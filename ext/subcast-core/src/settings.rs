//! Settings defaults, dot-path inspection/mutation, and provider/ASR/TTS resolution aligned with `src/lib/settings.ts`.
use crate::{cloud, ctx::CoreCtx, llm, ops, speech};
use anyhow::{anyhow, Result};
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProviderPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub protocol: &'static str,
    pub base_url: &'static str,
    pub model: &'static str,
    pub needs_key: bool,
    pub models: &'static [&'static str],
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AsrServicePreset {
    pub id: &'static str,
    pub name: &'static str,
    pub protocol: &'static str,
    pub base_url: &'static str,
    pub model: &'static str,
    pub needs_key: bool,
    pub chunk_secs: f64,
    pub models: &'static [&'static str],
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TtsServicePreset {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub protocol: &'static str,
    pub base_url: &'static str,
    pub model: &'static str,
    pub voice: &'static str,
    pub resource: Option<&'static str>,
    pub needs_key: bool,
}

pub const CHATGPT_FALLBACK_MODELS: &[&str] = &["gpt-6.3-astra", "gpt-6.2-sol", "gpt-6-luna"];

// i18n-ignore-start (mirrored from src/lib/settings.ts presets)
/// The only AI service this build talks to: the user's own OpenAI-compatible endpoint (Base URL + API Key +
/// model name). Upstream presets (vendor endpoints, ChatGPT account login, keyless/local services and local CLI
/// agents) are gone; ids they left in older settings resolve to this provider.
pub const USER_PROVIDER_ID: &str = "custom";

/// Shown wherever an AI or translation feature runs before the user has configured their endpoint.
pub const AI_NOT_CONFIGURED: &str = "还没有配置 AI 服务。请在「设置 → AI」填写 OpenAI 兼容接口的 Base URL、API Key 和模型名。";

pub const PROVIDER_PRESETS: &[ProviderPreset] = &[
    ProviderPreset { id: USER_PROVIDER_ID, name: "OpenAI 兼容接口", group: "provider", protocol: "openai", base_url: "", model: "", needs_key: true, models: &[] },
];

pub const ASR_PRESETS: &[AsrServicePreset] = &[
    AsrServicePreset { id: "doubao", name: "豆包语音（极速版）", protocol: "doubao", base_url: "https://openspeech.bytedance.com/api/v3", model: "bigmodel", needs_key: true, chunk_secs: 300.0, models: &["bigmodel"] },
    AsrServicePreset { id: "deepseek", name: "DeepSeek", protocol: "deepseek", base_url: "https://api.deepseek.com", model: "asr", needs_key: true, chunk_secs: 60.0, models: &["asr"] },
    AsrServicePreset { id: "siliconflow", name: "硅基流动", protocol: "openai", base_url: "https://api.siliconflow.cn/v1", model: "Qwen/Qwen3-ASR-1.7B", needs_key: true, chunk_secs: 20.0, models: &["Qwen/Qwen3-ASR-1.7B", "FunAudioLLM/SenseVoiceSmall", "XingChenAGI/XingChenASR-V3.2"] },
    AsrServicePreset { id: "groq", name: "Groq", protocol: "openai", base_url: "https://api.groq.com/openai/v1", model: "whisper-large-v3-turbo", needs_key: true, chunk_secs: 600.0, models: &["whisper-large-v3-turbo", "whisper-large-v3"] },
    AsrServicePreset { id: "openai", name: "OpenAI", protocol: "openai", base_url: "https://api.openai.com/v1", model: "gpt-4o-mini-transcribe", needs_key: true, chunk_secs: 600.0, models: &["whisper-1", "gpt-4o-mini-transcribe", "gpt-4o-transcribe"] },
    AsrServicePreset { id: "glm", name: "智谱 GLM-ASR", protocol: "openai", base_url: "https://open.bigmodel.cn/api/paas/v4", model: "glm-asr-2512", needs_key: true, chunk_secs: 25.0, models: &["glm-asr-2512"] },
    AsrServicePreset { id: "stepfun", name: "阶跃星辰", protocol: "openai", base_url: "https://api.stepfun.com/v1", model: "stepaudio-2.5-asr", needs_key: true, chunk_secs: 20.0, models: &["stepaudio-2.5-asr", "step-asr"] },
    AsrServicePreset { id: "local-server", name: "本机识别服务", protocol: "openai", base_url: "http://127.0.0.1:8765/v1", model: "Qwen/Qwen3-ASR-0.6B", needs_key: false, chunk_secs: 60.0, models: &["Qwen/Qwen3-ASR-0.6B", "whisper-1"] },
];

