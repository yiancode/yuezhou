/**
 * [INPUT]: depends on tokio::net::TcpListener, tempfile, book_db, rss_db, book_webdav, webdav_client
 * [OUTPUT]: End-to-end offline integration tests covering RFC 4918 WebDAV, Nutstore 429 retry, two-device semantic merge (books/covers/progress/bookmarks/highlights/chats/drafts), on-demand download, manual remote book discovery, deletion tombstones, and 1-request ETag fast path
 * [POS]: Test module included under #[cfg(test)] in book_webdav.rs
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use super::*;
use crate::book_db::{BookBookmark, BookChatSession, BookChatTurn};
use crate::book_server::BookAssetServer;
use parking_lot::Mutex;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Default)]
struct MockDavStore {
    dirs: BTreeSet<String>,
    files: BTreeMap<String, (Vec<u8>, String)>, // path -> (bytes, etag)
    etag_seq: usize,
    fail_429_once: bool,
    request_count: usize,
}

impl MockDavStore {
    fn next_etag(&mut self) -> String {
        self.etag_seq += 1;
        format!("\"etag-{}\"", self.etag_seq)
    }
}

async fn spawn_mock_webdav(
    expected_user: &str,
    expected_pass: &str,
) -> (String, Arc<Mutex<MockDavStore>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let store = Arc::new(Mutex::new(MockDavStore::default()));
    {
        let mut s = store.lock();
        s.dirs.insert("/dav".to_string());
    }
    let expected_auth = format!(
        "Basic {}",
        base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            format!("{expected_user}:{expected_pass}")
        )
    );

    let store_clone = Arc::clone(&store);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let store = Arc::clone(&store_clone);
            let auth = expected_auth.clone();
            tokio::spawn(async move {
                loop {
                    let mut header_buf = Vec::new();
                    let mut tmp = [0u8; 4096];
                    let header_end = loop {
                        match stream.read(&mut tmp).await {
                            Ok(0) => return,
                            Ok(n) => {
                                header_buf.extend_from_slice(&tmp[..n]);
                                if let Some(pos) =
                                    header_buf.windows(4).position(|w| w == b"\r\n\r\n")
                                {
                                    break pos + 4;
                                }
                            }
                            Err(_) => return,
                        }
                    };
                    let header_str = String::from_utf8_lossy(&header_buf[..header_end]).to_string();
                    let mut lines = header_str.lines();
                    let Some(req_line) = lines.next() else {
                        return;
                    };
                    let mut parts = req_line.split_whitespace();
                    let method = parts.next().unwrap_or("").to_string();
                    let raw_target = parts.next().unwrap_or("/").to_string();

                    let mut content_len = 0usize;
                    let mut req_auth = String::new();
                    let mut depth = "1".to_string();
                    for line in lines {
                        if let Some((k, v)) = line.split_once(':') {
                            match k.trim().to_ascii_lowercase().as_str() {
                                "content-length" => {
                                    content_len = v.trim().parse().unwrap_or(0);
                                }
                                "authorization" => req_auth = v.trim().to_string(),
                                "depth" => depth = v.trim().to_string(),
                                _ => {}
                            }
                        }
                    }

                    let mut body = header_buf[header_end..].to_vec();
                    while body.len() < content_len {
                        match stream.read(&mut tmp).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => body.extend_from_slice(&tmp[..n]),
                        }
                    }
                    body.truncate(content_len);

                    let decoded_path = urlencoding::decode(raw_target.split('?').next().unwrap_or("/"))
                        .map(|c| c.into_owned())
                        .unwrap_or_else(|_| raw_target.clone());
                    let norm_path = {
                        let t = decoded_path.trim_end_matches('/');
                        if t.is_empty() { "/".to_string() } else { t.to_string() }
                    };

                    let (status_line, extra_hdrs, resp_body) = {
                        let mut st = store.lock();
                        st.request_count += 1;
                        if req_auth != auth {
                            ("401 Unauthorized", vec![], Vec::new())
                        } else if st.fail_429_once {
                            st.fail_429_once = false;
                            (
                                "429 Too Many Requests",
                                vec![("Retry-After".to_string(), "1".to_string())],
                                Vec::new(),
                            )
                        } else {
                            match method.as_str() {
                                "MKCOL" => {
                                    if st.dirs.contains(&norm_path) {
                                        ("405 Method Not Allowed", vec![], Vec::new())
                                    } else {
                                        st.dirs.insert(norm_path);
                                        ("201 Created", vec![], Vec::new())
                                    }
                                }
                                "PUT" => {
                                    let etag = st.next_etag();
                                    st.files.insert(norm_path, (body, etag.clone()));
                                    ("201 Created", vec![("ETag".to_string(), etag)], Vec::new())
                                }
                                "GET" => {
                                    // Simulate strict Nutstore behavior: reject dot-prefixed segments & return 409 when parent dir doesn't exist
                                    let parent = norm_path.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
                                    if norm_path.split('/').any(|s| s.starts_with('.')) {
                                        ("409 Conflict", vec![], Vec::new())
                                    } else if let Some((bytes, etag)) = st.files.get(&norm_path) {
                                        (
                                            "200 OK",
                                            vec![("ETag".to_string(), etag.clone())],
                                            bytes.clone(),
                                        )
                                    } else if !parent.is_empty() && !st.dirs.contains(parent) {
                                        ("409 Conflict", vec![], Vec::new())
                                    } else {
                                        ("404 Not Found", vec![], Vec::new())
                                    }
                                }
                                "HEAD" => {
                                    let parent = norm_path.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
                                    if let Some((bytes, etag)) = st.files.get(&norm_path) {
                                        (
                                            "200 OK",
                                            vec![
                                                ("ETag".to_string(), etag.clone()),
                                                (
                                                    "Content-Length".to_string(),
                                                    bytes.len().to_string(),
                                                ),
                                            ],
                                            Vec::new(),
                                        )
                                    } else if !parent.is_empty() && !st.dirs.contains(parent) {
                                        ("409 Conflict", vec![], Vec::new())
                                    } else {
                                        ("404 Not Found", vec![], Vec::new())
                                    }
                                }
                                "DELETE" => {
                                    st.files.remove(&norm_path);
                                    st.dirs.remove(&norm_path);
                                    ("204 No Content", vec![], Vec::new())
                                }
                                "PROPFIND" => {
                                    if !st.dirs.contains(&norm_path) && !st.files.contains_key(&norm_path) {
                                        ("404 Not Found", vec![], Vec::new())
                                    } else {
                                        let mut xml = String::from(
                                            r#"<?xml version="1.0" encoding="utf-8"?><D:multistatus xmlns:D="DAV:">"#,
                                        );
                                        let enc_self = norm_path
                                            .split('/')
                                            .map(|s| urlencoding::encode(s).into_owned())
                                            .collect::<Vec<_>>()
                                            .join("/");
                                        xml.push_str(&format!(
                                            "<D:response><D:href>{enc_self}/</D:href><D:propstat><D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>"
                                        ));
                                        if depth != "0" {
                                            let prefix = format!("{norm_path}/");
                                            for d in &st.dirs {
                                                if let Some(rest) = d.strip_prefix(&prefix) {
                                                    if !rest.is_empty() && !rest.contains('/') {
                                                        let enc = d
                                                            .split('/')
                                                            .map(|s| urlencoding::encode(s).into_owned())
                                                            .collect::<Vec<_>>()
                                                            .join("/");
                                                        xml.push_str(&format!(
                                                            "<D:response><D:href>{enc}/</D:href><D:propstat><D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>"
                                                        ));
                                                    }
                                                }
                                            }
                                            for (f, (bytes, etag)) in &st.files {
                                                if let Some(rest) = f.strip_prefix(&prefix) {
                                                    if !rest.is_empty() && !rest.contains('/') {
                                                        let enc = f
                                                            .split('/')
                                                            .map(|s| urlencoding::encode(s).into_owned())
                                                            .collect::<Vec<_>>()
                                                            .join("/");
                                                        xml.push_str(&format!(
                                                            "<D:response><D:href>{enc}</D:href><D:propstat><D:prop><D:resourcetype/><D:getcontentlength>{}</D:getcontentlength><D:getetag>{etag}</D:getetag></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>",
                                                            bytes.len()
                                                        ));
                                                    }
                                                }
                                            }
                                        }
                                        xml.push_str("</D:multistatus>");
                                        (
                                            "207 Multi-Status",
                                            vec![(
                                                "Content-Type".to_string(),
                                                "application/xml; charset=utf-8".to_string(),
                                            )],
                                            xml.into_bytes(),
                                        )
                                    }
                                }
                                _ => ("405 Method Not Allowed", vec![], Vec::new()),
                            }
                        }
                    };

                    let mut resp = format!("HTTP/1.1 {status_line}\r\n");
                    let has_len = extra_hdrs
                        .iter()
                        .any(|(k, _)| k.eq_ignore_ascii_case("content-length"));
                    for (k, v) in extra_hdrs {
                        resp.push_str(&format!("{k}: {v}\r\n"));
                    }
                    if !has_len {
                        resp.push_str(&format!("Content-Length: {}\r\n", resp_body.len()));
                    }
                    resp.push_str("Connection: close\r\n\r\n");
                    let _ = stream.write_all(resp.as_bytes()).await;
                    if !resp_body.is_empty() && method != "HEAD" {
                        let _ = stream.write_all(&resp_body).await;
                    }
                    return;
                }
            });
        }
    });

    (format!("http://127.0.0.1:{}/dav", addr.port()), store)
}

fn make_test_state(dir: &Path) -> SipState {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    std::fs::create_dir_all(dir).unwrap();
    let rss_db = RssDb::open(&dir.join("sip-rss.db")).unwrap();
    let book_db = Arc::new(Mutex::new(
        BookDb::open(&dir.join("sip-books.db"), dir).unwrap(),
    ));
    let book_server =
        BookAssetServer::start(&rt, Arc::clone(&book_db), dir.to_path_buf())
            .unwrap();
    let subcast = Arc::new(subcast_core::ctx::CoreCtx::open(Some(dir.join("subcast.db"))).unwrap());
    let credentials = crate::credential_vault::CredentialVault::in_memory();
    SipState {
        rt,
        rss_db: Mutex::new(rss_db),
        rss_readers: Vec::new(),
        rss_read_cursor: AtomicUsize::new(0),
        book_db,
        book_server,
        subcast,
        tasks: Arc::new(Mutex::new(HashMap::new())),
        streams: Arc::new(Mutex::new(HashMap::new())),
        stream_statuses: Arc::new(Mutex::new(HashMap::new())),
        translate_handles: Arc::new(Mutex::new(HashMap::new())),
        local_keys: credentials.cache(),
        credentials,
        preview_articles: Arc::new(Mutex::new(HashMap::new())),
        preview_order: Arc::new(Mutex::new(std::collections::VecDeque::new())),
        data_dir: dir.to_path_buf(),
    }
}

static COUNTER: AtomicUsize = AtomicUsize::new(1);

fn add_sample_book(state: &SipState, name: &str, bytes: &[u8]) -> BookItem {
    let db = state.book_db.lock();
    let books_dir = db.books_dir();
    std::fs::create_dir_all(&books_dir).unwrap();
    let file_path = books_dir.join(name);
    std::fs::write(&file_path, bytes).unwrap();
    let hash = sha256_bytes(bytes);
    let now = chrono::Utc::now().timestamp_millis();
    let id = format!("book:test:{}", COUNTER.fetch_add(1, Ordering::SeqCst));
    let cover_path = db.covers_dir().join(format!("{}.jpg", id.replace(':', "_")));
    std::fs::write(&cover_path, b"\xFF\xD8\xFF\xE0FAKEJPGCOVERDATA1234567890").unwrap();
    let book = BookItem {
        id,
        file_path: file_path.to_string_lossy().to_string(),
        file_name: name.to_string(),
        format: "epub".to_string(),
        file_size: bytes.len() as i64,
        file_hash: hash,
        title: "测试书籍".to_string(),
        author: "测试作者".to_string(),
        language: "zh".to_string(),
        cover_path: Some(cover_path.to_string_lossy().to_string()),
        status: "reading".to_string(),
        progress_fraction: 0.42,
        last_cfi: "epubcfi(/6/8!/4/2)".to_string(),
        last_page: 42,
        total_pages: 100,
        current_chapter: "第三章".to_string(),
        reading_seconds: 600,
        is_starter: false,
        starter_id: None,
        linked_only: false,
        source_tag: "local".to_string(),
        added_at: now - 10_000,
        last_read_at: now - 5_000,
        highlight_count: 0,
        description: "一本好书".to_string(),
        tags: "技术".to_string(),
        publisher: String::new(),
        isbn: String::new(),
        rating: 9.0,
        audio_path: String::new(),
        sync_status: "local".to_string(),
        remote_path: String::new(),
        meta_updated_at: now - 5_000,
    };
    db.upsert_book(&book).unwrap();
    book
}

#[test]
fn webdav_end_to_end_two_devices_merge_on_demand_and_discovery() {
    let dir_a = tempfile::tempdir().unwrap();
    let dir_b = tempfile::tempdir().unwrap();
    let state_a = make_test_state(dir_a.path());
    let state_b = make_test_state(dir_b.path());

    let (base_url, store) = state_a.rt.block_on(spawn_mock_webdav("alice", "app-secret"));

    // Configure both devices
    for st in [&state_a, &state_b] {
        webdav_save_config(
            st,
            &json!({
                "enabled": true,
                "preset": "nutstore",
                "url": base_url,
                "remoteDir": "/SipBooks",
                "username": "alice",
                "password": "app-secret",
                "autoSync": true,
                "onDemandDownload": true
            }),
        )
        .unwrap();
    }

    // Test 429 retry resilience during connection test
    store.lock().fail_429_once = true;
    let test_res = state_a
        .rt
        .block_on(webdav_test_connection(&state_a, &json!({})))
        .unwrap();
    assert_eq!(test_res["ok"], true);

    // Device A creates a book with bookmark, highlight, AI chat, and draft
    let book_a = add_sample_book(&state_a, "深入理解 系统.epub", b"PK\x03\x04EPUB-CONTENT-BOOK-A");
    state_a
        .book_db
        .lock()
        .add_bookmark(&BookBookmark {
            id: "bm-a".into(),
            book_id: book_a.id.clone(),
            label: "精彩页".into(),
            cfi: "epubcfi(/6/8!/4/2)".into(),
            page: 42,
            fraction: 0.42,
            chapter: "第三章".into(),
            created_at: 1000,
        })
        .unwrap();
    state_a
        .rss_db
        .lock()
        .insert_highlight(&HighlightItem {
            id: "hl-a".into(),
            source_kind: "book".into(),
            source_id: book_a.id.clone(),
            source_title: book_a.title.clone(),
            source_author: book_a.author.clone(),
            source_url: format!("sip://book/{}", book_a.id),
            quote_orig: "简单是复杂度的最高形式".into(),
            quote_zh: String::new(),
            note: "设备A笔记".into(),
            time_label: "第三章".into(),
            timestamp_sec: None,
            created_at: 1000,
            color: "amber".into(),
            tags: vec![],
            anchor_json: "{\"cfi\":\"epubcfi(/6/8!/4/2)\"}".into(),
            position_order: 0.42,
            external_id: String::new(),
        })
        .unwrap();
    state_a
        .book_db
        .lock()
        .save_chat(&BookChatSession {
            id: "chat-a".into(),
            book_id: book_a.id.clone(),
            title: "核心问题".into(),
            turns: vec![BookChatTurn {
                role: "user".into(),
                content: "总结第三章".into(),
                model: None,
                source_quote: None,
                source_label: None,
                source_cfi: None,
                source_page: None,
                interrupted: false,
                created_at: 1000,
            }],
            updated_at: 1000,
        })
        .unwrap();
    state_a
        .book_db
        .lock()
        .save_draft_with_ts(&book_a.id, "设备A草稿", 1000)
        .unwrap();

    // Sync Device A → uploads book, cover, state
    let rep_a = state_a
        .rt
        .block_on(webdav_sync_now(&state_a, true))
        .unwrap();
    assert_eq!(rep_a["report"]["uploadedBooks"], 1);

    // Also drop a manual book directly into WebDAV root (simulating user NAS/Alist folder)
    {
        let mut st = store.lock();
        let etag = st.next_etag();
        st.files.insert(
            "/dav/SipBooks/网盘已有电子书.epub".to_string(),
            (b"PK\x03\x04MANUAL-REMOTE-EPUB".to_vec(), etag),
        );
    }

    // Sync Device B → receives book_a as cloud_only + discovers manually dropped book
    let rep_b = state_b
        .rt
        .block_on(webdav_sync_now(&state_b, true))
        .unwrap();
    assert_eq!(rep_b["report"]["cloudAdded"], 2);
    assert_eq!(rep_b["report"]["discoveredRemote"], 1);

    let book_b = state_b
        .book_db
        .lock()
        .find_by_hash(&book_a.file_hash)
        .unwrap()
        .expect("Device B should have synced book_a");
    assert_eq!(book_b.sync_status, "cloud_only");
    assert!(book_b.cover_path.is_some());
    assert_eq!(state_b.book_db.lock().list_bookmarks(&book_b.id).unwrap().len(), 1);
    assert_eq!(state_b.book_db.lock().list_chats(&book_b.id).unwrap().len(), 1);
    assert_eq!(state_b.book_db.lock().get_draft(&book_b.id), "设备A草稿");
    let b_hls: Vec<_> = state_b
        .rss_db
        .lock()
        .list_highlights(Some("book"), None)
        .unwrap()
        .into_iter()
        .filter(|h| h.source_id == book_b.id)
        .collect();
    assert_eq!(b_hls.len(), 1);
    assert_eq!(b_hls[0].note, "设备A笔记");

    // On-demand download on Device B (both indexed cloud book & manually dropped book)
    let downloaded_b = state_b
        .rt
        .block_on(ensure_book_downloaded(&state_b, &book_b.id))
        .unwrap();
    assert_eq!(downloaded_b.sync_status, "synced");
    assert!(Path::new(&downloaded_b.file_path).is_file());

    let manual_book = state_b
        .book_db
        .lock()
        .find_by_remote_path("网盘已有电子书.epub")
        .unwrap()
        .expect("Manually dropped book should be discovered");
    assert_eq!(manual_book.sync_status, "cloud_only");
    let downloaded_manual = state_b
        .rt
        .block_on(ensure_book_downloaded(&state_b, &manual_book.id))
        .unwrap();
    assert_eq!(downloaded_manual.sync_status, "synced");
    assert!(!downloaded_manual.file_hash.is_empty());

    // Concurrent edits on both A and B (zero-conflict merge)
    state_a
        .rss_db
        .lock()
        .insert_highlight(&HighlightItem {
            id: "hl-a2".into(),
            source_kind: "book".into(),
            source_id: book_a.id.clone(),
            source_title: book_a.title.clone(),
            source_author: book_a.author.clone(),
            source_url: format!("sip://book/{}", book_a.id),
            quote_orig: "设备A新增划线".into(),
            quote_zh: String::new(),
            note: String::new(),
            time_label: "第四章".into(),
            timestamp_sec: None,
            created_at: 2000,
            color: "sky".into(),
            tags: vec![],
            anchor_json: "{\"cfi\":\"a2\"}".into(),
            position_order: 0.5,
            external_id: String::new(),
        })
        .unwrap();
    state_a.book_db.lock().mark_sync_dirty();

    state_b
        .book_db
        .lock()
        .update_book_progress(&book_b.id, "epubcfi(/6/14!/4/2)", 0.78, 78, 100, "第七章", 300)
        .unwrap();
    state_b
        .rss_db
        .lock()
        .insert_highlight(&HighlightItem {
            id: "hl-b1".into(),
            source_kind: "book".into(),
            source_id: book_b.id.clone(),
            source_title: book_b.title.clone(),
            source_author: book_b.author.clone(),
            source_url: format!("sip://book/{}", book_b.id),
            quote_orig: "设备B新增划线".into(),
            quote_zh: String::new(),
            note: "B的想法".into(),
            time_label: "第七章".into(),
            timestamp_sec: None,
            created_at: 2500,
            color: "emerald".into(),
            tags: vec![],
            anchor_json: "{\"cfi\":\"b1\"}".into(),
            position_order: 0.78,
            external_id: String::new(),
        })
        .unwrap();
    state_b
        .book_db
        .lock()
        .save_draft_with_ts(&book_b.id, "设备B更新草稿", 5000)
        .unwrap();
    // Delete bm-a on Device B (tombstone test)
    state_b.book_db.lock().delete_bookmark("bm-a").unwrap();

    // Sync B then A then B
    state_b.rt.block_on(webdav_sync_now(&state_b, true)).unwrap();
    state_a.rt.block_on(webdav_sync_now(&state_a, true)).unwrap();
    state_b.rt.block_on(webdav_sync_now(&state_b, true)).unwrap();

    // Verify both A and B converged with ZERO data loss
    let final_a = state_a.book_db.lock().get_book(&book_a.id).unwrap().unwrap();
    assert!((final_a.progress_fraction - 0.78).abs() < 0.001);
    assert_eq!(final_a.reading_seconds, 900); // 600 + 300
    assert_eq!(state_a.book_db.lock().get_draft(&book_a.id), "设备B更新草稿");
    assert_eq!(state_a.book_db.lock().list_bookmarks(&book_a.id).unwrap().len(), 0); // tombstone propagated!
    let final_a_hls: Vec<_> = state_a
        .rss_db
        .lock()
        .list_highlights(Some("book"), None)
        .unwrap()
        .into_iter()
        .filter(|h| h.source_id == book_a.id)
        .collect();
    assert_eq!(final_a_hls.len(), 3); // hl-a + hl-a2 + hl-b1 all preserved!

    // Idle fast-path test: only 1 HEAD request when clean & ETag matches
    let before_reqs = store.lock().request_count;
    let fast_rep = state_a
        .rt
        .block_on(webdav_sync_now(&state_a, false))
        .unwrap();
    assert_eq!(fast_rep["report"]["upToDate"], true);
    assert_eq!(store.lock().request_count - before_reqs, 1);

    // Release local cache test
    let released = state_b.book_db.lock().release_local_book_file(&book_b.id).unwrap();
    assert_eq!(released.sync_status, "cloud_only");
    assert!(released.file_path.is_empty());

    // Manual dropped book downloaded on Device B must NOT be re-uploaded as duplicate on next sync
    let rep_b2 = state_b.rt.block_on(webdav_sync_now(&state_b, true)).unwrap();
    assert_eq!(rep_b2["report"]["uploadedBooks"], 0);

    // Pasting full URL ending with /SipBooks must not double-append /SipBooks/SipBooks
    let dup_client = WebDavClient::new(&format!("{base_url}/SipBooks"), "/SipBooks", "alice", "app-secret").unwrap();
    let dup_res = state_a.rt.block_on(dup_client.test_connection()).unwrap();
    assert!(!dup_res.entries.is_empty());

    // Disconnect clears config without removing local books
    let disc = webdav_disconnect(&state_b).unwrap();
    assert_eq!(disc["configured"], false);
    assert!(state_b.book_db.lock().get_book(&book_b.id).unwrap().is_some());
}

#[test]
fn local_cloud_folder_sync_zero_password_and_webdav_layout_compatible() {
    let dir_a = tempfile::tempdir().unwrap();
    let dir_b = tempfile::tempdir().unwrap();
    let cloud_dir = tempfile::tempdir().unwrap();
    let sync_root = cloud_dir.path().join("SipBooks");

    let state_a = make_test_state(dir_a.path());
    let state_b = make_test_state(dir_b.path());

    for st in [&state_a, &state_b] {
        webdav_save_config(
            st,
            &json!({
                "enabled": true,
                "mode": "folder",
                "localFolder": sync_root.to_string_lossy().to_string(),
                "localFolderLabel": "iCloud 云盘",
                "autoSync": true,
                "onDemandDownload": true
            }),
        )
        .unwrap();
    }

    let test_res = state_a
        .rt
        .block_on(webdav_test_connection(&state_a, &json!({})))
        .unwrap();
    assert_eq!(test_res["ok"], true);
    assert!(sync_root.is_dir());

    let book_a = add_sample_book(&state_a, "iCloud 测试书.epub", b"PK\x03\x04ICLOUD-EPUB");
    let rep_a = state_a
        .rt
        .block_on(webdav_sync_now(&state_a, true))
        .unwrap();
    assert_eq!(rep_a["report"]["uploadedBooks"], 1);
    // Exact same _sip/index.json + readable book file layout as WebDAV (Nutstore-safe, no leading dot)
    assert!(sync_root.join("_sip/index.json").is_file());
    assert!(sync_root.join("iCloud 测试书.epub").is_file());

    // Device B syncs with zero password and gets cloud_only book + cover + progress
    let rep_b = state_b
        .rt
        .block_on(webdav_sync_now(&state_b, true))
        .unwrap();
    assert_eq!(rep_b["report"]["cloudAdded"], 1);

    let book_b = state_b
        .book_db
        .lock()
        .find_by_hash(&book_a.file_hash)
        .unwrap()
        .expect("Device B should receive iCloud folder book");
    assert_eq!(book_b.sync_status, "cloud_only");
    let dl = state_b
        .rt
        .block_on(ensure_book_downloaded(&state_b, &book_b.id))
        .unwrap();
    assert_eq!(dl.sync_status, "synced");
    assert!(Path::new(&dl.file_path).is_file());

    // Browse nested subfolder & pick a single book on demand
    std::fs::create_dir_all(sync_root.join("历史")).unwrap();
    std::fs::write(sync_root.join("历史/资治通鉴.epub"), b"PK\x03\x04HISTORY-BOOK-1").unwrap();
    std::fs::write(sync_root.join("历史/宋史.epub"), b"PK\x03\x04HISTORY-BOOK-2").unwrap();

    let root_listing = state_b.rt.block_on(webdav_browse_dir(&state_b, "")).unwrap();
    let root_items = root_listing["items"].as_array().unwrap();
    assert!(root_items.iter().any(|i| i["name"] == "历史" && i["isDir"] == true));

    let sub_listing = state_b.rt.block_on(webdav_browse_dir(&state_b, "历史")).unwrap();
    let sub_items = sub_listing["items"].as_array().unwrap();
    assert_eq!(sub_items.len(), 2);
    assert_eq!(sub_items[0]["inLibrary"], false);

    // Pick only 资治通鉴.epub and download immediately
    let picked = state_b
        .rt
        .block_on(webdav_import_remote_items(
            &state_b,
            vec![RemotePickItem {
                rel_path: "历史/资治通鉴.epub".to_string(),
                name: "资治通鉴.epub".to_string(),
                size: 18,
            }],
            true,
        ))
        .unwrap();
    assert_eq!(picked["importedCount"], 1);
    assert!(state_b.book_db.lock().find_by_remote_path("历史/资治通鉴.epub").unwrap().is_some());
    assert!(state_b.book_db.lock().find_by_remote_path("历史/宋史.epub").unwrap().is_none());

    // Re-browse marks picked book as inLibrary = true
    let sub_after = state_b.rt.block_on(webdav_browse_dir(&state_b, "历史")).unwrap();
    let zztj = sub_after["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "资治通鉴.epub")
        .unwrap();
    assert_eq!(zztj["inLibrary"], true);

    // Enable scanSubfolders -> sync automatically discovers remaining subfolder book 宋史.epub
    webdav_save_config(&state_b, &json!({ "scanSubfolders": true })).unwrap();
    let sub_rep = state_b.rt.block_on(webdav_sync_now(&state_b, true)).unwrap();
    assert_eq!(sub_rep["report"]["discoveredRemote"], 1);
    assert!(state_b.book_db.lock().find_by_remote_path("历史/宋史.epub").unwrap().is_some());
}
