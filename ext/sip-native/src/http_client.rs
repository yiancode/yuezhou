/**
 * [INPUT]: depends on subcast_core::net::{effective_proxy, refresh_system_proxy}, reqwest::ClientBuilder, parking_lot::RwLock
 * [OUTPUT]: exports client(), build_with_proxy(), invalidate(), and SOCKS/NoProxy helpers
 * [POS]: Dynamic proxy-aware HTTP client hub for ext/sip-native so OS/app proxy switches take effect within 5s across RSS, Social, WebDAV, BookMeta, and Cards
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use anyhow::Result;
use once_cell::sync::Lazy;
use parking_lot::RwLock;
use std::time::{Duration, Instant};

const CACHE_TTL: Duration = Duration::from_secs(5);
const SIP_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

struct CachedClient {
    proxy_key: String,
    checked_at: Option<Instant>,
    client: Option<reqwest::Client>,
}

static STATE: Lazy<RwLock<CachedClient>> = Lazy::new(|| {
    RwLock::new(CachedClient {
        proxy_key: String::new(),
        checked_at: None,
        client: None,
    })
});

static FALLBACK_DIRECT: Lazy<reqwest::Client> = Lazy::new(|| {
    base_builder()
        .no_proxy()
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
});

fn base_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .user_agent(SIP_UA)
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(18))
        .timeout(Duration::from_secs(24))
        .pool_idle_timeout(Duration::from_secs(15))
        .tcp_keepalive(Duration::from_secs(30))
        .gzip(true)
        .brotli(true)
}

/// Rewrites `socks5://` and `socks4://` to remote-DNS variants so reqwest resolves hostnames on the proxy side.
pub fn for_reqwest_proxy(url: &str) -> String {
    let trimmed = url.trim();
    if let Some((scheme, rest)) = trimmed.split_once("://") {
        if scheme.eq_ignore_ascii_case("socks5") {
            return format!("socks5h://{rest}");
        }
        if scheme.eq_ignore_ascii_case("socks4") {
            return format!("socks4a://{rest}");
        }
    }
    trimmed.to_string()
}

fn no_proxy_rules() -> Option<reqwest::NoProxy> {
    let mut items = vec![
        "localhost".to_string(),
        "127.0.0.1".to_string(),
        "::1".to_string(),
    ];
    for key in ["NO_PROXY", "no_proxy"] {
        if let Ok(raw) = std::env::var(key) {
            for part in raw.split(',') {
                let p = part.trim();
                if !p.is_empty() && !items.iter().any(|x| x == p) {
                    items.push(p.to_string());
                }
            }
        }
    }
    reqwest::NoProxy::from_string(&items.join(","))
}

/// Applies the active explicit or OS system proxy (from `subcast_core::net::effective_proxy`) onto `builder`.
pub fn apply_proxy(mut builder: reqwest::ClientBuilder, proxy_url: &str) -> reqwest::ClientBuilder {
    builder = builder.no_proxy();
    let trimmed = proxy_url.trim();
    if !trimmed.is_empty() {
        let target = for_reqwest_proxy(trimmed);
        if let Ok(p) = reqwest::Proxy::all(&target) {
            builder = builder.proxy(p.no_proxy(no_proxy_rules()));
        }
    }
    builder
}

/// Builds a custom `reqwest::Client` using the currently active proxy configuration.
pub fn build_with_proxy(builder: reqwest::ClientBuilder) -> Result<reqwest::Client> {
    let proxy_url = subcast_core::net::effective_proxy();
    Ok(apply_proxy(builder, &proxy_url).build()?)
}

/// Returns the shared proxy-aware `reqwest::Client`, refreshing when TTL expires or proxy changes.
pub fn client() -> reqwest::Client {
    {
        let st = STATE.read();
        if let (Some(at), Some(c)) = (st.checked_at, &st.client) {
            if at.elapsed() < CACHE_TTL {
                return c.clone();
            }
        }
    }

    let proxy_url = subcast_core::net::effective_proxy();
    let now = Instant::now();
    {
        let st = STATE.read();
        if st.proxy_key == proxy_url {
            if let Some(c) = st.client.clone() {
                drop(st);
                let mut w = STATE.write();
                if w.proxy_key == proxy_url {
                    w.checked_at = Some(now);
                    if let Some(existing) = &w.client {
                        return existing.clone();
                    }
                }
                return c;
            }
        }
    }

    let built = apply_proxy(base_builder(), &proxy_url)
        .build()
        .unwrap_or_else(|_| FALLBACK_DIRECT.clone());
    let mut w = STATE.write();
    w.proxy_key = proxy_url;
    w.checked_at = Some(now);
    w.client = Some(built.clone());
    built
}

/// Clears the cached client so the next request immediately picks up updated proxy settings.
pub fn invalidate() {
    subcast_core::net::refresh_system_proxy();
    let mut w = STATE.write();
    w.checked_at = None;
    w.client = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_socks_schemes_for_remote_dns() {
        assert_eq!(for_reqwest_proxy("socks5://127.0.0.1:1080"), "socks5h://127.0.0.1:1080");
        assert_eq!(for_reqwest_proxy("SOCKS5://127.0.0.1:1080"), "socks5h://127.0.0.1:1080");
        assert_eq!(for_reqwest_proxy("socks4://127.0.0.1:1080"), "socks4a://127.0.0.1:1080");
        assert_eq!(for_reqwest_proxy("http://127.0.0.1:7897"), "http://127.0.0.1:7897");
    }

    #[test]
    fn invalidation_clears_cached_client() {
        let _ = client();
        assert!(STATE.read().client.is_some());
        invalidate();
        assert!(STATE.read().client.is_none());
        let _ = client();
        assert!(STATE.read().client.is_some());
    }
}