pub const TTS_PRESETS: &[TtsServicePreset] = &[
    TtsServicePreset { id: "system", name: "系统语音", group: "local", protocol: "system", base_url: "", model: "", voice: "", resource: None, needs_key: false },
    TtsServicePreset { id: "local", name: "本地语音", group: "local", protocol: "local", base_url: "", model: "melo", voice: "zf_001", resource: None, needs_key: false },
    TtsServicePreset { id: "doubao", name: "豆包语音", group: "cloud", protocol: "doubao", base_url: "https://openspeech.bytedance.com/api/v3/tts/unidirectional", model: "seed-tts-2.0", voice: "zh_female_vv_uranus_bigtts", resource: Some("seed-tts-2.0"), needs_key: true },
    TtsServicePreset { id: "deepseek", name: "DeepSeek", group: "cloud", protocol: "deepseek", base_url: "https://api.deepseek.com", model: "", voice: "stella", resource: None, needs_key: true },
    TtsServicePreset { id: "mimo", name: "小米 MiMo", group: "cloud", protocol: "mimo", base_url: "https://api.xiaomimimo.com/v1", model: "mimo-v2.5-tts", voice: "mimo_default", resource: None, needs_key: true },
    TtsServicePreset { id: "qwen", name: "通义 Qwen-TTS", group: "cloud", protocol: "qwen", base_url: "https://dashscope.aliyuncs.com/api/v1/services/aigc/multimodal-generation/generation", model: "qwen3-tts-flash", voice: "Cherry", resource: None, needs_key: true },
    TtsServicePreset { id: "openai", name: "OpenAI", group: "cloud", protocol: "openai", base_url: "https://api.openai.com/v1", model: "gpt-4o-mini-tts", voice: "alloy", resource: None, needs_key: true },
    TtsServicePreset { id: "edge", name: "Edge 在线语音", group: "cloud", protocol: "edge", base_url: "", model: "", voice: "zh-CN-YunxiNeural", resource: None, needs_key: false },
    TtsServicePreset { id: "siliconflow", name: "硅基流动", group: "cloud", protocol: "openai", base_url: "https://api.siliconflow.cn/v1", model: "FunAudioLLM/CosyVoice2-0.5B", voice: "anna", resource: None, needs_key: true },
    TtsServicePreset { id: "minimax", name: "MiniMax", group: "cloud", protocol: "minimax", base_url: "https://api.minimaxi.com/v1", model: "speech-02-hd", voice: "male-qn-qingse", resource: None, needs_key: true },
    TtsServicePreset { id: "elevenlabs", name: "ElevenLabs", group: "cloud", protocol: "elevenlabs", base_url: "https://api.elevenlabs.io/v1", model: "eleven_multilingual_v2", voice: "JBFqnCBsd6RMkjVDRZzb", resource: None, needs_key: true },
    TtsServicePreset { id: "custom", name: "其他（OpenAI 兼容）", group: "cloud", protocol: "openai", base_url: "http://127.0.0.1:8880/v1", model: "tts-1", voice: "alloy", resource: None, needs_key: false },
];
// i18n-ignore-end

