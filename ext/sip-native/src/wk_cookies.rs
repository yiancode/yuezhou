/**
 * [INPUT]: depends on src/macos_cookies.m C ABI on macOS and serde/serde_json
 * [OUTPUT]: exports read_all_wk_cookies, clear_platform_wk_cookies, fetch_page_via_wkwebview, extract_platform_cookie (X/Weibo/Jike/Zhihu/Xiaohongshu/Bilibili/知识星球), Bilibili session helpers (bilibili_signed_in, extract_bilibili_cookie), and YouTube WebKit session bridge (has_youtube_login_cookies, youtube_signed_in, extract_youtube_cookie_header, format_youtube_netscape_jar, write_youtube_temp_cookie_file)
 * [POS]: Native WebKit cookie bridge in ext/sip-native powering one-click in-app X/Weibo/Jike login without DevTools or Keychain prompts
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use serde::Deserialize;

fn default_cookie_path() -> String {
    "/".to_string()
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WkCookieItem {
    pub name: String,
    pub value: String,
    pub domain: String,
    #[serde(default = "default_cookie_path")]
    pub path: String,
    #[serde(default)]
    pub expires: i64,
    #[serde(default)]
    pub http_only: bool,
    #[serde(default)]
    pub secure: bool,
}

#[cfg(target_os = "macos")]
mod ffi {
    use std::ffi::{CStr, CString};
    use std::os::raw::{c_char, c_int};

    unsafe extern "C" {
        fn sip_read_wk_cookies_json() -> *mut c_char;
        fn sip_clear_wk_cookies(domains_csv: *const c_char) -> c_int;
        fn sip_wk_fetch_page_json(
            url_cstr: *const c_char,
            js_expr_cstr: *const c_char,
            timeout_ms: c_int,
        ) -> *mut c_char;
        fn sip_wk_fetch_page_with_script(
            url_cstr: *const c_char,
            bootstrap_js_cstr: *const c_char,
            js_expr_cstr: *const c_char,
            timeout_ms: c_int,
        ) -> *mut c_char;
        fn sip_free_cstr(ptr: *mut c_char);
    }

    pub fn read_json() -> String {
        unsafe {
            let ptr = sip_read_wk_cookies_json();
            if ptr.is_null() {
                return "[]".to_string();
            }
            let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
            sip_free_cstr(ptr);
            s
        }
    }

    pub fn clear_domains(csv: &str) -> i32 {
        let Ok(c) = CString::new(csv) else {
            return 0;
        };
        unsafe { sip_clear_wk_cookies(c.as_ptr()) as i32 }
    }

    pub fn fetch_page_json(url: &str, js_expr: &str, timeout_ms: i32) -> Option<String> {
        let c_url = CString::new(url).ok()?;
        let c_js = CString::new(js_expr).ok()?;
        unsafe {
            let ptr = sip_wk_fetch_page_json(c_url.as_ptr(), c_js.as_ptr(), timeout_ms as c_int);
            if ptr.is_null() {
                return None;
            }
            let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
            sip_free_cstr(ptr);
            if s.trim().is_empty() { None } else { Some(s) }
        }
    }

    pub fn fetch_page_with_script(
        url: &str,
        bootstrap_js: &str,
        js_expr: &str,
        timeout_ms: i32,
    ) -> Option<String> {
        let c_url = CString::new(url).ok()?;
        let c_boot = CString::new(bootstrap_js).ok()?;
        let c_js = CString::new(js_expr).ok()?;
        unsafe {
            let ptr = sip_wk_fetch_page_with_script(
                c_url.as_ptr(),
                c_boot.as_ptr(),
                c_js.as_ptr(),
                timeout_ms as c_int,
            );
            if ptr.is_null() {
                return None;
            }
            let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
            sip_free_cstr(ptr);
            if s.trim().is_empty() { None } else { Some(s) }
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod ffi {
    pub fn read_json() -> String {
        "[]".to_string()
    }
    pub fn clear_domains(_csv: &str) -> i32 {
        0
    }
    pub fn fetch_page_json(_url: &str, _js_expr: &str, _timeout_ms: i32) -> Option<String> {
        None
    }
    pub fn fetch_page_with_script(
        _url: &str,
        _bootstrap_js: &str,
        _js_expr: &str,
        _timeout_ms: i32,
    ) -> Option<String> {
        None
    }
}

pub fn fetch_page_via_wkwebview(
    url: &str,
    js_expr: &str,
    timeout_ms: i32,
) -> Option<serde_json::Value> {
    let raw = ffi::fetch_page_json(url, js_expr, timeout_ms)?;
    serde_json::from_str::<serde_json::Value>(&raw).ok()
}

pub fn fetch_page_via_wkwebview_with_script(
    url: &str,
    bootstrap_js: &str,
    js_expr: &str,
    timeout_ms: i32,
) -> Option<serde_json::Value> {
    let raw = ffi::fetch_page_with_script(url, bootstrap_js, js_expr, timeout_ms)?;
    serde_json::from_str::<serde_json::Value>(&raw).ok()
}

pub fn read_all_wk_cookies() -> Vec<WkCookieItem> {
    let raw = ffi::read_json();
    serde_json::from_str::<Vec<WkCookieItem>>(&raw).unwrap_or_default()
}

pub fn clear_platform_wk_cookies(platform: &str) -> i32 {
    match platform {
        "x" => ffi::clear_domains("x.com,twitter.com"),
        "weibo" => ffi::clear_domains("weibo.cn,weibo.com,sina.com.cn"),
        "jike" => ffi::clear_domains("okjike.com,ruguoapp.com"),
        "zhihu" => ffi::clear_domains("zhihu.com,zhuanlan.zhihu.com"),
        "zsxq" => ffi::clear_domains("zsxq.com,wx.zsxq.com,api.zsxq.com"),
        "xiaohongshu" => ffi::clear_domains("xiaohongshu.com,www.xiaohongshu.com,edith.xiaohongshu.com"),
        "youtube" => ffi::clear_domains("youtube.com,google.com"),
        "bilibili" => ffi::clear_domains("bilibili.com,www.bilibili.com,api.bilibili.com,passport.bilibili.com,space.bilibili.com"),
        _ => 0,
    }
}

fn norm_domain(domain: &str) -> String {
    domain.trim().trim_start_matches('.').to_ascii_lowercase()
}

fn domain_matches(domain: &str, target: &str) -> bool {
    let d = norm_domain(domain);
    d == target || d.ends_with(&format!(".{target}"))
}

fn pick_cookie<'a>(
    cookies: &'a [WkCookieItem],
    name: &str,
    preferred_domains: &[&str],
) -> Option<&'a str> {
    for target in preferred_domains {
        if let Some(found) = cookies.iter().find(|c| {
            c.name.eq_ignore_ascii_case(name)
                && !c.value.trim().is_empty()
                && domain_matches(&c.domain, target)
        }) {
            return Some(found.value.trim());
        }
    }
    None
}

/// Extracts a ready-to-store cookie header for `"x"` or `"weibo"` from WebKit cookies.
/// Returns `None` until the real authenticated session cookie (`auth_token` for X, `SUB` for Weibo) exists.
pub fn extract_platform_cookie(platform: &str, cookies: &[WkCookieItem]) -> Option<String> {
    match platform {
        "x" => {
            let auth = pick_cookie(cookies, "auth_token", &["x.com", "twitter.com"])?;
            if auth.len() < 16 {
                return None;
            }
            let ct0 = pick_cookie(cookies, "ct0", &["x.com", "twitter.com"]);
            match ct0 {
                Some(c) if !c.is_empty() => Some(format!("auth_token={auth}; ct0={c}")),
                _ => Some(format!("auth_token={auth}")),
            }
        }
        "weibo" => {
            let sub = pick_cookie(cookies, "SUB", &["weibo.com", "weibo.cn"])?;
            if sub.len() < 10 {
                return None;
            }
            let has_strong_marker = ["SSOLoginState", "ALF", "SCF"]
                .iter()
                .any(|k| pick_cookie(cookies, k, &["weibo.com", "weibo.cn"]).is_some())
                || pick_cookie(cookies, "MLOGIN", &["weibo.com", "weibo.cn"]) == Some("1");
            let has_real_subp = pick_cookie(cookies, "SUBP", &["weibo.com", "weibo.cn"])
                .is_some_and(|subp| !subp.contains("M72-") && !sub.starts_with("_2AkM"));
            if !has_strong_marker && !has_real_subp {
                return None;
            }
            let mut parts = vec![format!("SUB={sub}")];
            for extra in ["SUBP", "SCF", "ALF", "SSOLoginState", "MLOGIN", "XSRF-TOKEN", "WBPSESS"] {
                if let Some(val) = pick_cookie(cookies, extra, &["weibo.com", "weibo.cn"]) {
                    parts.push(format!("{extra}={val}"));
                }
            }
            Some(parts.join("; "))
        }
        "jike" => {
            let tok = pick_cookie(cookies, "x-jike-access-token", &["okjike.com", "ruguoapp.com"])?;
            if tok.len() < 12 {
                return None;
            }
            let mut parts = vec![format!("x-jike-access-token={tok}")];
            for extra in ["x-jike-refresh-token", "jike_sess", "sensorsdata2015jssdkcross"] {
                if let Some(val) = pick_cookie(cookies, extra, &["okjike.com", "ruguoapp.com"]) {
                    parts.push(format!("{extra}={val}"));
                }
            }
            Some(parts.join("; "))
        }
        "zhihu" => {
            let zc0 = pick_cookie(cookies, "z_c0", &["zhihu.com", "www.zhihu.com", "zhuanlan.zhihu.com"])?;
            if zc0.len() < 12 {
                return None;
            }
            let mut parts = vec![format!("z_c0={zc0}")];
            for extra in ["d_c0", "_xsrf", "KLBRSID", "SESSIONID", "q_c1"] {
                if let Some(val) = pick_cookie(cookies, extra, &["zhihu.com", "www.zhihu.com"]) {
                    parts.push(format!("{extra}={val}"));
                }
            }
            Some(parts.join("; "))
        }
        "zsxq" => {
            let tok = pick_cookie(cookies, "zsxq_access_token", &["zsxq.com", "wx.zsxq.com", "api.zsxq.com"])?;
            crate::zsxq_api::extract_token(tok).map(|t| format!("zsxq_access_token={t}"))
        }
        "xiaohongshu" => {
            let web_sess = pick_cookie(cookies, "web_session", &["www.xiaohongshu.com", "xiaohongshu.com"])?;
            if web_sess.len() < 12 {
                return None;
            }
            let mut parts = vec![format!("web_session={web_sess}")];
            let mut seen = std::collections::HashSet::new();
            seen.insert("web_session".to_string());
            for c in cookies {
                if !domain_matches(&c.domain, "xiaohongshu.com") {
                    continue;
                }
                let name = c.name.trim();
                let val = c.value.trim();
                if name.is_empty() || val.is_empty() || !seen.insert(name.to_string()) {
                    continue;
                }
                parts.push(format!("{name}={val}"));
            }
            Some(parts.join("; "))
        }
        "bilibili" => {
            let sess = pick_cookie(cookies, "SESSDATA", &["bilibili.com", "www.bilibili.com", "api.bilibili.com"])?;
            if sess.len() < 12 {
                return None;
            }
            let mut parts = vec![format!("SESSDATA={sess}")];
            let mut seen = std::collections::HashSet::new();
            seen.insert("SESSDATA".to_string());
            for extra in [
                "bili_jct",
                "DedeUserID",
                "DedeUserID__ckMd5",
                "buvid3",
                "buvid4",
                "b_nut",
                "sid",
                "bili_ticket",
                "bili_ticket_expires",
            ] {
                if let Some(val) = pick_cookie(cookies, extra, &["bilibili.com", "www.bilibili.com"]) {
                    if seen.insert(extra.to_string()) {
                        parts.push(format!("{extra}={val}"));
                    }
                }
            }
            Some(parts.join("; "))
        }
        _ => None,
    }
}

fn is_youtube_or_google_domain(domain: &str) -> bool {
    domain_matches(domain, "youtube.com") || domain_matches(domain, "google.com")
}

fn now_unix_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Returns true iff Sip's shared WKWebView cookie store holds an active YouTube login session.
pub fn has_youtube_login_cookies(cookies: &[WkCookieItem]) -> bool {
    let now = now_unix_secs();
    let active = |c: &WkCookieItem| c.expires == 0 || c.expires > now;
    let has_login = cookies.iter().any(|c| {
        c.name == "LOGIN_INFO"
            && !c.value.trim().is_empty()
            && domain_matches(&c.domain, "youtube.com")
            && active(c)
    });
    let has_auth = cookies.iter().any(|c| {
        matches!(
            c.name.as_str(),
            "SAPISID" | "__Secure-3PAPISID" | "SID" | "__Secure-1PSID"
        ) && !c.value.trim().is_empty()
            && domain_matches(&c.domain, "youtube.com")
            && active(c)
    });
    has_login && has_auth
}

pub fn youtube_signed_in() -> bool {
    has_youtube_login_cookies(&read_all_wk_cookies())
}

/// Extracts a Cookie header string for `www.youtube.com` requests when signed in.
pub fn extract_youtube_cookie_header() -> Option<String> {
    let cookies = read_all_wk_cookies();
    if !has_youtube_login_cookies(&cookies) {
        return None;
    }
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let mut parts = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for c in &cookies {
        if !domain_matches(&c.domain, "youtube.com") {
            continue;
        }
        if c.expires != 0 && c.expires <= now_secs {
            continue;
        }
        let name = c.name.trim();
        let val = c.value.trim();
        if name.is_empty() || val.is_empty() || !seen.insert(name.to_string()) {
            continue;
        }
        parts.push(format!("{name}={val}"));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("; "))
    }
}

pub fn extract_bilibili_cookie() -> Option<String> {
    extract_platform_cookie("bilibili", &read_all_wk_cookies())
}

pub fn bilibili_signed_in() -> bool {
    extract_bilibili_cookie().is_some()
}

/// Formats YouTube + Google WebKit cookies into a Netscape cookie jar for `yt-dlp --cookies`.
pub fn format_youtube_netscape_jar(cookies: &[WkCookieItem]) -> String {
    let mut out = String::from("# Netscape HTTP Cookie File\n");
    for c in cookies {
        if !is_youtube_or_google_domain(&c.domain) || c.name.trim().is_empty() {
            continue;
        }
        let raw_domain = c.domain.trim().trim_start_matches('.');
        let host_only = c.name.starts_with("__Host-")
            || raw_domain.starts_with("www.")
            || raw_domain.starts_with("accounts.")
            || raw_domain.starts_with("m.");
        let (out_domain, include_subdomains) = if host_only {
            (raw_domain.to_string(), false)
        } else {
            (format!(".{raw_domain}"), true)
        };
        let clean = |s: &str| s.replace(['\t', '\n', '\r'], "");
        let path = if c.path.trim().is_empty() { "/" } else { c.path.trim() };
        out.push_str(&format!(
            "{}{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            if c.http_only { "#HttpOnly_" } else { "" },
            out_domain,
            if include_subdomains { "TRUE" } else { "FALSE" },
            clean(path),
            if c.secure { "TRUE" } else { "FALSE" },
            c.expires.max(0),
            clean(&c.name),
            clean(&c.value),
        ));
    }
    out
}

/// Writes a private (`0600`) temporary Netscape cookie jar for one `yt-dlp` job, or `None` when not signed in.
/// Caller (`subcast-core`) deletes the file immediately after the job ends.
pub fn write_youtube_temp_cookie_file() -> Option<std::path::PathBuf> {
    let cookies = read_all_wk_cookies();
    if !has_youtube_login_cookies(&cookies) {
        return None;
    }
    let text = format_youtube_netscape_jar(&cookies);
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "sip-yt-{}-{}-{}.txt",
        std::process::id(),
        now_unix_secs(),
        seq
    ));
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .ok()?;
        f.write_all(text.as_bytes()).ok()?;
    }
    #[cfg(not(unix))]
    {
        std::fs::write(&path, text).ok()?;
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(name: &str, value: &str, domain: &str, http_only: bool) -> WkCookieItem {
        WkCookieItem {
            name: name.into(),
            value: value.into(),
            domain: domain.into(),
            path: "/".into(),
            expires: 0,
            http_only,
            secure: true,
        }
    }

    #[test]
    fn extracts_x_httponly_auth_token_and_prefers_x_com_ct0() {
        let cookies = vec![
            mk("ct0", "old_twitter_ct0", ".twitter.com", false),
            mk("ct0", "fresh_x_ct0_999", ".x.com", false),
            mk("auth_token", "0123456789abcdef0123456789abcdef", ".x.com", true),
            mk("guest_id", "v1%3A123", ".x.com", false),
        ];
        let got = extract_platform_cookie("x", &cookies).unwrap();
        assert_eq!(got, "auth_token=0123456789abcdef0123456789abcdef; ct0=fresh_x_ct0_999");
    }

    #[test]
    fn ignores_x_guest_cookies_without_auth_token() {
        let cookies = vec![
            mk("ct0", "guest_csrf_token", ".x.com", false),
            mk("guest_id", "v1%3A123", ".x.com", false),
        ];
        assert_eq!(extract_platform_cookie("x", &cookies), None);
    }

    #[test]
    fn extracts_weibo_sub_and_prefers_weibo_com() {
        let cookies = vec![
            mk("SUB", "_2A25_weibo_cn_alt", ".weibo.cn", true),
            mk("SUB", "_2A25_weibo_com_fresh", ".weibo.com", true),
            mk("SUBP", "0033WrSXqPxfM725", ".weibo.com", false),
            mk("XSRF-TOKEN", "tok123", ".weibo.com", false),
            mk("WBPSESS", "sess_xyz", ".weibo.com", true),
        ];
        let got = extract_platform_cookie("weibo", &cookies).unwrap();
        assert_eq!(
            got,
            "SUB=_2A25_weibo_com_fresh; SUBP=0033WrSXqPxfM725; XSRF-TOKEN=tok123; WBPSESS=sess_xyz"
        );
    }

    #[test]
    fn ignores_weibo_guest_sub_and_visitor_subp() {
        let guest_only = vec![
            mk("SUB", "_2AkMWguestVisitorToken123456", ".weibo.com", true),
            mk("SUBP", "0033WrSXqPxfM72-Ws9jqgMF55529P9D9WW_guest", ".weibo.com", false),
            mk("XSRF-TOKEN", "guest_xsrf", ".weibo.com", false),
        ];
        assert_eq!(extract_platform_cookie("weibo", &guest_only), None);
    }

    #[test]
    fn extracts_zhihu_zc0_cookie() {
        let cookies = vec![
            mk("z_c0", "2|1:0|10:1797200000|4:z_c0|demo_token_val", ".zhihu.com", true),
            mk("d_c0", "ABC_dc0_val", ".zhihu.com", false),
        ];
        let header = extract_platform_cookie("zhihu", &cookies).unwrap();
        assert!(header.contains("z_c0=2|1:0|"));
        assert!(header.contains("d_c0=ABC_dc0_val"));
    }

    #[test]
    fn extracts_xiaohongshu_web_session_cookie() {
        let missing_session = vec![mk("a1", "abc1234567890", ".xiaohongshu.com", false)];
        assert_eq!(extract_platform_cookie("xiaohongshu", &missing_session), None);

        let valid = vec![
            mk("web_session", "040069b1a2c3d4e5f6070809", ".xiaohongshu.com", true),
            mk("a1", "190a1b2c3d4e5", ".xiaohongshu.com", false),
            mk("webId", "wid123", ".xiaohongshu.com", false),
        ];
        let header = extract_platform_cookie("xiaohongshu", &valid).unwrap();
        assert!(header.contains("web_session=040069b1a2c3d4e5f6070809"));
        assert!(header.contains("a1=190a1b2c3d4e5"));
        assert!(header.contains("webId=wid123"));
    }

    #[test]
    fn detects_and_formats_youtube_netscape_cookies() {
        let guest = vec![mk("VISITOR_INFO1_LIVE", "abc", ".youtube.com", true)];
        assert!(!has_youtube_login_cookies(&guest));

        let authed = vec![
            mk("LOGIN_INFO", "AFmmF2swRQIhALtest", ".youtube.com", true),
            mk("SAPISID", "sapisid_test_val", ".youtube.com", false),
            mk("SID", "google_sid", ".google.com", false),
            mk("other", "ignore_me", ".example.com", false),
        ];
        assert!(has_youtube_login_cookies(&authed));
        let jar = format_youtube_netscape_jar(&authed);
        assert!(jar.starts_with("# Netscape HTTP Cookie File\n"));
        assert!(jar.contains("#HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t0\tLOGIN_INFO\tAFmmF2swRQIhALtest\n"));
        assert!(jar.contains(".youtube.com\tTRUE\t/\tTRUE\t0\tSAPISID\tsapisid_test_val\n"));
        assert!(jar.contains(".google.com\tTRUE\t/\tTRUE\t0\tSID\tgoogle_sid\n"));
        assert!(!jar.contains("example.com"));
    }
}
