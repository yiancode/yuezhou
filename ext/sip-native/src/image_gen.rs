/**
 * [INPUT]: depends on state::SipState, subcast_core::{agents, llm, settings}, reqwest, tokio::process::Command, tokio::sync::Notify, once_cell, base64, serde_json, chrono
 * [OUTPUT]: exports generate_chat_image, cancel_image_job, fetch_image_models, map_aspect_ratio_to_size
 * [POS]: Multi-engine conversational image generation module inside ext/sip-native supporting OpenAI-compatible /images/generations (Volcengine Ark Seedream, self-hosted Jimeng API, OpenAI, SiliconFlow), Codex app-server built-in imageGeneration, Google Gemini native image output, and cooperative cancellation
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use crate::state::SipState;
use anyhow::{anyhow, Context, Result};
use base64::Engine;
use once_cell::sync::Lazy;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};
use subcast_core::{llm, settings};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::Notify;

struct ImageCancelToken {
    cancelled: AtomicBool,
    notify: Notify,
}

impl ImageCancelToken {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            cancelled: AtomicBool::new(false),
            notify: Notify::new(),
        })
    }

    fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    async fn cancelled(&self) {
        let notified = self.notify.notified();
        if self.is_cancelled() {
            return;
        }
        notified.await;
    }
}

static IMAGE_CANCEL_TOKENS: Lazy<StdMutex<HashMap<String, Arc<ImageCancelToken>>>> =
    Lazy::new(|| StdMutex::new(HashMap::new()));

struct ImageCancelGuard(Option<String>);

impl Drop for ImageCancelGuard {
    fn drop(&mut self) {
        if let Some(id) = self.0.take() {
            if let Ok(mut map) = IMAGE_CANCEL_TOKENS.lock() {
                map.remove(&id);
            }
        }
    }
}

pub fn cancel_image_job(request_id: &str) -> bool {
    let rid = request_id.trim();
    if rid.is_empty() {
        return false;
    }
    if let Ok(map) = IMAGE_CANCEL_TOKENS.lock() {
        if let Some(token) = map.get(rid) {
            token.cancel();
            return true;
        }
    }
    false
}

pub fn map_aspect_ratio_to_size(ratio: &str, provider_id: &str) -> &'static str {
    let is_ark_or_jimeng = matches!(provider_id, "doubao" | "image-custom");
    match ratio.trim() {
        "16:9" => {
            if is_ark_or_jimeng {
                "2560x1440"
            } else {
                "1536x1024"
            }
        }
        "9:16" => {
            if is_ark_or_jimeng {
                "1440x2560"
            } else {
                "1024x1536"
            }
        }
        "3:4" => {
            if is_ark_or_jimeng {
                "1728x2304"
            } else {
                "1024x1536"
            }
        }
        "4:3" => {
            if is_ark_or_jimeng {
                "2304x1728"
            } else {
                "1536x1024"
            }
        }
        _ => {
            if is_ark_or_jimeng {
                "2048x2048"
            } else {
                "1024x1024"
            }
        }
    }
}

fn generated_images_dir(state: &SipState) -> Result<PathBuf> {
    let dir = state.data_dir.join("generated-images");
    std::fs::create_dir_all(&dir).context("无法创建生图缓存目录")?;
    Ok(dir)
}

fn save_image_bytes(dir: &Path, bytes: &[u8], ext: &str) -> Result<PathBuf> {
    let clean_ext = match ext.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "jpg",
        "webp" => "webp",
        "gif" => "gif",
        _ => "png",
    };
    let ts = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let rand_suffix = format!("{:08x}", rand_u32());
    let path = dir.join(format!("sip-img-{ts}-{rand_suffix}.{clean_ext}"));
    std::fs::write(&path, bytes).context("写入生成图片失败")?;
    Ok(path)
}

fn rand_u32() -> u32 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(42);
    nanos ^ (std::process::id().wrapping_mul(2654435761))
}

fn ext_from_mime(mime: &str) -> &'static str {
    let l = mime.to_ascii_lowercase();
    if l.contains("jpeg") || l.contains("jpg") {
        "jpg"
    } else if l.contains("webp") {
        "webp"
    } else if l.contains("gif") {
        "gif"
    } else {
        "png"
    }
}

fn is_image_model_entry(item: &Value) -> bool {
    if item["type"].as_str() == Some("image") {
        return true;
    }
    for path in [
        item.pointer("/capabilities/output_modalities"),
        item.pointer("/modalities/output_modalities"),
    ] {
        if let Some(arr) = path.and_then(Value::as_array) {
            if arr.iter().any(|v| v.as_str() == Some("image")) {
                return true;
            }
        }
    }
    let id = item["id"]
        .as_str()
        .or_else(|| item["name"].as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if id.is_empty() || id.contains("video") || id.contains("embedding") || id.contains("audio") {
        return false;
    }
    const IMAGE_HINTS: &[&str] = &[
        "seedream",
        "jimeng",
        "gpt-image",
        "dall-e",
        "imagen",
        "-image",
        "nano-banana",
        "flux",
        "kolors",
        "wanx",
        "qwen-image",
        "ideogram",
        "recraft",
    ];
    IMAGE_HINTS.iter().any(|h| id.contains(h))
}

pub async fn fetch_image_models(
    state: &SipState,
    provider_id: &str,
    base_url_override: Option<&str>,
    api_key_override: Option<&str>,
) -> Result<Value> {
    if provider_id == "cli-codex" {
        return Ok(json!({
            "providerId": "cli-codex",
            "models": [
                { "id": "codex-builtin", "name": "Codex 内置生图（ChatGPT 套餐）" }
            ]
        }));
    }

    let subcast = settings::load_effective(&state.subcast).unwrap_or_else(|_| settings::defaults_json());
    let base_url = base_url_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| {
            if provider_id == "image-custom" {
                subcast["imageCustomBaseUrl"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
            } else {
                subcast["providers"][provider_id]["baseUrl"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .or_else(|| {
                        settings::PROVIDER_PRESETS
                            .iter()
                            .find(|p| p.id == provider_id)
                            .map(|p| p.base_url.to_string())
                            .filter(|s| !s.is_empty())
                    })
            }
        })
        .ok_or_else(|| anyhow!("请先填写生图接口地址 (Base URL)"))?;

    let key = api_key_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| resolve_image_api_key(provider_id));

    let is_gemini = provider_id == "google-gemini"
        || base_url.to_ascii_lowercase().contains("generativelanguage.googleapis.com");

    let url = if is_gemini {
        "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000".to_string()
    } else {
        let trimmed = base_url.trim_end_matches('/');
        if trimmed.ends_with("/models") {
            trimmed.to_string()
        } else {
            format!("{trimmed}/models")
        }
    };

    let mut req = state
        .http()
        .get(&url)
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(20));
    if let Some(k) = key.as_deref().filter(|s| !s.is_empty()) {
        if is_gemini {
            req = req.header("x-goog-api-key", k);
        } else {
            req = req.bearer_auth(k);
        }
    }
    let resp = req
        .send()
        .await
        .with_context(|| format!("无法连接生图模型列表接口：{url}"))?;
    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        return Err(anyhow!(
            "拉取生图模型列表失败（HTTP {code}）：{}",
            body.trim().chars().take(160).collect::<String>()
        ));
    }
    let val: Value = resp.json().await.context("生图模型列表返回非 JSON")?;
    let items = val["data"]
        .as_array()
        .or_else(|| val["models"].as_array())
        .or_else(|| val.as_array())
        .cloned()
        .unwrap_or_default();

    let mut models = Vec::new();
    for item in &items {
        if !is_image_model_entry(item) {
            continue;
        }
        let raw_id = item["id"]
            .as_str()
            .or_else(|| item["name"].as_str())
            .unwrap_or("")
            .trim();
        let norm_id = if is_gemini {
            raw_id.strip_prefix("models/").unwrap_or(raw_id)
        } else {
            raw_id
        };
        if norm_id.is_empty() {
            continue;
        }
        let display = item["display_name"]
            .as_str()
            .or_else(|| item["displayName"].as_str())
            .or_else(|| item["name"].as_str())
            .map(|s| if is_gemini { s.strip_prefix("models/").unwrap_or(s) } else { s })
            .filter(|s| !s.is_empty())
            .unwrap_or(norm_id);
        models.push(json!({ "id": norm_id, "name": display }));
    }

    Ok(json!({
        "providerId": provider_id,
        "models": models,
        "count": models.len(),
    }))
}

fn resolve_image_api_key(provider_id: &str) -> Option<String> {
    if provider_id == "image-custom" {
        return llm::get_key("image.custom");
    }
    llm::get_key(&format!("image.{provider_id}")).or_else(|| llm::get_key(provider_id))
}

fn resolve_effective_image_provider(subcast: &Value, requested: Option<&str>) -> String {
    if let Some(p) = requested.map(str::trim).filter(|s| !s.is_empty()) {
        return p.to_string();
    }
    if let Some(p) = subcast["imageProvider"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return p.to_string();
    }
    // Smart auto-detection order for zero-config delight.
    if subcast["imageCustomBaseUrl"]
        .as_str()
        .is_some_and(|s| !s.trim().is_empty())
        && llm::get_key("image.custom").is_some()
    {
        return "image-custom".into();
    }
    if resolve_image_api_key("doubao").is_some() {
        return "doubao".into();
    }
    if resolve_image_api_key("google-gemini").is_some() {
        return "google-gemini".into();
    }
    if resolve_image_api_key("openai").is_some() {
        return "openai".into();
    }
    "cli-codex".into()
}

fn default_image_model_for(provider_id: &str) -> &'static str {
    match provider_id {
        "doubao" => "doubao-seedream-5-0-flash-260915",
        "image-custom" => "jimeng-5.0",
        "google-gemini" => "gemini-2.5-flash-image",
        "openai" => "gpt-image-1",
        "siliconflow" => "Kwai-Kolors/Kolors",
        "cli-codex" => "codex-builtin",
        _ => "gpt-image-1",
    }
}

async fn generate_openai_compat(
    state: &SipState,
    provider_id: &str,
    base_url: &str,
    api_key: Option<&str>,
    model: &str,
    prompt: &str,
    aspect_ratio: &str,
    out_dir: &Path,
) -> Result<(PathBuf, Option<String>)> {
    let url = format!("{}/images/generations", base_url.trim_end_matches('/'));
    let size = map_aspect_ratio_to_size(aspect_ratio, provider_id);
    let mut body = json!({
        "model": model,
        "prompt": prompt,
        "size": size,
        "n": 1,
    });
    if provider_id == "doubao" {
        body["response_format"] = json!("b64_json");
        body["watermark"] = json!(false);
    } else if provider_id == "openai" && !model.starts_with("gpt-image") {
        body["response_format"] = json!("b64_json");
    }

    let mut req = state
        .http()
        .post(&url)
        .timeout(Duration::from_secs(180))
        .json(&body);
    if let Some(k) = api_key.filter(|s| !s.trim().is_empty()) {
        req = req.bearer_auth(k.trim());
    }
    let resp = req
        .send()
        .await
        .with_context(|| format!("连接生图接口失败：{url}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let preview: String = text.trim().chars().take(240).collect();
        return Err(anyhow!(
            "生图请求失败（HTTP {}）：{}",
            status.as_u16(),
            preview
        ));
    }
    let v: Value = serde_json::from_str(&text).context("生图接口返回非 JSON")?;
    let first = v["data"]
        .as_array()
        .and_then(|a| a.first())
        .ok_or_else(|| anyhow!("生图接口未返回图片数据"))?;
    let revised = first["revised_prompt"].as_str().map(String::from);

    if let Some(b64) = first["b64_json"].as_str().filter(|s| !s.is_empty()) {
        let clean = b64
            .split_once(";base64,")
            .map(|(_, rest)| rest)
            .unwrap_or(b64);
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(clean)
            .context("解码生成图片 base64 失败")?;
        let path = save_image_bytes(out_dir, &bytes, "png")?;
        return Ok((path, revised));
    }

    if let Some(img_url) = first["url"].as_str().filter(|s| !s.is_empty()) {
        let img_resp = state
            .http()
            .get(img_url)
            .timeout(Duration::from_secs(90))
            .send()
            .await
            .context("下载生成图片失败")?;
        if !img_resp.status().is_success() {
            return Err(anyhow!("下载生成图片失败（HTTP {}）", img_resp.status().as_u16()));
        }
        let ext = img_resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|h| h.to_str().ok())
            .map(ext_from_mime)
            .unwrap_or("png");
        let bytes = img_resp.bytes().await.context("读取图片字节流失败")?;
        let path = save_image_bytes(out_dir, &bytes, ext)?;
        return Ok((path, revised));
    }

    Err(anyhow!("生图响应中既没有 b64_json 也没有 url"))
}

async fn generate_gemini_native(
    state: &SipState,
    api_key: &str,
    model: &str,
    prompt: &str,
    aspect_ratio: &str,
    out_dir: &Path,
) -> Result<(PathBuf, Option<String>)> {
    let clean_model = model.trim().strip_prefix("models/").unwrap_or(model.trim());
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{clean_model}:generateContent"
    );
    let ratio_hint = if aspect_ratio.trim().is_empty() {
        String::new()
    } else {
        format!("\n\nPreferred aspect ratio: {aspect_ratio}")
    };
    let body = json!({
        "contents": [{
            "role": "user",
            "parts": [{ "text": format!("{prompt}{ratio_hint}") }]
        }],
        "generationConfig": {
            "responseModalities": ["TEXT", "IMAGE"]
        }
    });
    let resp = state
        .http()
        .post(&url)
        .header("x-goog-api-key", api_key.trim())
        .timeout(Duration::from_secs(180))
        .json(&body)
        .send()
        .await
        .context("连接 Gemini 生图接口失败")?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let preview: String = text.trim().chars().take(240).collect();
        return Err(anyhow!(
            "Gemini 生图失败（HTTP {}）：{}",
            status.as_u16(),
            preview
        ));
    }
    let v: Value = serde_json::from_str(&text).context("Gemini 生图返回非 JSON")?;
    let parts = v
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("Gemini 未返回生成内容"))?;
    let mut caption = None;
    for part in parts {
        if let Some(t) = part["text"].as_str().filter(|s| !s.trim().is_empty()) {
            caption = Some(t.trim().to_string());
        }
        let inline = part.get("inlineData").or_else(|| part.get("inline_data"));
        if let Some(data_obj) = inline {
            if let Some(b64) = data_obj["data"].as_str().filter(|s| !s.is_empty()) {
                let mime = data_obj["mimeType"]
                    .as_str()
                    .or_else(|| data_obj["mime_type"].as_str())
                    .unwrap_or("image/png");
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(b64)
                    .context("解码 Gemini 图片失败")?;
                let path = save_image_bytes(out_dir, &bytes, ext_from_mime(mime))?;
                return Ok((path, caption));
            }
        }
    }
    Err(anyhow!(
        "Gemini 未返回图片（请确认所选模型支持图像输出，如 gemini-2.5-flash-image）"
    ))
}

fn find_codex_binary() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("QIAOMU_CODEX_BIN") {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    let mut candidates = vec![
        PathBuf::from("/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex"),
        PathBuf::from("/Applications/ChatGPT.app/Contents/Resources/codex"),
        PathBuf::from("/opt/homebrew/bin/codex"),
        PathBuf::from("/usr/local/bin/codex"),
    ];
    if let Some(home) = dirs::home_dir() {
        for rel in [".local/bin/codex", ".npm-global/bin/codex", ".bun/bin/codex", ".volta/bin/codex", ".cargo/bin/codex"] {
            candidates.push(home.join(rel));
        }
    }
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            candidates.push(dir.join("codex"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

async fn generate_codex_builtin(
    prompt: &str,
    aspect_ratio: &str,
    model: Option<&str>,
    out_dir: &Path,
) -> Result<(PathBuf, Option<String>)> {
    let bin = find_codex_binary()
        .ok_or_else(|| anyhow!("未找到本机 Codex CLI，请先安装并登录 codex，或在设置中切换其他生图模型"))?;

    let mut child = Command::new(&bin)
        .args(["app-server", "--listen", "stdio://", "-c", "mcp_servers={}"])
        .current_dir(out_dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .with_context(|| format!("无法启动 Codex app-server ({})", bin.display()))?;

    let mut stdin = child.stdin.take().ok_or_else(|| anyhow!("Codex stdin 不可用"))?;
    let stdout = child.stdout.take().ok_or_else(|| anyhow!("Codex stdout 不可用"))?;
    let mut reader = BufReader::new(stdout).lines();

    async fn send_rpc(stdin: &mut tokio::process::ChildStdin, val: &Value) -> Result<()> {
        let mut line = serde_json::to_string(val)?;
        line.push('\n');
        stdin.write_all(line.as_bytes()).await?;
        stdin.flush().await?;
        Ok(())
    }

    async fn wait_response(
        reader: &mut tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
        expected_id: u64,
    ) -> Result<Value> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        loop {
            let line = tokio::time::timeout_at(deadline, reader.next_line())
                .await
                .map_err(|_| anyhow!("等待 Codex 响应超时"))??
                .ok_or_else(|| anyhow!("Codex 进程意外退出"))?;
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if v.get("id").and_then(Value::as_u64) == Some(expected_id) {
                if let Some(err) = v.get("error") {
                    return Err(anyhow!(
                        "Codex 请求失败：{}",
                        err["message"].as_str().unwrap_or("未知错误")
                    ));
                }
                return Ok(v["result"].clone());
            }
        }
    }

    let result: Result<(PathBuf, Option<String>)> = async {
        send_rpc(
            &mut stdin,
            &json!({
                "id": 1,
                "method": "initialize",
                "params": { "clientInfo": { "name": crate::brand::SLUG, "title": crate::brand::APP_NAME, "version": "0.1.0" } }
            }),
        )
        .await?;
        let _ = wait_response(&mut reader, 1).await?;
        send_rpc(&mut stdin, &json!({ "method": "initialized", "params": {} })).await?;

        let mut thread_params = json!({
            "cwd": out_dir.to_string_lossy(),
            "approvalPolicy": "never",
            "sandbox": "workspace-write",
            "ephemeral": true,
            "serviceName": "sip_imagegen",
        });
        if let Some(m) = model.filter(|m| !m.trim().is_empty() && *m != "codex-builtin") {
            thread_params["model"] = json!(m.trim());
        }
        send_rpc(
            &mut stdin,
            &json!({ "id": 2, "method": "thread/start", "params": thread_params }),
        )
        .await?;
        let thread_res = wait_response(&mut reader, 2).await?;
        let thread_id = thread_res
            .pointer("/thread/id")
            .or_else(|| thread_res.get("threadId"))
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("Codex 未返回会话 ID"))?
            .to_string();

        let full_prompt = format!(
            "Please generate one high-quality image directly using your built-in image generation tool. Aspect ratio: {aspect_ratio}. Do not run shell commands or write code. Prompt:\n{prompt}"
        );
        send_rpc(
            &mut stdin,
            &json!({
                "id": 3,
                "method": "turn/start",
                "params": {
                    "threadId": thread_id,
                    "input": [{ "type": "text", "text": full_prompt }]
                }
            }),
        )
        .await?;
        let _ = wait_response(&mut reader, 3).await?;

        let deadline = tokio::time::Instant::now() + Duration::from_secs(210);
        let mut saved_path: Option<PathBuf> = None;
        let mut agent_note = String::new();
        loop {
            let line = tokio::time::timeout_at(deadline, reader.next_line())
                .await
                .map_err(|_| anyhow!("Codex 生图超时（210 秒）"))??
                .ok_or_else(|| anyhow!("Codex 进程提前结束"))?;
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let method = v["method"].as_str().unwrap_or("");
            if v.get("id").is_some() && !method.is_empty() {
                // Reject unexpected approval requests.
                let _ = send_rpc(
                    &mut stdin,
                    &json!({ "id": v["id"], "error": { "code": -32000, "message": "not allowed" } }),
                )
                .await;
                continue;
            }
            match method {
                "item/agentMessage/delta" => {
                    if let Some(d) = v["params"]["delta"].as_str() {
                        agent_note.push_str(d);
                    }
                }
                "item/completed" => {
                    let item = &v["params"]["item"];
                    let item_type = item["type"].as_str().unwrap_or("");
                    if item_type == "imageGeneration" || item_type == "imageView" {
                        if let Some(b64) = item["result"].as_str().filter(|s| !s.is_empty()) {
                            let clean = b64
                                .split_once(";base64,")
                                .map(|(_, rest)| rest)
                                .unwrap_or(b64);
                            if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(clean)
                            {
                                saved_path = Some(save_image_bytes(out_dir, &bytes, "png")?);
                            }
                        } else if let Some(p) = item["savedPath"]
                            .as_str()
                            .or_else(|| item["path"].as_str())
                        {
                            let clean_p = p.strip_prefix("file://").unwrap_or(p);
                            let pb = PathBuf::from(clean_p);
                            if pb.is_file() {
                                saved_path = Some(pb);
                            }
                        }
                    }
                }
                "turn/completed" => {
                    if let Some(path) = saved_path {
                        let note = if agent_note.trim().is_empty() {
                            None
                        } else {
                            Some(agent_note.trim().to_string())
                        };
                        return Ok((path, note));
                    }
                    let err_msg = v
                        .pointer("/params/turn/error/message")
                        .and_then(Value::as_str)
                        .unwrap_or_else(|| {
                            if agent_note.trim().is_empty() {
                                "Codex 未返回生成图片（请确认当前 ChatGPT/Codex 账号支持内置生图）"
                            } else {
                                agent_note.trim()
                            }
                        });
                    return Err(anyhow!("{err_msg}"));
                }
                "error" => {
                    let msg = v["params"]["error"]["message"]
                        .as_str()
                        .or_else(|| v["params"]["message"].as_str())
                        .unwrap_or("Codex 生图出错");
                    return Err(anyhow!("{msg}"));
                }
                _ => {}
            }
        }
    }
    .await;

    let _ = child.kill().await;
    result
}

fn should_enhance_image_prompt(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.chars().count() >= 90 {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    for kw in [
        "信息图", "图解", "概念图", "架构图", "流程图", "示意图", "思维导图",
        "海报", "封面", "配图", "文章", "核心内容", "核心观点", "总结",
        "infographic", "diagram", "poster", "cover",
    ] {
        if lower.contains(kw) {
            return true;
        }
    }
    false
}

/// Lightweight Visual Metaphor & Infographic Prompt Director (inspired by Seedream / GPT-Image
/// open-source prompt enhancers). Compresses raw article excerpts or abstract requests into a
/// clean, engine-tailored visual brief with double-quoted Chinese copy and strict character caps.
/// Falls back transparently to `raw_prompt` on any timeout or error.
async fn enhance_image_prompt(
    state: &SipState,
    raw_prompt: &str,
    provider_id: &str,
    aspect_ratio: &str,
) -> String {
    if !should_enhance_image_prompt(raw_prompt) {
        return raw_prompt.to_string();
    }
    let Ok(resolved) = subcast_core::settings::resolve_chat_provider(&state.subcast, None, None)
        .or_else(|_| subcast_core::settings::resolve_guide_provider(&state.subcast, None, None))
    else {
        return raw_prompt.to_string();
    };
    let mut fast_provider = resolved.provider.clone();
    if fast_provider.effort.is_some() {
        fast_provider.effort = Some("low".to_string());
    }

    let engine_hint = match provider_id {
        "doubao" | "image-custom" => {
            "目标引擎为 Seedream / 即梦：请用流畅紧凑的自然中文描述（120~240字），核心主体放最前，严禁堆砌英文标签；所有要绘制在画面中的中文标题与短标签必须用英文双引号 \"...\" 精确包住。"
        }
        "cli-codex" | "openai" => {
            "目标引擎为 GPT-Image / Codex 内置生图：请明确空间构图分区、网格留白边界与层级对比，所有画面文字用双引号 \"...\" 精确给出，强调杂志级中文排版的清晰可读性。"
        }
        "google-gemini" => {
            "目标引擎为 Google Gemini 原生多模态生图：请强调整洁的前景/主体/背景分层、实体物理视觉隐喻与高对比度双引号中文标题。"
        }
        _ => {
            "请输出清晰、具象、高审美的信息图/配图描述，画面内中文文字用双引号 \"...\" 精确包住。"
        }
    };

    let system = format!(
        r#"你是顶级的视觉隐喻架构师与信息图生图提示词导演（精通编辑杂志风、瑞士网格与中文视觉排版）。
你的任务是把用户的需求（及可能附带的文章/播客/书籍正文摘录）浓缩成**一段可直接发给生图模型的高品质最终提示词**。

【核心规则】：
1. {engine_hint}
2. **视觉隐喻优先**：把抽象观点转化为 1 个具象、令人眼前一亮的物理/空间隐喻（如精密玻璃齿轮、悬浮杂志卡片、等距微缩实验室、光束分流棱镜），绝不画枯燥的纯文字 PPT。
3. **严格控字防乱码**：
   - 画面主标题严格控制在 **6~12 个汉字**，用 `"..."` 包住；
   - 最多 **3~4 个核心节点短标签**，每个标签 **4~8 个汉字**，用 `"..."` 包住；
   - 绝对不要把大段散文、长句子或网址塞进画面！
4. **构图与留白**：明确画幅比例 {aspect_ratio}、构图骨架（如 Bento 网格 / 左右对比 / 阶梯演进 / 中心放射），强制 **≥ 30% 呼吸留白**、温润浅米白或高级深炭灰纸感底色、单一强调色点缀（如焦糖橙或宝石青）。
5. **只输出最终给生图模型的纯文本提示词本身**，不要输出标题、解释、Markdown 围栏或多余客套。"#
    );

    let clipped: String = raw_prompt.chars().take(2400).collect();
    let msgs = [llm::Message {
        role: "user".to_string(),
        content: format!("请将以下生图需求与素材提炼为最终生图提示词：\n\n{clipped}"),
    }];
    let req_id = format!("img-prompt-dir:{}", rand_u32());
    let sink = state.stream_sink(None);
    let res = tokio::time::timeout(
        Duration::from_secs(22),
        subcast_core::ops::llm_chat(
            &state.subcast,
            &req_id,
            &fast_provider,
            &system,
            &msgs,
            Some(700),
            Some(false),
            Some(false),
            &sink,
        ),
    )
    .await;

    match res {
        Ok(Ok(enhanced)) => {
            let clean = enhanced.trim().trim_matches('`').trim();
            if clean.chars().count() >= 24 {
                clean.to_string()
            } else {
                raw_prompt.to_string()
            }
        }
        _ => raw_prompt.to_string(),
    }
}

pub async fn generate_chat_image(state: &SipState, payload: &Value) -> Result<Value> {
    let raw_prompt = payload["prompt"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("请提供画图提示词"))?;
    let subcast = settings::load_effective(&state.subcast).unwrap_or_else(|_| settings::defaults_json());
    let provider_id = resolve_effective_image_provider(&subcast, payload["providerId"].as_str());
    let model = payload["model"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            subcast["imageModel"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| default_image_model_for(&provider_id))
        .to_string();
    let aspect_ratio = payload["aspectRatio"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            subcast["imageSize"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("1:1")
        .to_string();

    let out_dir = generated_images_dir(state)?;
    let started = Instant::now();
    let request_id = payload["requestId"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let cancel_token = request_id.as_ref().map(|rid| {
        let token = ImageCancelToken::new();
        if let Ok(mut map) = IMAGE_CANCEL_TOKENS.lock() {
            map.insert(rid.clone(), Arc::clone(&token));
        }
        token
    });
    let _cancel_guard = ImageCancelGuard(request_id);

    let run_generation = async {
        let effective_prompt = enhance_image_prompt(state, raw_prompt, &provider_id, &aspect_ratio).await;

        let (path, revised) = if provider_id == "cli-codex" {
            generate_codex_builtin(&effective_prompt, &aspect_ratio, Some(&model), &out_dir).await?
        } else if provider_id == "google-gemini" {
            let key = resolve_image_api_key("google-gemini")
                .ok_or_else(|| anyhow!("请先在「设置 → AI 模型」中配置 Google Gemini API Key"))?;
            generate_gemini_native(state, &key, &model, &effective_prompt, &aspect_ratio, &out_dir).await?
        } else {
            let base_url = if provider_id == "image-custom" {
                payload["baseUrl"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .or_else(|| {
                        subcast["imageCustomBaseUrl"]
                            .as_str()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                    })
                    .ok_or_else(|| anyhow!("请先在「设置 → AI 场景 → 对话生图」填写自定义生图 API 地址"))?
            } else {
                subcast["providers"][&provider_id]["baseUrl"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .or_else(|| {
                        settings::PROVIDER_PRESETS
                            .iter()
                            .find(|p| p.id == provider_id)
                            .map(|p| p.base_url.to_string())
                            .filter(|s| !s.is_empty())
                    })
                    .ok_or_else(|| anyhow!("未找到生图服务商 {provider_id} 的接口地址"))?
            };
            let key = resolve_image_api_key(&provider_id);
            if key.is_none() && provider_id != "image-custom" {
                return Err(anyhow!(
                    "请先在「设置 → AI 模型」为 {provider_id} 配置 API Key"
                ));
            }
            generate_openai_compat(
                state,
                &provider_id,
                &base_url,
                key.as_deref(),
                &model,
                &effective_prompt,
                &aspect_ratio,
                &out_dir,
            )
            .await?
        };
        Ok::<(PathBuf, Option<String>), anyhow::Error>((path, revised))
    };

    let (path, revised) = tokio::select! {
        res = run_generation => res?,
        _ = async {
            if let Some(ref token) = cancel_token {
                token.cancelled().await;
            } else {
                std::future::pending::<()>().await;
            }
        } => {
            return Err(anyhow!("已停止生图"));
        }
    };

    let elapsed_ms = started.elapsed().as_millis() as u64;
    let path_str = path.to_string_lossy().to_string();
    let encoded_path = path_str
        .replace(' ', "%20")
        .replace('(', "%28")
        .replace(')', "%29");
    let file_url = format!("file://{encoded_path}");
    let alt = raw_prompt
        .chars()
        .take(36)
        .collect::<String>()
        .replace(['[', ']', '\n', '\r'], " ");
    let markdown = format!("![{alt}]({file_url})");

    Ok(json!({
        "ok": true,
        "path": path_str,
        "fileUrl": file_url,
        "markdown": markdown,
        "prompt": raw_prompt,
        "revisedPrompt": revised,
        "provider": provider_id,
        "model": model,
        "aspectRatio": aspect_ratio,
        "elapsedMs": elapsed_ms,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_aspect_ratios_for_ark_and_openai() {
        assert_eq!(map_aspect_ratio_to_size("1:1", "doubao"), "2048x2048");
        assert_eq!(map_aspect_ratio_to_size("16:9", "image-custom"), "2560x1440");
        assert_eq!(map_aspect_ratio_to_size("16:9", "openai"), "1536x1024");
        assert_eq!(map_aspect_ratio_to_size("3:4", "openai"), "1024x1536");
    }

    #[test]
    fn filters_image_models_accurately() {
        assert!(is_image_model_entry(&json!({
            "id": "jimeng-5.0",
            "type": "image",
            "capabilities": { "output_modalities": ["image"] }
        })));
        assert!(!is_image_model_entry(&json!({
            "id": "jimeng-video-seedance-2.0",
            "type": "video",
            "capabilities": { "output_modalities": ["video"] }
        })));
        assert!(is_image_model_entry(&json!({
            "id": "doubao-seedream-5-0-flash-260915",
            "modalities": { "output_modalities": ["image"] }
        })));
        assert!(!is_image_model_entry(&json!({
            "id": "deepseek-v4-1-flash",
            "modalities": { "output_modalities": ["text"] }
        })));
    }

    #[test]
    fn cancels_registered_image_job_token() {
        let rid = "test-image-cancel-token";
        let token = ImageCancelToken::new();
        {
            let mut map = IMAGE_CANCEL_TOKENS.lock().unwrap();
            map.insert(rid.to_string(), Arc::clone(&token));
        }
        let _guard = ImageCancelGuard(Some(rid.to_string()));
        assert!(!token.is_cancelled());
        assert!(cancel_image_job(rid));
        assert!(token.is_cancelled());
        assert!(!cancel_image_job("nonexistent-image-job"));
    }
}