pub fn defaults_json() -> Value {
    let mut providers = serde_json::Map::new();
    for p in PROVIDER_PRESETS {
        providers.insert(p.id.into(), json!({
            "id": p.id, "name": p.name, "group": p.group, "protocol": p.protocol,
            "baseUrl": p.base_url, "model": p.model, "needsKey": p.needs_key, "models": p.models
        }));
    }
    let mut cloud_asr = serde_json::Map::new();
    for a in ASR_PRESETS {
        cloud_asr.insert(a.id.into(), json!({
            "id": a.id, "name": a.name, "protocol": a.protocol, "baseUrl": a.base_url,
            "model": a.model, "needsKey": a.needs_key, "chunkSecs": a.chunk_secs, "models": a.models
        }));
    }
    let mut tts_services = serde_json::Map::new();
    for t in TTS_PRESETS {
        tts_services.insert(t.id.into(), json!({
            "id": t.id, "name": t.name, "group": t.group, "protocol": t.protocol,
            "baseUrl": t.base_url, "model": t.model, "voice": t.voice,
            "resource": t.resource, "needsKey": t.needs_key
        }));
    }
    let mut m = serde_json::Map::new();
    m.insert("providers".into(), Value::Object(providers));
    m.insert("cloudAsr".into(), Value::Object(cloud_asr));
    m.insert("ttsServices".into(), Value::Object(tts_services));
    let kvs: &[(&str, Value)] = &[
        ("defaultProvider", USER_PROVIDER_ID.into()),
        ("defaultModel", "".into()),
        ("chatProvider", "".into()),
        ("articleProvider", "".into()),
        ("guideProvider", "".into()),
        ("chaptersProvider", "".into()),
        ("translateProvider", "".into()),
        ("imageProvider", "".into()),
        ("imageModel", "".into()),
        ("imageSize", "1:1".into()),
        ("imageCustomBaseUrl", "".into()),
        ("translateMode", "auto".into()),
        ("onboarded", false.into()),
        ("proxy", "".into()),
        ("asrModel", "qwen3-asr".into()),
        ("asrLanguage", "auto".into()),
        ("mirrorFirst", true.into()),
        ("autoTranslate", true.into()),
        ("translateQuality", "fast".into()),
        ("useShowNotes", true.into()),
        ("subtitleMode", "bilingual".into()),
        ("playbackRate", 1.0.into()),
        ("asrEngine", "local".into()),
        ("asrAlign", true.into()),
        ("ttsEngine", "system".into()),
        ("ttsRate", 1.0.into()),
        ("ttsVoice", "zh_female_vv_uranus_bigtts".into()),
        ("ttsResource", "seed-tts-2.0".into()),
        ("chatModel", "".into()),
        ("articleModel", "".into()),
        ("guideModel", "".into()),
        ("chaptersModel", "".into()),
        ("translateModel", "".into()),
        ("cliMaxConcurrency", 3.into()),
        ("aiConfigUpdatedAt", 0.into()),
        ("chatPrompt", "".into()),
        ("chatPromptOn", true.into()),
        ("quickPrompts", Value::Null),
        ("uiLang", "auto".into()),
        ("youtubePromo", true.into()),
        ("translateShowNames", false.into()),
        ("autoUpdate", true.into()),
        ("homeBannerHidden", false.into()),
        ("sideCurated", true.into()),
        ("learnOn", false.into()),
        ("learnLevel", "cet6".into()),
        ("learnMark", true.into()),
        ("learnCard", true.into()),
        ("learnAi", true.into()),
        ("learnSide", true.into()),
        ("learnDaily", 20.into()),
        ("learnRemind", false.into()),
        ("learnSounds", true.into()),
        ("learnPauseCard", false.into()),
        ("learnAsked", false.into()),
    ];
    for (k, v) in kvs {
        m.insert((*k).into(), v.clone());
    }
    // Community sharing / cloud uploads stay off until the user turns them on.
    m.insert("shareTranscripts".into(), false.into());
    m.insert("sync".into(), json!({
        "cloudEnabled": false,
        "cloudUrl": "",
        "icloudEnabled": false,
        "icloudDir": "",
        "webdavEnabled": false,
        "webdavUrl": "",
        "webdavPath": "/SubCast",
        "webdavUsername": "",
        "autoSync": true,
        "syncProgress": true,
        "syncContent": true,
        "syncAiConfig": true,
        "syncApiKeys": false
    }));
    Value::Object(m)
}

