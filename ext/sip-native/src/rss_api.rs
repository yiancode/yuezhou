/**
 * [INPUT]: depends on reqwest::Client, roxmltree, sha2, regex, rss_db::{PersonalFeed, QiaomuSource, RssArticle}
 * [OUTPUT]: exports Qiaomu RSS public API fetchers, RSS/Atom XML parser, and OPML 2.0 importer/exporter
 * [POS]: Network and feed parsing engine for all text/RSS channels in ext/sip-native
 * [PROTOCOL]: Update this header on change, then check GEMINI.md
 */
use crate::rss_db::{default_qiaomu_subscribed, PersonalFeed, QiaomuSource, RssArticle, FEATURED_WECHAT_IDS};
use crate::state::SipState;
use anyhow::{anyhow, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

const NEWSLETTER_IDS: &[&str] = &[
    "james-clear",
    "bensbites",
    "levelingup",
    "tldrai",
    "importai",
    "nlp-elvis",
    "interconnects",
    "brainfood",
    "oneusefulthing",
    "whytryai",
    "chinai",
    "dankoe",
    "tylerfolkman",
    "superhuman_ai",
    "aibreakfast",
    "garymarcus",
    "dwarkesh",
    "experimental-history",
    "construction-physics",
    "ds-ai-section",
];

fn classify_qiaomu_divider(id: &str, name: &str, category: &str, site_url: Option<&str>) -> String {
    let host = site_url
        .and_then(|u| reqwest::Url::parse(u).ok())
        .and_then(|u| u.host_str().map(|h| h.to_lowercase()))
        .unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    if host == "mp.weixin.qq.com" || id.starts_with("wechat-") {
        return "微信公众号".to_string();
    }
    if category == "podcast" || host == "xiaoyuzhoufm.com" {
        return "播客".to_string();
    }
    if NEWSLETTER_IDS.contains(&id)
        || host.ends_with(".substack.com")
        || host.ends_with(".beehiiv.com")
        || host.starts_with("newsletter.")
        || name.to_lowercase().contains("newsletter")
    {
        return "Newsletter".to_string();
    }
    "博客与资讯".to_string()
}

fn clean_origin(origin: &str) -> String {
    let trimmed = origin.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        "https://rss.qiaomu.ai".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn sha256_short(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    let out = hex::encode(hasher.finalize());
    out[..16].to_string()
}

fn parse_timestamp_ms(s: Option<&str>) -> i64 {
    let Some(raw) = s.map(str::trim).filter(|v| !v.is_empty()) else {
        return 0;
    };
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(raw) {
        return dt.timestamp_millis();
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc2822(raw) {
        return dt.timestamp_millis();
    }
    // Common YYYY-MM-DD HH:MM:SS or YYYY-MM-DD
    if let Ok(nd) = chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S") {
        return nd.and_utc().timestamp_millis();
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
        if let Some(dt) = d.and_hms_opt(0, 0, 0) {
            return dt.and_utc().timestamp_millis();
        }
    }
    0
}

fn strip_html_summary(html: &str, max_chars: usize) -> String {
    use once_cell::sync::Lazy;
    static SCRIPT_RE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?is)<script[^>]*>.*?</script>").unwrap());
    static STYLE_RE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?is)<style[^>]*>.*?</style>").unwrap());
    static TAG_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"<[^>]+>").unwrap());

    let no_script = SCRIPT_RE.replace_all(html, " ");
    let no_style = STYLE_RE.replace_all(&no_script, " ");
    let stripped = TAG_RE.replace_all(&no_style, " ");
    let decoded = stripped
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    let collapsed = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(max_chars).collect()
}

