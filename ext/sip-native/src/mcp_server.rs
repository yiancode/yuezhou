/**
 * [INPUT]: depends on tokio::net::TcpListener, tokio::io, serde_json, state::SipState, ambient_brain, knowledge, x_bookmarks, x_sync_sources
 * [OUTPUT]: exports embedded local MCP (Model Context Protocol 2025-03-26 JSON-RPC 2.0 Streamable HTTP) server on 127.0.0.1:41937 exposing 5 knowledge tools plus Bearer-authenticated local X Bookmarks sync endpoints (`/api/x-bookmarks/`) for Qiaomu Clipper
 * [POS]: Local AI Agent brain gateway and Clipper/CLI ingestion HTTP server turning Sip's SQLite library into a zero-latency hub
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use crate::state::SipState;
use anyhow::Result;
use once_cell::sync::OnceCell;
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

pub const PREFERRED_MCP_PORT: u16 = 41937;

#[derive(Clone, Debug)]
pub struct McpServerInfo {
    pub port: u16,
    pub endpoint_url: String,
    pub token: String,
    pub running: bool,
}

static MCP_INFO: OnceCell<McpServerInfo> = OnceCell::new();

pub fn get_mcp_info() -> Option<McpServerInfo> {
    MCP_INFO.get().cloned()
}

pub fn start_mcp_server(state: Arc<SipState>) {
    if MCP_INFO.get().is_some() {
        return;
    }
    let token = state.book_server.token.clone();
    let state_clone = Arc::clone(&state);
    let tok_clone = token.clone();

    let port_res = state.rt.block_on(async move {
        let listener = match TcpListener::bind(("127.0.0.1", PREFERRED_MCP_PORT)).await {
            Ok(l) => l,
            Err(_) => TcpListener::bind("127.0.0.1:0").await?,
        };
        let port = listener.local_addr()?.port();
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    continue;
                };
                let st = Arc::clone(&state_clone);
                let tok = tok_clone.clone();
                tokio::spawn(async move {
                    let _ = handle_mcp_conn(stream, st, &tok).await;
                });
            }
        });
        Ok::<u16, anyhow::Error>(port)
    });

    if let Ok(port) = port_res {
        let endpoint_url = format!("http://127.0.0.1:{port}/mcp");
        let info = McpServerInfo {
            port,
            endpoint_url: endpoint_url.clone(),
            token: token.clone(),
            running: true,
        };
        let _ = MCP_INFO.set(info);

        // Write 0600 discovery file so local CLI scripts can also discover active endpoint
        let cfg_path = state.data_dir.join("mcp-server.json");
        let cfg = json!({
            "name": crate::brand::SLUG,
            "transport": "streamable-http",
            "url": endpoint_url,
            "authorization": format!("Bearer {token}"),
            "protocolVersion": "2025-03-26",
        });
        if let Ok(raw) = serde_json::to_string_pretty(&cfg) {
            let _ = std::fs::write(&cfg_path, raw);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&cfg_path, std::fs::Permissions::from_mode(0o600));
            }
        }
    }
}

pub fn mcp_tools_schema() -> Value {
    json!([
        {
            "name": "sip_search_knowledge",
            "description": format!("Hybrid cross-modal search across all {} knowledge: highlights (RSS, WeRead, Obsidian, Podcasts, Books), articles, Obsidian notes, and ebooks.", crate::brand::APP_NAME),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search query in Chinese or English" },
                    "source_types": { "type": "array", "items": { "type": "string" }, "description": "Optional filter: highlight, article, obsidian, weread, media, book" },
                    "limit": { "type": "integer", "default": 12 }
                },
                "required": ["query"]
            }
        },
        {
            "name": "sip_list_highlights",
            "description": "List saved highlights and margin notes across RSS articles, Obsidian notes, WeRead books, Podcasts/Videos, and local EPUB/PDF books.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "kind": { "type": "string", "description": "all | article | obsidian | weread | media | book" },
                    "query": { "type": "string", "description": "Optional keyword or Omnivore Query DSL" },
                    "limit": { "type": "integer", "default": 20 }
                }
            }
        },
        {
            "name": "sip_get_document",
            "description": "Fetch the full content, labels, doc note, and associated highlights of a specific RSS article or Obsidian note by id.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Article or Obsidian document ID" }
                },
                "required": ["id"]
            }
        },
        {
            "name": "sip_get_ambient_connections",
            "description": "Find semantically related past highlights across all media sources for a given topic, draft paragraph, or article ID.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "Topic, draft excerpt, or question" },
                    "article_id": { "type": "string", "description": format!("Optional {} article ID", crate::brand::APP_NAME) },
                    "limit": { "type": "integer", "default": 8 }
                }
            }
        },
        {
            "name": "sip_add_highlight",
            "description": format!("Save a new quote, insight, or note directly into {}'s unified knowledge studio.", crate::brand::APP_NAME),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "quote": { "type": "string", "description": "Highlight or insight text" },
                    "note": { "type": "string", "description": "Optional personal commentary" },
                    "source_title": { "type": "string", "description": "Source title" },
                    "source_url": { "type": "string", "description": "Optional URL" },
                    "tags": { "type": "array", "items": { "type": "string" } }
                },
                "required": ["quote"]
            }
        }
    ])
}

pub fn handle_mcp_jsonrpc(state: &SipState, req: &Value) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "2025-03-26",
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": format!("{}-mcp", crate::brand::SLUG), "version": "0.1.0" }
            }
        }),
        "notifications/initialized" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
        "ping" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": { "tools": mcp_tools_schema() }
        }),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match execute_mcp_tool(state, name, &args) {
                Ok(data) => {
                    let text = serde_json::to_string_pretty(&data).unwrap_or_else(|_| "{}".into());
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": text }],
                            "isError": false
                        }
                    })
                }
                Err(e) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": format!("Error: {e}") }],
                        "isError": true
                    }
                }),
            }
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Method not found: {method}") }
        }),
    }
}

fn execute_mcp_tool(state: &SipState, name: &str, args: &Value) -> Result<Value> {
    match name {
        "sip_search_knowledge" => {
            let query = args.get("query").and_then(Value::as_str).unwrap_or("");
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(12) as usize;
            let types: Option<Vec<String>> = args.get("source_types").and_then(Value::as_array).map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            });
            crate::ambient_brain::hybrid_search_knowledge(state, query, types.as_deref(), limit)
        }
        "sip_list_highlights" => {
            let kind = args.get("kind").and_then(Value::as_str);
            let query = args.get("query").and_then(Value::as_str);
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
            let mut items = state.rss_db.lock().list_highlights(kind, query)?;
            items.truncate(limit.clamp(1, 100));
            Ok(json!({ "highlights": items, "count": items.len() }))
        }
        "sip_get_document" => {
            let id = args.get("id").and_then(Value::as_str).unwrap_or("");
            let art = state.rss_db.lock().get_article(id)?;
            let hls = state.rss_db.lock().list_highlights_for_source(id)?;
            Ok(json!({ "document": art, "highlights": hls }))
        }
        "sip_get_ambient_connections" => {
            let text = args.get("text").and_then(Value::as_str);
            let aid = args.get("article_id").and_then(Value::as_str);
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(8) as usize;
            crate::ambient_brain::find_ambient_connections(state, aid, text, limit)
        }
        "sip_add_highlight" => {
            let quote = args.get("quote").and_then(Value::as_str).unwrap_or("");
            let note = args.get("note").and_then(Value::as_str).unwrap_or("");
            let title = args
                .get("source_title")
                .and_then(Value::as_str)
                .unwrap_or("AI Agent 摘录");
            let url = args.get("source_url").and_then(Value::as_str).unwrap_or("");
            let tags = args.get("tags").cloned().unwrap_or_else(|| json!(["MCP"]));
            let payload = json!({
                "sourceKind": "article",
                "sourceId": "",
                "sourceTitle": title,
                "sourceAuthor": "MCP Agent",
                "sourceUrl": url,
                "quoteOrig": quote,
                "note": note,
                "tags": tags,
            });
            crate::knowledge::add_highlight(state, &payload)
        }
        _ => anyhow::bail!("Unknown MCP tool: {name}"),
    }
}

pub fn get_mcp_status_payload(state: &SipState) -> Value {
    let info = get_mcp_info();
    let hl_count = state
        .rss_db
        .lock()
        .list_highlights(None, None)
        .map(|v| v.len())
        .unwrap_or(0);
    let art_count = state
        .rss_db
        .lock()
        .list_articles(None, None, None, None, false, false, None, 500)
        .map(|v| v.len())
        .unwrap_or(0);
    let book_count = state
        .book_db
        .lock()
        .list_books()
        .map(|v| v.len())
        .unwrap_or(0);
    let (running, port, url, token) = match info {
        Some(i) => (i.running, i.port, i.endpoint_url, i.token),
        None => (false, 0, String::new(), String::new()),
    };

    json!({
        "running": running,
        "port": port,
        "endpointUrl": url,
        "token": token,
        "configFile": state.data_dir.join("mcp-server.json").to_string_lossy(),
        "tools": mcp_tools_schema(),
        "brainStats": {
            "highlights": hl_count,
            "articles": art_count,
            "books": book_count,
        }
    })
}

fn allowed_cors_origin(origin: &str) -> &str {
    let clean = origin.trim();
    if clean.starts_with("chrome-extension://")
        || clean.starts_with("moz-extension://")
        || clean.starts_with("safari-web-extension://")
        || clean.starts_with("http://127.0.0.1")
        || clean.starts_with("http://localhost")
    {
        clean
    } else {
        "http://127.0.0.1"
    }
}

fn query_param(target: &str, key: &str) -> Option<String> {
    let prefix = format!("{key}=");
    target
        .split_once('?')
        .and_then(|(_, q)| {
            q.split('&')
                .find_map(|p| p.strip_prefix(&prefix))
                .map(|v| {
                    urlencoding::decode(v)
                        .map(|s| s.into_owned())
                        .unwrap_or_else(|_| v.to_string())
                })
        })
}

async fn write_json_response(
    stream: &mut TcpStream,
    status: &str,
    cors_origin: &str,
    payload: &Value,
) -> Result<()> {
    let out = serde_json::to_string(payload)?;
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nAccess-Control-Allow-Origin: {cors_origin}\r\nAccess-Control-Allow-Headers: Content-Type, Authorization\r\nAccess-Control-Allow-Methods: POST, GET, OPTIONS\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}",
        out.len()
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.flush().await?;
    Ok(())
}

async fn handle_mcp_conn(mut stream: TcpStream, state: Arc<SipState>, expected_token: &str) -> Result<()> {
    let mut buf = Vec::with_capacity(8192);
    let mut chunk = [0u8; 4096];
    let mut header_end = None;
    let mut content_len: usize = 0;

    loop {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if header_end.is_none() {
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(pos + 4);
                let hdr_str = String::from_utf8_lossy(&buf[..pos]);
                for line in hdr_str.lines() {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.eq_ignore_ascii_case("content-length") {
                            content_len = v.trim().parse::<usize>().unwrap_or(0);
                        }
                    }
                }
            }
        }
        if let Some(he) = header_end {
            if buf.len() >= he + content_len || buf.len() > 8 * 1024 * 1024 {
                break;
            }
        }
    }

    let Some(he) = header_end else {
        return Ok(());
    };
    let hdr_str = String::from_utf8_lossy(&buf[..he]);
    let mut lines = hdr_str.lines();
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let target = parts.next().unwrap_or("/");
    let path_only = target.split('?').next().unwrap_or("/");

    let mut auth_header = "";
    let mut req_origin = "";
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("authorization") {
                auth_header = v.trim();
            } else if k.eq_ignore_ascii_case("origin") {
                req_origin = v.trim();
            }
        }
    }
    let cors_origin = allowed_cors_origin(req_origin);

    if method == "OPTIONS" {
        let resp = format!(
            "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: {cors_origin}\r\nAccess-Control-Allow-Headers: Content-Type, Authorization\r\nAccess-Control-Allow-Methods: POST, GET, OPTIONS\r\nAccess-Control-Max-Age: 600\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(resp.as_bytes()).await?;
        return Ok(());
    }

    let expected_auth = format!("Bearer {expected_token}");
    let query_tok = query_param(target, "token").unwrap_or_default();

    if path_only == "/health" {
        write_json_response(
            &mut stream,
            "200 OK",
            cors_origin,
            &json!({ "ok": true, "server": format!("{}-mcp", crate::brand::SLUG) }),
        )
        .await?;
        return Ok(());
    }

    if auth_header != expected_auth && query_tok != expected_token {
        write_json_response(
            &mut stream,
            "401 Unauthorized",
            cors_origin,
            &json!({ "error": "Unauthorized: missing or invalid Bearer token" }),
        )
        .await?;
        return Ok(());
    }

    if method == "POST" && path_only == "/mcp" {
        let body_bytes = &buf[he..buf.len().min(he + content_len)];
        let reply = match serde_json::from_slice::<Value>(body_bytes) {
            Ok(req_val) => handle_mcp_jsonrpc(&state, &req_val),
            Err(e) => json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32700, "message": format!("Parse error: {e}") }
            }),
        };
        write_json_response(&mut stream, "200 OK", cors_origin, &reply).await?;
        return Ok(());
    }

    // ── Local X Bookmarks Sync Gateway (for Qiaomu Clipper / local scripts) ──
    if method == "GET" && path_only == "/api/x-bookmarks/handshake" {
        let reply = match crate::x_bookmarks::get_extension_sync_state(&state, None) {
            Ok(st) => json!({
                "ok": true,
                "app": crate::brand::APP_NAME,
                "protocolVersion": 1,
                "total": st["total"],
                "pendingUnbookmarksCount": st["pendingUnbookmarks"].as_array().map(|a| a.len()).unwrap_or(0),
                "allowRemoteUnbookmark": st["allowRemoteUnbookmark"],
            }),
            Err(e) => json!({ "ok": false, "error": e.to_string() }),
        };
        write_json_response(&mut stream, "200 OK", cors_origin, &reply).await?;
        return Ok(());
    }

    if method == "GET" && path_only == "/api/x-bookmarks/state" {
        let account = query_param(target, "account");
        let reply = match crate::x_bookmarks::get_extension_sync_state(&state, account.as_deref()) {
            Ok(v) => v,
            Err(e) => json!({ "ok": false, "error": e.to_string() }),
        };
        write_json_response(&mut stream, "200 OK", cors_origin, &reply).await?;
        return Ok(());
    }

    if method == "POST" && path_only == "/api/x-bookmarks/ingest" {
        let body_bytes = &buf[he..buf.len().min(he + content_len)];
        let parsed = serde_json::from_slice::<Value>(body_bytes);
        let reply = match parsed {
            Ok(v) => {
                let source = v
                    .get("source")
                    .and_then(Value::as_str)
                    .unwrap_or("clipper");
                let account = v
                    .get("account")
                    .or_else(|| v.get("accountHandle"))
                    .and_then(Value::as_str);
                let items = crate::x_bookmarks::parse_bookmarks_json(&v, source);
                let auto_archive = crate::x_bookmarks::load_x_sync_settings(&state).auto_archive_links;
                let new_ids: Vec<String> = if auto_archive {
                    items
                        .iter()
                        .take(5)
                        .map(|it| crate::x_bookmarks::article_id_for_tweet(&it.tweet_id))
                        .collect()
                } else {
                    Vec::new()
                };
                match crate::x_bookmarks::ingest_bookmarks(&state, &items, source, account) {
                    Ok(res) => {
                        if auto_archive && !new_ids.is_empty() {
                            let st_bg = Arc::clone(&state);
                            tokio::spawn(async move {
                                for aid in new_ids {
                                    let _ = crate::x_sync_sources::enrich_x_bookmark_external_link(&st_bg, &aid).await;
                                }
                            });
                        }
                        res
                    }
                    Err(e) => json!({ "ok": false, "error": e.to_string() }),
                }
            }
            Err(e) => json!({ "ok": false, "error": format!("JSON 解析失败：{e}") }),
        };
        write_json_response(&mut stream, "200 OK", cors_origin, &reply).await?;
        return Ok(());
    }

    if method == "POST" && path_only == "/api/x-bookmarks/unbookmark-ack" {
        let body_bytes = &buf[he..buf.len().min(he + content_len)];
        let reply = match serde_json::from_slice::<Value>(body_bytes) {
            Ok(v) => {
                let results = v
                    .get("results")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                match crate::x_bookmarks::ack_pending_unbookmarks(&state, &results) {
                    Ok(r) => r,
                    Err(e) => json!({ "ok": false, "error": e.to_string() }),
                }
            }
            Err(e) => json!({ "ok": false, "error": format!("JSON 解析失败：{e}") }),
        };
        write_json_response(&mut stream, "200 OK", cors_origin, &reply).await?;
        return Ok(());
    }

    let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found";
    stream.write_all(resp.as_bytes()).await?;
    Ok(())
}

#[test]
fn published_tools_match_available_features() {
    let tools = mcp_tools_schema();
    let names: Vec<_> = tools.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["sip_search_knowledge", "sip_list_highlights", "sip_get_document",
                       "sip_get_ambient_connections", "sip_add_highlight"]);
}