fn merge_json(base: &mut Value, overlay: &Value) {
    match (base, overlay) {
        (Value::Object(b), Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(k) {
                    Some(existing) if existing.is_object() && v.is_object() => merge_json(existing, v),
                    _ => { b.insert(k.clone(), v.clone()); }
                }
            }
        }
        (b, o) if !o.is_null() => *b = o.clone(),
        _ => {}
    }
}

pub fn load_effective(ctx: &CoreCtx) -> Result<Value> {
    let mut base = defaults_json();
    let stored = ops::get_settings(ctx)?;
    if !stored.is_null() {
        merge_json(&mut base, &stored);
    }
    Ok(base)
}

pub fn get_path<'a>(val: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cur = val;
    for seg in path.split('.').filter(|s| !s.is_empty()) {
        cur = cur.get(seg)?;
    }
    Some(cur)
}

pub fn set_path(val: &mut Value, path: &str, new_val: Value) -> Result<()> {
    let segs: Vec<&str> = path.split('.').filter(|s| !s.is_empty()).collect();
    if segs.is_empty() {
        return Err(anyhow!("empty setting path")); // i18n-ignore
    }
    let mut cur = val;
    for &seg in &segs[..segs.len() - 1] {
        if !cur.is_object() {
            *cur = json!({});
        }
        let map = cur.as_object_mut().unwrap();
        if !map.contains_key(seg) || !map[seg].is_object() {
            map.insert(seg.to_string(), json!({}));
        }
        cur = map.get_mut(seg).unwrap();
    }
    if !cur.is_object() {
        *cur = json!({});
    }
    cur.as_object_mut().unwrap().insert(segs[segs.len() - 1].to_string(), new_val);
    Ok(())
}

pub fn parse_cli_value(raw: &str) -> Value {
    let trimmed = raw.trim();
    if trimmed == "true" { return Value::Bool(true); }
    if trimmed == "false" { return Value::Bool(false); }
    if trimmed == "null" { return Value::Null; }
    if (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
        || (trimmed.starts_with('"') && trimmed.ends_with('"'))
    {
        if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
            return v;
        }
    }
    if let Ok(i) = trimmed.parse::<i64>() {
        return Value::Number(i.into());
    }
    if let Ok(f) = trimmed.parse::<f64>() {
        if let Some(n) = serde_json::Number::from_f64(f) {
            return Value::Number(n);
        }
    }
    Value::String(raw.to_string())
}

pub fn normalize_model_id(provider_id: &str, base_url: &str, model: &str) -> String {
    let trimmed = model.trim();
    let is_gemini = provider_id == "google-gemini"
        || base_url.to_ascii_lowercase().contains("generativelanguage.googleapis.com");
    if is_gemini {
        trimmed.strip_prefix("models/").unwrap_or(trimmed).to_string()
    } else {
        trimmed.to_string()
    }
}

#[derive(Clone, Debug)]
pub struct ResolvedProvider {
    pub provider: llm::Provider,
    pub group: String,
    pub needs_key: bool,
}

/// Builds the user's OpenAI-compatible provider from `providers.custom` (Base URL and model) with an optional
/// per-task model and reasoning effort. The API key is looked up separately (`llm::get_key("custom")`).
pub fn resolve_user_provider(
    s: &Value,
    model_override: Option<&str>,
    effort_override: Option<&str>,
) -> ResolvedProvider {
    let p = &s["providers"][USER_PROVIDER_ID];
    let base_url = p["baseUrl"].as_str().map(str::trim).unwrap_or("").to_string();
    let model = model_override
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .or_else(|| p["model"].as_str().map(str::trim).filter(|m| !m.is_empty()))
        .or_else(|| s["defaultModel"].as_str().map(str::trim).filter(|m| !m.is_empty()))
        .unwrap_or("")
        .to_string();
    let effort = effort_override
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .or_else(|| p["effort"].as_str().map(str::trim).filter(|e| !e.is_empty()))
        .map(str::to_string);
    ResolvedProvider {
        provider: llm::Provider {
            id: USER_PROVIDER_ID.to_string(),
            protocol: "openai".into(),
            base_url,
            model,
            effort,
        },
        group: "provider".into(),
        needs_key: true,
    }
}

