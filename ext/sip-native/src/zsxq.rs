/**
 * [INPUT]: depends on zsxq_api（解析与错误分类）, state::SipState（http 客户端与凭据库缓存）, rss_db::RssArticle, social::{get_secret, SocialFetchOutcome, SocialPostMeta, SocialLinkCard}, tokio（串行限速）
 * [OUTPUT]: exports KEY_ZSXQ_TOKEN、save_token、claim_auto_refresh（每星球自动刷新 ≥20 分钟，失败也计入）、status、list_groups、fetch_group（订阅刷新：已加入星球的最新主题）
 * [POS]: 知识星球订阅的网络层。只用用户自己网页登录后的 zsxq_access_token（存于钥匙串），只读取账号已加入的星球；所有请求串行、间隔 ≥1.5 秒，遇 1059 限流指数退避，不做任何签名伪造或批量抓取。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use crate::rss_db::RssArticle;
use crate::social::{get_secret, SocialFetchOutcome, SocialLinkCard, SocialPostMeta};
use crate::state::SipState;
use crate::zsxq_api::{self as api, ZsxqApiError};
use anyhow::{anyhow, Result};
use once_cell::sync::Lazy;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const KEY_ZSXQ_TOKEN: &str = api::CREDENTIAL_SLOT;
const MIN_GAP: Duration = Duration::from_millis(1500);
const MAX_RETRIES: u32 = 3;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const BROWSER_UA: &str =
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.6 Safari/605.1.15";

/// Serializes every request and remembers when the last one went out.
static GATE: Lazy<tokio::sync::Mutex<Option<Instant>>> = Lazy::new(|| tokio::sync::Mutex::new(None));
/// Minimum interval between automatic refreshes of one group, counted from the last attempt (failed ones too).
const AUTO_REFRESH_EVERY: Duration = Duration::from_secs(20 * 60);
static LAST_AUTO: Lazy<parking_lot::Mutex<std::collections::HashMap<String, Instant>>> =
    Lazy::new(|| parking_lot::Mutex::new(std::collections::HashMap::new()));

/// Whether "refresh all" may fetch this group now; records the attempt when it may. `updated_ms` is the feed's
/// last successful update (Unix ms), so a restart does not reset the pacing.
pub fn claim_auto_refresh(feed_id: &str, updated_ms: i64, now_ms: i64) -> bool {
    if now_ms - updated_ms < AUTO_REFRESH_EVERY.as_millis() as i64 {
        return false;
    }
    let mut last = LAST_AUTO.lock();
    if last.get(feed_id).is_some_and(|t| t.elapsed() < AUTO_REFRESH_EVERY) {
        return false;
    }
    last.insert(feed_id.to_string(), Instant::now());
    true
}

/// Stores a pasted token / cookie after validating its shape; empty clears it.
pub fn save_token(state: &SipState, raw: &str) -> Result<()> {
    if raw.trim().is_empty() {
        return state.set_local_api_key(KEY_ZSXQ_TOKEN, "");
    }
    let token = api::extract_token(raw)
        .ok_or_else(|| anyhow!("没有识别到 zsxq_access_token：请粘贴该 Cookie 的值，或包含它的整段 Cookie"))?;
    state.set_local_api_key(KEY_ZSXQ_TOKEN, &token)
}

async fn api_get(state: &SipState, path_and_query: &str) -> Result<Value> {
    let token = get_secret(state, KEY_ZSXQ_TOKEN).ok_or_else(|| anyhow!("还没有登录知识星球：请在「设置 → 社交平台 → 知识星球」登录"))?;
    let url = format!("{}{}", api::API_BASE, path_and_query);
    let mut backoff = Duration::from_secs(3);
    for attempt in 0..=MAX_RETRIES {
        let mut last = GATE.lock().await;
        if let Some(t) = *last {
            let wait = MIN_GAP.saturating_sub(t.elapsed());
            if !wait.is_zero() {
                tokio::time::sleep(wait).await;
            }
        }
        let sent = state
            .http()
            .get(&url)
            .timeout(REQUEST_TIMEOUT)
            .header("Cookie", api::cookie_header(&token))
            .header("User-Agent", BROWSER_UA)
            .header("Origin", api::WEB_ORIGIN)
            .header("Referer", format!("{}/", api::WEB_ORIGIN))
            .header("Accept", "application/json, text/plain, */*")
            .send()
            .await;
        *last = Some(Instant::now());
        drop(last);
        let resp = sent.map_err(|e| anyhow!("无法连接知识星球：{e}"))?;
        let status = resp.status().as_u16();
        let text = resp.text().await.unwrap_or_default();
        let body: Value = serde_json::from_str(&text).map_err(|_| {
            anyhow!("知识星球返回了非 JSON 内容（HTTP {status}），可能触发了访问验证，请稍后在浏览器中打开 wx.zsxq.com 确认账号状态")
        })?;
        match api::check_response(status, &body) {
            Ok(data) => return Ok(data.clone()),
            Err(ZsxqApiError::RateLimited) if attempt < MAX_RETRIES => {
                tokio::time::sleep(backoff).await;
                backoff *= 2;
            }
            Err(e) => return Err(anyhow!(e)),
        }
    }
    Err(anyhow!(ZsxqApiError::RateLimited))
}

