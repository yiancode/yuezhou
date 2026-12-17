/**
 * [INPUT]: depends on state::SipState, subcast_core::{llm, settings}, reqwest, serde_json
 * [OUTPUT]: exports fetch_provider_models with Gemini native/OpenAI normalization, pagination, deduplication, and newest-first sorting
 * [POS]: Remote LLM catalog discovery module inside ext/sip-native invoked by /settings/fetch-models
 * [PROTOCOL]: Update this header on change, then check GEMINI.md
 */
use crate::state::SipState;
use anyhow::{anyhow, Context, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use subcast_core::{llm, settings};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteModelInfo {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_length: Option<u64>,
    pub is_free: bool,
}

fn is_zero_price(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x == 0.0),
        Some(Value::String(s)) => s.trim().parse::<f64>().is_ok_and(|x| x == 0.0),
        _ => false,
    }
}

fn is_google_gemini(provider_id: &str, base_url: &str) -> bool {
    provider_id == "google-gemini"
        || base_url
            .to_ascii_lowercase()
            .contains("generativelanguage.googleapis.com")
}

fn normalize_catalog_id(raw_id: &str, is_gemini: bool) -> String {
    let trimmed = raw_id.trim();
    if is_gemini {
        trimmed.strip_prefix("models/").unwrap_or(trimmed).to_string()
    } else {
        trimmed.to_string()
    }
}

fn is_gemini_chat_model(id: &str) -> bool {
    let l = id.to_ascii_lowercase();
    const EXCLUDED: [&str; 13] = [
        "embedding",
        "text-embedding",
        "aqa",
        "imagen",
        "veo",
        "lyria",
        "chirp",
        "bison",
        "gecko",
        "tts",
        "native-audio",
        "robotics",
        "computer-use",
    ];
    !EXCLUDED.iter().any(|kw| l.contains(kw))
}

fn parse_gemini_minor(lower: &str, prefix: &str) -> i32 {
    let Some(rest) = lower.strip_prefix(prefix) else {
        return 0;
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<i32>().unwrap_or(0)
}

fn gemini_model_sort_key(id: &str) -> (u8, i32, i32, String) {
    let lower = id.to_ascii_lowercase();
    if lower.starts_with("gemini-4") {
        let family_rank = if lower.starts_with("gemini-4-hydrogen") {
            0
        } else if lower.starts_with("gemini-4-neon") {
            1
        } else if lower.starts_with("gemini-4-carbon") {
            2
        } else if lower.starts_with("gemini-4-argon") {
            3
        } else {
            4
        };
        let exact_rank = if matches!(
            lower.as_str(),
            "gemini-4-hydrogen" | "gemini-4-neon" | "gemini-4-carbon" | "gemini-4-argon"
        ) {
            0
        } else {
            1
        };
        return (0, family_rank, exact_rank, lower);
    }
    if lower.starts_with("gemini-3") {
        let minor = parse_gemini_minor(&lower, "gemini-3.");
        return (1, -minor, 0, lower);
    }
    if lower.starts_with("gemini-2") {
        let minor = parse_gemini_minor(&lower, "gemini-2.");
        return (2, -minor, 0, lower);
    }
    if lower.starts_with("gemma-4") {
        return (3, 0, 0, lower);
    }
    if lower.starts_with("gemma-3") {
        return (3, 1, 0, lower);
    }
    if lower.starts_with("gemma") {
        return (3, 2, 0, lower);
    }
    (4, 0, 0, lower)
}

fn parse_models_payload_into(
    body: &Value,
    is_gemini: bool,
    seen: &mut HashSet<String>,
    out: &mut Vec<RemoteModelInfo>,
) {
    let arr = body
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| body.get("models").and_then(Value::as_array))
        .or_else(|| body.as_array());
    let Some(items) = arr else {
        return;
    };

    for item in items {
        if is_gemini {
            if let Some(methods) = item.get("supportedGenerationMethods").and_then(Value::as_array) {
                let supports_chat = methods
                    .iter()
                    .filter_map(Value::as_str)
                    .any(|m| m == "generateContent");
                if !supports_chat {
                    continue;
                }
            }
        }
        if let Some(vis) = item.get("visibility").and_then(Value::as_str) {
            if vis != "list" {
                continue;
            }
        }
        let raw_id = item
            .get("slug")
            .and_then(Value::as_str)
            .or_else(|| item.get("id").and_then(Value::as_str))
            .or_else(|| item.get("model").and_then(Value::as_str))
            .or_else(|| item.get("name").and_then(Value::as_str))
            .unwrap_or("")
            .trim();
        let norm_id = normalize_catalog_id(raw_id, is_gemini);
        if norm_id.is_empty() {
            continue;
        }
        if is_gemini && !is_gemini_chat_model(&norm_id) {
            continue;
        }
        if !seen.insert(norm_id.clone()) {
            continue;
        }
        let display_name = item
            .get("displayName")
            .and_then(Value::as_str)
            .or_else(|| item.get("display_name").and_then(Value::as_str))
            .or_else(|| item.get("name").and_then(Value::as_str))
            .map(|s| normalize_catalog_id(s, is_gemini))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| norm_id.clone());
        let context_length = item
            .get("context_length")
            .and_then(Value::as_u64)
            .or_else(|| item.get("inputTokenLimit").and_then(Value::as_u64))
            .or_else(|| item.get("top_provider").and_then(|t| t.get("context_length")).and_then(Value::as_u64))
            .or_else(|| item.get("context_window").and_then(Value::as_u64));
        let pricing = item.get("pricing");
        let free_by_price = pricing.is_some_and(|p| {
            is_zero_price(p.get("prompt")) && is_zero_price(p.get("completion"))
        });
        let is_free = norm_id.ends_with(":free") || free_by_price;

        out.push(RemoteModelInfo {
            id: norm_id,
            name: display_name,
            context_length,
            is_free,
        });
    }
}