pub fn provider_ready(r: &ResolvedProvider) -> bool {
    r.provider.protocol == "openai"
        && r.provider.id == USER_PROVIDER_ID
        && !r.provider.model.trim().is_empty()
        && !r.provider.base_url.trim().is_empty()
        && llm::get_key(&r.provider.id).is_some_and(|k| !k.trim().is_empty())
}

/// Errors with [`AI_NOT_CONFIGURED`] unless `p` is the user's OpenAI-compatible endpoint with a URL, model and key.
pub fn ensure_user_provider_ready(p: &llm::Provider) -> Result<()> {
    let r = ResolvedProvider { provider: p.clone(), group: "provider".into(), needs_key: true };
    if provider_ready(&r) { Ok(()) } else { Err(anyhow!(AI_NOT_CONFIGURED)) }
}

/// Guards official single-vendor endpoints (ChatGPT/Codex, OpenAI, Anthropic, Google Gemini, DeepSeek)
/// against stale foreign-vendor model IDs left over after switching providers or inheriting global defaults.
/// Open relays / aggregators / local / custom gateways accept any model ID.
pub fn is_model_compatible_with_provider(
    id: &str,
    protocol: &str,
    base_url: &str,
    group: &str,
    model: &str,
) -> bool {
    let m = model.trim().to_ascii_lowercase();
    if m.is_empty() {
        return false;
    }
    if matches!(group, "relay" | "local")
        || matches!(
            id,
            "openrouter" | "siliconflow" | "tokendance" | "opencode-go" | "ollama" | "magpie"
        )
        || id.starts_with("custom")
    {
        return true;
    }
    // Strip optional vendor prefix like "google/gemini-..." when inspecting model family
    let tail = m.rsplit('/').next().unwrap_or(&m);
    let url = base_url.to_ascii_lowercase();

    let is_openai_family = tail.starts_with("gpt-")
        || tail.starts_with("o1")
        || tail.starts_with("o3")
        || tail.starts_with("o4")
        || tail.starts_with("codex")
        || tail.starts_with("chatgpt-");
    let is_claude_family = tail.starts_with("claude-");
    let is_gemini_family = tail.starts_with("gemini-") || tail.starts_with("gemma-");
    let is_deepseek_family = tail.starts_with("deepseek-");
    let is_other_cn_family = tail.starts_with("qwen")
        || tail.starts_with("glm-")
        || tail.starts_with("kimi-")
        || tail.starts_with("moonshot-")
        || tail.starts_with("minimax-")
        || tail.starts_with("doubao-")
        || tail.starts_with("abab");

    if id == "chatgpt" || protocol == "chatgpt-siwc" || id == "cli-codex" {
        return is_openai_family;
    }
    if id == "openai" || url.contains("api.openai.com") {
        return !(is_claude_family || is_gemini_family || is_deepseek_family || is_other_cn_family);
    }
    if id == "anthropic" || protocol == "anthropic" || id == "cli-claude" || url.contains("api.anthropic.com") {
        return !(is_openai_family || is_gemini_family || is_deepseek_family || is_other_cn_family);
    }
    if id == "google-gemini" || id == "cli-gemini" || url.contains("generativelanguage.googleapis.com") {
        return !(is_openai_family || is_claude_family || is_deepseek_family || is_other_cn_family);
    }
    if id == "deepseek" || url.contains("api.deepseek.com") {
        return !(is_openai_family || is_claude_family || is_gemini_family || is_other_cn_family);
    }
    true
}