/// Login state for Settings: `{connected, user?, expired?, message?}`.
pub async fn status(state: &SipState) -> Value {
    if get_secret(state, KEY_ZSXQ_TOKEN).is_none() {
        return json!({ "connected": false });
    }
    match api_get(state, "/users/self").await {
        Ok(data) => match api::parse_self(&data) {
            Some(u) => json!({ "connected": true, "user": { "name": u.name, "avatar": u.avatar } }),
            None => json!({ "connected": true }),
        },
        Err(e) => {
            let expired = e.downcast_ref::<ZsxqApiError>() == Some(&ZsxqApiError::LoginExpired);
            json!({ "connected": !expired, "expired": expired, "message": e.to_string() })
        }
    }
}

/// Groups the account has joined, each with the input that subscribes to it.
pub async fn list_groups(state: &SipState) -> Result<Value> {
    let data = api_get(state, "/groups").await?;
    let groups: Vec<Value> = api::parse_groups(&data)
        .into_iter()
        .map(|g| {
            json!({
                "groupId": g.group_id,
                "name": g.name,
                "avatar": g.avatar,
                "owner": g.owner,
                "kind": g.kind,
                "url": api::group_url(&g.group_id),
                "subscribeInput": api::group_url(&g.group_id),
            })
        })
        .collect();
    Ok(json!({ "groups": groups }))
}

/// Latest topics of one joined group.
pub async fn fetch_group(state: &SipState, feed_id: &str, group_id: &str) -> Result<SocialFetchOutcome> {
    let group_id = api::ensure_group_id(group_id)?;
    let path = format!("/groups/{group_id}/topics?scope=all&count={}", api::TOPICS_PER_PAGE);
    let data = api_get(state, &path).await?;
    let topics = api::parse_topics(&data);
    let group_name = topics
        .iter()
        .map(|t| t.group_name.trim())
        .find(|n| !n.is_empty())
        .map(String::from)
        .unwrap_or_else(|| format!("知识星球 {group_id}"));
    let articles = topics.into_iter().map(|t| to_article(feed_id, &group_name, t)).collect();
    Ok(SocialFetchOutcome {
        title: group_name,
        avatar: None,
        site_url: Some(api::group_url(&group_id)),
        articles,
        fetch_mode: "zsxq_web",
        notice: None,
    })
}

fn to_article(feed_id: &str, group_name: &str, t: api::ZsxqTopic) -> RssArticle {
    let mut html = t.html.clone();
    let link_card = t.article_url.as_ref().map(|url| SocialLinkCard {
        url: url.clone(),
        title: t.title.clone(),
        description: String::new(),
        thumb: None,
        domain: "articles.zsxq.com".to_string(),
    });
    if let Some(url) = t.article_url.as_ref() {
        html.push_str(&format!("<p><a href=\"{}\">阅读星球长文</a></p>", api::escape_html(url)));
    }
    let mut labels = vec!["知识星球".to_string()];
    if t.digested {
        labels.push("精华".to_string());
    }
    if t.kind == "q&a" {
        labels.push("问答".to_string());
    }
    let meta = SocialPostMeta {
        platform: "zsxq".to_string(),
        author: t.author.clone(),
        handle: group_name.to_string(),
        avatar: t.author_avatar.clone(),
        images: t.images.clone(),
        link_card: link_card.clone(),
        links: link_card.into_iter().collect(),
        likes: t.likes,
        replies: t.comments,
        ..Default::default()
    };
    RssArticle {
        id: format!("social:zsxq:{}", t.topic_id),
        source_id: feed_id.to_string(),
        source_name: group_name.to_string(),
        origin: "social".to_string(),
        title: t.title,
        summary: t.text.chars().take(280).collect(),
        link: api::topic_url(&t.topic_id),
        image: t.images.first().cloned(),
        published: Some(t.created_raw),
        published_ts: t.created_ts,
        content_html: Some(html),
        labels,
        reading_minutes: ((t.text.chars().count() / 400) as i32).max(1),
        social_meta_json: serde_json::to_string(&meta).ok(),
        ..Default::default()
    }
}