#[cfg(test)]
fn parse_models_payload(body: &Value) -> Vec<RemoteModelInfo> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    parse_models_payload_into(body, false, &mut seen, &mut out);
    out
}

fn build_models_url(base_url: &str, protocol: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/models") {
        return trimmed.to_string();
    }
    if protocol == "anthropic" {
        if trimmed.ends_with("/v1") {
            return format!("{trimmed}/models");
        }
        return format!("{trimmed}/v1/models");
    }
    format!("{trimmed}/models")
}

async fn request_json(
    http: &reqwest::Client,
    url: &str,
    protocol: &str,
    provider_id: &str,
    api_key: Option<&str>,
) -> Result<Value> {
    let mut req = http
        .get(url)
        .header("Accept", "application/json")
        .timeout(std::time::Duration::from_secs(20));

    if let Some(key) = api_key.map(str::trim).filter(|s| !s.is_empty()) {
        if protocol == "gemini-native" {
            req = req.header("x-goog-api-key", key);
        } else if protocol == "anthropic" {
            req = req
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01");
        } else {
            req = req.header("Authorization", format!("Bearer {key}"));
        }
    } else if protocol == "anthropic" {
        req = req.header("anthropic-version", "2023-06-01");
    }

    if provider_id == "openrouter" || url.contains("openrouter.ai") {
        req = req
            .header("X-Title", crate::brand::APP_NAME);
    }

    let resp = req
        .send()
        .await
        .with_context(|| format!("无法连接模型列表接口：{url}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let preview: String = text.trim().chars().take(180).collect();
        return Err(anyhow!(
            "拉取模型列表失败（HTTP {}）{}",
            status.as_u16(),
            if preview.is_empty() {
                String::new()
            } else {
                format!("：{preview}")
            }
        ));
    }
    serde_json::from_str::<Value>(&text).with_context(|| format!("模型列表返回的不是有效 JSON：{url}"))
}

async fn fetch_paginated_models(
    http: &reqwest::Client,
    base_url: &str,
    protocol: &str,
    provider_id: &str,
    api_key: Option<&str>,
    is_gemini: bool,
) -> Result<Vec<RemoteModelInfo>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut page_token: Option<String> = None;

    for _ in 0..5 {
        let url = match page_token.as_deref() {
            Some(tok) => {
                let sep = if base_url.contains('?') { '&' } else { '?' };
                format!("{base_url}{sep}pageToken={}", urlencoding::encode(tok))
            }
            None => base_url.to_string(),
        };
        let val = request_json(http, &url, protocol, provider_id, api_key).await?;
        parse_models_payload_into(&val, is_gemini, &mut seen, &mut out);
        page_token = val
            .get("nextPageToken")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        if page_token.is_none() {
            break;
        }
    }
    Ok(out)
}