fn is_lightweight_auxiliary_task(task_provider_key: &str) -> bool {
    matches!(
        task_provider_key,
        "translateProvider" | "bilingualProvider" | "titleProvider" | "chaptersProvider"
    )
}

fn is_heavy_effort(level: &str) -> bool {
    matches!(
        level.trim().to_ascii_lowercase().as_str(),
        "xhigh" | "high" | "max" | "heavy" | "very_high"
    )
}

/// Picks the lightest safe effort ("low" > "medium", never "minimal") when a lightweight
/// auxiliary task inherits or falls back to a provider configured with a heavy reasoning budget.
fn clamp_auxiliary_effort(
    s: &Value,
    provider_id: &str,
    model_id: &str,
    effort: Option<String>,
) -> Option<String> {
    let cur = effort?;
    if !is_heavy_effort(&cur) {
        return Some(cur);
    }
    if let Some(arr) = s["providers"][provider_id]["modelEfforts"][model_id].as_array() {
        let levels: Vec<&str> = arr.iter().filter_map(|v| v.as_str()).collect();
        if let Some(low) = levels.iter().find(|l| l.eq_ignore_ascii_case("low")) {
            return Some((*low).to_string());
        }
        if let Some(med) = levels.iter().find(|l| l.eq_ignore_ascii_case("medium")) {
            return Some((*med).to_string());
        }
    }
    Some("low".to_string())
}

/// Resolves the provider for one task. Every task uses the user's OpenAI-compatible endpoint; only the model
/// (`<task>Model`, else the endpoint's model) and the reasoning effort (`<task>Effort`, else `defaultEffort`)
/// differ per task. `_id_override` is accepted for older callers and ignored.
fn resolve_task_provider(
    s: &Value,
    task_provider_key: &str,
    task_model_key: &str,
    _id_override: Option<&str>,
    model_override: Option<&str>,
) -> Option<ResolvedProvider> {
    let task_model = model_override.map(str::trim).filter(|x| !x.is_empty()).or_else(|| {
        if task_model_key.is_empty() {
            None
        } else {
            s[task_model_key].as_str().map(str::trim).filter(|x| !x.is_empty())
        }
    });
    let task_effort_key = task_provider_key
        .strip_suffix("Provider")
        .map(|prefix| format!("{prefix}Effort"));
    let explicit_task_effort = task_effort_key
        .as_deref()
        .and_then(|k| s[k].as_str().filter(|x| !x.is_empty()));
    let effort = explicit_task_effort.or_else(|| s["defaultEffort"].as_str().filter(|x| !x.is_empty()));
    let clamp_aux = is_lightweight_auxiliary_task(task_provider_key) && explicit_task_effort.is_none();
    let mut resolved = resolve_user_provider(s, task_model, effort);
    if clamp_aux {
        resolved.provider.effort = clamp_auxiliary_effort(
            s,
            &resolved.provider.id,
            &resolved.provider.model,
            resolved.provider.effort.take(),
        );
    }
    Some(resolved)
}

pub fn resolve_default_provider(ctx: &CoreCtx, id_override: Option<&str>, model_override: Option<&str>) -> Result<ResolvedProvider> {
    let s = load_effective(ctx)?;
    resolve_task_provider(&s, "", "", id_override, model_override)
        .ok_or_else(|| anyhow!(crate::settings::AI_NOT_CONFIGURED))
}

pub fn resolve_chat_provider(ctx: &CoreCtx, id_override: Option<&str>, model_override: Option<&str>) -> Result<ResolvedProvider> {
    let s = load_effective(ctx)?;
    resolve_task_provider(&s, "chatProvider", "chatModel", id_override, model_override)
        .ok_or_else(|| anyhow!(crate::settings::AI_NOT_CONFIGURED))
}

