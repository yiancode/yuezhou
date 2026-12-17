/**
 * [INPUT]: depends on crate::{llm, net}, tokio::net::TcpListener, reqwest, ring (RS256 JWKS verification), sha2, base64, uuid, chrono, serde_json
 * [OUTPUT]: exports OAuthKind, ChatGptCredentials, start_oauth_login, cancel_oauth_login, oauth_status, sign_out_oauth, ensure_chatgpt_access_token, build_chatgpt_responses_body, set_app_identity（宿主产品名与主页：授权页、密钥标签与本机回调页使用，未设置时为 SubCast）
 * [POS]: Unified OAuth 2.0 PKCE loopback authentication engine in subcast-core powering ChatGPT (SIWC), TokenDance (词元跳动), and OpenRouter one-click login
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use crate::{llm, net};
use anyhow::{anyhow, Context, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use once_cell::sync::Lazy;
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{UnparsedPublicKey, RSA_PKCS1_2048_8192_SHA256};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, Notify};

const OPENAI_ISSUER: &str = "https://auth.openai.com";
const OPENAI_TOKEN_URL: &str = "https://auth.openai.com/api/accounts/oauth/token";
const OPENAI_RESOURCE: &str = "https://api.openai.com/v1";
const OPENAI_SCOPE: &str =
    "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
const OAUTH_HOST_KEY: &str = "sip-oauth-host-id";

/// Product name and homepage the host shows to OAuth providers (consent page, key label) and on the
/// loopback callback page. Set once at startup by the host app; standalone builds fall back to "SubCast".
static APP_IDENTITY: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new();

pub fn set_app_identity(name: &str, url: &str) {
    let _ = APP_IDENTITY.set((name.trim().to_string(), url.trim().to_string()));
}

fn app_label() -> &'static str {
    APP_IDENTITY.get().map(|(n, _)| n.as_str()).filter(|n| !n.is_empty()).unwrap_or("SubCast")
}

fn app_url() -> &'static str {
    APP_IDENTITY.get().map(|(_, u)| u.as_str()).filter(|u| !u.is_empty()).unwrap_or("https://github.com/joeseesun/sip")
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OAuthKind {
    ChatGpt,
    TokenDance,
    OpenRouter,
}

impl OAuthKind {
    pub fn from_provider(id: &str) -> Option<Self> {
        match id.trim().to_ascii_lowercase().as_str() {
            "chatgpt" => Some(Self::ChatGpt),
            "tokendance" => Some(Self::TokenDance),
            "openrouter" => Some(Self::OpenRouter),
            _ => None,
        }
    }

    pub fn provider_id(self) -> &'static str {
        match self {
            Self::ChatGpt => "chatgpt",
            Self::TokenDance => "tokendance",
            Self::OpenRouter => "openrouter",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatGptCredentials {
    pub version: u8,
    pub client_id: String,
    pub subject: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub host_id: String,
    pub access: String,
    pub refresh: String,
    #[serde(default)]
    pub id_token: String,
    pub expires: i64,
    #[serde(default)]
    pub scopes: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthLoginOutcome {
    pub provider: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(skip)]
    pub secret: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthStatusInfo {
    pub provider: String,
    pub supported: bool,
    pub connected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires: Option<i64>,
}

static ACTIVE_LOGIN_GEN: AtomicU64 = AtomicU64::new(0);
static CANCEL_NOTIFY: Lazy<Notify> = Lazy::new(Notify::new);
static REFRESH_LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

pub fn cancel_oauth_login() {
    ACTIVE_LOGIN_GEN.fetch_add(1, Ordering::SeqCst);
    CANCEL_NOTIFY.notify_waiters();
}

pub fn read_chatgpt_credentials(raw: &str) -> Option<ChatGptCredentials> {
    let creds: ChatGptCredentials = serde_json::from_str(raw).ok()?;
    if creds.version != 1
        || creds.client_id.trim().is_empty()
        || creds.subject.trim().is_empty()
        || creds.access.trim().is_empty()
        || creds.refresh.trim().is_empty()
    {
        return None;
    }
    Some(creds)
}

pub fn oauth_status(provider: &str) -> OAuthStatusInfo {
    let Some(kind) = OAuthKind::from_provider(provider) else {
        return OAuthStatusInfo {
            provider: provider.to_string(),
            supported: false,
            connected: false,
            email: None,
            expires: None,
        };
    };
    let saved = llm::get_key(kind.provider_id());
    match kind {
        OAuthKind::ChatGpt => {
            if let Some(creds) = saved.as_deref().and_then(read_chatgpt_credentials) {
                OAuthStatusInfo {
                    provider: "chatgpt".into(),
                    supported: true,
                    connected: true,
                    email: if creds.email.is_empty() {
                        None
                    } else {
                        Some(creds.email)
                    },
                    expires: Some(creds.expires),
                }
            } else {
                OAuthStatusInfo {
                    provider: "chatgpt".into(),
                    supported: true,
                    connected: false,
                    email: None,
                    expires: None,
                }
            }
        }
        OAuthKind::TokenDance | OAuthKind::OpenRouter => OAuthStatusInfo {
            provider: kind.provider_id().into(),
            supported: true,
            connected: saved.is_some_and(|k| !k.trim().is_empty()),
            email: None,
            expires: None,
        },
    }
}

pub fn random_oauth_token() -> Result<String> {
    let rng = SystemRandom::new();
    let mut buf = [0u8; 48];
    rng.fill(&mut buf)
        .map_err(|_| anyhow!("无法生成安全随机数"))?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

pub fn pkce_s256_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

fn get_or_create_host_id() -> String {
    if let Some(id) = llm::get_key(OAUTH_HOST_KEY).filter(|s| !s.trim().is_empty()) {
        return id;
    }
    let id = format!("urn:uuid:{}", uuid::Uuid::new_v4());
    let _ = llm::set_key(OAUTH_HOST_KEY, &id);
    id
}

pub fn build_authorization_url(
    kind: OAuthKind,
    redirect_uri: &str,
    state: &str,
    challenge: &str,
    nonce: &str,
    host_id: &str,
    existing: Option<&ChatGptCredentials>,
) -> String {
    let enc = |s: &str| urlencoding::encode(s).into_owned();
    match kind {
        OAuthKind::ChatGpt => {
            let client_id = existing
                .map(|c| c.client_id.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("dynamic_agent_client");
            let mut params = vec![
                ("client_id", client_id.to_string()),
                ("ext_agent_host_id", host_id.to_string()),
                ("response_type", "code".to_string()),
                ("redirect_uri", redirect_uri.to_string()),
                ("scope", OPENAI_SCOPE.to_string()),
                ("resource", OPENAI_RESOURCE.to_string()),
                ("state", state.to_string()),
                ("nonce", nonce.to_string()),
                ("code_challenge", challenge.to_string()),
                ("code_challenge_method", "S256".to_string()),
            ];
            if existing.is_none() {
                params.insert(1, ("agent_name_hint", app_label().to_string()));
            }
            let qs = params
                .into_iter()
                .map(|(k, v)| format!("{k}={}", enc(&v)))
                .collect::<Vec<_>>()
                .join("&");
            format!("{OPENAI_ISSUER}/api/accounts/authorize?{qs}")
        }
        OAuthKind::OpenRouter => format!(
            "https://openrouter.ai/auth?callback_url={}&code_challenge={}&code_challenge_method=S256&state={}&key_label={}",
            enc(redirect_uri),
            enc(challenge),
            enc(state),
            enc(app_label()),
        ),
        OAuthKind::TokenDance => format!(
            "https://tokendance.space/auth?callback_url={}&code_challenge={}&code_challenge_method=S256&app_url={}&key_name={}",
            enc(redirect_uri),
            enc(challenge),
            enc(app_url()),
            enc(app_label()),
        ),
    }
}

fn open_system_browser(url: &str) -> Result<()> {
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("/usr/bin/open")
        .arg(url)
        .status()
        .context("无法打开系统浏览器")?;
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .status()
        .context("无法打开系统浏览器")?;
    #[cfg(all(unix, not(target_os = "macos")))]
    let status = std::process::Command::new("xdg-open")
        .arg(url)
        .status()
        .context("无法打开系统浏览器")?;
    if !status.success() {
        return Err(anyhow!("无法打开系统浏览器完成授权"));
    }
    Ok(())
}

fn parse_query_params(raw_query: &str) -> HashMap<String, Vec<String>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    for pair in raw_query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        let key = urlencoding::decode(k).unwrap_or_else(|_| k.into()).into_owned();
        let val = urlencoding::decode(&v.replace('+', "%20"))
            .unwrap_or_else(|_| v.into())
            .into_owned();
        map.entry(key).or_default().push(val);
    }
    map
}

/// Listen on 127.0.0.1 ephemeral port for one valid `/auth/callback` matching `state`.
async fn listen_for_callback(
    listener: TcpListener,
    expected_state: String,
    my_gen: u64,
) -> Result<HashMap<String, Vec<String>>> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(300);
    loop {
        if ACTIVE_LOGIN_GEN.load(Ordering::SeqCst) != my_gen {
            return Err(anyhow!("登录已取消"));
        }
        let accept_fut = listener.accept();
        let (mut stream, _) = tokio::select! {
            res = accept_fut => res.context("等待浏览器授权回调失败")?,
            _ = CANCEL_NOTIFY.notified() => {
                if ACTIVE_LOGIN_GEN.load(Ordering::SeqCst) != my_gen {
                    return Err(anyhow!("登录已取消"));
                }
                continue;
            }
            _ = tokio::time::sleep_until(deadline) => {
                return Err(anyhow!("等待浏览器登录超时（5 分钟），请重试"));
            }
        };

        let mut buf = vec![0u8; 8192];
        let n = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buf))
            .await
            .unwrap_or(Ok(0))
            .unwrap_or(0);
        if n == 0 {
            continue;
        }
        let req_str = String::from_utf8_lossy(&buf[..n]);
        let first_line = req_str.lines().next().unwrap_or("");
        let mut parts = first_line.split_whitespace();
        let method = parts.next().unwrap_or("");
        let target = parts.next().unwrap_or("");
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let params = parse_query_params(query);
        let state_ok = params
            .get("state")
            .is_some_and(|v| v.len() == 1 && v[0] == expected_state);

        if method != "GET" || path != "/auth/callback" || !state_ok {
            let resp = "HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\n\r\nInvalid callback";
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.shutdown().await;
            continue;
        }

        let has_error = params.contains_key("error");
        let code_ok = params.get("code").is_some_and(|v| v.len() == 1 && !v[0].is_empty());
        let label = html_escape(app_label());
        let body = if !has_error && code_ok {
            format!("<!doctype html><meta charset=\"utf-8\"><title>{label} 授权完成</title><body style=\"font-family:-apple-system,BlinkMacSystemFont,sans-serif;display:flex;align-items:center;justify-content:center;height:100vh;margin:0;background:#faf9f6;color:#1f1d1a\"><div style=\"text-align:center;padding:32px;border-radius:16px;background:#fff;border:1px solid #e7e2d8;max-width:380px\"><h2 style=\"margin:0 0 8px;font-size:18px\">授权已完成</h2><p style=\"margin:0;font-size:14px;color:#6c665d\">可以关闭此页面并返回 {label}。</p></div></body>")
        } else {
            format!("<!doctype html><meta charset=\"utf-8\"><title>{label} 授权未完成</title><body style=\"font-family:-apple-system,BlinkMacSystemFont,sans-serif;display:flex;align-items:center;justify-content:center;height:100vh;margin:0;background:#faf9f6;color:#1f1d1a\"><div style=\"text-align:center;padding:32px;border-radius:16px;background:#fff;border:1px solid #e7e2d8;max-width:380px\"><h2 style=\"margin:0 0 8px;font-size:18px\">授权未完成</h2><p style=\"margin:0;font-size:14px;color:#6c665d\">请返回 {label} 重试。</p></div></body>")
        };
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(resp.as_bytes()).await;
        let _ = stream.shutdown().await;

        if has_error || !code_ok {
            let err_desc = params
                .get("error_description")
                .or_else(|| params.get("error"))
                .and_then(|v| v.first())
                .cloned()
                .unwrap_or_else(|| "授权被取消或未返回授权码".into());
            return Err(anyhow!("登录失败：{err_desc}"));
        }
        return Ok(params);
    }
}

/// Encode ASN.1 DER length.
fn der_len(len: usize) -> Vec<u8> {
    if len < 0x80 {
        vec![len as u8]
    } else if len < 0x100 {
        vec![0x81, len as u8]
    } else {
        vec![0x82, (len >> 8) as u8, (len & 0xff) as u8]
    }
}

/// Encode an unsigned big-endian integer as an ASN.1 DER INTEGER.
fn der_uint(bytes: &[u8]) -> Vec<u8> {
    let trimmed = match bytes.iter().position(|&b| b != 0) {
        Some(pos) => &bytes[pos..],
        None => &[0u8],
    };
    let mut content = Vec::with_capacity(trimmed.len() + 1);
    if trimmed[0] & 0x80 != 0 {
        content.push(0x00);
    }
    content.extend_from_slice(trimmed);
    let mut out = vec![0x02];
    out.extend(der_len(content.len()));
    out.extend(content);
    out
}

/// Build RSAPublicKey DER (SEQUENCE { n INTEGER, e INTEGER }) for ring's RSA verifier.
fn rsa_public_key_der(n: &[u8], e: &[u8]) -> Vec<u8> {
    let mut seq = Vec::new();
    seq.extend(der_uint(n));
    seq.extend(der_uint(e));
    let mut out = vec![0x30];
    out.extend(der_len(seq.len()));
    out.extend(seq);
    out
}

async fn validate_openai_id_token(
    jwt: &str,
    client_id: &str,
    expected_nonce: &str,
) -> Result<(String, String)> {
    let parts: Vec<&str> = jwt.split('.').collect();
    if parts.len() != 3 {
        return Err(anyhow!("登录身份令牌格式无效"));
    }
    let header_bytes = URL_SAFE_NO_PAD
        .decode(parts[0])
        .map_err(|_| anyhow!("无法解码令牌头"))?;
    let claims_bytes = URL_SAFE_NO_PAD
        .decode(parts[1])
        .map_err(|_| anyhow!("无法解码令牌声明"))?;
    let sig_bytes = URL_SAFE_NO_PAD
        .decode(parts[2])
        .map_err(|_| anyhow!("无法解码令牌签名"))?;

    let header: Value = serde_json::from_slice(&header_bytes)?;
    let claims: Value = serde_json::from_slice(&claims_bytes)?;
    if header["alg"].as_str() != Some("RS256") {
        return Err(anyhow!("不支持的身份令牌签名算法"));
    }
    let kid = header["kid"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("身份令牌缺少 kid"))?;

    // Fetch OpenID discovery & JWKS from issuer.
    let discovery: Value = net::client()
        .get(format!("{OPENAI_ISSUER}/.well-known/openid-configuration"))
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .context("无法获取 OpenAI OIDC 配置")?
        .error_for_status()
        .context("OpenAI OIDC 配置响应异常")?
        .json()
        .await?;
    let jwks_uri = discovery["jwks_uri"]
        .as_str()
        .ok_or_else(|| anyhow!("OIDC 配置缺少 jwks_uri"))?;
    if !jwks_uri.starts_with(OPENAI_ISSUER) || discovery["issuer"].as_str() != Some(OPENAI_ISSUER) {
        return Err(anyhow!("OIDC 配置来源校验失败"));
    }
    let jwks: Value = net::client()
        .get(jwks_uri)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .context("无法获取 OpenAI 公钥集")?
        .error_for_status()?
        .json()
        .await?;
    let keys = jwks["keys"]
        .as_array()
        .ok_or_else(|| anyhow!("公钥集格式无效"))?;
    let jwk = keys
        .iter()
        .find(|k| {
            k["kid"].as_str() == Some(kid)
                && k["kty"].as_str() == Some("RSA")
                && k["use"].as_str().is_none_or(|u| u == "sig")
                && k["alg"].as_str().is_none_or(|a| a == "RS256")
        })
        .ok_or_else(|| anyhow!("未找到匹配的签名公钥"))?;

    let n = URL_SAFE_NO_PAD
        .decode(jwk["n"].as_str().unwrap_or(""))
        .map_err(|_| anyhow!("公钥 n 解码失败"))?;
    let e = URL_SAFE_NO_PAD
        .decode(jwk["e"].as_str().unwrap_or(""))
        .map_err(|_| anyhow!("公钥 e 解码失败"))?;
    let der = rsa_public_key_der(&n, &e);
    let signing_input = format!("{}.{}", parts[0], parts[1]);
    UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, &der)
        .verify(signing_input.as_bytes(), &sig_bytes)
        .map_err(|_| anyhow!("登录身份令牌签名校验失败"))?;

    let now_secs = chrono::Utc::now().timestamp();
    if claims["iss"].as_str() != Some(OPENAI_ISSUER) {
        return Err(anyhow!("令牌签发方不匹配"));
    }
    let aud_ok = match &claims["aud"] {
        Value::String(s) => s == client_id,
        Value::Array(arr) => {
            arr.iter().any(|v| v.as_str() == Some(client_id))
                && (arr.len() <= 1 || claims["azp"].as_str() == Some(client_id))
        }
        _ => false,
    };
    if !aud_ok {
        return Err(anyhow!("令牌受众校验失败"));
    }
    if claims["nonce"].as_str() != Some(expected_nonce) {
        return Err(anyhow!("令牌 nonce 校验失败"));
    }
    let exp = claims["exp"]
        .as_i64()
        .ok_or_else(|| anyhow!("令牌缺少过期时间"))?;
    if exp <= now_secs {
        return Err(anyhow!("登录令牌已过期"));
    }
    if let Some(nbf) = claims["nbf"].as_i64() {
        if nbf > now_secs + 60 {
            return Err(anyhow!("登录令牌尚未生效"));
        }
    }
    let sub = claims["sub"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("令牌缺少用户标识"))?
        .to_string();
    let email = claims["email"].as_str().unwrap_or("").to_string();
    Ok((sub, email))
}

fn compute_expiry_ms(expires_in: Option<i64>) -> i64 {
    let secs = expires_in.unwrap_or(3600).max(60);
    chrono::Utc::now().timestamp_millis() + secs * 1000
}

pub async fn start_oauth_login(provider: &str) -> Result<OAuthLoginOutcome> {
    let kind = OAuthKind::from_provider(provider)
        .ok_or_else(|| anyhow!("该服务商暂不支持 OAuth 一键登录"))?;

    // Cancel any previous in-flight login attempt.
    let my_gen = ACTIVE_LOGIN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    CANCEL_NOTIFY.notify_waiters();

    let verifier = random_oauth_token()?;
    let state = random_oauth_token()?;
    let nonce = random_oauth_token()?;
    let challenge = pkce_s256_challenge(&verifier);
    let host_id = get_or_create_host_id();
    let existing = if kind == OAuthKind::ChatGpt {
        llm::get_key("chatgpt").and_then(|raw| read_chatgpt_credentials(&raw))
    } else {
        None
    };

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .context("无法启动本机 OAuth 回调监听")?;
    let port = listener.local_addr()?.port();
    let redirect_uri = if kind == OAuthKind::TokenDance {
        format!(
            "http://127.0.0.1:{port}/auth/callback?state={}",
            urlencoding::encode(&state)
        )
    } else {
        format!("http://127.0.0.1:{port}/auth/callback")
    };

    let auth_url = build_authorization_url(
        kind,
        &redirect_uri,
        &state,
        &challenge,
        &nonce,
        &host_id,
        existing.as_ref(),
    );
    open_system_browser(&auth_url)?;

    let params = listen_for_callback(listener, state, my_gen).await?;
    let code = params
        .get("code")
        .and_then(|v| v.first())
        .cloned()
        .ok_or_else(|| anyhow!("授权回调缺少 code"))?;

    match kind {
        OAuthKind::OpenRouter | OAuthKind::TokenDance => {
            let exchange_url = if kind == OAuthKind::OpenRouter {
                "https://openrouter.ai/api/v1/auth/keys"
            } else {
                "https://tokendance.space/portal/api/v1/auth/keys"
            };
            let res = net::client()
                .post(exchange_url)
                .timeout(Duration::from_secs(30))
                .json(&json!({
                    "code": code,
                    "code_verifier": verifier,
                    "code_challenge_method": "S256",
                }))
                .send()
                .await
                .context("交换授权密钥失败")?;
            if !res.status().is_success() {
                let status = res.status().as_u16();
                let txt = res.text().await.unwrap_or_default();
                return Err(anyhow!("授权交换失败（HTTP {status}）：{}", txt.trim()));
            }
            let data: Value = res.json().await.context("解析授权密钥响应失败")?;
            let api_key = data["key"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| anyhow!("授权服务未返回有效 API Key"))?;
            let _ = llm::set_key(kind.provider_id(), api_key);
            let label = if kind == OAuthKind::OpenRouter {
                "OpenRouter".into()
            } else {
                "词元跳动 · TokenDance".into()
            };
            Ok(OAuthLoginOutcome {
                provider: kind.provider_id().into(),
                label,
                email: None,
                secret: api_key.to_string(),
            })
        }
        OAuthKind::ChatGpt => {
            let client_id = params
                .get("client_id")
                .and_then(|v| v.first())
                .cloned()
                .or_else(|| existing.as_ref().map(|c| c.client_id.clone()))
                .ok_or_else(|| anyhow!("ChatGPT 回调缺少 client_id"))?;
            if client_id == "dynamic_agent_client"
                || existing
                    .as_ref()
                    .is_some_and(|c| c.client_id != client_id)
            {
                return Err(anyhow!("ChatGPT 客户端标识校验失败，请重新登录"));
            }

            let res = net::client()
                .post(OPENAI_TOKEN_URL)
                .timeout(Duration::from_secs(30))
                .form(&[
                    ("grant_type", "authorization_code"),
                    ("client_id", client_id.as_str()),
                    ("code", code.as_str()),
                    ("code_verifier", verifier.as_str()),
                    ("redirect_uri", redirect_uri.as_str()),
                    ("resource", OPENAI_RESOURCE),
                ])
                .send()
                .await
                .context("无法换取 ChatGPT 访问令牌")?;
            if !res.status().is_success() {
                let status = res.status().as_u16();
                return Err(anyhow!("ChatGPT 授权换取令牌失败（HTTP {status}）"));
            }
            let data: Value = res.json().await?;
            let id_token = data["id_token"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow!("ChatGPT 未返回 id_token"))?;
            let (subject, email) = validate_openai_id_token(id_token, &client_id, &nonce).await?;
            if existing.as_ref().is_some_and(|c| c.subject != subject) {
                return Err(anyhow!("登录账号与原有会话不一致，请先退出后再登录"));
            }
            let scopes: Vec<String> = data["scope"]
                .as_str()
                .unwrap_or("")
                .split_whitespace()
                .map(String::from)
                .collect();
            if !scopes.iter().any(|s| s == "chatgpt.tokens.use.direct") {
                return Err(anyhow!(
                    "该 ChatGPT 账号尚未授权套餐直连（chatgpt.tokens.use.direct），请确认账号已开通 Plus/Pro 套餐"
                ));
            }
            let access = data["access_token"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow!("ChatGPT 未返回 access_token"))?
                .to_string();
            let refresh = data["refresh_token"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow!("ChatGPT 未返回 refresh_token"))?
                .to_string();
            let creds = ChatGptCredentials {
                version: 1,
                client_id,
                subject,
                email: email.clone(),
                host_id,
                access,
                refresh,
                id_token: id_token.to_string(),
                expires: compute_expiry_ms(data["expires_in"].as_i64()),
                scopes,
            };
            let secret_json = serde_json::to_string(&creds)?;
            let _ = llm::set_key("chatgpt", &secret_json);
            Ok(OAuthLoginOutcome {
                provider: "chatgpt".into(),
                label: if email.is_empty() {
                    "ChatGPT".into()
                } else {
                    format!("ChatGPT · {email}")
                },
                email: if email.is_empty() { None } else { Some(email) },
                secret: secret_json,
            })
        }
    }
}

pub async fn ensure_chatgpt_access_token() -> Result<String> {
    let raw = llm::get_key("chatgpt")
        .ok_or_else(|| anyhow!("尚未登录 ChatGPT 账号，请前往「设置 → AI 模型」完成一键登录"))?;
    let creds = read_chatgpt_credentials(&raw)
        .ok_or_else(|| anyhow!("ChatGPT 登录态已失效，请重新登录"))?;
    let now_ms = chrono::Utc::now().timestamp_millis();
    if creds.expires > now_ms + 180_000 {
        return Ok(creds.access);
    }

    let _guard = REFRESH_LOCK.lock().await;
    // Double-check after acquiring lock in case another task already refreshed.
    let latest_raw = llm::get_key("chatgpt")
        .ok_or_else(|| anyhow!("ChatGPT 登录态已失效，请重新登录"))?;
    let latest = read_chatgpt_credentials(&latest_raw)
        .ok_or_else(|| anyhow!("ChatGPT 登录态已失效，请重新登录"))?;
    let now_ms = chrono::Utc::now().timestamp_millis();
    if latest.expires > now_ms + 180_000 {
        return Ok(latest.access);
    }

    let res = net::client()
        .post(OPENAI_TOKEN_URL)
        .timeout(Duration::from_secs(30))
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", latest.client_id.as_str()),
            ("refresh_token", latest.refresh.as_str()),
            ("resource", OPENAI_RESOURCE),
        ])
        .send()
        .await
        .context("刷新 ChatGPT 访问令牌失败")?;
    if !res.status().is_success() {
        return Err(anyhow!("ChatGPT 登录已过期，请前往设置重新登录"));
    }
    let data: Value = res.json().await?;
    let access = data["access_token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("ChatGPT 刷新令牌响应无效，请重新登录"))?
        .to_string();
    let scopes: Vec<String> = match data["scope"].as_str() {
        Some(s) => s.split_whitespace().map(String::from).collect(),
        None => latest.scopes.clone(),
    };
    if !scopes.iter().any(|s| s == "chatgpt.tokens.use.direct") {
        return Err(anyhow!("该 ChatGPT 账号已失去套餐直连授权"));
    }
    let refresh = data["refresh_token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or(latest.refresh.clone());
    let next = ChatGptCredentials {
        access: access.clone(),
        refresh,
        expires: compute_expiry_ms(data["expires_in"].as_i64()),
        scopes,
        ..latest
    };
    llm::set_key("chatgpt", &serde_json::to_string(&next)?)?;
    Ok(access)
}

pub async fn sign_out_oauth(provider: &str) -> Result<bool> {
    let kind = OAuthKind::from_provider(provider)
        .ok_or_else(|| anyhow!("不支持的 OAuth 服务商"))?;
    let saved = llm::get_key(kind.provider_id());
    // Clear local key first so in-flight refreshes cannot restore the session.
    llm::set_key(kind.provider_id(), "")?;
    if kind != OAuthKind::ChatGpt {
        return Ok(true);
    }
    let Some(creds) = saved.as_deref().and_then(read_chatgpt_credentials) else {
        return Ok(true);
    };
    let mut revoked = false;
    if let Ok(resp) = net::client()
        .get(format!("{OPENAI_ISSUER}/.well-known/openid-configuration"))
        .timeout(Duration::from_secs(12))
        .send()
        .await
    {
        if let Ok(discovery) = resp.json::<Value>().await {
            if let Some(revoke_url) = discovery["revocation_endpoint"]
                .as_str()
                .filter(|u| u.starts_with(OPENAI_ISSUER))
            {
                if let Ok(r) = net::client()
                    .post(revoke_url)
                    .timeout(Duration::from_secs(12))
                    .form(&[
                        ("token", creds.refresh.as_str()),
                        ("token_type_hint", "refresh_token"),
                        ("client_id", creds.client_id.as_str()),
                    ])
                    .send()
                    .await
                {
                    revoked = r.status().is_success();
                }
            }
        }
    }
    Ok(revoked)
}

/// Build an OpenAI Responses API payload compliant with Sign in with ChatGPT (SIWC) rules:
/// - `store: false`, `stream: true`
/// - `system` role mapped to `developer`
/// - forbidden fields (`max_output_tokens`, `temperature`, `top_p`, etc.) omitted
pub fn build_chatgpt_responses_body(
    model: &str,
    system: &str,
    messages: &[llm::Message],
    effort: Option<&str>,
) -> Value {
    let mut input = Vec::with_capacity(messages.len() + 1);
    if !system.trim().is_empty() {
        input.push(json!({
            "role": "developer",
            "content": system,
        }));
    }
    for m in messages {
        let role = if m.role == "system" {
            "developer"
        } else {
            m.role.as_str()
        };
        input.push(json!({
            "role": role,
            "content": m.content,
        }));
    }
    let mut body = json!({
        "model": model,
        "input": input,
        "store": false,
        "stream": true,
    });
    if let Some(lvl) = effort
        .map(str::trim)
        .filter(|s| !s.is_empty() && !matches!(*s, "auto" | "default"))
    {
        body["reasoning"] = json!({ "effort": lvl });
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_matches_rfc7636_vector() {
        // RFC 7636 Appendix B test vector
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            pkce_s256_challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn authorization_urls_contain_expected_params() {
        let gpt = build_authorization_url(
            OAuthKind::ChatGpt,
            "http://127.0.0.1:4321/auth/callback",
            "st",
            "ch",
            "no",
            "urn:uuid:1234",
            None,
        );
        assert!(gpt.starts_with("https://auth.openai.com/api/accounts/authorize?"));
        assert!(gpt.contains("client_id=dynamic_agent_client"));
        assert!(gpt.contains("chatgpt.tokens.use.direct"));

        let td = build_authorization_url(
            OAuthKind::TokenDance,
            "http://127.0.0.1:4321/auth/callback?state=st",
            "st",
            "ch",
            "no",
            "urn:uuid:1234",
            None,
        );
        assert!(td.starts_with("https://tokendance.space/auth?"));
        assert!(td.contains(&format!("key_name={}", urlencoding::encode(app_label()))));

        let or = build_authorization_url(
            OAuthKind::OpenRouter,
            "http://127.0.0.1:4321/auth/callback",
            "st",
            "ch",
            "no",
            "urn:uuid:1234",
            None,
        );
        assert!(or.starts_with("https://openrouter.ai/auth?"));
        assert!(or.contains(&format!("key_label={}", urlencoding::encode(app_label()))));
    }

    #[test]
    fn siwc_body_maps_system_to_developer_and_omits_restricted_fields() {
        let body = build_chatgpt_responses_body(
            "gpt-5.4",
            "Be helpful",
            &[llm::Message {
                role: "user".into(),
                content: "Hello".into(),
            }],
            Some("medium"),
        );
        assert_eq!(body["store"], json!(false));
        assert_eq!(body["stream"], json!(true));
        assert_eq!(body["input"][0]["role"], json!("developer"));
        assert_eq!(body["reasoning"]["effort"], json!("medium"));
        assert!(body.get("temperature").is_none());
        assert!(body.get("max_output_tokens").is_none());
    }
}