pub async fn fetch_provider_models(
    state: &SipState,
    provider_id: &str,
    base_url_override: Option<&str>,
    api_key_override: Option<&str>,
) -> Result<Value> {
    let preset = settings::PROVIDER_PRESETS.iter().find(|p| p.id == provider_id);
    let subcast = settings::load_effective(&state.subcast).unwrap_or_else(|_| settings::defaults_json());
    let saved = &subcast["providers"][provider_id];

    let base_url = base_url_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| saved["baseUrl"].as_str().map(str::trim).filter(|s| !s.is_empty()))
        .or_else(|| preset.map(|p| p.base_url).filter(|s| !s.is_empty()))
        .ok_or_else(|| anyhow!("请先填写接口地址 (Base URL)"))?;

    let protocol = saved["protocol"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| preset.map(|p| p.protocol))
        .unwrap_or("openai");

    let saved_key = if provider_id == "chatgpt" || protocol == "chatgpt-siwc" {
        Some(subcast_core::oauth::ensure_chatgpt_access_token().await?)
    } else {
        llm::get_key(provider_id)
    };
    let effective_key = api_key_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(saved_key.as_deref());

    let is_gemini = is_google_gemini(provider_id, base_url);
    let primary_url = build_models_url(base_url, protocol);
    let mut source_url = primary_url.clone();

    let mut models = if is_gemini
        && base_url
            .to_ascii_lowercase()
            .contains("generativelanguage.googleapis.com")
    {
        let native_url = "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000";
        match fetch_paginated_models(
            &state.http(),
            native_url,
            "gemini-native",
            provider_id,
            effective_key,
            true,
        )
        .await
        {
            Ok(list) if !list.is_empty() => {
                source_url = native_url.to_string();
                list
            }
            _ => {
                fetch_paginated_models(
                    &state.http(),
                    &primary_url,
                    protocol,
                    provider_id,
                    effective_key,
                    true,
                )
                .await?
            }
        }
    } else {
        match fetch_paginated_models(
            &state.http(),
            &primary_url,
            protocol,
            provider_id,
            effective_key,
            is_gemini,
        )
        .await
        {
            Ok(list) => list,
            Err(primary_err) => {
                // Ollama fallback: /api/tags
                if provider_id == "ollama" {
                    let root = base_url.trim_end_matches('/').trim_end_matches("/v1");
                    let tags_url = format!("{root}/api/tags");
                    source_url = tags_url.clone();
                    fetch_paginated_models(
                        &state.http(),
                        &tags_url,
                        "openai",
                        provider_id,
                        effective_key,
                        false,
                    )
                    .await
                    .map_err(|_| primary_err)?
                } else {
                    return Err(primary_err);
                }
            }
        }
    };

    if is_gemini {
        models.sort_by(|a, b| gemini_model_sort_key(&a.id).cmp(&gemini_model_sort_key(&b.id)));
    } else if provider_id != "openrouter" && !primary_url.contains("openrouter.ai") {
        // For non-OpenRouter OpenAI endpoints, sort alphabetically for clean browsing.
        // OpenRouter already orders newest/featured models first.
        models.sort_by(|a, b| a.id.to_lowercase().cmp(&b.id.to_lowercase()));
    }

    Ok(json!({
        "models": models,
        "count": models.len(),
        "sourceUrl": source_url,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gemini_catalog_strips_prefix_dedups_filters_and_ranks_gemini4_first() {
        let payload = json!({
            "models": [
                { "name": "models/gemini-1.5-pro", "displayName": "Gemini 1.5 Pro", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/gemini-3.5-flash", "displayName": "Gemini 3.5 Flash", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/gemini-4-neon", "displayName": "Gemini 4 Neon", "inputTokenLimit": 1000000, "supportedGenerationMethods": ["generateContent"] },
                { "name": "gemini-4-neon", "displayName": "gemini-4-neon", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/gemini-4-hydrogen", "displayName": "Gemini 4 Hydrogen", "inputTokenLimit": 1000000, "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/text-embedding-004", "displayName": "Text Embedding", "supportedGenerationMethods": ["embedContent"] },
                { "name": "models/imagen-3.0-generate-002", "displayName": "Imagen 3", "supportedGenerationMethods": ["generateContent"] }
            ]
        });
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        parse_models_payload_into(&payload, true, &mut seen, &mut out);
        out.sort_by(|a, b| gemini_model_sort_key(&a.id).cmp(&gemini_model_sort_key(&b.id)));

        let ids: Vec<&str> = out.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["gemini-4-hydrogen", "gemini-4-neon", "gemini-3.5-flash", "gemini-1.5-pro"]);
        assert_eq!(out[0].context_length, Some(1_000_000));

        // Ensure generic OpenAI parsing still works
        let openai_payload = json!({ "data": [{ "id": "gpt-5.6-luna" }] });
        assert_eq!(parse_models_payload(&openai_payload)[0].id, "gpt-5.6-luna");
    }
}
