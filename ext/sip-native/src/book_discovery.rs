/**
 * [INPUT]: depends on state::SipState, book_db, roxmltree, reqwest, serde_json, sha2
 * [OUTPUT]: exports Hacker Books personal lists, Project Gutenberg OPDS search & download, and Qiaomu Ebook Library (ebook-mcp.qiaomu.ai) activate/search/covers/download flows
 * [POS]: Three-source book discovery backend seamlessly integrated into Sip DiscoverView
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use crate::book_db::{sha256_bytes, supported_book_format, BookItem};
use crate::state::SipState;
use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::collections::HashSet;

const GUTENBERG_ORIGIN: &str = "https://www.gutenberg.org";
const EBOOK_MCP_API: &str = "https://ebook-mcp.qiaomu.ai/reader/api";
const EBOOK_MCP_KEY_SLOT: &str = "qiaomu_ebook_refresh_token";
const MAX_DOWNLOAD_BYTES: usize = 35 * 1024 * 1024;

// ── 1. Hacker Books (Want/Read Lists) ───────
pub fn hackerbooks_get_lists(state: &SipState) -> Value {
    let raw = state
        .book_db
        .lock()
        .get_kv("hackerbooks_lists")
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .unwrap_or_else(|| json!({ "want": [], "read": [] }));
    raw
}

pub fn hackerbooks_toggle_list(state: &SipState, work_id: &str, list_kind: &str) -> Result<Value> {
    if !matches!(list_kind, "want" | "read") {
        return Err(anyhow!("无效清单类型"));
    }
    let mut current = hackerbooks_get_lists(state);
    let mut want: Vec<String> = current
        .get("want")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
        .unwrap_or_default();
    let mut read: Vec<String> = current
        .get("read")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
        .unwrap_or_default();

    let id_str = work_id.trim().to_string();
    if list_kind == "want" {
        if want.contains(&id_str) {
            want.retain(|x| x != &id_str);
        } else {
            want.insert(0, id_str.clone());
            read.retain(|x| x != &id_str);
        }
    } else if read.contains(&id_str) {
        read.retain(|x| x != &id_str);
    } else {
        read.insert(0, id_str.clone());
        want.retain(|x| x != &id_str);
    }
    current = json!({ "want": want, "read": read });
    state
        .book_db
        .lock()
        .set_kv("hackerbooks_lists", &current.to_string())?;
    Ok(current)
}

// ── 2. Project Gutenberg OPDS Public Search & EPUB Download ──────────────────
pub async fn gutenberg_search(state: &SipState, query: &str) -> Result<Value> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(json!({ "results": [] }));
    }
    let url = format!(
        "{GUTENBERG_ORIGIN}/ebooks/search.opds/?query={}",
        urlencoding::encode(q)
    );
    let xml = state.http().get(&url).send().await?.text().await?;
    let doc = roxmltree::Document::parse(&xml)
        .map_err(|e| anyhow!("Gutenberg 目录解析失败：{e}"))?;

    let mut seen = HashSet::new();
    let mut results = Vec::new();
    for entry in doc.descendants().filter(|n| n.tag_name().name() == "entry") {
        let id_raw = entry
            .children()
            .find(|c| c.tag_name().name() == "id")
            .and_then(|c| c.text())
            .unwrap_or("");
        let gid = id_raw
            .trim()
            .rsplit('/')
            .next()
            .unwrap_or("")
            .trim_end_matches(".opds");
        if gid.is_empty() || !gid.chars().all(|c| c.is_ascii_digit()) || !seen.insert(gid.to_string()) {
            continue;
        }
        let title = entry
            .children()
            .find(|c| c.tag_name().name() == "title")
            .and_then(|c| c.text())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let author: String = entry
            .children()
            .filter(|c| c.tag_name().name() == "author")
            .filter_map(|a| {
                a.children()
                    .find(|n| n.tag_name().name() == "name")
                    .and_then(|n| n.text())
            })
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ");

        results.push(json!({
            "id": gid,
            "title": title,
            "author": author,
            "format": "epub",
            "coverUrl": format!("{GUTENBERG_ORIGIN}/cache/epub/{gid}/pg{gid}.cover.medium.jpg"),
            "pageUrl": format!("{GUTENBERG_ORIGIN}/ebooks/{gid}"),
        }));
        if results.len() >= 25 {
            break;
        }
    }
    Ok(json!({ "results": results }))
}

pub async fn gutenberg_download(
    state: &SipState,
    gid: &str,
    title: &str,
    author: &str,
) -> Result<Value> {
    if !gid.chars().all(|c| c.is_ascii_digit()) {
        return Err(anyhow!("无效的 Gutenberg 书籍编号"));
    }
    let detail_url = format!("{GUTENBERG_ORIGIN}/ebooks/{gid}.opds");
    let xml = state.http().get(&detail_url).send().await?.text().await?;
    let doc = roxmltree::Document::parse(&xml)?;

    let mut choices: Vec<String> = Vec::new();
    for link in doc.descendants().filter(|n| n.tag_name().name() == "link") {
        if link.attribute("type") == Some("application/epub+zip") {
            if let Some(href) = link.attribute("href") {
                let full = if href.starts_with("http") {
                    href.to_string()
                } else {
                    format!("{GUTENBERG_ORIGIN}{href}")
                };
                choices.push(full);
            }
        }
    }
    choices.sort_by_key(|u| !u.contains(".epub3.images"));
    let epub_url = choices
        .first()
        .cloned()
        .unwrap_or_else(|| format!("{GUTENBERG_ORIGIN}/ebooks/{gid}.epub3.images"));

    let bytes = state.http().get(&epub_url).send().await?.bytes().await?;
    if bytes.len() < 100 || bytes.len() > MAX_DOWNLOAD_BYTES || &bytes[0..4] != b"PK\x03\x04" {
        return Err(anyhow!("下载的文件不是有效的 EPUB 格式"));
    }

    let safe_title: String = title
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { ' ' } else { c })
        .take(80)
        .collect();
    let file_name = format!("{} (Gutenberg {}).epub", safe_title.trim(), gid);
    let book = import_downloaded_book(state, &bytes, &file_name, title, author, "gutenberg", None)?;

    // Also try fetching cover image best-effort
    let cover_url = format!("{GUTENBERG_ORIGIN}/cache/epub/{gid}/pg{gid}.cover.medium.jpg");
    if let Ok(resp) = state.http().get(&cover_url).send().await {
        if resp.status().is_success() {
            if let Ok(cbytes) = resp.bytes().await {
                if cbytes.len() > 200 {
                    let cp = state
                        .book_db
                        .lock()
                        .covers_dir()
                        .join(format!("{}.jpg", book.id.replace(':', "_")));
                    if std::fs::write(&cp, &cbytes).is_ok() {
                        let _ = state.book_db.lock().update_book_meta(
                            &book.id,
                            None,
                            None,
                            None,
                            None,
                            Some(&cp.to_string_lossy()),
                        );
                    }
                }
            }
        }
    }

    let updated = state.book_db.lock().get_book(&book.id)?.unwrap_or(book);
    Ok(json!({ "book": updated }))
}

// ── 3. Qiaomu Ebook Library (ebook-mcp.qiaomu.ai, Opt-In Activation) ─────────
fn ebook_mcp_state(state: &SipState) -> Value {
    state
        .book_db
        .lock()
        .get_kv("ebook_mcp_state")
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .unwrap_or_else(|| json!({}))
}

fn save_ebook_mcp_state(state: &SipState, val: &Value) -> Result<()> {
    state
        .book_db
        .lock()
        .set_kv("ebook_mcp_state", &val.to_string())
}

fn get_refresh_token(state: &SipState) -> Option<String> {
    state
        .local_keys
        .lock()
        .get(EBOOK_MCP_KEY_SLOT)
        .cloned()
        .filter(|s| !s.trim().is_empty())
}

async fn ebook_mcp_access_token(state: &SipState) -> Result<String> {
    let refresh = get_refresh_token(state).ok_or_else(|| anyhow!("请先输入激活码激活乔木书库"))?;
    let resp = state
        .http()
        .post(format!("{EBOOK_MCP_API}/refresh"))
        .json(&json!({ "refreshToken": refresh }))
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(anyhow!("乔木书库凭证已失效，请重新激活 (HTTP {})", resp.status()));
    }
    let body: Value = resp.json().await?;
    let access = body
        .get("accessToken")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("乔木书库服务返回异常"))?
        .to_string();
    if let Some(next_refresh) = body.get("refreshToken").and_then(Value::as_str) {
        let _ = state.set_local_api_key(EBOOK_MCP_KEY_SLOT, next_refresh);
    }
    Ok(access)
}

pub async fn qiaomu_ebook_status(state: &SipState) -> Result<Value> {
    if get_refresh_token(state).is_none() {
        return Ok(json!({ "activated": false }));
    }
    match ebook_mcp_access_token(state).await {
        Ok(tok) => {
            let resp = state
                .http()
                .get(format!("{EBOOK_MCP_API}/me"))
                .bearer_auth(&tok)
                .send()
                .await?;
            let profile: Value = resp.json().await.unwrap_or_else(|_| json!({}));
            Ok(json!({ "activated": true, "profile": profile }))
        }
        Err(e) => Ok(json!({ "activated": false, "error": e.to_string() })),
    }
}

pub async fn qiaomu_ebook_activate(state: &SipState, code: &str) -> Result<Value> {
    let clean = code.trim().to_ascii_uppercase();
    if !clean.starts_with("QM-") || clean.len() < 16 {
        return Err(anyhow!("激活码格式无效（应以 QM- 开头）"));
    }
    let mut st = ebook_mcp_state(state);
    let install_id = st
        .get("installationId")
        .and_then(Value::as_str)
        .map(String::from)
        .unwrap_or_else(|| {
            format!(
                "sip-{:x}",
                chrono::Utc::now().timestamp_nanos_opt().unwrap_or(1)
            )
        });
    st["installationId"] = json!(install_id);
    save_ebook_mcp_state(state, &st)?;

    let resp = state
        .http()
        .post(format!("{EBOOK_MCP_API}/activate"))
        .json(&json!({
            "code": clean,
            "installationId": install_id,
            "deviceName": format!("{} macOS", crate::brand::APP_NAME)
        }))
        .send()
        .await?;
    if !resp.status().is_success() {
        let err_json: Value = resp.json().await.unwrap_or_else(|_| json!({}));
        let msg = err_json
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("激活失败，请检查激活码是否有效或已超设备数");
        return Err(anyhow!("{msg}"));
    }
    let data: Value = resp.json().await?;
    let refresh = data
        .get("refreshToken")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("激活响应缺少凭证"))?;
    state.set_local_api_key(EBOOK_MCP_KEY_SLOT, refresh)?;
    qiaomu_ebook_status(state).await
}

pub async fn qiaomu_ebook_logout(state: &SipState) -> Result<Value> {
    if let Ok(tok) = ebook_mcp_access_token(state).await {
        let _ = state
            .http()
            .post(format!("{EBOOK_MCP_API}/logout"))
            .bearer_auth(&tok)
            .json(&json!({}))
            .send()
            .await;
    }
    state.set_local_api_key(EBOOK_MCP_KEY_SLOT, "")?;
    Ok(json!({ "activated": false }))
}

pub async fn qiaomu_ebook_search(state: &SipState, query: &str) -> Result<Value> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(json!({ "results": [] }));
    }
    let tok = ebook_mcp_access_token(state).await?;
    let resp = state
        .http()
        .post(format!("{EBOOK_MCP_API}/search"))
        .bearer_auth(&tok)
        .json(&json!({ "query": q }))
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(anyhow!("乔木书库搜索失败 (HTTP {})", resp.status()));
    }
    let data: Value = resp.json().await?;
    let mut results = data
        .get("results")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    // Best-effort Open Library work covers lookup for top 15 candidates
    let ids: Vec<String> = results
        .iter()
        .take(15)
        .filter_map(|r| r.get("id").and_then(Value::as_str).map(String::from))
        .collect();
    if !ids.is_empty() {
        if let Ok(c_resp) = state
            .http()
            .post(format!("{EBOOK_MCP_API}/covers"))
            .bearer_auth(&tok)
            .json(&json!({ "candidateIds": ids }))
            .send()
            .await
        {
            if let Ok(c_data) = c_resp.json::<Value>().await {
                if let Some(c_arr) = c_data.get("results").and_then(Value::as_array) {
                    for item in &mut results {
                        if let Some(cid) = item.get("id").and_then(Value::as_str) {
                            if let Some(hit) = c_arr.iter().find(|c| c.get("id").and_then(Value::as_str) == Some(cid)) {
                                if let Some(url) = hit.get("cover").and_then(|c| c.get("url")).and_then(Value::as_str) {
                                    item["coverUrl"] = json!(url);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(json!({ "results": results }))
}

pub async fn qiaomu_ebook_download(state: &SipState, payload: &Value) -> Result<Value> {
    let candidate_id = payload
        .get("candidateId")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("缺少 candidateId"))?;
    let title = payload.get("title").and_then(Value::as_str).unwrap_or("电子书");
    let author = payload.get("author").and_then(Value::as_str).unwrap_or("");
    let tok = ebook_mcp_access_token(state).await?;

    let req_id = format!("sip-dl-{}", chrono::Utc::now().timestamp_millis());
    let mut job: Value = state
        .http()
        .post(format!("{EBOOK_MCP_API}/jobs"))
        .bearer_auth(&tok)
        .json(&json!({ "candidateId": candidate_id, "requestId": req_id }))
        .send()
        .await?
        .json()
        .await?;

    let job_id = job
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("创建下载任务失败"))?
        .to_string();

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
    while matches!(
        job.get("state").and_then(Value::as_str),
        Some("queued") | Some("running")
    ) {
        if std::time::Instant::now() > deadline {
            return Err(anyhow!("下载等待超时，请稍后重试"));
        }
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        job = state
            .http()
            .get(format!("{EBOOK_MCP_API}/jobs/{job_id}"))
            .bearer_auth(&tok)
            .send()
            .await?
            .json()
            .await?;
    }

    if job.get("state").and_then(Value::as_str) != Some("complete") {
        let err = job
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("下载任务失败");
        return Err(anyhow!("{err}"));
    }

    let result = job
        .get("result")
        .ok_or_else(|| anyhow!("下载结果缺失"))?;
    let filename = result
        .get("filename")
        .and_then(Value::as_str)
        .unwrap_or("book.epub");
    let expected_sha = result.get("sha256").and_then(Value::as_str).unwrap_or("");

    let bytes = state
        .http()
        .get(format!("{EBOOK_MCP_API}/jobs/{job_id}/file"))
        .bearer_auth(&tok)
        .send()
        .await?
        .bytes()
        .await?;

    if !expected_sha.is_empty() && sha256_bytes(&bytes) != expected_sha {
        return Err(anyhow!("文件 SHA-256 校验未通过，已中止导入"));
    }

    let book = import_downloaded_book(state, &bytes, filename, title, author, "qiaomu", None)?;
    Ok(json!({ "book": book }))
}

// ── Shared Importer Helper for Downloaded Books ──────────────────────────────
pub fn import_downloaded_book(
    state: &SipState,
    bytes: &[u8],
    file_name: &str,
    title: &str,
    author: &str,
    source_tag: &str,
    cover_path: Option<String>,
) -> Result<BookItem> {
    let ext = std::path::Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("epub");
    let format = supported_book_format(ext)
        .ok_or_else(|| anyhow!("暂不支持该电子书格式：.{ext}"))?;
    let hash = sha256_bytes(bytes);

    let db = state.book_db.lock();
    if let Some(existing) = db.find_by_hash(&hash)? {
        return Ok(existing);
    }

    let books_dir = db.books_dir();
    std::fs::create_dir_all(&books_dir)?;
    let safe_name: String = file_name
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .take(120)
        .collect();
    let mut target = books_dir.join(&safe_name);
    if target.exists() {
        let stem = target
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("book");
        target = books_dir.join(format!("{stem}-{}.{format}", &hash[..6]));
    }
    std::fs::write(&target, bytes)?;

    let clean_title = if title.trim().is_empty() {
        target
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("未命名书籍")
            .to_string()
    } else {
        title.trim().to_string()
    };

    let now = chrono::Utc::now().timestamp_millis();
    let book = BookItem {
        id: format!("book:{}:{}", now, &hash[..8]),
        file_path: target.to_string_lossy().to_string(),
        file_name: target
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&safe_name)
            .to_string(),
        format: format.to_string(),
        file_size: bytes.len() as i64,
        file_hash: hash,
        title: clean_title,
        author: author.trim().to_string(),
        language: String::new(),
        cover_path,
        status: "unread".to_string(),
        progress_fraction: 0.0,
        last_cfi: String::new(),
        last_page: 1,
        total_pages: 0,
        current_chapter: String::new(),
        reading_seconds: 0,
        is_starter: false,
        starter_id: None,
        linked_only: false,
        source_tag: source_tag.to_string(),
        added_at: now,
        last_read_at: 0,
        highlight_count: 0,
        description: String::new(),
        tags: String::new(),
        publisher: String::new(),
        isbn: String::new(),
        rating: 0.0,
        audio_path: String::new(),
        sync_status: "local".to_string(),
        remote_path: String::new(),
        meta_updated_at: now,
    };
    db.upsert_book(&book)?;
    Ok(book)
}
