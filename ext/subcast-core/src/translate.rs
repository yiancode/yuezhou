//! Line translation through the user's own OpenAI-compatible endpoint (the `translateProvider` task).
//!
//! Upstream routed this layer to free web translators (Microsoft Edge, Google, Yandex, DeepL Free and a
//! relay). Those are gone: every caller that used to fall back to "free machine translation" now reaches the
//! endpoint the user configured, and gets [`settings::AI_NOT_CONFIGURED`] until one is set up.
//!
//! The host installs the core context once at startup ([`install_llm_backend`]); lines are sent in numbered
//! batches (`[0] …`, `[1] …`) and realigned with [`parse_anchored`], falling back to one request per line
//! when a reply loses the markers.
use crate::ctx::{CoreCtx, NoopSink};
use crate::{llm, ops, settings};
use anyhow::{anyhow, Result};
use futures_util::stream::{self, StreamExt};
use parking_lot::RwLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, Weak};

/// Lines per request, and characters per request, sent to the model.
const BATCH_MAX_ITEMS: usize = 40;
const BATCH_MAX_CHARS: usize = 6000;
/// A single line longer than this is cut, so one request never balloons.
const LINE_MAX_CHARS: usize = 6000;
/// Requests in flight at once for one call.
const PARALLEL: usize = 3;

static BACKEND: OnceLock<RwLock<Weak<CoreCtx>>> = OnceLock::new();
static REQ_SEQ: AtomicU64 = AtomicU64::new(0);

/// Lets this module read the translation settings and call the model. The host calls it after opening the
/// core context; until then translation reports that it is not configured.
pub fn install_llm_backend(ctx: &Arc<CoreCtx>) {
    *BACKEND.get_or_init(|| RwLock::new(Weak::new())).write() = Arc::downgrade(ctx);
}

fn backend() -> Option<Arc<CoreCtx>> {
    BACKEND.get().and_then(|w| w.read().upgrade())
}

/// Human name of a target language for the prompt.
fn language_name(tl: &str) -> String {
    match tl.trim().to_ascii_lowercase().as_str() {
        "zh" | "zh-cn" | "zh-hans" => "简体中文".into(),
        "zh-tw" | "zh-hk" | "zh-hant" => "繁體中文".into(),
        "en" | "en-us" | "en-gb" => "English".into(),
        "ja" => "日本語".into(),
        "ko" => "한국어".into(),
        "fr" => "Français".into(),
        "de" => "Deutsch".into(),
        "es" => "Español".into(),
        other => other.to_string(),
    }
}

/// A cheap guess of the source language ("zh-CN" or "en") for callers that used the detector of the old
/// web translators, e.g. to swap the target when the text is already in it.
pub fn guess_lang(text: &str) -> &'static str {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count().max(1);
    let cjk = text
        .chars()
        .filter(|c| ('\u{4E00}'..='\u{9FFF}').contains(c) || ('\u{3400}'..='\u{4DBF}').contains(c))
        .count();
    if cjk * 10 >= letters * 3 { "zh-CN" } else { "en" }
}

