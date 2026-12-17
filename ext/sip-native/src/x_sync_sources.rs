/**
 * [INPUT]: depends on reqwest, tokio, sha2, base64, regex, serde_json, state::SipState, x_bookmarks, x_client, web_archive
 * [OUTPUT]: exports native Sip X GraphQL bookmark sync & remote unbookmark, official X API v2 OAuth 2.0 PKCE login/refresh/sync/unbookmark, JSON file importer, and external link readability archiver
 * [POS]: Native synchronization engine powering X Bookmarks in ext/sip-native with zero external CLI dependencies
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use crate::rss_db::RssArticle;
use crate::social::{
    domain_from_url, make_post_title, normalize_social_media_url, plain_social_text_to_html,
    SocialLinkCard, SocialPostMeta, SocialQuotedPost, SocialVideoMeta,
};
use crate::state::SipState;
use crate::x_bookmarks::{
    self, ensure_x_tables, ingest_bookmarks, load_x_sync_settings, mark_unbookmark_done,
    mark_unbookmark_failed, parse_bookmarks_json, parse_x_api_v2_response, save_x_sync_settings,
    XBookmarkInput,
};
use anyhow::{anyhow, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub const X_OAUTH_PORT: u16 = 41938;
pub const X_OAUTH_REDIRECT_URI: &str = "http://127.0.0.1:41938/x-callback";

#[derive(Clone, Debug, Default)]
struct OAuthPending {
    state_token: String,
    code_verifier: String,
    client_id: String,
    status: String, // waiting | done | error
    message: String,
    username: String,
}

static OAUTH_FLOW: Lazy<Mutex<OAuthPending>> = Lazy::new(|| Mutex::new(OAuthPending::default()));

/// Syncs X Bookmarks natively via Sip's built-in X Web GraphQL engine (no external CLIs).
pub async fn sync_via_native_x(state: &SipState, max_pages: usize) -> Result<Value> {
    let items = crate::x_client::fetch_x_bookmarks_via_cookie(state, max_pages).await?;
    let mut res = ingest_bookmarks(state, &items, "x_native", None)?;
    if let Some(obj) = res.as_object_mut() {
        obj.insert("fetched".into(), json!(items.len()));
    }
    Ok(res)
}

pub fn import_bookmarks_from_json_file(state: &SipState, file_path: &str) -> Result<Value> {
    let p = Path::new(file_path.trim());
    if !p.is_file() {
        return Err(anyhow!("文件不存在：{file_path}"));
    }
    let text = std::fs::read_to_string(p).map_err(|e| anyhow!("读取文件失败：{e}"))?;
    let raw: Value = serde_json::from_str(&text)
        .map_err(|e| anyhow!("JSON 解析失败（请确认导出文件格式）：{e}"))?;
    let items = parse_bookmarks_json(&raw, "json_import");
    if items.is_empty() {
        return Err(anyhow!(
            "未在 JSON 中识别出可导入的 X 书签（支持 Clipper / twitter-web-exporter / xarchive / qiaomu-x-helper 格式）"
        ));
    }
    let mut res = ingest_bookmarks(state, &items, "json_import", None)?;
    if let Some(obj) = res.as_object_mut() {
        obj.insert("parsed".into(), json!(items.len()));
        obj.insert("filePath".into(), json!(p.to_string_lossy()));
    }
    Ok(res)
}

// ── Official X API v2 (BYO Client ID + OAuth 2.0 PKCE) ────────────────────────

fn random_url_token(seed_tag: &str) -> String {
    let mut bytes = Vec::with_capacity(48);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    bytes.extend_from_slice(&nanos.to_le_bytes());
    bytes.extend_from_slice(seed_tag.as_bytes());
    let pid = std::process::id();
    bytes.extend_from_slice(&pid.to_le_bytes());
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let mut r = [0u8; 32];
        if std::io::Read::read_exact(&mut f, &mut r).is_ok() {
            bytes.extend_from_slice(&r);
        }
    }
    let digest = Sha256::digest(&bytes);
    let digest2 = Sha256::digest([digest.as_slice(), seed_tag.as_bytes()].concat());
    URL_SAFE_NO_PAD.encode([digest.as_slice(), &digest2[..16]].concat())
}

pub fn get_oauth_flow_status() -> Value {
    let f = OAUTH_FLOW.lock();
    json!({
        "status": f.status,
        "message": f.message,
        "username": f.username,
    })
}

pub fn start_x_oauth_pkce(state: Arc<SipState>, client_id: &str) -> Result<Value> {
    let cid = client_id.trim().to_string();
    if cid.is_empty() {
        return Err(anyhow!("请先填写你的 X Developer App Client ID"));
    }
    save_x_sync_settings(&state, &json!({ "apiClientId": cid }))?;

    let state_token = random_url_token("x-oauth-state");
    let code_verifier = random_url_token("x-oauth-pkce-verifier");
    let challenge_hash = Sha256::digest(code_verifier.as_bytes());
    let code_challenge = URL_SAFE_NO_PAD.encode(challenge_hash);

    {
        let mut f = OAUTH_FLOW.lock();
        f.state_token = state_token.clone();
        f.code_verifier = code_verifier.clone();
        f.client_id = cid.clone();
        f.status = "waiting".into();
        f.message = "请在打开的浏览器中完成 X 授权…".into();
        f.username.clear();
    }

    let scopes = "tweet.read users.read bookmark.read bookmark.write offline.access";
    let auth_url = format!(
        "https://x.com/i/oauth2/authorize?response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&code_challenge={}&code_challenge_method=S256",
        urlencoding::encode(&cid),
        urlencoding::encode(X_OAUTH_REDIRECT_URI),
        urlencoding::encode(scopes),
        urlencoding::encode(&state_token),
        urlencoding::encode(&code_challenge),
    );

    let st_clone = Arc::clone(&state);
    let expected_state = state_token.clone();
    let verifier_clone = code_verifier.clone();
    let cid_clone = cid.clone();

    state.rt.spawn(async move {
        let listener = match TcpListener::bind(("127.0.0.1", X_OAUTH_PORT)).await {
            Ok(l) => l,
            Err(e) => {
                let mut f = OAUTH_FLOW.lock();
                f.status = "error".into();
                f.message = format!("无法监听本机回调端口 {X_OAUTH_PORT}：{e}");
                return;
            }
        };

        let accept_res = tokio::time::timeout(Duration::from_secs(300), listener.accept()).await;
        let Ok(Ok((mut stream, _))) = accept_res else {
            let mut f = OAUTH_FLOW.lock();
            if f.status == "waiting" {
                f.status = "error".into();
                f.message = "等待 X 授权回调超时（5 分钟）".into();
            }
            return;
        };

        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf).await.unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]);
        let path = req
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .unwrap_or("");
        let query = path.split_once('?').map(|(_, q)| q).unwrap_or("");
        let mut params_map: HashMap<String, String> = HashMap::new();
        for pair in query.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                params_map.insert(
                    k.to_string(),
                    urlencoding::decode(v)
                        .map(|s| s.into_owned())
                        .unwrap_or_else(|_| v.to_string()),
                );
            }
        }

        let reply_html = |ok: bool, msg: &str| -> String {
            let color = if ok { "#16A34A" } else { "#DC2626" };
            let title = if ok { format!("{} 已连接 X 书签", crate::brand::APP_NAME_ZH) } else { "X 授权未完成".to_string() };
            let body = format!(
                "<!doctype html><html><head><meta charset='utf-8'><title>{title}</title></head><body style='font-family:-apple-system,sans-serif;max-width:460px;margin:80px auto;padding:24px;color:#181715;'><h2 style='color:{color};'>{title}</h2><p style='line-height:1.6;color:#555;'>{msg}</p><p style='font-size:13px;color:#888;'>你可以关闭此浏览器标签页并回到 {brand}。</p></body></html>",
                brand = crate::brand::APP_NAME_ZH
            );
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
        };

        if let Some(err) = params_map.get("error") {
            let desc = params_map.get("error_description").cloned().unwrap_or_default();
            let msg = format!("X 拒绝或取消授权：{err} {desc}");
            let _ = stream.write_all(reply_html(false, &msg).as_bytes()).await;
            let mut f = OAUTH_FLOW.lock();
            f.status = "error".into();
            f.message = msg;
            return;
        }

        if params_map.get("state").map(String::as_str) != Some(expected_state.as_str()) {
            let msg = format!("OAuth state 校验失败，请回到 {} 重新发起授权。", crate::brand::APP_NAME_ZH);
            let msg = msg.as_str();
            let _ = stream.write_all(reply_html(false, msg).as_bytes()).await;
            let mut f = OAUTH_FLOW.lock();
            f.status = "error".into();
            f.message = msg.into();
            return;
        }

        let Some(code) = params_map.get("code") else {
            let msg = "回调缺少授权 code。";
            let _ = stream.write_all(reply_html(false, msg).as_bytes()).await;
            let mut f = OAUTH_FLOW.lock();
            f.status = "error".into();
            f.message = msg.into();
            return;
        };

        match exchange_x_oauth_code(&st_clone, &cid_clone, code, &verifier_clone).await {
            Ok(username) => {
                let msg = format!("已成功连接账号 @{username}，现在可以在 {} 中自动同步与管理 X 书签。", crate::brand::APP_NAME_ZH);
                let _ = stream.write_all(reply_html(true, &msg).as_bytes()).await;
                let mut f = OAUTH_FLOW.lock();
                f.status = "done".into();
                f.username = username;
                f.message = msg;
            }
            Err(e) => {
                let msg = format!("换取 X 访问令牌失败：{e}");
                let _ = stream.write_all(reply_html(false, &msg).as_bytes()).await;
                let mut f = OAUTH_FLOW.lock();
                f.status = "error".into();
                f.message = msg;
            }
        }
    });

    Ok(json!({
        "ok": true,
        "authUrl": auth_url,
        "redirectUri": X_OAUTH_REDIRECT_URI,
    }))
}

async fn exchange_x_oauth_code(
    state: &SipState,
    client_id: &str,
    code: &str,
    code_verifier: &str,
) -> Result<String> {
    let resp = state
        .http()
        .post("https://api.x.com/2/oauth2/token")
        .form(&[
            ("code", code),
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("redirect_uri", X_OAUTH_REDIRECT_URI),
            ("code_verifier", code_verifier),
        ])
        .send()
        .await?;
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
    if !status.is_success() {
        return Err(anyhow!(
            "HTTP {status}: {}",
            body.get("error_description")
                .or_else(|| body.get("error"))
                .and_then(Value::as_str)
                .unwrap_or("token exchange failed")
        ));
    }

    let access_token = body
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("响应缺少 access_token"))?;
    let refresh_token = body
        .get("refresh_token")
        .and_then(Value::as_str)
        .unwrap_or("");
    let expires_in = body.get("expires_in").and_then(Value::as_i64).unwrap_or(7200);
    let expires_at = chrono::Utc::now().timestamp() + expires_in - 120;

    state.set_local_api_key("x_oauth_access_token", access_token)?;
    if !refresh_token.is_empty() {
        state.set_local_api_key("x_oauth_refresh_token", refresh_token)?;
    }
    state.set_local_api_key("x_oauth_expires_at", &expires_at.to_string())?;

    // Fetch /2/users/me
    let me_resp = state
        .http()
        .get("https://api.x.com/2/users/me")
        .bearer_auth(access_token)
        .send()
        .await?;
    let me: Value = me_resp.json().await.unwrap_or_else(|_| json!({}));
    let uid = me
        .pointer("/data/id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let username = me
        .pointer("/data/username")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    save_x_sync_settings(
        state,
        &json!({
            "apiUserId": uid,
            "apiUsername": username,
        }),
    )?;
    Ok(username)
}

pub fn disconnect_x_oauth(state: &SipState) -> Result<()> {
    let _ = state.set_local_api_key("x_oauth_access_token", "");
    let _ = state.set_local_api_key("x_oauth_refresh_token", "");
    let _ = state.set_local_api_key("x_oauth_expires_at", "");
    let _ = save_x_sync_settings(state, &json!({ "apiUserId": "", "apiUsername": "" }));
    Ok(())
}

pub(crate) fn is_official_x_api_connected(state: &SipState) -> bool {
    state
        .local_keys
        .lock()
        .get("x_oauth_access_token")
        .is_some_and(|s| !s.trim().is_empty())
}

pub(crate) async fn ensure_fresh_x_api_token(state: &SipState) -> Result<(String, String, String)> {
    let settings = load_x_sync_settings(state);
    let (access, refresh, exp) = {
        let keys = state.local_keys.lock();
        (
            keys.get("x_oauth_access_token").cloned().unwrap_or_default(),
            keys.get("x_oauth_refresh_token").cloned().unwrap_or_default(),
            keys.get("x_oauth_expires_at")
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0),
        )
    };
    if access.trim().is_empty() {
        return Err(anyhow!("尚未授权连接官方 X API v2"));
    }
    let now = chrono::Utc::now().timestamp();
    let token = if exp > 0 && now >= exp && !refresh.trim().is_empty() && !settings.api_client_id.is_empty() {
        let resp = state
            .http()
            .post("https://api.x.com/2/oauth2/token")
            .form(&[
                ("refresh_token", refresh.as_str()),
                ("grant_type", "refresh_token"),
                ("client_id", settings.api_client_id.as_str()),
            ])
            .send()
            .await?;
        if resp.status().is_success() {
            let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
            if let Some(new_access) = body.get("access_token").and_then(Value::as_str) {
                let expires_in = body.get("expires_in").and_then(Value::as_i64).unwrap_or(7200);
                let _ = state.set_local_api_key("x_oauth_access_token", new_access);
                if let Some(new_ref) = body.get("refresh_token").and_then(Value::as_str) {
                    let _ = state.set_local_api_key("x_oauth_refresh_token", new_ref);
                }
                let _ = state.set_local_api_key(
                    "x_oauth_expires_at",
                    &(chrono::Utc::now().timestamp() + expires_in - 120).to_string(),
                );
                new_access.to_string()
            } else {
                access
            }
        } else {
            access
        }
    } else {
        access
    };

    let uid = if !settings.api_user_id.is_empty() {
        settings.api_user_id
    } else {
        let me: Value = state
            .http()
            .get("https://api.x.com/2/users/me")
            .bearer_auth(&token)
            .send()
            .await?
            .json()
            .await?;
        let id = me
            .pointer("/data/id")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("无法获取当前 X 用户 ID"))?
            .to_string();
        let uname = me
            .pointer("/data/username")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let _ = save_x_sync_settings(state, &json!({ "apiUserId": id, "apiUsername": uname }));
        id
    };
    Ok((token, uid, settings.api_username))
}

pub(crate) fn x_inputs_to_social_articles(
    feed_id: &str,
    handle: &str,
    display_name: &str,
    avatar: Option<&str>,
    items: &[XBookmarkInput],
) -> Vec<RssArticle> {
    let clean_handle = handle.trim().trim_start_matches('@');
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        if item.tweet_id.trim().is_empty() {
            continue;
        }
        let author = if item.author_name.trim().is_empty() {
            display_name.to_string()
        } else {
            item.author_name.clone()
        };
        let uname = if item.author_handle.trim().is_empty() {
            clean_handle.to_string()
        } else {
            item.author_handle.trim().trim_start_matches('@').to_string()
        };
        let item_avatar = item
            .author_avatar
            .as_deref()
            .map(|u| normalize_social_media_url(&u.replace("_normal", "_400x400")))
            .filter(|s| !s.is_empty())
            .or_else(|| avatar.map(str::to_string));

        let mut images = Vec::new();
        let mut video: Option<SocialVideoMeta> = None;
        for m in &item.media {
            if m.kind == "video" || m.kind == "animated_gif" {
                if video.is_none() && !m.url.trim().is_empty() {
                    video = Some(SocialVideoMeta {
                        url: normalize_social_media_url(&m.url),
                        poster: m
                            .preview_url
                            .as_deref()
                            .map(normalize_social_media_url)
                            .filter(|s| !s.is_empty()),
                        duration_ms: None,
                        is_gif: m.kind == "animated_gif",
                    });
                }
            } else if !m.url.trim().is_empty() {
                images.push(normalize_social_media_url(&m.url));
            }
        }

        let links: Vec<SocialLinkCard> = item
            .external_urls
            .iter()
            .filter(|u| {
                !u.url.trim().is_empty()
                    && !u.url.contains("x.com/")
                    && !u.url.contains("twitter.com/")
            })
            .map(|u| {
                let dom = domain_from_url(&u.url);
                let title = u
                    .title
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| {
                        u.display_url
                            .as_deref()
                            .filter(|s| !s.is_empty())
                            .unwrap_or(dom.as_str())
                    })
                    .to_string();
                SocialLinkCard {
                    url: u.url.clone(),
                    title,
                    description: u.description.clone().unwrap_or_default(),
                    thumb: None,
                    domain: dom,
                }
            })
            .collect();

        let quoted = item.quoted.as_ref().map(|q| SocialQuotedPost {
            author: if q.author_name.is_empty() {
                "Quoted".to_string()
            } else {
                q.author_name.clone()
            },
            handle: if q.author_handle.is_empty() {
                String::new()
            } else {
                format!("@{}", q.author_handle.trim_start_matches('@'))
            },
            text: q.text.clone(),
            url: if q.url.is_empty() {
                None
            } else {
                Some(q.url.clone())
            },
            images: q
                .media
                .iter()
                .filter(|m| m.kind == "photo" && !m.url.trim().is_empty())
                .map(|m| normalize_social_media_url(&m.url))
                .collect(),
            video: None,
            ..Default::default()
        });

        let text = item.text.trim().to_string();
        let meta = SocialPostMeta {
            platform: "x".to_string(),
            author: author.clone(),
            handle: format!("@{uname}"),
            avatar: item_avatar,
            images: images.clone(),
            video: video.clone(),
            quoted: quoted.clone(),
            link_card: links.first().cloned(),
            links: links.clone(),
            repost_by: None,
            likes: item.metrics.as_ref().map(|m| m.likes).unwrap_or(0),
            reposts: item.metrics.as_ref().map(|m| m.retweets).unwrap_or(0),
            replies: item.metrics.as_ref().map(|m| m.replies).unwrap_or(0),
            is_repost: false,
            ..Default::default()
        };

        let summary_text = if !text.is_empty() {
            text.chars().take(280).collect()
        } else if let Some(ref q) = quoted {
            format!("引用 {}：{}", q.author, q.text.chars().take(180).collect::<String>())
        } else {
            String::new()
        };
        let cover_img = images
            .first()
            .cloned()
            .or_else(|| video.as_ref().and_then(|v| v.poster.clone()))
            .or_else(|| links.first().and_then(|c| c.thumb.clone()));

        out.push(RssArticle {
            id: format!("social:x:{}", item.tweet_id),
            source_id: feed_id.to_string(),
            source_name: author.clone(),
            origin: "social".to_string(),
            title: make_post_title(&text, &author),
            title_zh: None,
            summary: summary_text,
            link: item.url.clone(),
            image: cover_img,
            audio_url: None,
            video_url: video.as_ref().map(|v| v.url.clone()),
            published: item.created_at.clone(),
            published_ts: item.published_ts,
            content_html: Some(plain_social_text_to_html(&text)),
            rewrite_title: None,
            rewrite_body: None,
            translation_md: None,
            is_read: false,
            is_bookmarked: false,
            has_rewrite: false,
            has_translation: false,
            local_path: None,
            labels: vec!["X".to_string()],
            doc_note: None,
            triage_status: String::new(),
            reading_minutes: 1,
            highlight_count: 0,
            social_meta_json: serde_json::to_string(&meta).ok(),
        });
    }
    out.sort_by(|a, b| b.published_ts.cmp(&a.published_ts));
    out
}

pub(crate) async fn fetch_x_user_via_official_api(
    state: &SipState,
    feed_id: &str,
    handle: &str,
) -> Result<(String, Option<String>, Vec<RssArticle>)> {
    let (token, _, _) = ensure_fresh_x_api_token(state).await?;
    let clean = handle.trim().trim_start_matches('@');
    if clean.is_empty() {
        return Err(anyhow!("无效的 X 用户名"));
    }

    let user_url = format!(
        "https://api.x.com/2/users/by/username/{}?user.fields=name,username,profile_image_url",
        urlencoding::encode(clean)
    );
    let user_resp = state.http().get(&user_url).bearer_auth(&token).send().await?;
    let user_status = user_resp.status();
    let user_body: Value = user_resp.json().await.unwrap_or_else(|_| json!({}));
    if !user_status.is_success() {
        let detail = user_body
            .get("detail")
            .or_else(|| user_body.get("title"))
            .and_then(Value::as_str)
            .unwrap_or("查询用户失败");
        return Err(anyhow!("官方 X API HTTP {user_status}: {detail}"));
    }
    let user_data = user_body
        .get("data")
        .ok_or_else(|| anyhow!("官方 X API 未找到 @{clean}"))?;
    let user_id = user_data
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("官方 X API 未返回用户 ID"))?;
    let display_name = user_data
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("@{clean}"));
    let avatar = user_data
        .get("profile_image_url")
        .and_then(Value::as_str)
        .map(|u| normalize_social_media_url(&u.replace("_normal", "_400x400")))
        .filter(|s| !s.is_empty());

    let tweets_url = format!(
        "https://api.x.com/2/users/{}/tweets?max_results=20&exclude=replies&tweet.fields=id,text,note_tweet,created_at,author_id,entities,attachments,referenced_tweets,public_metrics&expansions=author_id,attachments.media_keys,referenced_tweets.id,referenced_tweets.id.author_id&user.fields=name,username,profile_image_url&media.fields=url,preview_image_url,type,alt_text,variants",
        urlencoding::encode(user_id)
    );
    let tweets_resp = state.http().get(&tweets_url).bearer_auth(&token).send().await?;
    let tweets_status = tweets_resp.status();
    let tweets_body: Value = tweets_resp.json().await.unwrap_or_else(|_| json!({}));
    if !tweets_status.is_success() {
        let detail = tweets_body
            .get("detail")
            .or_else(|| tweets_body.get("title"))
            .and_then(Value::as_str)
            .unwrap_or("拉取推文失败");
        return Err(anyhow!("官方 X API HTTP {tweets_status}: {detail}"));
    }

    let parsed = parse_x_api_v2_response(&tweets_body, None, "x_api_v2");
    let articles = x_inputs_to_social_articles(
        feed_id,
        clean,
        &display_name,
        avatar.as_deref(),
        &parsed,
    );
    Ok((display_name, avatar, articles))
}

pub async fn sync_via_x_api_v2(state: &SipState, max_pages: usize) -> Result<Value> {
    ensure_x_tables(state)?;
    let (token, uid, username) = ensure_fresh_x_api_token(state).await?;

    // Known IDs for early-stop to minimize Pay-Per-Use read cost
    let known_ids: HashSet<String> = {
        let db = state.rss_db.lock();
        let mut stmt = db
            .conn()
            .prepare("SELECT tweet_id FROM x_bookmarks_meta")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        rows.filter_map(|r| r.ok()).collect()
    };

    // Optional: fetch bookmark folders (best-effort; requires X Premium on some accounts)
    let mut folder_tweet_map: HashMap<String, (String, String)> = HashMap::new();
    if let Ok(resp) = state
        .http()
        .get(format!("https://api.x.com/2/users/{uid}/bookmarks/folders"))
        .bearer_auth(&token)
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(v) = resp.json::<Value>().await {
                if let Some(folders) = v.get("data").and_then(Value::as_array) {
                    for f in folders.iter().take(20) {
                        let fid = f.get("id").and_then(Value::as_str).unwrap_or("");
                        let fname = f.get("name").and_then(Value::as_str).unwrap_or("");
                        if fid.is_empty() || fname.is_empty() {
                            continue;
                        }
                        if let Ok(fr) = state
                            .http()
                            .get(format!(
                                "https://api.x.com/2/users/{uid}/bookmarks/folders/{fid}"
                            ))
                            .bearer_auth(&token)
                            .send()
                            .await
                        {
                            if let Ok(fv) = fr.json::<Value>().await {
                                if let Some(arr) = fv.get("data").and_then(Value::as_array) {
                                    for item in arr {
                                        if let Some(tid) = item.get("id").and_then(Value::as_str) {
                                            folder_tweet_map.insert(
                                                tid.to_string(),
                                                (fid.to_string(), fname.to_string()),
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut all_items: Vec<XBookmarkInput> = Vec::new();
    let mut next_token: Option<String> = None;
    let pages_limit = max_pages.clamp(1, 10);

    for _ in 0..pages_limit {
        let mut url = format!(
            "https://api.x.com/2/users/{uid}/bookmarks?max_results=100&tweet.fields=id,text,note_tweet,created_at,author_id,entities,attachments,referenced_tweets,public_metrics&expansions=author_id,attachments.media_keys,referenced_tweets.id,referenced_tweets.id.author_id&user.fields=name,username,profile_image_url&media.fields=url,preview_image_url,type,alt_text,variants"
        );
        if let Some(ref pt) = next_token {
            url.push_str("&pagination_token=");
            url.push_str(&urlencoding::encode(pt));
        }

        let resp = state.http().get(&url).bearer_auth(&token).send().await?;
        let status = resp.status();
        let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
        if !status.is_success() {
            let detail = body
                .get("detail")
                .or_else(|| body.get("title"))
                .and_then(Value::as_str)
                .unwrap_or("X API 请求失败");
            return Err(anyhow!("X API v2 HTTP {status}: {detail}"));
        }

        let mut page_items = parse_x_api_v2_response(
            &body,
            if username.is_empty() { None } else { Some(username.as_str()) },
            "x_api_v2",
        );

        let mut hit_known = false;
        for it in &mut page_items {
            if let Some((fid, fname)) = folder_tweet_map.get(&it.tweet_id) {
                it.folder_id = Some(fid.clone());
                it.folder_name = Some(fname.clone());
            }
            if known_ids.contains(&it.tweet_id) {
                hit_known = true;
            }
        }
        all_items.extend(page_items);

        next_token = body
            .pointer("/meta/next_token")
            .and_then(Value::as_str)
            .map(str::to_string);
        if next_token.is_none() || (hit_known && pages_limit <= 2) {
            break;
        }
    }

    let mut res = ingest_bookmarks(
        state,
        &all_items,
        "x_api_v2",
        if username.is_empty() { None } else { Some(username.as_str()) },
    )?;
    if let Some(obj) = res.as_object_mut() {
        obj.insert("fetched".into(), json!(all_items.len()));
    }
    Ok(res)
}

pub async fn unbookmark_via_x_api_v2(state: &SipState, tweet_id: &str) -> Result<()> {
    let (token, uid, _) = ensure_fresh_x_api_token(state).await?;
    let resp = state
        .http()
        .delete(format!(
            "https://api.x.com/2/users/{uid}/bookmarks/{}",
            tweet_id.trim()
        ))
        .bearer_auth(&token)
        .send()
        .await?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(anyhow!(
            "X API v2 取消书签失败 HTTP {status}: {}",
            text.chars().take(180).collect::<String>()
        ));
    }
    Ok(())
}

/// Unified delete + optional immediate remote unbookmark (X API v2 → CLI → fallback queue for Clipper).
pub async fn delete_and_maybe_unbookmark(
    state: &SipState,
    article_or_tweet_id: &str,
    also_unbookmark_remote: bool,
) -> Result<Value> {
    let (tweet_id, _acc, _title) =
        x_bookmarks::delete_x_bookmark_local(state, article_or_tweet_id, also_unbookmark_remote)?;

    if !also_unbookmark_remote {
        return Ok(json!({
            "ok": true,
            "tweetId": tweet_id,
            "remoteStatus": "local_only",
            "message": format!("已从 {} 移除并加入忽略列表，后续同步不会重复导入", crate::brand::APP_NAME_ZH),
        }));
    }

    // 1. Try Official X API v2 if connected
    let has_api = state
        .local_keys
        .lock()
        .get("x_oauth_access_token")
        .is_some_and(|s| !s.trim().is_empty());
    if has_api {
        match unbookmark_via_x_api_v2(state, &tweet_id).await {
            Ok(()) => {
                let _ = mark_unbookmark_done(state, &tweet_id);
                return Ok(json!({
                    "ok": true,
                    "tweetId": tweet_id,
                    "remoteStatus": "removed_via_api",
                    "message": format!("已从 {} 移除，并通过 X API v2 同步取消 X 端书签", crate::brand::APP_NAME_ZH),
                }));
            }
            Err(e) => {
                let _ = mark_unbookmark_failed(state, &tweet_id, &e.to_string());
            }
        }
    }

    // 2. Try Sip native X GraphQL if user is logged into X in-app
    let has_native_x = state
        .local_keys
        .lock()
        .get(crate::social::KEY_X_COOKIE)
        .is_some_and(|s| !s.trim().is_empty());
    if has_native_x {
        match crate::x_client::delete_bookmark_via_cookie(state, &tweet_id).await {
            Ok(()) => {
                let _ = mark_unbookmark_done(state, &tweet_id);
                return Ok(json!({
                    "ok": true,
                    "tweetId": tweet_id,
                    "remoteStatus": "removed_via_native",
                    "message": format!("已从 {} 移除，并同步取消 X 端书签", crate::brand::APP_NAME_ZH),
                }));
            }
            Err(e) => {
                let _ = mark_unbookmark_failed(state, &tweet_id, &e.to_string());
            }
        }
    }

    // 3. Keep queued for qiaomu-clipper Chrome extension next time user opens X
    Ok(json!({
        "ok": true,
        "tweetId": tweet_id,
        "remoteStatus": "queued_for_extension",
        "message": format!("已从 {} 移除；取消 X 端书签已加入队列，下次在浏览器打开 X 时将由乔木剪藏自动执行", crate::brand::APP_NAME_ZH),
    }))
}

/// Fetches the linked external web article of an X bookmark, appends readable HTML to the bookmark,
/// and creates a single-file offline HTML archive with inlined images.
pub async fn enrich_x_bookmark_external_link(state: &SipState, article_id: &str) -> Result<Value> {
    let url = x_bookmarks::get_x_bookmark_external_url(state, article_id)?
        .ok_or_else(|| anyhow!("这条书签没有可抓取的外部网页链接"))?;

    let extracted = crate::readability::fetch_and_extract_article(state, &url, true)
        .await
        .map_err(|e| anyhow!("拉取外链网页失败：{e}"))?;
    let page_title = extracted.title;
    let clipped: String = extracted.content_html.chars().take(120_000).collect();

    let existing_html = state
        .rss_db
        .lock()
        .get_article(article_id)?
        .and_then(|a| a.content_html)
        .unwrap_or_default();

    let marker = "<!-- sip:x-external-article -->";
    let base_html = existing_html
        .split(marker)
        .next()
        .unwrap_or(&existing_html);

    let merged_html = format!(
        "{base_html}\n{marker}\n<hr/>\n<h2>关联外链全文 · {}</h2>\n<p><a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a></p>\n<div class=\"x-external-article\">{clipped}</div>",
        page_title.replace('<', "&lt;").replace('>', "&gt;"),
        url.replace('"', "&quot;"),
        url.replace('<', "&lt;"),
    );

    state.rss_db.lock().update_article_versions(
        article_id,
        Some(&merged_html),
        None,
        None,
        None,
    )?;

    let archive = crate::web_archive::archive_article_offline(state, article_id).await.ok();
    let updated = state.rss_db.lock().get_article(article_id)?;

    Ok(json!({
        "ok": true,
        "url": url,
        "pageTitle": page_title,
        "archive": archive,
        "article": updated,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::x_bookmarks::{XMediaItem, XMetrics, XQuotedTweet};

    #[test]
    fn converts_official_x_api_inputs_to_social_articles() {
        let items = vec![
            XBookmarkInput {
                tweet_id: "2001".to_string(),
                account_handle: "default".to_string(),
                author_name: "OpenAI".to_string(),
                author_handle: "OpenAI".to_string(),
                author_avatar: Some("https://pbs.twimg.com/a_normal.jpg".to_string()),
                text: "Hello official X API v2".to_string(),
                article_title: None,
                article_html: None,
                url: "https://x.com/OpenAI/status/2001".to_string(),
                created_at: Some("2026-12-14T10:00:00Z".to_string()),
                published_ts: 1797242400000,
                bookmarked_at: 0,
                folder_id: None,
                folder_name: None,
                media: vec![XMediaItem {
                    kind: "photo".to_string(),
                    url: "https://pbs.twimg.com/media/abc.jpg".to_string(),
                    preview_url: None,
                    alt_text: None,
                }],
                quoted: Some(XQuotedTweet {
                    tweet_id: "1999".to_string(),
                    author_name: "Sam".to_string(),
                    author_handle: "sama".to_string(),
                    text: "Quoted post".to_string(),
                    url: "https://x.com/sama/status/1999".to_string(),
                    media: Vec::new(),
                }),
                external_urls: Vec::new(),
                metrics: Some(XMetrics {
                    likes: 42,
                    retweets: 7,
                    replies: 3,
                    views: 1000,
                }),
                is_partial: false,
                source_channel: "x_api_v2".to_string(),
            },
        ];
        let arts = x_inputs_to_social_articles("social:x:OpenAI", "OpenAI", "OpenAI", None, &items);
        assert_eq!(arts.len(), 1);
        assert_eq!(arts[0].id, "social:x:2001");
        assert_eq!(arts[0].origin, "social");
        let meta: SocialPostMeta =
            serde_json::from_str(arts[0].social_meta_json.as_deref().unwrap()).unwrap();
        assert_eq!(meta.platform, "x");
        assert_eq!(meta.likes, 42);
        assert_eq!(meta.images.len(), 1);
        assert_eq!(meta.quoted.as_ref().unwrap().handle, "@sama");
        assert!(meta.avatar.as_deref().unwrap().contains("_400x400"));
    }
}
