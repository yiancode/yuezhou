/**
 * [INPUT]: depends on serde_json, base64, chrono, anyhow（纯函数，无网络、无 SipState）
 * [OUTPUT]: exports normalize_site_url、origin_of、is_local_host、ApiRoot（/wp-json/ 与 ?rest_route= 两种形态）、api_root_candidates、api_root_from_link_header、
 *           basic_auth_header、credential_slot、WpCredentials、WpSiteInfo / WpUser / WpPost 与 parse_site_info / parse_user / parse_posts / parse_error、html_to_text
 * [POS]: WordPress 订阅与登录的协议层（REST API v2 + Application Passwords，WordPress 5.6+）。wordpress.rs 负责请求与入库；本文件只做 URL、鉴权头与 JSON 解析，便于离线单测。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use anyhow::{anyhow, Result};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Prefix of a WordPress subscription's canonical address: `wordpress:https://example.com/blog`.
pub const TARGET_PREFIX: &str = "wordpress:";
/// Vault slot prefix; the slot is `wordpress:<origin + path>` of the site.
pub const CREDENTIAL_SLOT_PREFIX: &str = "wordpress:";
pub const POSTS_PER_PAGE: u32 = 20;

/// Username + Application Password for one site (stored as JSON in the credential vault).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WpCredentials {
    pub username: String,
    pub app_password: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WpSiteInfo {
    pub name: String,
    pub description: String,
    pub home: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WpUser {
    pub id: i64,
    pub name: String,
    pub username: String,
    pub roles: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WpPost {
    pub id: i64,
    pub title: String,
    pub link: String,
    pub published: String,
    pub published_ts: i64,
    pub status: String,
    pub excerpt: String,
    pub content_html: String,
    pub author: String,
    pub featured_image: Option<String>,
    /// Password-protected: the content is not served without the post password.
    pub protected: bool,
}

pub fn is_local_host(host: &str) -> bool {
    let h = host.trim_matches(|c| c == '[' || c == ']').to_ascii_lowercase();
    h == "localhost" || h == "127.0.0.1" || h == "::1" || h.ends_with(".localhost") || h.ends_with(".local") || h.ends_with(".test")
}

fn split_url(url: &str) -> Option<(&str, &str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    Some((scheme, authority, path))
}

fn host_of_authority(authority: &str) -> &str {
    let no_user = authority.rsplit('@').next().unwrap_or(authority);
    if no_user.starts_with('[') {
        return no_user.split(']').next().map(|h| h.trim_start_matches('[')).unwrap_or(no_user);
    }
    no_user.split(':').next().unwrap_or(no_user)
}

/// `scheme://host[:port]` of a URL, lower-cased.
pub fn origin_of(url: &str) -> Option<String> {
    let (scheme, authority, _) = split_url(url.trim())?;
    if authority.is_empty() {
        return None;
    }
    Some(format!("{}://{}", scheme.to_ascii_lowercase(), authority.to_ascii_lowercase()))
}

/// Turns what a user pastes (domain, home page, admin or REST URL) into the site base: `https://host[/path]`
/// without a trailing slash. Application Passwords only travel over HTTPS, so `http://` is accepted only for
/// local development hosts.
pub fn normalize_site_url(raw: &str) -> Result<String> {
    let mut s = raw.trim().trim_start_matches(TARGET_PREFIX).trim().to_string();
    if s.is_empty() {
        return Err(anyhow!("请填写 WordPress 站点地址"));
    }
    if !s.contains("://") {
        s = format!("https://{s}");
    }
    let (scheme, authority, path) = split_url(&s).ok_or_else(|| anyhow!("站点地址无法识别：{raw}"))?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return Err(anyhow!("站点地址需要以 https:// 开头"));
    }
    if authority.is_empty() || authority.contains('@') {
        return Err(anyhow!("站点地址无法识别：{raw}"));
    }
    let host = host_of_authority(authority);
    if scheme == "http" && !is_local_host(host) {
        return Err(anyhow!("为保护账号密码，WordPress 站点必须使用 https://（本机开发地址除外）"));
    }
    let path = path.split(['?', '#']).next().unwrap_or("");
    // Keep the segments before the first WordPress-internal one (`/blog/wp-admin/…` → `/blog`).
    let mut kept: Vec<&str> = Vec::new();
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        let low = seg.to_ascii_lowercase();
        if matches!(low.as_str(), "wp-json" | "wp-admin" | "wp-login.php" | "feed" | "index.php") {
            break;
        }
        kept.push(seg);
    }
    let path = if kept.is_empty() { String::new() } else { format!("/{}", kept.join("/")) };
    Ok(format!("{scheme}://{}{path}", authority.to_ascii_lowercase()))
}

/// The vault slot holding a site's credentials.
pub fn credential_slot(site: &str) -> String {
    format!("{CREDENTIAL_SLOT_PREFIX}{site}")
}

/// Where the REST API answers: `https://site/wp-json/` (pretty permalinks) or `https://site/?rest_route=/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApiRoot {
    Path(String),
    Query(String),
}

impl ApiRoot {
    /// Full URL of `route` (e.g. `wp/v2/posts`) with query parameters.
    pub fn endpoint(&self, route: &str, query: &[(&str, String)]) -> String {
        let route = route.trim_start_matches('/');
        let params: Vec<String> = query
            .iter()
            .map(|(k, v)| format!("{}={}", k, urlencode(v)))
            .collect();
        match self {
            ApiRoot::Path(root) => {
                let base = format!("{}/{route}", root.trim_end_matches('/'));
                if params.is_empty() { base } else { format!("{base}?{}", params.join("&")) }
            }
            ApiRoot::Query(site) => {
                let mut url = format!("{}/?rest_route=/{route}", site.trim_end_matches('/'));
                for p in params {
                    url.push('&');
                    url.push_str(&p);
                }
                url
            }
        }
    }

    pub fn origin(&self) -> Option<String> {
        match self {
            ApiRoot::Path(u) | ApiRoot::Query(u) => origin_of(u),
        }
    }
}

fn urlencode(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for b in v.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b',' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Roots to try, in order, for a normalized site base.
pub fn api_root_candidates(site: &str) -> Vec<ApiRoot> {
    vec![ApiRoot::Path(format!("{site}/wp-json/")), ApiRoot::Query(site.to_string())]
}

/// The REST root a WordPress home page advertises: `Link: <https://site/wp-json/>; rel="https://api.w.org/"`.
pub fn api_root_from_link_header(link: &str) -> Option<String> {
    for part in link.split(',') {
        let part = part.trim();
        if !part.contains("rel=\"https://api.w.org/\"") {
            continue;
        }
        let start = part.find('<')? + 1;
        let end = part[start..].find('>')? + start;
        let url = part[start..end].trim();
        if url.starts_with("https://") || url.starts_with("http://") {
            return Some(url.to_string());
        }
    }
    None
}

/// `Authorization` value for an Application Password (spaces inside it are fine; WordPress ignores them).
pub fn basic_auth_header(creds: &WpCredentials) -> String {
    let raw = format!("{}:{}", creds.username.trim(), creds.app_password.trim());
    format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(raw))
}

/// `(code, message)` of a WordPress REST error body (`{"code":"rest_forbidden","message":"…","data":{"status":403}}`).
pub fn parse_error(v: &Value) -> Option<(String, String)> {
    let code = v.get("code")?.as_str()?.to_string();
    let message = v.get("message").and_then(Value::as_str).map(html_to_text).unwrap_or_default();
    Some((code, message))
}

/// A readable Chinese explanation of a failed request.
pub fn describe_error(status: u16, body: &Value) -> String {
    let (code, message) = parse_error(body).unwrap_or_default();
    match (status, code.as_str()) {
        (401, _) | (_, "invalid_username") | (_, "incorrect_password") | (_, "rest_not_logged_in") => {
            "WordPress 拒绝了用户名或应用密码（Application Password），请在站点后台「用户 → 个人资料 → 应用密码」重新生成后再试".into()
        }
        (403, _) | (_, "rest_forbidden") | (_, "rest_cannot_view") => {
            format!("WordPress 拒绝访问（{code}）：该账号没有读取权限或站点禁用了 REST API")
        }
        (404, _) | (_, "rest_no_route") => "该站点没有开放 WordPress REST API（/wp-json/），无法用应用密码登录".into(),
        _ if !message.is_empty() => format!("WordPress 返回错误（HTTP {status}，{code}）：{message}"),
        _ => format!("WordPress 返回错误（HTTP {status}）"),
    }
}

pub fn parse_site_info(v: &Value) -> Option<WpSiteInfo> {
    // A REST index has `namespaces`; anything else (an HTML page, a 404 JSON) is not WordPress.
    let namespaces = v.get("namespaces")?.as_array()?;
    if !namespaces.iter().any(|n| n.as_str() == Some("wp/v2")) {
        return None;
    }
    Some(WpSiteInfo {
        name: v.get("name").and_then(Value::as_str).map(html_to_text).unwrap_or_default(),
        description: v.get("description").and_then(Value::as_str).map(html_to_text).unwrap_or_default(),
        home: v
            .get("home")
            .or_else(|| v.get("url"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
    })
}

pub fn parse_user(v: &Value) -> Option<WpUser> {
    let id = v.get("id")?.as_i64()?;
    Some(WpUser {
        id,
        name: v.get("name").and_then(Value::as_str).map(html_to_text).unwrap_or_default(),
        username: v
            .get("username")
            .or_else(|| v.get("slug"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        roles: v
            .get("roles")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
            .unwrap_or_default(),
    })
}

fn rendered(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(|f| f.get("rendered").or(Some(f)))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// `date_gmt` (`2024-05-01T08:00:00`, UTC without offset) or `date` with an offset → Unix milliseconds.
pub fn parse_wp_date(date_gmt: Option<&str>, date: Option<&str>) -> i64 {
    if let Some(d) = date_gmt.filter(|d| !d.is_empty()) {
        if let Ok(t) = chrono::NaiveDateTime::parse_from_str(d, "%Y-%m-%dT%H:%M:%S") {
            return t.and_utc().timestamp_millis();
        }
    }
    if let Some(d) = date.filter(|d| !d.is_empty()) {
        if let Ok(t) = chrono::DateTime::parse_from_rfc3339(d) {
            return t.timestamp_millis();
        }
        if let Ok(t) = chrono::NaiveDateTime::parse_from_str(d, "%Y-%m-%dT%H:%M:%S") {
            return t.and_utc().timestamp_millis();
        }
    }
    0
}

/// Posts from `/wp/v2/posts?_embed` (author name and featured image come from `_embedded`).
pub fn parse_posts(v: &Value) -> Vec<WpPost> {
    let Some(arr) = v.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|p| {
            let id = p.get("id")?.as_i64()?;
            let link = p.get("link").and_then(Value::as_str).unwrap_or_default().to_string();
            let date_gmt = p.get("date_gmt").and_then(Value::as_str);
            let date = p.get("date").and_then(Value::as_str);
            let protected = p
                .get("content")
                .and_then(|c| c.get("protected"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let embedded = p.get("_embedded");
            let author = embedded
                .and_then(|e| e.get("author"))
                .and_then(|a| a.get(0))
                .and_then(|a| a.get("name"))
                .and_then(Value::as_str)
                .map(html_to_text)
                .unwrap_or_default();
            let featured_image = embedded
                .and_then(|e| e.get("wp:featuredmedia"))
                .and_then(|m| m.get(0))
                .and_then(|m| m.get("source_url"))
                .and_then(Value::as_str)
                .or_else(|| p.get("jetpack_featured_media_url").and_then(Value::as_str))
                .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
                .map(String::from);
            let content_html = if protected { String::new() } else { rendered(p, "content") };
            Some(WpPost {
                id,
                title: html_to_text(&rendered(p, "title")),
                link,
                published: date_gmt.or(date).unwrap_or_default().to_string(),
                published_ts: parse_wp_date(date_gmt, date),
                status: p.get("status").and_then(Value::as_str).unwrap_or("publish").to_string(),
                excerpt: html_to_text(&rendered(p, "excerpt")),
                content_html,
                author,
                featured_image,
                protected,
            })
        })
        .collect()
}

fn decode_entity(entity: &str) -> Option<char> {
    match entity {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        "hellip" => Some('…'),
        "mdash" => Some('—'),
        "ndash" => Some('–'),
        "lsquo" => Some('‘'),
        "rsquo" => Some('’'),
        "ldquo" => Some('“'),
        "rdquo" => Some('”'),
        _ => {
            let num = entity.strip_prefix('#')?;
            let code = if let Some(hex) = num.strip_prefix('x').or_else(|| num.strip_prefix('X')) {
                u32::from_str_radix(hex, 16).ok()?
            } else {
                num.parse().ok()?
            };
            char::from_u32(code)
        }
    }
}

/// Strips tags and decodes common entities; collapses whitespace.
pub fn html_to_text(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                text.push(' ');
            }
            _ if !in_tag => text.push(ch),
            _ => {}
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find(';').filter(|&j| j <= 10) {
            Some(j) => match decode_entity(&after[..j]) {
                Some(c) => {
                    out.push(c);
                    rest = &after[j + 1..];
                }
                None => {
                    out.push('&');
                    rest = after;
                }
            },
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_what_users_paste() {
        assert_eq!(normalize_site_url("example.com").unwrap(), "https://example.com");
        assert_eq!(normalize_site_url("https://Example.com/").unwrap(), "https://example.com");
        assert_eq!(normalize_site_url("https://example.com/blog/wp-admin/profile.php").unwrap(), "https://example.com/blog");
        assert_eq!(normalize_site_url("https://example.com/wp-json/wp/v2/posts?x=1").unwrap(), "https://example.com");
        assert_eq!(normalize_site_url("wordpress:https://example.com/news/feed/").unwrap(), "https://example.com/news");
        assert_eq!(normalize_site_url("http://localhost:8080/").unwrap(), "http://localhost:8080");
        assert_eq!(normalize_site_url("https://example.com/feedback-blog/").unwrap(), "https://example.com/feedback-blog");
        assert!(normalize_site_url("http://example.com").is_err());
        assert!(normalize_site_url("ftp://example.com").is_err());
        assert!(normalize_site_url("https://user:pw@example.com").is_err());
        assert!(normalize_site_url("  ").is_err());
    }

    #[test]
    fn builds_rest_endpoints_for_both_root_styles() {
        let q = [("per_page", "20".to_string()), ("_embed", "author,wp:featuredmedia".to_string())];
        assert_eq!(
            ApiRoot::Path("https://example.com/wp-json/".into()).endpoint("wp/v2/posts", &q),
            "https://example.com/wp-json/wp/v2/posts?per_page=20&_embed=author,wp%3Afeaturedmedia"
        );
        assert_eq!(
            ApiRoot::Query("https://example.com/blog".into()).endpoint("/wp/v2/users/me", &[("context", "edit".into())]),
            "https://example.com/blog/?rest_route=/wp/v2/users/me&context=edit"
        );
        let c = api_root_candidates("https://example.com/blog");
        assert_eq!(c, vec![ApiRoot::Path("https://example.com/blog/wp-json/".into()), ApiRoot::Query("https://example.com/blog".into())]);
        assert_eq!(c[0].endpoint("", &[]), "https://example.com/blog/wp-json/");
        assert_eq!(c[1].endpoint("", &[]), "https://example.com/blog/?rest_route=/");
        assert_eq!(origin_of("https://Example.com:8443/x/y").as_deref(), Some("https://example.com:8443"));
    }

    #[test]
    fn reads_api_root_from_link_header() {
        let h = r#"<https://example.com/wp-json/>; rel="https://api.w.org/", <https://example.com/?p=1>; rel=shortlink"#;
        assert_eq!(api_root_from_link_header(h).as_deref(), Some("https://example.com/wp-json/"));
        assert_eq!(api_root_from_link_header("<https://x/>; rel=shortlink"), None);
    }

    #[test]
    fn basic_auth_for_application_passwords() {
        let c = WpCredentials { username: "editor".into(), app_password: "abcd efgh ijkl mnop".into() };
        assert_eq!(basic_auth_header(&c), "Basic ZWRpdG9yOmFiY2QgZWZnaCBpamtsIG1ub3A=");
        assert_eq!(credential_slot("https://example.com/blog"), "wordpress:https://example.com/blog");
    }

    #[test]
    fn parses_index_user_and_errors() {
        let idx = json!({"name":"Tom &amp; Jerry","description":"A <b>blog</b>","home":"https://example.com","namespaces":["oembed/1.0","wp/v2"]});
        let info = parse_site_info(&idx).unwrap();
        assert_eq!(info.name, "Tom & Jerry");
        assert_eq!(info.description, "A blog");
        assert!(parse_site_info(&json!({"name":"x","namespaces":["other/v1"]})).is_none());
        assert!(parse_site_info(&json!({"code":"rest_no_route"})).is_none());

        let me = json!({"id":7,"name":"Editor","username":"editor","roles":["editor"]});
        assert_eq!(parse_user(&me).unwrap(), WpUser { id: 7, name: "Editor".into(), username: "editor".into(), roles: vec!["editor".into()] });

        let err = json!({"code":"incorrect_password","message":"The provided password is an invalid application password.","data":{"status":401}});
        assert_eq!(parse_error(&err).unwrap().0, "incorrect_password");
        assert!(describe_error(401, &err).contains("应用密码"));
        assert!(describe_error(404, &json!({"code":"rest_no_route"})).contains("REST API"));
    }

    #[test]
    fn parses_posts_with_embeds_private_and_protected() {
        let posts = json!([
            {
                "id": 11, "date": "2024-05-01T16:00:00", "date_gmt": "2024-05-01T08:00:00",
                "link": "https://example.com/hello/", "status": "publish",
                "title": {"rendered": "Hello &#8220;World&#8221;"},
                "excerpt": {"rendered": "<p>Short &hellip;</p>\n"},
                "content": {"rendered": "<p>Body</p>", "protected": false},
                "_embedded": {
                    "author": [{"name": "Alice"}],
                    "wp:featuredmedia": [{"source_url": "https://example.com/a.jpg"}]
                }
            },
            {
                "id": 12, "date_gmt": "2024-05-02T00:00:00", "link": "https://example.com/members/",
                "status": "private", "title": {"rendered": "Private: Members"},
                "excerpt": {"rendered": ""}, "content": {"rendered": "<p>Secret body</p>", "protected": false}
            },
            {
                "id": 13, "date_gmt": "2024-05-03T00:00:00", "link": "https://example.com/locked/",
                "title": {"rendered": "Locked"}, "excerpt": {"rendered": "<p>There is no excerpt because this is a protected post.</p>"},
                "content": {"rendered": "", "protected": true}
            },
            {"no_id": true}
        ]);
        let got = parse_posts(&posts);
        assert_eq!(got.len(), 3);
        assert_eq!(got[0].title, "Hello “World”");
        assert_eq!(got[0].excerpt, "Short …");
        assert_eq!(got[0].author, "Alice");
        assert_eq!(got[0].featured_image.as_deref(), Some("https://example.com/a.jpg"));
        assert_eq!(got[0].published_ts, 1_714_550_400_000);
        assert_eq!(got[1].status, "private");
        assert_eq!(got[1].content_html, "<p>Secret body</p>");
        assert!(got[2].protected && got[2].content_html.is_empty());
        assert!(parse_posts(&json!({"code":"rest_forbidden"})).is_empty());
    }

    #[test]
    fn html_to_text_handles_entities_and_tags() {
        assert_eq!(html_to_text("<p>a&nbsp;&amp;&nbsp;b</p><p>c &#x4F60;&#22909;</p>"), "a & b c 你好");
        assert_eq!(html_to_text("AT&T &unknown; x"), "AT&T &unknown; x");
    }
}