fn extract_first_image(html: &str) -> Option<String> {
    let re = Regex::new(r#"(?i)<img[^>]+src=["'](https?://[^"']+)["']"#).ok()?;
    re.captures(html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
}

fn parse_qiaomu_entry(v: &Value, source_names: &std::collections::HashMap<String, String>) -> Option<RssArticle> {
    let id = v.get("id")?.as_str()?.to_string();
    let source_id = v
        .get("sourceId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let source_name = v
        .get("sourceName")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| source_names.get(&source_id).cloned())
        .unwrap_or_else(|| source_id.clone());
    let title = v
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("无标题")
        .to_string();
    let title_zh = v
        .get("titleZh")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let summary_raw = v.get("summary").and_then(Value::as_str).unwrap_or("");
    let content_html = v
        .get("content")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let summary = if !summary_raw.is_empty() {
        strip_html_summary(summary_raw, 220)
    } else if let Some(ref c) = content_html {
        strip_html_summary(c, 220)
    } else {
        String::new()
    };
    let link = v
        .get("link")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let image = v
        .get("image")
        .and_then(Value::as_str)
        .filter(|s| s.starts_with("http"))
        .map(String::from);
    let audio_url = v
        .get("audio")
        .and_then(Value::as_str)
        .or_else(|| v.get("audioUrl").and_then(Value::as_str))
        .filter(|s| s.starts_with("http"))
        .map(String::from);
    let video_url = v
        .get("videoUrl")
        .and_then(Value::as_str)
        .filter(|s| s.starts_with("http"))
        .map(String::from)
        .or_else(|| {
            if link.contains("youtube.com/watch") || link.contains("youtu.be/") {
                Some(link.clone())
            } else {
                None
            }
        });
    let published = v
        .get("published")
        .and_then(Value::as_str)
        .map(String::from);
    let published_ts = v
        .get("publishedTs")
        .and_then(Value::as_i64)
        .filter(|ts| *ts > 0)
        .unwrap_or_else(|| parse_timestamp_ms(published.as_deref()));

    let rewrite_title = v
        .get("rewrite")
        .and_then(|r| r.get("title"))
        .and_then(Value::as_str)
        .map(String::from);
    let rewrite_body = v
        .get("rewrite")
        .and_then(|r| r.get("body"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(String::from);

    let has_rewrite = rewrite_body.is_some()
        || v.get("hasRewrite").and_then(Value::as_bool).unwrap_or(false);
    let has_translation = v
        .get("hasTranslation")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    Some(RssArticle {
        id,
        source_id,
        source_name,
        origin: "qiaomu".to_string(),
        title,
        title_zh,
        summary,
        link,
        image,
        audio_url,
        video_url,
        published,
        published_ts,
        content_html,
        rewrite_title,
        rewrite_body,
        translation_md: None,
        is_read: false,
        is_bookmarked: false,
        has_rewrite,
        has_translation,
        local_path: None,
        labels: Vec::new(),
        doc_note: None,
        triage_status: String::new(),
        reading_minutes: 0,
        highlight_count: 0,
        social_meta_json: None,
    })
}

pub async fn sync_qiaomu_sources(state: &SipState) -> Result<Vec<QiaomuSource>> {
    let origin = clean_origin(&state.rss_db.lock().get_sip_settings().rss_origin);
    let url = format!("{origin}/api/sources");
    let resp: Value = state
        .http()
        .get(&url)
        .header("X-Rss-List", "reader-v1")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let mut sources = Vec::new();
    if let Some(arr) = resp.get("sources").and_then(Value::as_array) {
        for item in arr {
            let Some(id) = item.get("id").and_then(Value::as_str) else {
                continue;
            };
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(id)
                .to_string();
            let enabled = item
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let category = item
                .get("category")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if category == "community" || !enabled {
                continue;
            }
            let site_url = item
                .get("siteUrl")
                .and_then(Value::as_str)
                .map(String::from);
            let divider = classify_qiaomu_divider(id, &name, &category, site_url.as_deref());
            sources.push(QiaomuSource {
                id: id.to_string(),
                original_name: name.clone(),
                name,
                custom_name: String::new(),
                group_name: String::new(),
                category,
                site_url,
                enabled,
                subscribed: default_qiaomu_subscribed(id, &divider),
                divider,
            });
        }
    }
    let merged = {
        let mut db = state.rss_db.lock();
        db.upsert_qiaomu_sources(&sources)?;
        db.list_qiaomu_sources()?
    };
    Ok(merged)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QiaomuSyncResult {
    pub count: usize,
    pub added: usize,
    pub has_more: bool,
    pub next_cursor: Option<String>,
}

pub async fn sync_qiaomu_entries(
    state: &SipState,
    source_id: Option<&str>,
    cursor: Option<&str>,
    limit: usize,
) -> Result<QiaomuSyncResult> {
    let origin = clean_origin(&state.rss_db.lock().get_sip_settings().rss_origin);
    let existing_sources = state.rss_db.lock().list_qiaomu_sources().unwrap_or_default();
    let source_names: std::collections::HashMap<String, String> = existing_sources
        .into_iter()
        .map(|s| (s.id, s.name))
        .collect();

    let base_path = match source_id.filter(|s| !s.is_empty()) {
        Some(sid) => format!("{origin}/api/sources/{}/entries", urlencoding::encode(sid)),
        None => format!("{origin}/api/entries"),
    };
    let mut url = format!("{base_path}?limit={limit}");
    if let Some(c) = cursor.filter(|s| !s.is_empty()) {
        url.push_str(&format!("&cursor={}", urlencoding::encode(c)));
    }

    let resp: Value = state
        .http()
        .get(&url)
        .header("X-Rss-List", "reader-v1")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let mut parsed = Vec::new();
    if let Some(arr) = resp.get("entries").and_then(Value::as_array) {
        for item in arr {
            if let Some(a) = parse_qiaomu_entry(item, &source_names) {
                parsed.push(a);
            }
        }
    }
    let count = parsed.len();
    let added = state.rss_db.lock().upsert_articles(&parsed)?;
    let has_more = resp.get("hasMore").and_then(Value::as_bool).unwrap_or(false);
    let next_cursor = resp
        .get("nextCursor")
        .and_then(Value::as_str)
        .map(String::from);
    Ok(QiaomuSyncResult {
        count,
        added,
        has_more,
        next_cursor,
    })
}

/// Syncs entries across the top sources in a Qiaomu divider (especially `微信公众号`,
/// whose sources are `optIn: true` and omitted from the global `/api/entries` feed).
pub async fn sync_qiaomu_divider_entries(
    state: &SipState,
    divider: &str,
    per_source_limit: usize,
) -> Result<QiaomuSyncResult> {
    let origin = clean_origin(&state.rss_db.lock().get_sip_settings().rss_origin);
    let all_sources = state.rss_db.lock().list_qiaomu_sources().unwrap_or_default();
    let source_names: std::collections::HashMap<String, String> = all_sources
        .iter()
        .map(|s| (s.id.clone(), s.name.clone()))
        .collect();

    let mut matching: Vec<QiaomuSource> = all_sources
        .into_iter()
        .filter(|s| s.divider == divider && s.subscribed)
        .collect();
    if matching.is_empty() {
        return Ok(QiaomuSyncResult {
            count: 0,
            added: 0,
            has_more: false,
            next_cursor: None,
        });
    }

    // Prioritize curated WeChat accounts first so the feed immediately shows high-signal articles
    matching.sort_by_key(|s| {
        FEATURED_WECHAT_IDS
            .iter()
            .position(|&id| id == s.id)
            .unwrap_or(999)
    });
    let target_ids: Vec<String> = matching.into_iter().take(18).map(|s| s.id).collect();
    let limit = per_source_limit.clamp(5, 20);

    let mut join_set = tokio::task::JoinSet::new();
    for sid in target_ids {
        let http = state.http();
        let url = format!(
            "{origin}/api/sources/{}/entries?limit={limit}",
            urlencoding::encode(&sid)
        );
        let names = source_names.clone();
        join_set.spawn(async move {
            let resp = http
                .get(&url)
                .header("X-Rss-List", "reader-v1")
                .send()
                .await
                .ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let json: Value = resp.json().await.ok()?;
            let mut out = Vec::new();
            if let Some(arr) = json.get("entries").and_then(Value::as_array) {
                for item in arr {
                    if let Some(a) = parse_qiaomu_entry(item, &names) {
                        out.push(a);
                    }
                }
            }
            Some(out)
        });
    }

    let mut all_parsed = Vec::new();
    while let Some(res) = join_set.join_next().await {
        if let Ok(Some(list)) = res {
            all_parsed.extend(list);
        }
    }
    let count = all_parsed.len();
    let added = if count > 0 {
        state.rss_db.lock().upsert_articles(&all_parsed)?
    } else {
        0
    };
    Ok(QiaomuSyncResult {
        count,
        added,
        has_more: false,
        next_cursor: None,
    })
}

pub async fn fetch_qiaomu_article_detail(state: &SipState, article_id: &str) -> Result<RssArticle> {
    let origin = clean_origin(&state.rss_db.lock().get_sip_settings().rss_origin);
    let enc_id = urlencoding::encode(article_id);
    let detail_url = format!("{origin}/api/entry/{enc_id}");
    let rw_url = format!("{origin}/api/entry/{enc_id}/rewrite");
    let tr_url = format!("{origin}/api/entry/{enc_id}/translation");

    let (detail_res, rw_res, tr_res) = tokio::join!(
        state.http().get(&detail_url).send(),
        state.http().get(&rw_url).send(),
        state.http().get(&tr_url).send(),
    );

    let mut content_html: Option<String> = None;
    let mut rewrite_title: Option<String> = None;
    let mut rewrite_body: Option<String> = None;
    let mut translation_md: Option<String> = None;

    if let Ok(r) = detail_res {
        if r.status().is_success() {
            if let Ok(v) = r.json::<Value>().await {
                if let Some(entry) = v.get("entry") {
                    content_html = entry
                        .get("content")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(String::from);
                    if let Some(rw) = entry.get("rewrite") {
                        rewrite_title = rw.get("title").and_then(Value::as_str).map(String::from);
                        rewrite_body = rw
                            .get("body")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .map(String::from);
                    }
                    // Ensure entry exists in DB if opened directly
                    if state.rss_db.lock().get_article(article_id)?.is_none() {
                        let map = std::collections::HashMap::new();
                        if let Some(parsed) = parse_qiaomu_entry(entry, &map) {
                            state.rss_db.lock().upsert_articles(&[parsed])?;
                        }
                    }
                }
            }
        }
    }

    if let Ok(r) = rw_res {
        if r.status().is_success() {
            if let Ok(v) = r.json::<Value>().await {
                if let Some(rw) = v.get("rewrite") {
                    if let Some(t) = rw.get("title").and_then(Value::as_str) {
                        rewrite_title = Some(t.to_string());
                    }
                    if let Some(b) = rw.get("body").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                        rewrite_body = Some(b.to_string());
                    }
                }
            }
        }
    }

    if let Ok(r) = tr_res {
        if r.status().is_success() {
            if let Ok(v) = r.json::<Value>().await {
                if let Some(tr) = v.get("translation") {
                    if let Some(blocks) = tr.get("content").and_then(Value::as_array) {
                        let mut parts = Vec::new();
                        for b in blocks {
                            if let Some(html) = b
                                .get("targetHtml")
                                .and_then(Value::as_str)
                                .filter(|s| !s.trim().is_empty())
                            {
                                parts.push(html.to_string());
                            } else if let Some(txt) = b
                                .get("target")
                                .and_then(Value::as_str)
                                .filter(|s| !s.trim().is_empty())
                            {
                                parts.push(format!("<p>{txt}</p>"));
                            }
                        }
                        if !parts.is_empty() {
                            translation_md = Some(parts.join("\n"));
                        }
                    }
                }
            }
        }
    }

    {
        let db = state.rss_db.lock();
        db.update_article_versions(
            article_id,
            content_html.as_deref(),
            rewrite_title.as_deref(),
            rewrite_body.as_deref(),
            translation_md.as_deref(),
        )?;
        db.set_read(article_id, true)?;
        db.get_article(article_id)?
            .ok_or_else(|| anyhow!("文章不存在：{article_id}"))
    }
}

/// Parses RSS 2.0, Atom 1.0, or RSS 1.0/RDF XML into feed metadata and normalized articles.
pub fn parse_feed_xml(
    feed_id: &str,
    feed_url: &str,
    fallback_title: &str,
    xml_text: &str,
) -> Result<(String, Option<String>, Vec<RssArticle>)> {
    // Strip UTF-8 BOM, leading whitespace, and DOCTYPE/entity declarations for XML safety
    let trimmed_xml = xml_text.trim_start_matches('\u{feff}').trim_start();
    let cleaned = if trimmed_xml.contains("<!DOCTYPE") || trimmed_xml.contains("<!ENTITY") {
        let re = Regex::new(r"(?is)<!DOCTYPE[^>]*>").unwrap();
        re.replace_all(trimmed_xml, "").into_owned()
    } else {
        trimmed_xml.to_string()
    };

    let doc = roxmltree::Document::parse(&cleaned)
        .map_err(|e| anyhow!("RSS/Atom XML 解析失败：{e}"))?;
    let root = doc.root_element();
    let root_name = root.tag_name().name().to_lowercase();

    let child_text = |node: roxmltree::Node, names: &[&str]| -> Option<String> {
        // Respect caller's priority order (e.g. <content> MUST win over <summary> even when <summary> appears first in Atom XML!)
        for &target in names {
            if let Some(el) = node
                .children()
                .find(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case(target))
            {
                // Collect ALL direct text/CDATA children so a leading newline before <![CDATA[...]]> never truncates the body!
                let joined: String = el
                    .children()
                    .filter(|n| n.is_text())
                    .filter_map(|n| n.text())
                    .collect();
                let trimmed = joined.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
                // Handle Atom <content type="xhtml"><div>...</div></content> by extracting inner raw XML slice
                let range = el.range();
                if let Some(raw_el) = cleaned.get(range) {
                    if let (Some(open_end), Some(close_start)) = (raw_el.find('>'), raw_el.rfind("</")) {
                        if open_end + 1 < close_start {
                            let inner = raw_el[open_end + 1..close_start].trim();
                            if !inner.is_empty() {
                                return Some(inner.to_string());
                            }
                        }
                    }
                }
            }
        }
        None
    };

    let mut feed_title = fallback_title.to_string();
    let site_url: Option<String>;
    let mut articles = Vec::new();

    if root_name == "feed" {
        // Atom 1.0
        if let Some(t) = child_text(root, &["title"]) {
            feed_title = t;
        }
        site_url = root
            .children()
            .find(|c| {
                c.is_element()
                    && c.tag_name().name().eq_ignore_ascii_case("link")
                    && c.attribute("rel").unwrap_or("alternate") == "alternate"
            })
            .and_then(|c| c.attribute("href"))
            .map(String::from);

        for entry in root
            .children()
            .filter(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case("entry"))
            .take(50)
        {
            let title = child_text(entry, &["title"]).unwrap_or_else(|| "无标题".to_string());
            let link = entry
                .children()
                .find(|c| {
                    c.is_element()
                        && c.tag_name().name().eq_ignore_ascii_case("link")
                        && c.attribute("rel").unwrap_or("alternate") == "alternate"
                })
                .or_else(|| {
                    entry
                        .children()
                        .find(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case("link"))
                })
                .and_then(|c| c.attribute("href"))
                .unwrap_or("")
                .to_string();
            let audio_url = entry
                .children()
                .find(|c| {
                    c.is_element()
                        && c.tag_name().name().eq_ignore_ascii_case("link")
                        && c.attribute("rel").is_some_and(|r| r.eq_ignore_ascii_case("enclosure"))
                        && (c.attribute("type").unwrap_or("").to_ascii_lowercase().starts_with("audio/")
                            || c.attribute("href").is_some_and(looks_like_audio_url))
                })
                .and_then(|c| c.attribute("href"))
                .map(String::from);
            let guid = child_text(entry, &["id"])
                .unwrap_or_else(|| if !link.is_empty() { link.clone() } else { title.clone() });
            let published = child_text(entry, &["published", "updated"]);
            let published_ts = parse_timestamp_ms(published.as_deref());
            let content_raw = child_text(entry, &["content", "summary"]);
            let summary_raw = child_text(entry, &["summary"]).or_else(|| content_raw.clone());
            let content_html = content_raw.map(|s| s.chars().take(100_000).collect::<String>());
            let summary = summary_raw
                .as_deref()
                .map(|s| strip_html_summary(s, 220))
                .unwrap_or_default();
            let image = content_html.as_deref().and_then(extract_first_image);
            let id = format!("local:{}", sha256_short(&format!("{feed_url}|{guid}")));
            articles.push(RssArticle {
                id,
                source_id: feed_id.to_string(),
                source_name: feed_title.clone(),
                origin: "personal".to_string(),
                title,
                title_zh: None,
                summary,
                link: link.clone(),
                image,
                audio_url,
                video_url: if link.contains("youtube.com/watch") || link.contains("youtu.be/") {
                    Some(link)
                } else {
                    None
                },
                published,
                published_ts,
                content_html,
                rewrite_title: None,
                rewrite_body: None,
                translation_md: None,
                is_read: false,
                is_bookmarked: false,
                has_rewrite: false,
                has_translation: false,
                local_path: None,
                labels: Vec::new(),
                doc_note: None,
                triage_status: String::new(),
                reading_minutes: 0,
                highlight_count: 0,
                social_meta_json: None,
            });
        }
    } else {
        // RSS 2.0 or RSS 1.0 / RDF
        let channel = root
            .children()
            .find(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case("channel"))
            .unwrap_or(root);
        if let Some(t) = child_text(channel, &["title"]) {
            feed_title = t;
        }
        site_url = child_text(channel, &["link"]);

        let items: Vec<roxmltree::Node> = channel
            .children()
            .filter(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case("item"))
            .chain(
                root.children()
                    .filter(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case("item")),
            )
            .take(50)
            .collect();

        for item in items {
            let title = child_text(item, &["title"]).unwrap_or_else(|| "无标题".to_string());
            let link = child_text(item, &["link"]).unwrap_or_default();
            let guid = child_text(item, &["guid"])
                .unwrap_or_else(|| if !link.is_empty() { link.clone() } else { title.clone() });
            let published = child_text(item, &["pubDate", "date", "published"]);
            let published_ts = parse_timestamp_ms(published.as_deref());
            let content_encoded = child_text(item, &["encoded", "content"]);
            let description = child_text(item, &["description", "summary"]);
            let content_html = content_encoded
                .or_else(|| description.clone())
                .map(|s| s.chars().take(100_000).collect::<String>());
            let summary = description
                .as_deref()
                .or(content_html.as_deref())
                .map(|s| strip_html_summary(s, 220))
                .unwrap_or_default();

            let mut audio_url = None;
            let mut image = None;
            for c in item.children().filter(|n| n.is_element()) {
                let name = c.tag_name().name().to_lowercase();
                if name == "enclosure" {
                    let typ = c.attribute("type").unwrap_or("").to_ascii_lowercase();
                    if let Some(u) = c.attribute("url") {
                        if typ.starts_with("audio/") || looks_like_audio_url(u) {
                            audio_url = Some(u.to_string());
                        } else if typ.starts_with("image/") && image.is_none() {
                            image = Some(u.to_string());
                        }
                    }
                } else if (name == "thumbnail" || name == "content") && image.is_none() {
                    if let Some(u) = c.attribute("url") {
                        if u.starts_with("http") {
                            image = Some(u.to_string());
                        }
                    }
                }
            }
            if image.is_none() {
                image = content_html.as_deref().and_then(extract_first_image);
            }

            let id = format!("local:{}", sha256_short(&format!("{feed_url}|{guid}")));
            articles.push(RssArticle {
                id,
                source_id: feed_id.to_string(),
                source_name: feed_title.clone(),
                origin: "personal".to_string(),
                title,
                title_zh: None,
                summary,
                link: link.clone(),
                image,
                audio_url,
                video_url: if link.contains("youtube.com/watch") || link.contains("youtu.be/") {
                    Some(link)
                } else {
                    None
                },
                published,
                published_ts,
                content_html,
                rewrite_title: None,
                rewrite_body: None,
                translation_md: None,
                is_read: false,
                is_bookmarked: false,
                has_rewrite: false,
                has_translation: false,
                local_path: None,
                labels: Vec::new(),
                doc_note: None,
                triage_status: String::new(),
                reading_minutes: 0,
                highlight_count: 0,
                social_meta_json: None,
            });
        }
    }

    Ok((feed_title, site_url, articles))
}

fn looks_like_audio_url(u: &str) -> bool {
    let base = u.split('?').next().unwrap_or(u).to_ascii_lowercase();
    [".mp3", ".m4a", ".aac", ".ogg", ".opus", ".wav", ".flac"]
        .iter()
        .any(|ext| base.ends_with(ext))
}

/// Extracts readable article body HTML from a source URL via the unified 3-layer readability engine
/// (site-specific extractors -> pure-Rust HTML5 dom_smoothie -> macOS WKWebView + Defuddle fallback).
pub async fn fetch_readable_article_html(state: &SipState, url: &str) -> Result<String> {
    let extracted = crate::readability::fetch_and_extract_article(state, url, true).await?;
    let trimmed_clean = extracted
        .content_html
        .trim()
        .chars()
        .take(240_000)
        .collect::<String>();
    if trimmed_clean.is_empty() {
        return Err(anyhow!("未能从原文页提取到正文"));
    }
    Ok(trimmed_clean)
}

fn discover_feed_url_from_html(base_url: &str, html: &str) -> Option<String> {
    let re = Regex::new(
        r#"(?is)<link\b[^>]*rel=["'][^"']*alternate[^"']*["'][^>]*>"#,
    )
    .ok()?;
    let type_re = Regex::new(r#"(?i)type=["']application/(?:rss|atom)\+xml["']"#).ok()?;
    let href_re = Regex::new(r#"(?i)href=["']([^"']+)["']"#).ok()?;
    let base = reqwest::Url::parse(base_url).ok()?;
    for m in re.find_iter(html) {
        let tag = m.as_str();
        if type_re.is_match(tag) {
            if let Some(cap) = href_re.captures(tag).and_then(|c| c.get(1)) {
                if let Ok(resolved) = base.join(cap.as_str().trim()) {
                    return Some(resolved.to_string());
                }
            }
        }
    }
    None
}

async fn fetch_feed_text(state: &SipState, url: &str) -> Result<String> {
    let resp = state
        .http()
        .get(url)
        .header(
            "Accept",
            "application/rss+xml, application/atom+xml, application/xml, text/xml;q=0.9, */*;q=0.8",
        )
        .send()
        .await?
        .error_for_status()?;
    let bytes = resp.bytes().await?;
    if bytes.len() > 5 * 1024 * 1024 {
        return Err(anyhow!("订阅源内容超过 5 MB 限制"));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub async fn preview_rss_feed(
    state: &SipState,
    url: &str,
    custom_title: Option<&str>,
) -> Result<(String, String, Option<String>, Vec<RssArticle>)> {
    let trimmed = url.trim();
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err(anyhow!("请输入完整的 http(s):// RSS 订阅地址"));
    }
    let mut feed_url = trimmed.to_string();
    let mut body = fetch_feed_text(state, &feed_url).await?;
    let looks_html = {
        let head = body.trim_start_matches('\u{feff}').trim_start();
        head.starts_with("<!DOCTYPE html")
            || head.starts_with("<!doctype html")
            || head.starts_with("<html")
    };
    if looks_html {
        if let Some(discovered) = discover_feed_url_from_html(&feed_url, &body) {
            feed_url = discovered;
            body = fetch_feed_text(state, &feed_url).await?;
        }
    }
    let feed_id = format!("preview:{}", sha256_short(&feed_url.to_lowercase()));
    let fallback = custom_title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&feed_url);
    let (title, site_url, mut articles) = parse_feed_xml(&feed_id, &feed_url, fallback, &body)?;
    articles.truncate(20);
    state.cache_preview_articles(&articles);
    Ok((feed_url, title, site_url, articles))
}

pub async fn subscribe_personal_feed(
    state: &SipState,
    url: &str,
    custom_title: Option<&str>,
    group_name: Option<&str>,
) -> Result<(PersonalFeed, usize)> {
    let trimmed = url.trim();
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err(anyhow!("请输入完整的 http(s):// 订阅地址"));
    }
    let mut feed_url = trimmed.to_string();
    let mut body = fetch_feed_text(state, &feed_url).await?;
    // If user pasted a blog homepage instead of the XML URL, auto-discover the <link rel="alternate"> feed
    let looks_html = {
        let head = body.trim_start_matches('\u{feff}').trim_start();
        head.starts_with("<!DOCTYPE html")
            || head.starts_with("<!doctype html")
            || head.starts_with("<html")
    };
    if looks_html {
        if let Some(discovered) = discover_feed_url_from_html(&feed_url, &body) {
            feed_url = discovered;
            body = fetch_feed_text(state, &feed_url).await?;
        }
    }
    let feed_id = format!("feed:{}", sha256_short(&feed_url.to_lowercase()));
    let fallback = custom_title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&feed_url);
    let (parsed_title, site_url, articles) = parse_feed_xml(&feed_id, &feed_url, fallback, &body)?;
    let final_title = custom_title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or(parsed_title);
    let now = chrono::Utc::now().timestamp_millis();
    let feed = PersonalFeed {
        id: feed_id.clone(),
        title: final_title,
        url: feed_url,
        group_name: group_name.unwrap_or("").trim().to_string(),
        site_url,
        updated_at: now,
        last_error: None,
        unread_count: articles.len() as i64,
        feed_kind: "rss".to_string(),
        platform: String::new(),
        handle: String::new(),
        avatar_url: None,
        created_at: now,
        article_count: articles.len() as i64,
        latest_published_ts: articles.iter().map(|a| a.published_ts).max().unwrap_or(0),
    };
    let count = articles.len();
    {
        let mut db = state.rss_db.lock();
        db.upsert_personal_feed(&feed)?;
        db.upsert_articles(&articles)?;
    }
    Ok((feed, count))
}

pub async fn refresh_personal_feed(state: &SipState, feed_id: &str) -> Result<(usize, usize)> {
    let feed = state
        .rss_db
        .lock()
        .get_personal_feed(feed_id)?
        .ok_or_else(|| anyhow!("订阅源不存在：{feed_id}"))?;
    match state.http().get(&feed.url).send().await {
        Ok(resp) if resp.status().is_success() => {
            let text = resp.text().await?;
            let (_, _, articles) = parse_feed_xml(&feed.id, &feed.url, &feed.title, &text)?;
            let count = articles.len();
            let mut db = state.rss_db.lock();
            let added = db.upsert_articles(&articles)?;
            db.set_personal_feed_error(&feed.id, None)?;
            Ok((count, added))
        }
        Ok(resp) => {
            let msg = format!("HTTP {}", resp.status().as_u16());
            let _ = state.rss_db.lock().set_personal_feed_error(&feed.id, Some(&msg));
            Err(anyhow!("刷新失败：{msg}"))
        }
        Err(e) => {
            let msg = e.to_string();
            let _ = state.rss_db.lock().set_personal_feed_error(&feed.id, Some(&msg));
            Err(anyhow!("刷新失败：{msg}"))
        }
    }
}

pub async fn refresh_all_personal_feeds(state: &SipState) -> Result<(usize, usize, usize)> {
    let feeds: Vec<PersonalFeed> = state
        .rss_db
        .lock()
        .list_personal_feeds()?
        .into_iter()
        .filter(|f| f.feed_kind != "social")
        .collect();
    let mut ok = 0usize;
    let mut total_items = 0usize;
    let mut total_added = 0usize;
    for feed in feeds {
        if let Ok((n, added)) = refresh_personal_feed(state, &feed.id).await {
            ok += 1;
            total_items += n;
            total_added += added;
        }
    }
    Ok((ok, total_items, total_added))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpmlEntry {
    pub title: String,
    pub url: String,
    pub group_name: String,
    pub site_url: Option<String>,
}

pub fn parse_opml(xml: &str) -> Result<Vec<OpmlEntry>> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| anyhow!("OPML 解析失败：{e}"))?;
    let mut out = Vec::new();
    fn walk(node: roxmltree::Node, group_path: &[String], out: &mut Vec<OpmlEntry>) {
        for child in node.children().filter(|c| c.is_element()) {
            if child.tag_name().name().eq_ignore_ascii_case("outline") {
                if let Some(url) = child
                    .attribute("xmlUrl")
                    .or_else(|| child.attribute("xmlurl"))
                    .map(str::trim)
                    .filter(|s| s.starts_with("http"))
                {
                    let title = child
                        .attribute("title")
                        .or_else(|| child.attribute("text"))
                        .unwrap_or(url)
                        .trim()
                        .to_string();
                    let site_url = child
                        .attribute("htmlUrl")
                        .or_else(|| child.attribute("htmlurl"))
                        .map(String::from);
                    out.push(OpmlEntry {
                        title,
                        url: url.to_string(),
                        group_name: group_path.join(" / "),
                        site_url,
                    });
                } else {
                    let label = child
                        .attribute("title")
                        .or_else(|| child.attribute("text"))
                        .unwrap_or("")
                        .trim();
                    let mut next = group_path.to_vec();
                    if !label.is_empty() {
                        next.push(label.to_string());
                    }
                    walk(child, &next, out);
                }
            } else {
                walk(child, group_path, out);
            }
        }
    }
    walk(doc.root_element(), &[], &mut out);
    Ok(out)
}

pub fn import_opml_into_db(state: &SipState, xml: &str) -> Result<usize> {
    let entries = parse_opml(xml)?;
    let existing: std::collections::HashSet<String> = state
        .rss_db
        .lock()
        .list_personal_feeds()?
        .into_iter()
        .map(|f| f.url.trim().to_lowercase())
        .collect();
    let now = chrono::Utc::now().timestamp_millis();
    let db = state.rss_db.lock();
    let mut added = 0usize;
    for e in entries {
        if existing.contains(&e.url.trim().to_lowercase()) {
            continue;
        }
        let feed = PersonalFeed {
            id: format!("feed:{}", sha256_short(&e.url.to_lowercase())),
            title: e.title,
            url: e.url,
            group_name: e.group_name,
            site_url: e.site_url,
            updated_at: 0,
            last_error: None,
            unread_count: 0,
            feed_kind: "rss".to_string(),
            platform: String::new(),
            handle: String::new(),
            avatar_url: None,
            created_at: now,
            article_count: 0,
            latest_published_ts: 0,
        };
        if db.upsert_personal_feed(&feed).is_ok() {
            added += 1;
        }
    }
    Ok(added)
}

pub fn export_opml_from_db(state: &SipState) -> Result<String> {
    let feeds = state.rss_db.lock().list_personal_feeds()?;
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let mut xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n  <head><title>{} RSS 订阅</title></head>\n  <body>\n",
        crate::brand::APP_NAME_ZH
    );
    for f in feeds {
        let html_attr = f
            .site_url
            .as_deref()
            .map(|u| format!(" htmlUrl=\"{}\"", esc(u)))
            .unwrap_or_default();
        if !f.group_name.is_empty() {
            xml.push_str(&format!(
                "    <outline text=\"{}\" title=\"{}\">\n      <outline type=\"rss\" text=\"{}\" title=\"{}\" xmlUrl=\"{}\"{}/>\n    </outline>\n",
                esc(&f.group_name),
                esc(&f.group_name),
                esc(&f.title),
                esc(&f.title),
                esc(&f.url),
                html_attr
            ));
        } else {
            xml.push_str(&format!(
                "    <outline type=\"rss\" text=\"{}\" title=\"{}\" xmlUrl=\"{}\"{}/>\n",
                esc(&f.title),
                esc(&f.title),
                esc(&f.url),
                html_attr
            ));
        }
    }
    xml.push_str("  </body>\n</opml>\n");
    Ok(xml)
}
