/**
 * [INPUT]: depends on reqwest, base64, regex, chrono, state::SipState
 * [OUTPUT]: exports pure-Rust Monolith-inspired single-file offline HTML archiver and local snapshot lookup
 * [POS]: Anti-link-rot offline web archiving engine saving self-contained HTML snapshots inside Sip data_dir/archives
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use crate::state::SipState;
use anyhow::{anyhow, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};
use std::path::PathBuf;

static RE_HTML_IMG: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?i)<img\b([^>]*?)\bsrc=["']([^"']+)["']([^>]*)>"#).unwrap());

const MAX_IMAGES: usize = 24;
const MAX_SINGLE_IMG_BYTES: usize = 800 * 1024;
const MAX_TOTAL_IMG_BYTES: usize = 8 * 1024 * 1024;

pub fn archive_file_path(state: &SipState, article_id: &str) -> PathBuf {
    let hash = crate::rss_api::sha256_short(article_id);
    state.data_dir.join("archives").join(format!("{hash}.html"))
}

pub fn get_archive_status(state: &SipState, article_id: &str) -> Value {
    let p = archive_file_path(state, article_id);
    if p.is_file() {
        let bytes = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        let url = format!(
            "{}/archive/{}?token={}",
            state.book_server.base_url(),
            urlencoding::encode(article_id),
            state.book_server.token
        );
        json!({
            "archived": true,
            "filePath": p.to_string_lossy(),
            "bytes": bytes,
            "archiveUrl": url,
        })
    } else {
        json!({
            "archived": false,
            "filePath": null,
            "bytes": 0,
            "archiveUrl": null,
        })
    }
}

fn resolve_abs_url(base: &str, raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with("data:") {
        return None;
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Some(trimmed.to_string());
    }
    if trimmed.starts_with("//") {
        return Some(format!("https:{trimmed}"));
    }
    let parsed = reqwest::Url::parse(base).ok()?;
    parsed.join(trimmed).ok().map(|u| u.to_string())
}

fn guess_image_mime(url: &str, content_type: Option<&str>) -> String {
    if let Some(ct) = content_type {
        let clean = ct.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
        if clean.starts_with("image/") {
            return clean;
        }
    }
    let low = url.to_ascii_lowercase();
    if low.contains(".png") {
        "image/png".to_string()
    } else if low.contains(".webp") {
        "image/webp".to_string()
    } else if low.contains(".gif") {
        "image/gif".to_string()
    } else if low.contains(".svg") {
        "image/svg+xml".to_string()
    } else {
        "image/jpeg".to_string()
    }
}

/// Builds a self-contained single-file HTML snapshot with inlined base64 images so articles survive link rot.
pub async fn archive_article_offline(state: &SipState, article_id: &str) -> Result<Value> {
    let art = state
        .resolve_article(article_id)?
        .ok_or_else(|| anyhow!("文章不存在：{article_id}"))?;

    let mut body_html = art
        .content_html
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| art.rewrite_body.clone())
        .unwrap_or_else(|| format!("<p>{}</p>", html_escape(&art.summary)));

    // If the body looks like plain Markdown (e.g. Obsidian note), wrap paragraphs cleanly
    if !body_html.contains("<p") && !body_html.contains("<div") && !body_html.contains("<h1") {
        body_html = body_html
            .split("\n\n")
            .map(|p| format!("<p>{}</p>", html_escape(p.trim()).replace('\n', "<br/>")))
            .collect::<Vec<_>>()
            .join("\n");
    }

    // Inline remote images into Base64 data URIs (bounded for speed and safety)
    let mut inlined_images = 0usize;
    let mut total_bytes = 0usize;
    let mut replacements: Vec<(String, String)> = Vec::new();

    for cap in RE_HTML_IMG.captures_iter(&body_html) {
        if inlined_images >= MAX_IMAGES || total_bytes >= MAX_TOTAL_IMG_BYTES {
            break;
        }
        let raw_src = cap.get(2).map(|m| m.as_str()).unwrap_or("");
        let Some(abs_url) = resolve_abs_url(&art.link, raw_src) else {
            continue;
        };
        if replacements.iter().any(|(src, _)| src == raw_src) {
            continue;
        }
        if let Ok(resp) = state.http().get(&abs_url).send().await {
            if resp.status().is_success() {
                let ct = resp
                    .headers()
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_string);
                if let Ok(bytes) = resp.bytes().await {
                    if !bytes.is_empty()
                        && bytes.len() <= MAX_SINGLE_IMG_BYTES
                        && total_bytes + bytes.len() <= MAX_TOTAL_IMG_BYTES
                    {
                        let mime = guess_image_mime(&abs_url, ct.as_deref());
                        let data_uri = format!("data:{mime};base64,{}", B64.encode(&bytes));
                        total_bytes += bytes.len();
                        inlined_images += 1;
                        replacements.push((raw_src.to_string(), data_uri));
                    }
                }
            }
        }
    }

    for (orig, data_uri) in replacements {
        body_html = body_html.replace(&orig, &data_uri);
    }

    let saved_date = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    let title_esc = html_escape(art.title_zh.as_deref().unwrap_or(&art.title));
    let src_esc = html_escape(&art.source_name);
    let link_esc = html_escape(&art.link);
    let brand_name = html_escape(crate::brand::APP_NAME_ZH);

    let snapshot = format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>{title_esc} · {brand_name} 离线归档</title>
<style>
  :root {{ color-scheme: light dark; }}
  body {{
    font-family: "LXGW WenKai", "Noto Serif SC", -apple-system, BlinkMacSystemFont, sans-serif;
    max-width: 760px; margin: 0 auto; padding: 36px 24px 80px;
    line-height: 1.85; font-size: 17px; color: #181715; background: #FAF9F6;
  }}
  @media (prefers-color-scheme: dark) {{
    body {{ color: #ECEAE4; background: #141413; }}
    .sip-banner {{ background: #1E1D1B; border-color: #2E2C28; color: #A6A198; }}
    body a {{ color: #FFA45C; }}
  }}
  .sip-banner {{
    font-size: 12.5px; color: #6E6B65; background: #F2EFE8; border: 1px solid #E5E2DA;
    border-radius: 12px; padding: 10px 14px; margin-bottom: 28px;
  }}
  h1 {{ font-size: 28px; line-height: 1.35; margin: 0 0 12px; }}
  img {{ max-width: 100%; height: auto; border-radius: 10px; margin: 16px 0; }}
  pre {{ overflow-x: auto; padding: 14px; border-radius: 10px; background: rgba(0,0,0,0.05); }}
  blockquote {{ margin: 16px 0; padding: 12px 16px; border-radius: 10px; background: rgba(0,0,0,0.04); }}
  a {{ color: #AF490C; text-underline-offset: 0.16em; }}
</style>
</head>
<body>
  <div class="sip-banner">
    <strong>{brand_name} 永久离线快照</strong> · 归档于 {saved_date} · 来源：{src_esc} ·
    <a href="{link_esc}" target="_blank" rel="noopener">原始链接</a>
  </div>
  <h1>{title_esc}</h1>
  <article>{body_html}</article>
</body>
</html>"#
    );

    let out_path = archive_file_path(state, &art.id);
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&out_path, snapshot.as_bytes())?;
    let bytes = snapshot.len();
    let url = format!(
        "{}/archive/{}?token={}",
        state.book_server.base_url(),
        urlencoding::encode(&art.id),
        state.book_server.token
    );

    Ok(json!({
        "ok": true,
        "archived": true,
        "articleId": art.id,
        "filePath": out_path.to_string_lossy(),
        "archiveUrl": url,
        "bytes": bytes,
        "inlinedImages": inlined_images,
    }))
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_and_protocol_urls() {
        assert_eq!(
            resolve_abs_url("https://blog.qiaomu.ai/posts/a.html", "/img/1.png").as_deref(),
            Some("https://blog.qiaomu.ai/img/1.png")
        );
        assert_eq!(
            resolve_abs_url("https://blog.qiaomu.ai/a", "//cdn.example.com/x.webp").as_deref(),
            Some("https://cdn.example.com/x.webp")
        );
        assert!(resolve_abs_url("https://blog.qiaomu.ai/a", "data:image/png;base64,AAA").is_none());
    }
}
