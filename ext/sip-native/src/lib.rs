/**
 * [INPUT]: card_ai 提供卡片 AI 提炼与容错解析。system_fonts 扫描并缓存本机已安装字体供原生界面与电子书安全加载。study 接入精听。shadow_rpc 接入跟读打分。pdf_export 提供原生 A4 PDF 导出。http_client 提供动态代理客户端。transcript_history 保存上一版。cohere_worker 读取暂停标记。SubCast worker_main 解码音频并执行 Whisper。social_filter 提供非 AI NSFW 与垃圾小号过滤。weibo 提供微博登录校验、长文展开、超话、关注导入、搜索与单条剪藏。zhihu 提供知乎登录校验、懒图/外链归一、答主与专栏混排、关注与专栏导入、全站搜索及单篇剪藏。xiaohongshu 提供小红书 WKWebView 串行限流引擎、15 分钟风控熔断、xsec_token 缓存、博主搜索、主页笔记流与单篇按需水合。depends on nsh_core::prelude::*, router::dispatch
 * [OUTPUT]: 转写子进程在窗口创建前退出。exports SipEngine NSH native module (`request(route, body)`) to TSX
 * [POS]: Crate root of ext/sip-native registered via #[native_module("sip-native")]
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
mod activity_history;
mod ambient_brain;
mod bilibili;
mod book_ai;
mod book_db;
mod book_discovery;
mod book_meta;
mod book_read_along;
mod book_server;
mod book_tools;
mod book_webdav;
pub mod brand;
pub mod credential_vault;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod cohere_worker;
mod cohere;
mod http_client;
mod image_gen;
mod pdf_export;
mod shadow_rpc;
mod video_gen;
mod video_prompt;
mod transcript_history;
mod study;
mod transcription;
mod reading_cache;
mod card_ai;
mod card_art;
mod cards;
mod quote_poster;
mod discovery;
mod english_study;
mod font_assets;
mod hackerbooks;
mod hn;
mod hn_discussion;
mod kindle_sync;
mod knowledge;
mod mcp_server;
mod media;
mod models_catalog;
mod obsidian_db;
mod obsidian_source;
mod query_dsl;
mod readability;
mod recommend_pool;
mod recommender;
mod router;
mod rss_api;
mod rss_db;
mod social;
mod social_filter;
mod stats;
mod weibo;
mod weread_policy;
mod state;
mod system_fonts;
mod walk_translation;
mod web_archive;
mod web_clipper;
mod webdav_client;
mod weread_sync;
mod youtube;
mod wk_cookies;
mod wordpress;
pub mod wordpress_api;
mod zsxq;
pub mod zsxq_api;
mod word_atlas;
mod x_bookmarks;
mod x_client;
mod x_sync_sources;
mod xiaohongshu;
mod zhihu;

use nsh_core::prelude::*;

/// Unified native Rust backend for Sip (细品): RSS, SubCast Video/Podcast, ASR Transcription, and AI Learning.
#[module]
pub struct SipEngine;

#[module]
impl SipEngine {
    /// Dispatches a JSON-RPC request off the UI thread and returns the JSON response string.
    pub async fn request(route: String, body: String) -> Result<String, String> {
        // Errors reach the UI as text: mask anything credential-shaped (URLs with keys, cookies, tokens).
        blocking(move || router::dispatch(&route, &body).map_err(|e| crate::credential_vault::redact(&format!("{e:#}"))))
            .await
            .map_err(|e| e.to_string())?
    }
}

#[native_module("sip-native")]
fn native(registry: &mut Registry) {
    // SubCast 用当前可执行文件隔离解码和 Whisper。子进程不启动 UI。
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("--asr-worker")) {
        let params: Vec<_> = args.map(|v| v.to_string_lossy().into_owned()).collect();
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        if let [audio, model, lang, marker] = params.as_slice() {
            if std::path::Path::new(model).file_name()==Some(std::ffi::OsStr::new(cohere::FILE)) {
                std::process::exit(cohere_worker::main(audio, model, lang, marker));
            }
        }
        std::process::exit(subcast_core::asr::worker_main(&params));
    }
    registry.module::<SipEngine>();
}
