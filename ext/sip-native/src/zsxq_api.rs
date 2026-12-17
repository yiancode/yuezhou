/**
 * [INPUT]: depends on serde_json, chrono, anyhow（纯函数，无网络、无 SipState）
 * [OUTPUT]: exports API_BASE、TOKEN_COOKIE、CREDENTIAL_SLOT、extract_token、extract_group_id、group_url、topic_url、cookie_header、
 *           escape_html、ZsxqApiError / check_envelope、ZsxqUser / ZsxqGroup / ZsxqTopic 与 parse_self / parse_groups / parse_topics、render_rich_text、parse_zsxq_time、next_end_time
 * [POS]: 知识星球订阅的协议层（非官方 Web 接口 api.zsxq.com/v2，凭网页登录后的 zsxq_access_token Cookie 读取「已加入」星球的主题）。zsxq.rs 负责请求、限速与入库；本文件只做解析，便于用合成数据离线单测。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const API_BASE: &str = "https://api.zsxq.com/v2";
pub const WEB_ORIGIN: &str = "https://wx.zsxq.com";
pub const TOKEN_COOKIE: &str = "zsxq_access_token";
/// Vault slot holding the login token.
pub const CREDENTIAL_SLOT: &str = "social_zsxq_token";
pub const TOPICS_PER_PAGE: u32 = 20;
/// Envelope code the web API returns when requests come too fast; the client waits and retries.
pub const CODE_RATE_LIMITED: i64 = 1059;

/// The token from what a user pastes: a bare token, `zsxq_access_token=…`, or a whole Cookie header.
pub fn extract_token(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_matches('"').trim();
    if raw.is_empty() {
        return None;
    }
    let value = if raw.contains('=') {
        raw.split(';')
            .filter_map(|p| p.trim().split_once('='))
            .find(|(k, _)| k.trim() == TOKEN_COOKIE)
            .map(|(_, v)| v.trim().to_string())?
    } else {
        raw.to_string()
    };
    let ok = value.len() >= 16
        && value.len() <= 256
        && value.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    ok.then_some(value)
}

/// Group id from `https://wx.zsxq.com/group/<id>`, `…/dweb2/index/group/<id>`, `zsxq:<id>` or bare digits.
pub fn extract_group_id(raw: &str) -> Option<String> {
    let t = raw.trim();
    let digits = |s: &str| -> Option<String> {
        let d: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
        (d.len() >= 5 && d.len() <= 20).then_some(d)
    };
    if let Some(rest) = t.strip_prefix("zsxq:") {
        return digits(rest.trim());
    }
    let low = t.to_ascii_lowercase();
    if low.contains("zsxq.com") {
        let i = low.find("/group/")? + "/group/".len();
        return digits(&t[i..]);
    }
    if t.chars().all(|c| c.is_ascii_digit()) {
        return digits(t);
    }
    None
}

pub fn group_url(group_id: &str) -> String {
    format!("{WEB_ORIGIN}/group/{group_id}")
}

pub fn topic_url(topic_id: &str) -> String {
    format!("{WEB_ORIGIN}/dweb2/index/topic_detail/{topic_id}")
}

pub fn cookie_header(token: &str) -> String {
    format!("{TOKEN_COOKIE}={token}")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZsxqApiError {
    /// Code 1059: too many requests; wait and retry.
    RateLimited,
    /// The token is missing, expired or was revoked (logged out elsewhere).
    LoginExpired,
    /// The account has not joined the group (or the group is gone).
    NotMember(String),
    Other { code: i64, message: String },
}

impl std::fmt::Display for ZsxqApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RateLimited => write!(f, "知识星球请求过于频繁（1059），请稍后再试"),
            Self::LoginExpired => write!(f, "知识星球登录已失效，请在「设置 → 社交平台 → 知识星球」重新登录"),
            Self::NotMember(msg) => write!(f, "无法读取该星球（可能未加入或已退出）：{msg}"),
            Self::Other { code, message } => write!(f, "知识星球返回错误（{code}）：{message}"),
        }
    }
}

impl std::error::Error for ZsxqApiError {}

/// `resp_data` of a `{"succeeded": true, "resp_data": …}` envelope, or why it failed.
pub fn check_envelope(v: &Value) -> std::result::Result<&Value, ZsxqApiError> {
    if v.get("succeeded").and_then(Value::as_bool) == Some(true) {
        return Ok(v.get("resp_data").unwrap_or(&Value::Null));
    }
    let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
    let message = v
        .get("error")
        .or_else(|| v.get("info"))
        .or_else(|| v.get("message"))
        .and_then(Value::as_str)
        .unwrap_or("未知错误")
        .to_string();
    Err(match code {
        CODE_RATE_LIMITED => ZsxqApiError::RateLimited,
        401 | 14210 | 14_000..=14_009 => ZsxqApiError::LoginExpired,
        403 | 404 | 14_101..=14_199 => ZsxqApiError::NotMember(message),
        _ => ZsxqApiError::Other { code, message },
    })
}

/// HTTP status first: 401 means the token is not accepted at all.
pub fn check_response(status: u16, body: &Value) -> std::result::Result<&Value, ZsxqApiError> {
    if status == 401 {
        return Err(ZsxqApiError::LoginExpired);
    }
    if status == 429 {
        return Err(ZsxqApiError::RateLimited);
    }
    check_envelope(body)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ZsxqUser {
    pub user_id: String,
    pub name: String,
    pub avatar: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ZsxqGroup {
    pub group_id: String,
    pub name: String,
    pub avatar: Option<String>,
    pub owner: String,
    /// "pay" | "free" | …
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ZsxqTopic {
    pub topic_id: String,
    pub group_id: String,
    pub group_name: String,
    /// "talk" | "q&a" | "task" | "solution"
    pub kind: String,
    pub title: String,
    pub author: String,
    pub author_avatar: Option<String>,
    pub created_raw: String,
    pub created_ts: i64,
    pub html: String,
    pub text: String,
    pub images: Vec<String>,
    pub article_url: Option<String>,
    pub likes: i64,
    pub comments: i64,
    pub digested: bool,
}

fn id_string(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn str_at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut cur = v;
    for k in path {
        cur = cur.get(*k)?;
    }
    cur.as_str()
}

pub fn parse_self(resp: &Value) -> Option<ZsxqUser> {
    let u = resp.get("user")?;
    Some(ZsxqUser {
        user_id: id_string(u.get("user_id")),
        name: u.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
        avatar: u.get("avatar_url").and_then(Value::as_str).map(String::from),
    })
}

pub fn parse_groups(resp: &Value) -> Vec<ZsxqGroup> {
    resp.get("groups")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|g| {
                    let group_id = id_string(g.get("group_id"));
                    if group_id.is_empty() {
                        return None;
                    }
                    Some(ZsxqGroup {
                        group_id,
                        name: g.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
                        avatar: g.get("background_url").and_then(Value::as_str).map(String::from),
                        owner: str_at(g, &["owner", "name"]).unwrap_or_default().to_string(),
                        kind: g.get("type").and_then(Value::as_str).unwrap_or_default().to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `2024-05-01T10:00:00.123+0800` → Unix milliseconds.
pub fn parse_zsxq_time(raw: &str) -> i64 {
    chrono::DateTime::parse_from_str(raw.trim(), "%Y-%m-%dT%H:%M:%S%.3f%z")
        .or_else(|_| chrono::DateTime::parse_from_str(raw.trim(), "%Y-%m-%dT%H:%M:%S%z"))
        .map(|t| t.timestamp_millis())
        .unwrap_or(0)
}

/// `end_time` for the next (older) page: 1 ms before the oldest topic, in the API's own format.
pub fn next_end_time(oldest_created_raw: &str) -> Option<String> {
    let t = chrono::DateTime::parse_from_str(oldest_created_raw.trim(), "%Y-%m-%dT%H:%M:%S%.3f%z").ok()?;
    let prev = t - chrono::Duration::milliseconds(1);
    Some(prev.format("%Y-%m-%dT%H:%M:%S%.3f%z").to_string())
}

fn percent_decode(s: &str, plus_as_space: bool) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
            if let Some(b) = hex {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(if plus_as_space && bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!(" {name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')? + start;
    // Titles are form-encoded (`+` = space); hrefs keep a literal `+`.
    Some(percent_decode(&tag[start..end], name != "href"))
}

fn safe_href(href: &str) -> Option<String> {
    let h = href.trim();
    (h.starts_with("https://") || h.starts_with("http://")).then(|| h.to_string())
}

/// Renders topic text with `<e type="web|hashtag|mention|text_bold|text_italic" …/>` tags into
/// `(html, plain_text)`. Everything else is escaped; only http(s) links become anchors.
pub fn render_rich_text(raw: &str) -> (String, String) {
    let mut html = String::new();
    let mut plain = String::new();
    let mut rest = raw;
    while let Some(i) = rest.find("<e ") {
        let before = &rest[..i];
        html.push_str(&escape_html(before));
        plain.push_str(before);
        let after = &rest[i..];
        let Some(end) = after.find("/>") else {
            html.push_str(&escape_html(after));
            plain.push_str(after);
            rest = "";
            break;
        };
        let tag = &after[..end + 2];
        let kind = attr(tag, "type").unwrap_or_default();
        let title = attr(tag, "title").unwrap_or_default();
        match kind.as_str() {
            "web" => {
                let href = attr(tag, "href").and_then(|h| safe_href(&h));
                let label = if title.trim().is_empty() { href.clone().unwrap_or_default() } else { title.clone() };
                match href {
                    Some(h) => html.push_str(&format!("<a href=\"{}\">{}</a>", escape_html(&h), escape_html(&label))),
                    None => html.push_str(&escape_html(&label)),
                }
                plain.push_str(&label);
            }
            "text_bold" => {
                html.push_str(&format!("<strong>{}</strong>", escape_html(&title)));
                plain.push_str(&title);
            }
            "text_italic" => {
                html.push_str(&format!("<em>{}</em>", escape_html(&title)));
                plain.push_str(&title);
            }
            // hashtag (`#话题#`), mention (`@名字`) and anything unknown: show the title as text.
            _ => {
                html.push_str(&escape_html(&title));
                plain.push_str(&title);
            }
        }
        rest = &after[end + 2..];
    }
    html.push_str(&escape_html(rest));
    plain.push_str(rest);
    let html = html
        .split('\n')
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .map(|l| format!("<p>{l}</p>"))
        .collect::<Vec<_>>()
        .join("");
    (html, plain.trim().to_string())
}

fn images_of(section: Option<&Value>) -> Vec<String> {
    section
        .and_then(|s| s.get("images"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|img| {
                    ["large", "original", "thumbnail"]
                        .iter()
                        .find_map(|k| str_at(img, &[k, "url"]))
                        .and_then(safe_href)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn owner_of(section: Option<&Value>) -> (String, Option<String>) {
    let owner = section.and_then(|s| s.get("owner"));
    (
        owner.and_then(|o| o.get("name")).and_then(Value::as_str).unwrap_or_default().to_string(),
        owner.and_then(|o| o.get("avatar_url")).and_then(Value::as_str).map(String::from),
    )
}

/// Topics from `/v2/groups/{id}/topics`.
pub fn parse_topics(resp: &Value) -> Vec<ZsxqTopic> {
    let Some(arr) = resp.get("topics").and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|t| {
            let topic_id = id_string(t.get("topic_id"));
            if topic_id.is_empty() {
                return None;
            }
            let kind = t.get("type").and_then(Value::as_str).unwrap_or("talk").to_string();
            let created_raw = t.get("create_time").and_then(Value::as_str).unwrap_or_default().to_string();
            let (html, text, images, author, avatar, article_url, article_title) = if kind == "q&a" {
                let q = t.get("question");
                let a = t.get("answer");
                let (q_html, q_text) = render_rich_text(q.and_then(|q| q.get("text")).and_then(Value::as_str).unwrap_or_default());
                let (a_html, a_text) = render_rich_text(a.and_then(|a| a.get("text")).and_then(Value::as_str).unwrap_or_default());
                let anonymous = q.and_then(|q| q.get("anonymous")).and_then(Value::as_bool).unwrap_or(false);
                let (asker, _) = owner_of(q);
                let asker = if anonymous || asker.is_empty() { "匿名用户".to_string() } else { asker };
                let (answerer, avatar) = owner_of(a);
                let mut imgs = images_of(q);
                imgs.extend(images_of(a));
                (
                    format!("<blockquote><p>{}：</p>{q_html}</blockquote>{a_html}", escape_html(&asker)),
                    format!("{asker} 提问：{q_text}\n{answerer} 回答：{a_text}"),
                    imgs,
                    answerer,
                    avatar,
                    None,
                    None,
                )
            } else {
                let section = t.get("talk").or_else(|| t.get("task")).or_else(|| t.get("solution"));
                let (html, text) = render_rich_text(section.and_then(|s| s.get("text")).and_then(Value::as_str).unwrap_or_default());
                let (author, avatar) = owner_of(section);
                let article = section.and_then(|s| s.get("article"));
                let article_url = article
                    .and_then(|a| a.get("article_url").or_else(|| a.get("inline_article_url")))
                    .and_then(Value::as_str)
                    .and_then(safe_href);
                let article_title = article.and_then(|a| a.get("title")).and_then(Value::as_str).map(String::from);
                (html, text, images_of(section), author, avatar, article_url, article_title)
            };
            let title = t
                .get("title")
                .and_then(Value::as_str)
                .map(String::from)
                .or(article_title)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| {
                    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim();
                    let short: String = first.chars().take(40).collect();
                    if short.is_empty() { "（图片）".to_string() } else { short }
                });
            Some(ZsxqTopic {
                topic_id,
                group_id: id_string(t.get("group").and_then(|g| g.get("group_id"))),
                group_name: str_at(t, &["group", "name"]).unwrap_or_default().to_string(),
                kind,
                title,
                author,
                author_avatar: avatar,
                created_ts: parse_zsxq_time(&created_raw),
                created_raw,
                html,
                text,
                images,
                article_url,
                likes: t.get("likes_count").and_then(Value::as_i64).unwrap_or(0),
                comments: t.get("comments_count").and_then(Value::as_i64).unwrap_or(0),
                digested: t.get("digested").and_then(Value::as_bool).unwrap_or(false),
            })
        })
        .collect()
}

/// Validates a group id before it goes into a URL path.
pub fn ensure_group_id(raw: &str) -> Result<String> {
    extract_group_id(raw).ok_or_else(|| anyhow!("知识星球地址无法识别：请粘贴 https://wx.zsxq.com/group/<数字ID> 形式的链接"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FAKE_TOKEN: &str = "0A1B2C3D-4E5F-6789-ABCD-EF0123456789_FAKE";

    #[test]
    fn extracts_tokens_and_group_ids() {
        assert_eq!(extract_token(FAKE_TOKEN).as_deref(), Some(FAKE_TOKEN));
        assert_eq!(extract_token(&format!("abtest_env=x; zsxq_access_token={FAKE_TOKEN}; other=1")).as_deref(), Some(FAKE_TOKEN));
        assert_eq!(extract_token("other=1; foo=bar"), None);
        assert_eq!(extract_token("short"), None);
        assert_eq!(extract_token("has space inside the token value"), None);

        assert_eq!(extract_group_id("https://wx.zsxq.com/group/88885124155152").as_deref(), Some("88885124155152"));
        assert_eq!(extract_group_id("https://wx.zsxq.com/dweb2/index/group/51122858222824?x=1").as_deref(), Some("51122858222824"));
        assert_eq!(extract_group_id("zsxq:123456789").as_deref(), Some("123456789"));
        assert_eq!(extract_group_id("123456789").as_deref(), Some("123456789"));
        assert_eq!(extract_group_id("https://example.com/group/123456"), None);
        assert_eq!(extract_group_id("12"), None);
        assert!(ensure_group_id("https://wx.zsxq.com/").is_err());
        assert_eq!(group_url("1234567"), "https://wx.zsxq.com/group/1234567");
        assert_eq!(cookie_header("t0ken"), "zsxq_access_token=t0ken");
    }

    #[test]
    fn envelope_errors_are_classified() {
        let ok = json!({"succeeded": true, "resp_data": {"x": 1}});
        assert_eq!(check_envelope(&ok).unwrap()["x"], 1);
        assert_eq!(check_envelope(&json!({"succeeded": false, "code": 1059})).unwrap_err(), ZsxqApiError::RateLimited);
        assert_eq!(check_envelope(&json!({"succeeded": false, "code": 401, "error": "unauthorized"})).unwrap_err(), ZsxqApiError::LoginExpired);
        assert!(matches!(check_envelope(&json!({"succeeded": false, "code": 14101, "error": "未加入"})).unwrap_err(), ZsxqApiError::NotMember(_)));
        assert!(matches!(check_envelope(&json!({"succeeded": false, "code": 500, "error": "x"})).unwrap_err(), ZsxqApiError::Other { code: 500, .. }));
        assert_eq!(check_response(401, &ok).unwrap_err(), ZsxqApiError::LoginExpired);
        assert_eq!(check_response(429, &ok).unwrap_err(), ZsxqApiError::RateLimited);
        assert!(ZsxqApiError::LoginExpired.to_string().contains("重新登录"));
    }

    #[test]
    fn parses_self_and_groups() {
        let me = json!({"user": {"user_id": 4242, "name": "测试用户", "avatar_url": "https://images.zsxq.com/a.jpg"}});
        assert_eq!(parse_self(&me).unwrap().user_id, "4242");
        let groups = json!({"groups": [
            {"group_id": 111111111, "name": "合成星球甲", "type": "pay", "background_url": "https://images.zsxq.com/bg.jpg", "owner": {"name": "星主"}},
            {"group_id": "222222222", "name": "合成星球乙", "type": "free"},
            {"name": "no id"}
        ]});
        let g = parse_groups(&groups);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0], ZsxqGroup { group_id: "111111111".into(), name: "合成星球甲".into(), avatar: Some("https://images.zsxq.com/bg.jpg".into()), owner: "星主".into(), kind: "pay".into() });
        assert_eq!(g[1].group_id, "222222222");
    }

    #[test]
    fn renders_rich_text_tags_safely() {
        let raw = "看这个 <e type=\"web\" href=\"https%3A%2F%2Fexample.com%2Fa%3Fb%3D1\" title=\"%E7%A4%BA%E4%BE%8B%E9%93%BE%E6%8E%A5\" cache=\"\" /> 和 <e type=\"hashtag\" hid=\"1\" title=\"%23%E8%AF%9D%E9%A2%98%23\" />\n第二行 <e type=\"mention\" uid=\"9\" title=\"%40%E5%BC%A0%E4%B8%89\" /> <script>x</script> <e type=\"text_bold\" title=\"%E9%87%8D%E7%82%B9\" />";
        let (html, text) = render_rich_text(raw);
        assert_eq!(
            html,
            "<p>看这个 <a href=\"https://example.com/a?b=1\">示例链接</a> 和 #话题#</p><p>第二行 @张三 &lt;script&gt;x&lt;/script&gt; <strong>重点</strong></p>"
        );
        assert_eq!(text, "看这个 示例链接 和 #话题#\n第二行 @张三 <script>x</script> 重点");
        let (bad, _) = render_rich_text("<e type=\"web\" href=\"javascript%3Aalert(1)\" title=\"x\" />");
        assert_eq!(bad, "<p>x</p>");
        let (plus, _) = render_rich_text("<e type=\"web\" href=\"https%3A%2F%2Fx.com%2Fa+b%E4\" title=\"a+b%E4%BD%A0%\" />");
        assert_eq!(plus, "<p><a href=\"https://x.com/a+b\u{FFFD}\">a b你%</a></p>");
    }

    #[test]
    fn parses_talk_and_qa_topics() {
        let resp = json!({"topics": [
            {
                "topic_id": 5555555555_i64, "type": "talk", "create_time": "2024-05-01T10:00:00.123+0800",
                "group": {"group_id": 111111111, "name": "合成星球甲"},
                "talk": {
                    "owner": {"name": "作者甲", "avatar_url": "https://images.zsxq.com/u.jpg"},
                    "text": "第一行标题\n正文内容",
                    "images": [{"large": {"url": "https://images.zsxq.com/l.jpg"}, "thumbnail": {"url": "https://images.zsxq.com/t.jpg"}}],
                    "article": {"title": "长文标题", "article_url": "https://articles.zsxq.com/id_abc.html"}
                },
                "likes_count": 3, "comments_count": 2, "digested": true
            },
            {
                "topic_id": "6666666666", "type": "q&a", "create_time": "2024-05-02T09:30:00.000+0800",
                "question": {"owner": {"name": "提问者"}, "anonymous": true, "text": "问题是什么？"},
                "answer": {"owner": {"name": "星主"}, "text": "回答在这里"}
            },
            {"type": "talk"}
        ]});
        let t = parse_topics(&resp);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].topic_id, "5555555555");
        assert_eq!(t[0].title, "长文标题");
        assert_eq!(t[0].author, "作者甲");
        assert_eq!(t[0].images, vec!["https://images.zsxq.com/l.jpg".to_string()]);
        assert_eq!(t[0].article_url.as_deref(), Some("https://articles.zsxq.com/id_abc.html"));
        assert_eq!(t[0].created_ts, 1_714_528_800_123);
        assert!(t[0].digested && t[0].likes == 3);
        assert_eq!(t[1].author, "星主");
        assert!(t[1].text.starts_with("匿名用户 提问：问题是什么？"));
        assert!(t[1].html.contains("<blockquote>"));
        assert_eq!(t[1].title, "匿名用户 提问：问题是什么？");
    }

    #[test]
    fn pagination_end_time_steps_back_one_millisecond() {
        assert_eq!(next_end_time("2024-05-01T10:00:00.000+0800").as_deref(), Some("2024-05-01T09:59:59.999+0800"));
        assert_eq!(parse_zsxq_time("bad"), 0);
        assert_eq!(topic_url("42"), "https://wx.zsxq.com/dweb2/index/topic_detail/42");
    }
}