/// Groups line indices into requests of at most `max_items` lines and `max_chars` characters.
fn batches(lines: &[String], max_items: usize, max_chars: usize) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    let mut size = 0usize;
    for (i, l) in lines.iter().enumerate() {
        if l.trim().is_empty() {
            continue;
        }
        let n = l.chars().count().min(LINE_MAX_CHARS) + 8;
        if !cur.is_empty() && (cur.len() >= max_items || size + n > max_chars) {
            out.push(std::mem::take(&mut cur));
            size = 0;
        }
        size += n;
        cur.push(i);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn parse_marker_at(bytes: &[u8], i: usize) -> Option<(usize, usize)> {
    let (after_open, full_width) = if bytes[i] == b'[' {
        (i + 1, false)
    } else if bytes[i..].starts_with("【".as_bytes()) {
        (i + "【".len(), true)
    } else {
        return None;
    };
    let mut j = after_open;
    while j < bytes.len() && bytes[j] == b' ' {
        j += 1;
    }
    let d_start = j;
    while j < bytes.len() && bytes[j].is_ascii_digit() {
        j += 1;
    }
    if j == d_start {
        return None;
    }
    let idx: usize = std::str::from_utf8(&bytes[d_start..j]).ok()?.parse().ok()?;
    while j < bytes.len() && bytes[j] == b' ' {
        j += 1;
    }
    let end = if !full_width && bytes.get(j) == Some(&b']') {
        j + 1
    } else if full_width && bytes[j..].starts_with("】".as_bytes()) {
        j + "】".len()
    } else {
        return None;
    };
    Some((idx, end))
}

/// Parses `[0] ... [1] ...` anchored output even if the model merged lines onto one line or wrapped them.
fn parse_anchored(text: &str, count: usize) -> Option<Vec<String>> {
    if count <= 1 {
        return None;
    }
    let bytes = text.as_bytes();
    let mut hits: Vec<(usize, usize, usize)> = Vec::new();
    let mut expected = 0usize;
    let mut i = 0usize;
    while i < bytes.len() && expected < count {
        if let Some((idx, end)) = parse_marker_at(bytes, i) {
            if idx == expected {
                hits.push((idx, i, end));
                expected += 1;
                i = end;
                continue;
            }
        }
        let ch_len = text[i..].chars().next().map_or(1, char::len_utf8);
        i += ch_len;
    }
    if hits.len() != count {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for k in 0..hits.len() {
        let content_start = hits[k].2;
        let content_end = if k + 1 < hits.len() { hits[k + 1].1 } else { text.len() };
        let piece = text[content_start..content_end]
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        out.push(piece);
    }
    Some(out)
}

/// Strips wrappers some models add around a bare translation (code fences, matching quotes).
fn clean_single(raw: &str) -> String {
    let mut t = raw.trim();
    if let Some(rest) = t.strip_prefix("```") {
        let rest = rest.split_once('\n').map_or(rest, |(_, body)| body);
        t = rest.strip_suffix("```").unwrap_or(rest).trim();
    }
    for (open, close) in [("\"", "\""), ("“", "”"), ("「", "」")] {
        if t.len() > open.len() + close.len() && t.starts_with(open) && t.ends_with(close) {
            t = t[open.len()..t.len() - close.len()].trim();
        }
    }
    t.to_string()
}

fn single_prompt(lang: &str) -> String {
    format!(
        "你是专业译者。把用户给出的文本翻译成{lang}，自然流畅、忠实原意。只输出译文本身，不要解释、不要加引号；网址、代码和专有名词按惯例保留。"
    )
}

fn batch_prompt(lang: &str) -> String {
    format!(
        "你是专业译者。用户会给出若干行，每行以 [序号] 开头。把每一行分别翻译成{lang}，逐行输出，并保留原来的 [序号] 标记，行数和序号必须与原文一一对应；不要合并、拆分或省略任何一行，不要输出解释。网址、代码和专有名词按惯例保留。"
    )
}

async fn ask(ctx: &CoreCtx, provider: &llm::Provider, system: &str, user: String, max_tokens: u32) -> Result<String> {
    let rid = format!("translate:{}", REQ_SEQ.fetch_add(1, Ordering::Relaxed));
    ops::llm_chat(
        ctx,
        &rid,
        provider,
        system,
        &[llm::Message { role: "user".into(), content: user }],
        Some(max_tokens),
        Some(false),
        Some(true),
        &NoopSink,
    )
    .await
}

async fn translate_one(ctx: &CoreCtx, provider: &llm::Provider, text: &str, lang: &str) -> Result<String> {
    let text: String = text.chars().take(LINE_MAX_CHARS).collect();
    let budget = (text.chars().count() as u32 * 3).clamp(256, 8000);
    let out = clean_single(&ask(ctx, provider, &single_prompt(lang), text, budget).await?);
    if out.is_empty() {
        return Err(anyhow!("翻译返回为空"));
    }
    Ok(out)
}

async fn translate_group(
    ctx: &CoreCtx,
    provider: &llm::Provider,
    texts: &[String],
    lang: &str,
) -> Result<Vec<String>> {
    if texts.len() == 1 {
        return Ok(vec![translate_one(ctx, provider, &texts[0], lang).await?]);
    }
    let numbered = texts
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let line: String = t.replace('\n', " ").chars().take(LINE_MAX_CHARS).collect();
            format!("[{i}] {line}")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let budget = (numbered.chars().count() as u32 * 3).clamp(512, 16_000);
    let raw = ask(ctx, provider, &batch_prompt(lang), numbered, budget).await?;
    if let Some(parsed) = parse_anchored(&raw, texts.len()) {
        if parsed.iter().all(|s| !s.trim().is_empty()) {
            return Ok(parsed);
        }
    }
    // The reply lost its markers: translate line by line so every result stays aligned.
    let mut out = Vec::with_capacity(texts.len());
    for t in texts {
        out.push(translate_one(ctx, provider, t, lang).await?);
    }
    Ok(out)
}

/// Translates each line into `tl` (e.g. "zh-CN", "en") with the user's endpoint. Blank lines stay blank and
/// the result always has one entry per input line.
pub async fn translate_lines(lines: &[String], tl: &str) -> Result<Vec<String>> {
    if lines.iter().all(|l| l.trim().is_empty()) {
        return Ok(vec![String::new(); lines.len()]);
    }
    let ctx = backend().ok_or_else(|| anyhow!(settings::AI_NOT_CONFIGURED))?;
    let resolved = settings::resolve_translate_provider(&ctx, None, None)
        .ok_or_else(|| anyhow!(settings::AI_NOT_CONFIGURED))?;
    let lang = language_name(tl);
    let groups = batches(lines, BATCH_MAX_ITEMS, BATCH_MAX_CHARS);
    let results: Vec<Result<(Vec<usize>, Vec<String>)>> = stream::iter(groups.into_iter().map(|ids| {
        let ctx = Arc::clone(&ctx);
        let provider = resolved.provider.clone();
        let texts: Vec<String> = ids.iter().map(|&i| lines[i].clone()).collect();
        let lang = lang.clone();
        async move {
            let got = translate_group(&ctx, &provider, &texts, &lang).await?;
            Ok((ids, got))
        }
    }))
    .buffered(PARALLEL)
    .collect()
    .await;
    let mut out = vec![String::new(); lines.len()];
    for r in results {
        let (ids, got) = r?;
        for (i, t) in ids.into_iter().zip(got) {
            out[i] = t;
        }
    }
    Ok(out)
}

/// Translates one text into `tl`, returning `(translation, guessed_source_language)`.
pub async fn translate_single(text: &str, tl: &str) -> Result<(String, String)> {
    let detected = guess_lang(text).to_string();
    let mut v = translate_lines(&[text.to_string()], tl).await?;
    let t = v.pop().unwrap_or_default();
    if t.trim().is_empty() {
        return Err(anyhow!("翻译返回为空"));
    }
    Ok((t.trim().to_string(), detected))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batching_skips_blank_lines_and_respects_limits() {
        let mut lines: Vec<String> = (0..10).map(|i| format!("line number {i}")).collect();
        lines.insert(3, "   ".into());
        let b = batches(&lines, 4, 10_000);
        assert_eq!(b.iter().map(Vec::len).sum::<usize>(), 10);
        assert!(b.iter().all(|g| g.len() <= 4));
        assert!(!b.iter().flatten().any(|&i| i == 3));
        let by_chars = batches(&lines, 100, 40);
        assert!(by_chars.len() > 1);
    }

    #[test]
    fn anchored_parsing_recovers_merged_and_cjk_brackets() {
        let merged = "[0] 第一句\n而且换行了 【 1 】 第二句 [2] 第三句";
        let got = parse_anchored(merged, 3).expect("should parse all 3 anchors");
        assert_eq!(got, vec!["第一句 而且换行了", "第二句", "第三句"]);
        assert!(parse_anchored("[0] only one", 2).is_none());
    }

    #[test]
    fn single_replies_are_unwrapped() {
        assert_eq!(clean_single("  “你好，世界”  "), "你好，世界");
        assert_eq!(clean_single("```\nHello\n```"), "Hello");
        assert_eq!(clean_single("```text\nHello\n```"), "Hello");
        assert_eq!(clean_single("\"a\""), "a");
    }

    #[test]
    fn language_guess_and_names() {
        assert_eq!(guess_lang("这是一个中文句子"), "zh-CN");
        assert_eq!(guess_lang("This is English"), "en");
        assert_eq!(language_name("zh-CN"), "简体中文");
        assert_eq!(language_name("en"), "English");
    }

    #[tokio::test]
    async fn without_a_backend_translation_reports_missing_configuration() {
        // No context installed in this test process: the user is told to configure their endpoint.
        if backend().is_none() {
            let err = translate_lines(&["hello".to_string()], "zh-CN").await.unwrap_err();
            assert_eq!(err.to_string(), settings::AI_NOT_CONFIGURED);
        }
        assert_eq!(translate_lines(&["  ".to_string()], "zh-CN").await.unwrap(), vec![String::new()]);
    }
}
