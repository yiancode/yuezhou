/**
 * [INPUT]: depends on wordpress_api（URL/鉴权头/解析）, state::SipState（http 客户端与凭据库缓存）, rss_api::sha256_short, rss_db::RssArticle, social::{SocialFetchOutcome, SocialPostMeta, strip_tags_keep_breaks}
 * [OUTPUT]: exports connect（应用密码校验并存入钥匙串）、disconnect、list_sites、fetch_site（订阅刷新：公开文章，已登录时含 private 与会员可见正文）
 * [POS]: WordPress 订阅与登录的网络层。凭据按站点存于 credential_vault（槽位 wordpress:<站点>，JSON {username, appPassword}），只发给与站点同源的 REST 地址，且仅限 https（本机开发地址除外）。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use crate::rss_api::sha256_short;
use crate::rss_db::RssArticle;
use crate::social::{strip_tags_keep_breaks, SocialFetchOutcome, SocialPostMeta};
use crate::state::SipState;
use crate::wordpress_api::{self as api, ApiRoot, WpCredentials, WpSiteInfo};
use anyhow::{anyhow, Result};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
static ROOTS: Lazy<Mutex<HashMap<String, (ApiRoot, WpSiteInfo)>>> = Lazy::new(|| Mutex::new(HashMap::new()));

fn user_agent() -> String {
    format!("{}/{} (WordPress reader)", crate::brand::SLUG, env!("CARGO_PKG_VERSION"))
}

pub fn load_credentials(state: &SipState, site: &str) -> Option<WpCredentials> {
    let raw = crate::social::get_secret(state, &api::credential_slot(site))?;
    serde_json::from_str(&raw).ok()
}

/// Sites with saved credentials: `[{site, username}]` (never the password).
pub fn list_sites(state: &SipState) -> Vec<Value> {
    let keys = state.local_keys.lock();
    let mut out: Vec<Value> = keys
        .iter()
        .filter_map(|(slot, raw)| {
            let site = slot.strip_prefix(api::CREDENTIAL_SLOT_PREFIX)?;
            let creds: WpCredentials = serde_json::from_str(raw).ok()?;
            Some(json!({ "site": site, "username": creds.username }))
        })
        .collect();
    out.sort_by(|a, b| a["site"].as_str().cmp(&b["site"].as_str()));
    out
}

async fn get_json(state: &SipState, url: &str, auth: Option<&WpCredentials>) -> Result<(u16, Value, Option<String>)> {
    let mut req = state
        .http()
        .get(url)
        .timeout(REQUEST_TIMEOUT)
        .header("User-Agent", user_agent())
        .header("Accept", "application/json");
    if let Some(c) = auth {
        // reqwest drops Authorization on redirects to another host or port.
        req = req.header("Authorization", api::basic_auth_header(c));
    }
    let resp = req.send().await.map_err(|e| anyhow!("无法连接 WordPress 站点：{e}"))?;
    let status = resp.status().as_u16();
    let link = resp
        .headers()
        .get("link")
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let text = resp.text().await.unwrap_or_default();
    let body = serde_json::from_str(&text).unwrap_or(Value::Null);
    Ok((status, body, link))
}

fn root_from_advertised(url: &str, site: &str) -> ApiRoot {
    if url.contains("rest_route=") {
        ApiRoot::Query(site.to_string())
    } else {
        ApiRoot::Path(url.to_string())
    }
}

async fn try_root(state: &SipState, root: &ApiRoot) -> Result<Option<WpSiteInfo>, (u16, String)> {
    match get_json(state, &root.endpoint("", &[]), None).await {
        Ok((200, body, _)) => Ok(api::parse_site_info(&body)),
        Ok((status, _, _)) => Err((status, String::new())),
        Err(e) => Err((0, e.to_string())),
    }
}

/// Finds the REST root of a normalized site (`/wp-json/`, then `?rest_route=`, then the home page's Link header).
pub async fn discover(state: &SipState, site: &str) -> Result<(ApiRoot, WpSiteInfo)> {
    if let Some(hit) = ROOTS.lock().get(site).cloned() {
        return Ok(hit);
    }
    let mut candidates = api::api_root_candidates(site);
    if let Ok((_, _, Some(link))) = get_json(state, &format!("{site}/"), None).await {
        if let Some(url) = api::api_root_from_link_header(&link) {
            let advertised = root_from_advertised(&url, site);
            if !candidates.contains(&advertised) {
                candidates.insert(0, advertised);
            }
        }
    }
    let mut last = (0u16, String::new());
    for root in candidates {
        match try_root(state, &root).await {
            Ok(Some(info)) => {
                ROOTS.lock().insert(site.to_string(), (root.clone(), info.clone()));
                return Ok((root, info));
            }
            Ok(None) => last = (200, "返回的不是 WordPress REST 索引".to_string()),
            Err(e) => last = e,
        }
    }
    let detail = match last {
        (0, msg) => msg,
        (status, msg) if msg.is_empty() => format!("HTTP {status}"),
        (_, msg) => msg,
    };
    Err(anyhow!(
        "没有在 {site} 找到 WordPress REST API（{detail}）。请确认这是 WordPress 站点，且未禁用 /wp-json/"
    ))
}

fn same_origin(root: &ApiRoot, site: &str) -> bool {
    root.origin().is_some() && root.origin() == api::origin_of(site)
}

/// Verifies username + Application Password against `/wp/v2/users/me` and stores them in the keychain.
pub async fn connect(state: &SipState, site_raw: &str, username: &str, app_password: &str) -> Result<Value> {
    let site = api::normalize_site_url(site_raw)?;
    let username = username.trim();
    let app_password = app_password.trim();
    if username.is_empty() || app_password.is_empty() {
        return Err(anyhow!("请填写用户名和应用密码（在站点后台「用户 → 个人资料 → 应用密码」生成）"));
    }
    let (root, info) = discover(state, &site).await?;
    if !same_origin(&root, &site) {
        return Err(anyhow!(
            "该站点的 REST API 不在同一域名下，为避免把应用密码发给第三方，暂不支持登录；仍可不登录订阅公开文章"
        ));
    }
    let creds = WpCredentials { username: username.to_string(), app_password: app_password.to_string() };
    let url = root.endpoint("wp/v2/users/me", &[("context", "edit".to_string())]);
    let (status, body, _) = get_json(state, &url, Some(&creds)).await?;
    if status != 200 {
        return Err(anyhow!(api::describe_error(status, &body)));
    }
    let user = api::parse_user(&body).ok_or_else(|| anyhow!("WordPress 返回了无法识别的用户信息"))?;
    state.set_local_api_key(&api::credential_slot(&site), &serde_json::to_string(&creds)?)?;
    Ok(json!({
        "site": site,
        "siteName": info.name,
        "subscribeInput": format!("{}{site}", api::TARGET_PREFIX),
        "user": { "name": user.name, "username": user.username, "roles": user.roles },
        "sites": list_sites(state),
    }))
}

pub fn disconnect(state: &SipState, site_raw: &str) -> Result<Value> {
    let site = api::normalize_site_url(site_raw)?;
    state.set_local_api_key(&api::credential_slot(&site), "")?;
    Ok(json!({ "ok": true, "sites": list_sites(state) }))
}

async fn fetch_posts(state: &SipState, root: &ApiRoot, auth: Option<&WpCredentials>, with_private: bool) -> Result<(u16, Value)> {
    let mut q = vec![
        ("per_page", api::POSTS_PER_PAGE.to_string()),
        ("orderby", "date".to_string()),
        ("order", "desc".to_string()),
        ("_embed", "author,wp:featuredmedia".to_string()),
    ];
    if with_private {
        q.push(("status", "publish,private".to_string()));
    }
    let (status, body, _) = get_json(state, &root.endpoint("wp/v2/posts", &q), auth).await?;
    Ok((status, body))
}

/// Latest posts of a subscribed site. Signed in: private posts (when the account may read them) and
/// member-only content; if the saved password stopped working the public posts are still shown with a notice.
pub async fn fetch_site(state: &SipState, feed_id: &str, site: &str) -> Result<SocialFetchOutcome> {
    let (root, info) = discover(state, site).await?;
    let creds = load_credentials(state, site).filter(|_| same_origin(&root, site));
    let mut notice = None;
    let (mut status, mut body) = (0u16, Value::Null);
    if let Some(c) = creds.as_ref() {
        (status, body) = fetch_posts(state, &root, Some(c), true).await?;
        if matches!(status, 400 | 403) {
            // Not allowed to list private posts: published posts, still authenticated for member content.
            (status, body) = fetch_posts(state, &root, Some(c), false).await?;
        }
        if status == 401 {
            notice = Some("WordPress 应用密码已失效，当前只显示公开文章；请在「设置 → 社交平台 → WordPress」重新登录".to_string());
        }
    }
    if creds.is_none() || status == 401 {
        (status, body) = fetch_posts(state, &root, None, false).await?;
    }
    if status != 200 {
        return Err(anyhow!(api::describe_error(status, &body)));
    }
    let site_name = if info.name.trim().is_empty() { site.to_string() } else { info.name.clone() };
    let site_hash = sha256_short(site);
    let articles = api::parse_posts(&body)
        .into_iter()
        .map(|p| to_article(feed_id, &site_name, site, &site_hash, p))
        .collect();
    Ok(SocialFetchOutcome {
        title: site_name,
        avatar: None,
        site_url: Some(if info.home.is_empty() { site.to_string() } else { info.home }),
        articles,
        fetch_mode: if creds.is_some() && notice.is_none() { "wordpress_auth" } else { "wordpress_public" },
        notice,
    })
}

fn to_article(feed_id: &str, site_name: &str, site: &str, site_hash: &str, p: api::WpPost) -> RssArticle {
    let summary = if p.protected {
        "这篇文章受密码保护，请打开原文输入密码阅读。".to_string()
    } else if !p.excerpt.is_empty() {
        p.excerpt.chars().take(280).collect()
    } else {
        strip_tags_keep_breaks(&p.content_html).chars().take(280).collect()
    };
    let mut labels = vec!["WordPress".to_string()];
    if p.status == "private" {
        labels.push("私密".to_string());
    }
    let meta = SocialPostMeta {
        platform: "wordpress".to_string(),
        author: if p.author.is_empty() { site_name.to_string() } else { p.author.clone() },
        handle: site.trim_start_matches("https://").trim_start_matches("http://").to_string(),
        images: p.featured_image.iter().cloned().collect(),
        ..Default::default()
    };
    let words = strip_tags_keep_breaks(&p.content_html).chars().count();
    RssArticle {
        id: format!("social:wp:{site_hash}:{}", p.id),
        source_id: feed_id.to_string(),
        source_name: site_name.to_string(),
        origin: "social".to_string(),
        title: if p.title.is_empty() { "（无标题）".to_string() } else { p.title },
        summary,
        link: p.link,
        image: p.featured_image,
        published: Some(p.published),
        published_ts: p.published_ts,
        content_html: (!p.content_html.trim().is_empty()).then_some(p.content_html),
        labels,
        reading_minutes: ((words / 400) as i32).max(1),
        social_meta_json: serde_json::to_string(&meta).ok(),
        ..Default::default()
    }
}

/// Settings view: saved sites and whether the store can persist new credentials.
pub fn status(state: &SipState) -> Value {
    json!({
        "sites": list_sites(state),
        "credentialStore": state.credentials.backend_label(),
    })
}