pub fn resolve_article_provider(ctx: &CoreCtx, id_override: Option<&str>, model_override: Option<&str>) -> Result<ResolvedProvider> {
    let s = load_effective(ctx)?;
    resolve_task_provider(&s, "articleProvider", "articleModel", id_override, model_override)
        .ok_or_else(|| anyhow!(crate::settings::AI_NOT_CONFIGURED))
}

pub fn resolve_guide_provider(ctx: &CoreCtx, id_override: Option<&str>, model_override: Option<&str>) -> Result<ResolvedProvider> {
    let s = load_effective(ctx)?;
    resolve_task_provider(&s, "guideProvider", "guideModel", id_override, model_override)
        .ok_or_else(|| anyhow!(crate::settings::AI_NOT_CONFIGURED))
}

pub fn resolve_chapters_provider(ctx: &CoreCtx, id_override: Option<&str>, model_override: Option<&str>) -> Result<ResolvedProvider> {
    let s = load_effective(ctx)?;
    resolve_task_provider(&s, "chaptersProvider", "chaptersModel", id_override, model_override)
        .ok_or_else(|| anyhow!(crate::settings::AI_NOT_CONFIGURED))
}

/// The translation provider, or `None` while the user's endpoint is not fully configured.
pub fn resolve_translate_provider(ctx: &CoreCtx, id_override: Option<&str>, model_override: Option<&str>) -> Option<ResolvedProvider> {
    let s = load_effective(ctx).ok()?;
    resolve_task_provider(&s, "translateProvider", "translateModel", id_override, model_override)
        .filter(provider_ready)
}

pub fn resolve_cloud_asr(ctx: &CoreCtx, engine_id: Option<&str>, model_override: Option<&str>) -> Result<Option<cloud::CloudAsr>> {
    let s = load_effective(ctx)?;
    let engine = engine_id
        .filter(|x| !x.is_empty())
        .or_else(|| s["asrEngine"].as_str())
        .unwrap_or("local");
    if engine == "local" {
        return Ok(None);
    }
    let obj = &s["cloudAsr"][engine];
    if !obj.is_object() {
        return Err(anyhow!("未知的云端语音识别服务：{engine}")); // i18n-ignore
    }
    let mut cfg: cloud::CloudAsr = serde_json::from_value(obj.clone())?;
    if let Some(m) = model_override.filter(|m| !m.is_empty()) {
        cfg.model = m.to_string();
    }
    Ok(Some(cfg))
}

pub fn resolve_tts_request(
    ctx: &CoreCtx,
    text: &str,
    engine_override: Option<&str>,
    voice_override: Option<&str>,
    rate_override: Option<f64>,
    model_override: Option<&str>,
) -> Result<speech::TtsRequest> {
    let s = load_effective(ctx)?;
    let engine = engine_override
        .filter(|x| !x.is_empty())
        .or_else(|| s["ttsEngine"].as_str())
        .unwrap_or("system");
    let svc = &s["ttsServices"][engine];
    if !svc.is_object() {
        return Err(anyhow!("未知的朗读引擎：{engine}")); // i18n-ignore
    }
    let protocol = svc["protocol"].as_str().unwrap_or(engine).to_string();
    let voice = voice_override
        .filter(|v| !v.is_empty())
        .or_else(|| svc["voice"].as_str())
        .unwrap_or("")
        .to_string();
    let wanted_rate = rate_override.or_else(|| s["ttsRate"].as_f64()).unwrap_or(1.0);
    let rate = if protocol == "deepseek" { 1.0 } else { wanted_rate };
    Ok(speech::TtsRequest {
        engine: engine.to_string(),
        protocol,
        base_url: svc["baseUrl"].as_str().filter(|x| !x.is_empty()).map(String::from),
        model: model_override
            .filter(|x| !x.is_empty())
            .or_else(|| svc["model"].as_str().filter(|x| !x.is_empty()))
            .map(String::from),
        voice,
        resource: svc["resource"].as_str().filter(|x| !x.is_empty()).map(String::from),
        text: text.to_string(),
        rate: Some(rate),
        needs_key: svc["needsKey"].as_bool(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_and_set_path_preserves_unknown_fields() {
        let mut v = json!({ "proxy": "", "customGuiFlag": { "nested": 42 } });
        set_path(&mut v, "providers.openai.model", Value::String("gpt-5".into())).unwrap();
        assert_eq!(get_path(&v, "providers.openai.model").unwrap(), &json!("gpt-5"));
        assert_eq!(get_path(&v, "customGuiFlag.nested").unwrap(), &json!(42));
    }

    #[test]
    fn only_the_user_openai_compatible_provider_is_offered() {
        assert_eq!(PROVIDER_PRESETS.len(), 1);
        let p = &PROVIDER_PRESETS[0];
        assert_eq!((p.id, p.protocol, p.needs_key), (USER_PROVIDER_ID, "openai", true));
        assert!(p.base_url.is_empty() && p.model.is_empty());
        let defs = defaults_json();
        assert_eq!(defs["defaultProvider"], USER_PROVIDER_ID);
        assert_eq!(defs["shareTranscripts"], false);
        assert_eq!(defs["cliMaxConcurrency"], 3);
        assert_eq!(normalize_model_id("google-gemini", "", "models/gemini-4-neon"), "gemini-4-neon");
    }

    #[test]
    fn legacy_provider_ids_resolve_to_the_user_endpoint() {
        let s = json!({
            "defaultProvider": "cli-codex",
            "chatProvider": "chatgpt",
            "translateProvider": "bilibili",
            "providers": {
                "custom": { "baseUrl": " https://llm.example.invalid/v1 ", "model": "my-model" },
                "chatgpt": { "model": "gpt-6.3-astra" }
            }
        });
        for key in ["", "chatProvider", "translateProvider", "cardsProvider"] {
            let model_key = key.strip_suffix("Provider").map(|p| format!("{p}Model")).unwrap_or_default();
            let r = resolve_task_provider(&s, key, &model_key, Some("anthropic"), None).unwrap();
            assert_eq!(r.provider.id, USER_PROVIDER_ID);
            assert_eq!(r.provider.protocol, "openai");
            assert_eq!(r.provider.base_url, "https://llm.example.invalid/v1");
            assert_eq!(r.provider.model, "my-model");
        }
    }

    #[test]
    fn per_task_model_and_effort_apply_to_the_same_endpoint() {
        let s = json!({
            "defaultEffort": "xhigh",
            "translateModel": "small-model",
            "chatEffort": "high",
            "providers": {
                "custom": {
                    "baseUrl": "https://llm.example.invalid/v1",
                    "model": "big-model",
                    "modelEfforts": { "small-model": ["minimal", "low", "medium", "high"] }
                }
            }
        });
        let tr = resolve_task_provider(&s, "translateProvider", "translateModel", None, None).unwrap();
        assert_eq!(tr.provider.model, "small-model");
        // Lightweight tasks never inherit a heavy reasoning budget.
        assert_eq!(tr.provider.effort.as_deref(), Some("low"));
        let chat = resolve_task_provider(&s, "chatProvider", "chatModel", None, None).unwrap();
        assert_eq!(chat.provider.model, "big-model");
        assert_eq!(chat.provider.effort.as_deref(), Some("high"));
        let over = resolve_task_provider(&s, "chatProvider", "chatModel", None, Some("other")).unwrap();
        assert_eq!(over.provider.model, "other");
    }

    #[test]
    fn endpoint_without_url_model_or_key_is_not_ready() {
        let empty = resolve_user_provider(&json!({}), None, None);
        assert!(!provider_ready(&empty));
        let mut foreign = resolve_user_provider(
            &json!({ "providers": { "custom": { "baseUrl": "https://llm.example.invalid/v1", "model": "m" } } }),
            None,
            None,
        );
        foreign.provider.protocol = "anthropic".into();
        assert!(!provider_ready(&foreign));
    }
}
