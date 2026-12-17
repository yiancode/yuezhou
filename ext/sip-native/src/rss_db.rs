/**
 * [INPUT]: depends on rusqlite::{Connection, params}, serde, serde_json, chrono
 * [OUTPUT]: 提供 `list_articles_paged` 偏移分页及零 Schema 迁移的 `FTS5 trigram + 零分配 INSTR/LIKE 正文与作者融合召回`（覆盖 1–2 字中文短词、英文缩写与中英混合检索）。支持精选源本地别名/跨模态分组/订阅态覆盖与公众号目录默认收敛、节目自定义名称与批量更新（含事务删除、恢复与批量标已读）、侧栏排序模式与展开记忆（`sidebarSortMode`/`sidebarExpandedFolders`）、任意订阅桶手动排序（`subscription_order`）与拖拽重排（`reorder_feed_folders`）以及订阅入库时间/内容活跃度聚合。支持社交动态与学习统计开关、动态元字段、study_pulse 与 hn_discussions 讨论缓存表。阅读状态和收藏独立保存，保留历史数据表。 保存频道倍速、精读语速。按名称移动现有分组，保留订阅关系。exports RssDb, HnDiscussionRow and core RSS domain models (PersonalFeed, QiaomuSource, RssArticle, SipSettings 含海报与 HN 双轨默认值)
 * [POS]: Local SQLite persistence layer for Sip RSS feeds, Qiaomu cache, read/bookmark state, and typography preferences
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use anyhow::Result;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

pub const FEATURED_WECHAT_IDS: &[&str] = &[
    "wechat-qiaomu",
    "wechat-agentju",
    "wechat-cyberzen",
    "wechat-kazike",
    "wechat-latepost",
    "wechat-xinzhiyuan",
    "wechat-elsewhere",
    "wechat-zangai",
    "wechat-bestblogs-1c3e3571b1627d23ee9c64521a0b0a41d3fe2987",
    "wechat-bestblogs-9645a69180041ff935c458753174fa8bc2061295",
];

pub fn default_qiaomu_subscribed(id: &str, divider: &str) -> bool {
    if divider != "微信公众号" {
        return true;
    }
    FEATURED_WECHAT_IDS.contains(&id)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QiaomuSource {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub original_name: String,
    #[serde(default)]
    pub custom_name: String,
    #[serde(default)]
    pub group_name: String,
    pub category: String,
    pub site_url: Option<String>,
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub subscribed: bool,
    pub divider: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PersonalFeed {
    pub id: String,
    pub title: String,
    pub url: String,
    pub group_name: String,
    pub site_url: Option<String>,
    pub updated_at: i64,
    pub last_error: Option<String>,
    pub unread_count: i64,
    #[serde(default = "default_feed_kind")]
    pub feed_kind: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub handle: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub article_count: i64,
    #[serde(default)]
    pub latest_published_ts: i64,
}

impl Default for PersonalFeed {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            url: String::new(),
            group_name: String::new(),
            site_url: None,
            updated_at: 0,
            last_error: None,
            unread_count: 0,
            feed_kind: default_feed_kind(),
            platform: String::new(),
            handle: String::new(),
            avatar_url: None,
            created_at: 0,
            article_count: 0,
            latest_published_ts: 0,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RssArticle {
    pub id: String,
    pub source_id: String,
    pub source_name: String,
    /// "qiaomu" | "personal" | "obsidian"
    pub origin: String,
    pub title: String,
    pub title_zh: Option<String>,
    pub summary: String,
    pub link: String,
    pub image: Option<String>,
    pub audio_url: Option<String>,
    pub video_url: Option<String>,
    pub published: Option<String>,
    pub published_ts: i64,
    pub content_html: Option<String>,
    pub rewrite_title: Option<String>,
    pub rewrite_body: Option<String>,
    pub translation_md: Option<String>,
    pub is_read: bool,
    pub is_bookmarked: bool,
    pub has_rewrite: bool,
    pub has_translation: bool,
    #[serde(default)]
    pub local_path: Option<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub doc_note: Option<String>,
    #[serde(default)]
    pub triage_status: String,
    #[serde(default)]
    pub reading_minutes: i32,
    #[serde(default)]
    pub highlight_count: i64,
    #[serde(default)]
    pub social_meta_json: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorEvent {
    pub id: i64,
    pub item_id: String,
    pub item_kind: String,
    pub source_id: String,
    pub event_type: String,
    pub value: f64,
    pub meta_text: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HighlightItem {
    pub id: String,
    /// "article" | "media" | "book" | "obsidian" | "web_clip" | "weread"
    pub source_kind: String,
    pub source_id: String,
    pub source_title: String,
    pub source_author: String,
    pub source_url: String,
    pub quote_orig: String,
    pub quote_zh: String,
    pub note: String,
    pub time_label: String,
    pub timestamp_sec: Option<f64>,
    pub created_at: i64,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub anchor_json: String,
    #[serde(default)]
    pub position_order: f64,
    #[serde(default)]
    pub external_id: String,
}

fn default_true() -> bool { true }
fn default_feed_kind() -> String { "rss".to_string() }
fn default_rsshub_base() -> String { "https://rsshub.app".to_string() }
fn default_rss_origin() -> String { "https://rss.qiaomu.ai".to_string() }
fn default_hn_origin() -> String { "https://hn.qiaomu.ai".to_string() }
fn default_hn_source_mode() -> String { "hybrid".to_string() }
fn default_font_family() -> String { "LXGW WenKai".to_string() }
fn default_font_size() -> i32 { 17 }
fn default_line_height() -> f64 { 1.85 }
fn default_max_width() -> i32 { 740 }
fn default_list_density() -> String { "comfortable".to_string() }
fn default_subtitle_mode() -> String { "bilingual".to_string() }
fn default_subtitle_order() -> String { "zh-first".to_string() }
fn default_bilingual_mode() -> String { "bilingual".to_string() }
fn default_bilingual_order() -> String { "orig-first".to_string() }
fn default_bilingual_style() -> String { "subtle".to_string() }
fn default_bilingual_translate_style() -> String { "standard".to_string() }
fn default_english_level() -> String { "off".to_string() }
fn default_media_layout() -> String { "side".to_string() }
fn default_subtitle_font_size() -> i32 { 15 }
fn default_sidebar_width() -> i32 { 226 }
fn default_stream_width() -> i32 { 320 }
fn default_media_panel_width() -> i32 { 420 }
fn default_inspector_width() -> i32 { 330 }
fn default_social_view_mode() -> String { "split".to_string() }
fn default_theme_id() -> String { "frost-amber".to_string() }
fn default_color_mode() -> String { "system".to_string() }
fn default_social_sidebar_view() -> String { "people".to_string() }
fn default_sidebar_sort_mode() -> String { "manual".to_string() }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SipSettings {
    #[serde(default = "default_rss_origin")]
    pub rss_origin: String,
    #[serde(default = "default_font_family")]
    pub font_family: String,
    #[serde(default)]
    pub english_font_family: String,
    #[serde(default)]
    pub english_font_size_offset: i32,
    #[serde(default = "default_font_size")]
    pub font_size: i32,
    #[serde(default = "default_line_height")]
    pub line_height: f64,
    #[serde(default = "default_max_width")]
    pub max_width: i32,
    #[serde(default = "default_true")]
    pub show_images: bool,
    // Customizable Sidebar Sections
    #[serde(default = "default_true")]
    pub show_highlights: bool,
    #[serde(default = "default_true")]
    pub show_vocab: bool,
    #[serde(default = "default_true")]
    pub show_social: bool,
    #[serde(default = "default_true")]
    pub show_stats: bool,
    #[serde(default = "default_social_view_mode")]
    pub social_view_mode: String,
    #[serde(default = "default_rsshub_base")]
    pub rsshub_base_url: String,
    // Customizable Stream List Display
    #[serde(default = "default_list_density")]
    pub list_density: String,
    #[serde(default = "default_true")]
    pub show_thumbnails: bool,
    #[serde(default = "default_true")]
    pub show_summary: bool,
    // Customizable SubCast Media & Bilingual Subtitle Preferences
    #[serde(default = "default_subtitle_mode")]
    pub subtitle_mode: String,
    #[serde(default = "default_subtitle_order")]
    pub subtitle_order: String,
    #[serde(default = "default_media_layout")]
    pub media_layout: String,
    #[serde(default = "default_subtitle_font_size")]
    pub subtitle_font_size: i32,
    #[serde(default = "default_true")]
    pub video_subtitle_overlay: bool,
    // Customizable Resizable Pane Widths
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: i32,
    #[serde(default = "default_stream_width")]
    pub stream_width: i32,
    #[serde(default = "default_media_panel_width")]
    pub media_panel_width: i32,
    #[serde(default = "default_inspector_width")]
    pub inspector_width: i32,
    // First-run onboarding completion flag
    #[serde(default)]
    pub onboarding_completed: bool,
    // AI & Background Auto-Generation Preferences
    #[serde(default)]
    pub auto_generate_cards: bool,
    #[serde(default)]
    pub auto_generate_deep: bool,
    #[serde(default)]
    pub auto_generate_guide: bool,
    // 自动翻译默认关闭（2026-12-17 用户决定）；旧配置缺少该字段时同样视为关闭。
    #[serde(default)]
    pub auto_translate_subtitles: bool,
    #[serde(default)]
    pub auto_translate_titles: bool,
    #[serde(default = "default_true")]
    pub auto_bilingual: bool,
    #[serde(default = "default_bilingual_mode")]
    pub bilingual_default_mode: String,
    #[serde(default = "default_bilingual_order")]
    pub bilingual_order: String,
    #[serde(default = "default_bilingual_style")]
    pub bilingual_style: String,
    #[serde(default = "default_bilingual_translate_style")]
    pub bilingual_translate_style: String,
    #[serde(default = "default_english_level")]
    pub english_level: String,
    #[serde(default = "default_true")]
    pub auto_fetch_subtitles: bool,
    #[serde(default)]
    pub poster_auto_save: bool,
    #[serde(default = "default_true")]
    pub poster_show_logo: bool,
    #[serde(default)]
    pub poster_directory: String,
    #[serde(default)]
    pub clip_folder_path: String,
    #[serde(default)]
    pub poster_ratio: String,
    #[serde(default)]
    pub show_rates: std::collections::BTreeMap<String, f64>,
    #[serde(default)]
    pub read_rate: Option<f64>,
    #[serde(default = "default_theme_id")]
    pub theme_id: String,
    #[serde(default = "default_color_mode")]
    pub color_mode: String,
    #[serde(default = "default_social_sidebar_view")]
    pub social_sidebar_view: String,
    #[serde(default)]
    pub social_original_only: bool,
    #[serde(default)]
    pub muted_social_feed_ids: Vec<String>,
    #[serde(default = "default_true")]
    pub show_x_bookmarks: bool,
    #[serde(default = "default_hn_origin")]
    pub hn_origin: String,
    #[serde(default = "default_hn_source_mode")]
    pub hn_source_mode: String,
    #[serde(default = "default_sidebar_sort_mode")]
    pub sidebar_sort_mode: String,
    #[serde(default)]
    pub sidebar_expanded_folders: Vec<String>,
    #[serde(default)]
    pub sidebar_pinned_keys: Vec<String>,
    #[serde(default)]
    pub ai_memory_markdown: String,
    #[serde(default)]
    pub dismissed_tips: Vec<String>,
}

impl Default for SipSettings {
    fn default() -> Self {
        Self {
            rss_origin: default_rss_origin(),
            font_family: default_font_family(),
            english_font_family: String::new(),
            english_font_size_offset: 0,
            font_size: default_font_size(),
            line_height: default_line_height(),
            max_width: default_max_width(),
            show_images: true,
            show_highlights: true,
            show_vocab: true,
            show_social: true,
            show_stats: true,
            social_view_mode: default_social_view_mode(),
            rsshub_base_url: default_rsshub_base(),
            list_density: default_list_density(),
            show_thumbnails: true,
            show_summary: true,
            subtitle_mode: default_subtitle_mode(),
            subtitle_order: default_subtitle_order(),
            media_layout: default_media_layout(),
            subtitle_font_size: default_subtitle_font_size(),
            video_subtitle_overlay: true,
            sidebar_width: default_sidebar_width(),
            stream_width: default_stream_width(),
            media_panel_width: default_media_panel_width(),
            inspector_width: default_inspector_width(),
            onboarding_completed: false,
            auto_generate_cards: false,
            auto_generate_deep: false,
            auto_generate_guide: false,
            auto_translate_subtitles: false,
            auto_translate_titles: false,
            auto_bilingual: true,
            bilingual_default_mode: default_bilingual_mode(),
            bilingual_order: default_bilingual_order(),
            bilingual_style: default_bilingual_style(),
            bilingual_translate_style: default_bilingual_translate_style(),
            english_level: default_english_level(),
            auto_fetch_subtitles: true,
            poster_auto_save: false,
            poster_show_logo: true,
            poster_directory: String::new(),
            clip_folder_path: String::new(),
            poster_ratio: "3:4".into(),
            show_rates: Default::default(),
            read_rate: None,
            theme_id: default_theme_id(),
            color_mode: default_color_mode(),
            social_sidebar_view: default_social_sidebar_view(),
            social_original_only: false,
            muted_social_feed_ids: Vec::new(),
            show_x_bookmarks: true,
            hn_origin: default_hn_origin(),
            hn_source_mode: default_hn_source_mode(),
            sidebar_sort_mode: default_sidebar_sort_mode(),
            sidebar_expanded_folders: Vec::new(),
            sidebar_pinned_keys: Vec::new(),
            ai_memory_markdown: String::new(),
            dismissed_tips: Vec::new(),
        }
    }
}

#[cfg(test)]
pub fn split_fts_and_short_tokens(q: &str) -> (Option<String>, Vec<String>) {
    let mut fts_tokens: Vec<String> = Vec::new();
    let mut short_tokens: Vec<String> = Vec::new();
    for raw in q.split_whitespace().map(str::trim).filter(|s| !s.is_empty()) {
        if raw.chars().count() >= 3 {
            fts_tokens.push(format!("\"{}\"", raw.replace('"', "\"\"")));
        } else {
            short_tokens.push(raw.to_string());
        }
    }
    let fts_query = if fts_tokens.is_empty() {
        None
    } else {
        Some(fts_tokens.join(" AND "))
    };
    (fts_query, short_tokens)
}

#[cfg(test)]
pub fn build_fts5_trigram_query(q: &str) -> Option<String> {
    let (fts_q, short) = split_fts_and_short_tokens(q);
    if short.is_empty() {
        fts_q
    } else {
        None
    }
}

fn append_article_body_and_meta_fallback(sql: &mut String, bind: &mut Vec<String>, tok: &str) {
    if !tok.is_ascii() {
        sql.push_str(
            "INSTR(COALESCE(a.content_html,''), ?) > 0
             OR INSTR(COALESCE(a.rewrite_title,''), ?) > 0
             OR INSTR(COALESCE(a.rewrite_body,''), ?) > 0
             OR INSTR(COALESCE(a.translation_md,''), ?) > 0
             OR INSTR(COALESCE(NULLIF(qs.custom_name,''), pf.title, os.name, qs.name, ''), ?) > 0
             OR INSTR(COALESCE(am.labels_json,''), ?) > 0
             OR INSTR(COALESCE(am.doc_note,''), ?) > 0",
        );
        for _ in 0..7 {
            bind.push(tok.to_string());
        }
    } else {
        sql.push_str(
            "COALESCE(a.content_html,'') LIKE ?
             OR COALESCE(a.rewrite_title,'') LIKE ?
             OR COALESCE(a.rewrite_body,'') LIKE ?
             OR COALESCE(a.translation_md,'') LIKE ?
             OR COALESCE(NULLIF(qs.custom_name,''), pf.title, os.name, qs.name, '') LIKE ?
             OR COALESCE(am.labels_json,'') LIKE ?
             OR COALESCE(am.doc_note,'') LIKE ?",
        );
        let pat = format!("%{tok}%");
        for _ in 0..7 {
            bind.push(pat.clone());
        }
    }
}
fn append_article_short_token_clause(sql: &mut String, bind: &mut Vec<String>, tok: &str) {
    if !tok.is_ascii() {
        // CJK / non-ASCII short token: zero-allocation INSTR scan across title, summary, source, meta, AND full body columns
        sql.push_str(
            " AND (INSTR(a.title, ?) > 0
                OR INSTR(COALESCE(a.title_zh,''), ?) > 0
                OR INSTR(a.summary, ?) > 0
                OR INSTR(COALESCE(a.content_html,''), ?) > 0
                OR INSTR(COALESCE(a.rewrite_title,''), ?) > 0
                OR INSTR(COALESCE(a.rewrite_body,''), ?) > 0
                OR INSTR(COALESCE(a.translation_md,''), ?) > 0
                OR INSTR(COALESCE(NULLIF(qs.custom_name,''), pf.title, os.name, NULLIF(a.source_name,''), qs.name, ''), ?) > 0
                OR INSTR(COALESCE(am.labels_json,''), ?) > 0
                OR INSTR(COALESCE(am.doc_note,''), ?) > 0)",
        );
        for _ in 0..10 {
            bind.push(tok.to_string());
        }
    } else {
        // ASCII 1-2 char token (e.g. "AI", "Go", "X"): SQLite LIKE is ASCII case-insensitive without LOWER() allocation
        sql.push_str(
            " AND (a.title LIKE ?
                OR COALESCE(a.title_zh,'') LIKE ?
                OR a.summary LIKE ?
                OR COALESCE(a.content_html,'') LIKE ?
                OR COALESCE(a.rewrite_title,'') LIKE ?
                OR COALESCE(a.rewrite_body,'') LIKE ?
                OR COALESCE(a.translation_md,'') LIKE ?
                OR COALESCE(NULLIF(qs.custom_name,''), pf.title, os.name, NULLIF(a.source_name,''), qs.name, '') LIKE ?
                OR COALESCE(am.labels_json,'') LIKE ?
                OR COALESCE(am.doc_note,'') LIKE ?)",
        );
        let pat = format!("%{tok}%");
        for _ in 0..10 {
            bind.push(pat.clone());
        }
    }
}

fn append_highlight_short_token_clause(sql: &mut String, bind: &mut Vec<String>, tok: &str) {
    if !tok.is_ascii() {
        sql.push_str(
            " AND (INSTR(quote_orig, ?) > 0
                OR INSTR(quote_zh, ?) > 0
                OR INSTR(note, ?) > 0
                OR INSTR(source_title, ?) > 0
                OR INSTR(source_author, ?) > 0
                OR INSTR(COALESCE(tags_json,''), ?) > 0)",
        );
        for _ in 0..6 {
            bind.push(tok.to_string());
        }
    } else {
        sql.push_str(
            " AND (quote_orig LIKE ?
                OR quote_zh LIKE ?
                OR note LIKE ?
                OR source_title LIKE ?
                OR source_author LIKE ?
                OR COALESCE(tags_json,'') LIKE ?)",
        );
        let pat = format!("%{tok}%");
        for _ in 0..6 {
            bind.push(pat.clone());
        }
    }
}

pub struct RssDb {
    conn: Connection,
}

impl RssDb {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        conn.pragma_update(None, "cache_size", -32000_i64)?;
        conn.pragma_update(None, "mmap_size", 134_217_728_i64)?;
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS qiaomu_sources (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                category TEXT NOT NULL DEFAULT '',
                site_url TEXT,
                enabled INTEGER NOT NULL DEFAULT 1,
                divider TEXT NOT NULL DEFAULT '博客与资讯',
                updated_at INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS personal_feeds (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                url TEXT NOT NULL UNIQUE,
                group_name TEXT NOT NULL DEFAULT '',
                site_url TEXT,
                updated_at INTEGER NOT NULL DEFAULT 0,
                last_error TEXT
            );
            CREATE TABLE IF NOT EXISTS articles (
                id TEXT PRIMARY KEY,
                source_id TEXT NOT NULL,
                source_name TEXT NOT NULL DEFAULT '',
                origin TEXT NOT NULL,
                title TEXT NOT NULL,
                title_zh TEXT,
                summary TEXT NOT NULL DEFAULT '',
                link TEXT NOT NULL DEFAULT '',
                image TEXT,
                audio_url TEXT,
                video_url TEXT,
                published TEXT,
                published_ts INTEGER NOT NULL DEFAULT 0,
                content_html TEXT,
                rewrite_title TEXT,
                rewrite_body TEXT,
                translation_md TEXT,
                fetched_at INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_articles_origin_ts ON articles(origin, published_ts DESC);
            CREATE INDEX IF NOT EXISTS idx_articles_source_ts ON articles(source_id, published_ts DESC);
            CREATE TABLE IF NOT EXISTS read_state (
                article_id TEXT PRIMARY KEY,
                read_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS bookmarks (
                article_id TEXT PRIMARY KEY,
                saved_at INTEGER NOT NULL,
                note TEXT
            );
            CREATE TABLE IF NOT EXISTS highlights (
                id TEXT PRIMARY KEY,
                source_kind TEXT NOT NULL,
                source_id TEXT NOT NULL DEFAULT '',
                source_title TEXT NOT NULL DEFAULT '',
                source_author TEXT NOT NULL DEFAULT '',
                source_url TEXT NOT NULL DEFAULT '',
                quote_orig TEXT NOT NULL DEFAULT '',
                quote_zh TEXT NOT NULL DEFAULT '',
                note TEXT NOT NULL DEFAULT '',
                time_label TEXT NOT NULL DEFAULT '',
                timestamp_sec REAL,
                created_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_highlights_created ON highlights(created_at DESC);
            CREATE TABLE IF NOT EXISTS kv_settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS known_words (
                lemma TEXT PRIMARY KEY,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS behavior_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                item_id TEXT NOT NULL,
                item_kind TEXT NOT NULL,
                source_id TEXT NOT NULL DEFAULT '',
                event_type TEXT NOT NULL,
                value REAL NOT NULL DEFAULT 1.0,
                meta_text TEXT NOT NULL DEFAULT '',
                created_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_behavior_created ON behavior_events(created_at DESC);
            CREATE INDEX IF NOT EXISTS idx_behavior_source ON behavior_events(source_id, event_type);
            CREATE TABLE IF NOT EXISTS article_meta (
                article_id TEXT PRIMARY KEY,
                local_path TEXT,
                labels_json TEXT NOT NULL DEFAULT '[]',
                doc_note TEXT NOT NULL DEFAULT '',
                triage_status TEXT NOT NULL DEFAULT '',
                reading_minutes INTEGER NOT NULL DEFAULT 0,
                content_hash TEXT NOT NULL DEFAULT '',
                updated_at INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_article_meta_path ON article_meta(local_path);
            CREATE TABLE IF NOT EXISTS obsidian_sources (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                folder_path TEXT NOT NULL UNIQUE,
                vault_root TEXT NOT NULL DEFAULT '',
                recursive INTEGER NOT NULL DEFAULT 1,
                writeback_mode TEXT NOT NULL DEFAULT 'readonly',
                enabled INTEGER NOT NULL DEFAULT 1,
                file_count INTEGER NOT NULL DEFAULT 0,
                last_scan_at INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS study_pulse (
                day TEXT NOT NULL,
                hour INTEGER NOT NULL,
                modality TEXT NOT NULL,
                item_id TEXT NOT NULL,
                source_id TEXT NOT NULL DEFAULT '',
                source_title TEXT NOT NULL DEFAULT '',
                item_title TEXT NOT NULL DEFAULT '',
                seconds REAL NOT NULL DEFAULT 0.0,
                foreign_flag INTEGER NOT NULL DEFAULT 0,
                translated_flag INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (day, hour, modality, item_id)
            );
            CREATE INDEX IF NOT EXISTS idx_study_pulse_day ON study_pulse(day DESC);
            CREATE TABLE IF NOT EXISTS hn_discussions (
                hn_id TEXT PRIMARY KEY,
                story_json TEXT NOT NULL,
                comments_json TEXT NOT NULL,
                translations_json TEXT NOT NULL,
                best_comments_json TEXT NOT NULL,
                article_json TEXT,
                comments_status TEXT NOT NULL DEFAULT 'ready',
                source_mode TEXT NOT NULL DEFAULT 'cloud',
                fetched_at INTEGER NOT NULL
            );
            ",
        )?;
        crate::activity_history::ensure_schema(&conn)?;
        // Smooth backward-compatible column migrations on highlights, personal_feeds, articles
        for ddl in [
            "ALTER TABLE highlights ADD COLUMN color TEXT NOT NULL DEFAULT 'amber'",
            "ALTER TABLE highlights ADD COLUMN tags_json TEXT NOT NULL DEFAULT '[]'",
            "ALTER TABLE highlights ADD COLUMN anchor_json TEXT NOT NULL DEFAULT '{}'",
            "ALTER TABLE personal_feeds ADD COLUMN feed_kind TEXT NOT NULL DEFAULT 'rss'",
            "ALTER TABLE personal_feeds ADD COLUMN platform TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE personal_feeds ADD COLUMN handle TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE personal_feeds ADD COLUMN avatar_url TEXT",
            "ALTER TABLE personal_feeds ADD COLUMN created_at INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE articles ADD COLUMN social_meta_json TEXT",
            "ALTER TABLE highlights ADD COLUMN position_order REAL NOT NULL DEFAULT 0",
            "ALTER TABLE highlights ADD COLUMN external_id TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE highlights ADD COLUMN deleted_at INTEGER",
            "ALTER TABLE qiaomu_sources ADD COLUMN custom_name TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE qiaomu_sources ADD COLUMN group_name TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE qiaomu_sources ADD COLUMN subscribed INTEGER NOT NULL DEFAULT 1",
            "ALTER TABLE obsidian_sources ADD COLUMN group_name TEXT NOT NULL DEFAULT ''",
        ] {
            let _ = conn.execute(ddl, []);
        }
        let _ = conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_highlights_external_id ON highlights(external_id)",
            [],
        );
        let _ = conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_highlights_source_pos ON highlights(source_id, position_order ASC, created_at ASC)",
            [],
        );
        let _ = conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_articles_ts ON articles(published_ts DESC, fetched_at DESC)",
            [],
        );
        let _ = conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_articles_origin_source_ts ON articles(origin, source_id, published_ts DESC)",
            [],
        );
        let _ = conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_highlights_active_kind_source ON highlights(source_kind, source_id) WHERE deleted_at IS NULL",
            [],
        );
        let db = Self { conn };
        let _ = db.migrate_clean_highlight_colors();
        let _ = db.migrate_qiaomu_wechat_opt_in();
        db.ensure_fts5_indexes()?;
        Ok(db)
    }

    pub fn open_readonly(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "query_only", "ON")?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        conn.pragma_update(None, "cache_size", -16000_i64)?;
        conn.pragma_update(None, "mmap_size", 134_217_728_i64)?;
        Ok(Self { conn })
    }

    fn ensure_fts5_indexes(&self) -> Result<()> {
        self.conn.execute_batch(
            "
            CREATE VIRTUAL TABLE IF NOT EXISTS articles_fts USING fts5(
                article_id UNINDEXED,
                title,
                title_zh,
                summary,
                source_name,
                tokenize='trigram'
            );
            CREATE TRIGGER IF NOT EXISTS trg_articles_fts_ai AFTER INSERT ON articles BEGIN
                DELETE FROM articles_fts WHERE article_id = NEW.id;
                INSERT INTO articles_fts(article_id, title, title_zh, summary, source_name)
                VALUES (NEW.id, NEW.title, COALESCE(NEW.title_zh,''), NEW.summary, NEW.source_name);
            END;
            CREATE TRIGGER IF NOT EXISTS trg_articles_fts_au AFTER UPDATE ON articles BEGIN
                DELETE FROM articles_fts WHERE article_id = OLD.id;
                INSERT INTO articles_fts(article_id, title, title_zh, summary, source_name)
                VALUES (NEW.id, NEW.title, COALESCE(NEW.title_zh,''), NEW.summary, NEW.source_name);
            END;
            CREATE TRIGGER IF NOT EXISTS trg_articles_fts_ad AFTER DELETE ON articles BEGIN
                DELETE FROM articles_fts WHERE article_id = OLD.id;
            END;

            CREATE VIRTUAL TABLE IF NOT EXISTS highlights_fts USING fts5(
                highlight_id UNINDEXED,
                quote_orig,
                quote_zh,
                note,
                source_title,
                tags_json,
                tokenize='trigram'
            );
            CREATE TRIGGER IF NOT EXISTS trg_highlights_fts_ai AFTER INSERT ON highlights BEGIN
                DELETE FROM highlights_fts WHERE highlight_id = NEW.id;
                INSERT INTO highlights_fts(highlight_id, quote_orig, quote_zh, note, source_title, tags_json)
                SELECT NEW.id, NEW.quote_orig, COALESCE(NEW.quote_zh,''), COALESCE(NEW.note,''), NEW.source_title, COALESCE(NEW.tags_json,'[]')
                WHERE NEW.deleted_at IS NULL;
            END;
            CREATE TRIGGER IF NOT EXISTS trg_highlights_fts_au AFTER UPDATE ON highlights BEGIN
                DELETE FROM highlights_fts WHERE highlight_id = OLD.id;
                INSERT INTO highlights_fts(highlight_id, quote_orig, quote_zh, note, source_title, tags_json)
                SELECT NEW.id, NEW.quote_orig, COALESCE(NEW.quote_zh,''), COALESCE(NEW.note,''), NEW.source_title, COALESCE(NEW.tags_json,'[]')
                WHERE NEW.deleted_at IS NULL;
            END;
            CREATE TRIGGER IF NOT EXISTS trg_highlights_fts_ad AFTER DELETE ON highlights BEGIN
                DELETE FROM highlights_fts WHERE highlight_id = OLD.id;
            END;
            ",
        )?;
        if self.get_kv("fts5_trigram_v1").as_deref() != Some("1") {
            self.conn.execute_batch(
                "
                BEGIN;
                DELETE FROM articles_fts;
                INSERT INTO articles_fts(article_id, title, title_zh, summary, source_name)
                SELECT id, title, COALESCE(title_zh,''), summary, source_name FROM articles;
                DELETE FROM highlights_fts;
                INSERT INTO highlights_fts(highlight_id, quote_orig, quote_zh, note, source_title, tags_json)
                SELECT id, quote_orig, COALESCE(quote_zh,''), COALESCE(note,''), source_title, COALESCE(tags_json,'[]')
                FROM highlights WHERE deleted_at IS NULL;
                COMMIT;
                ",
            )?;
            self.set_kv("fts5_trigram_v1", "1")?;
        }
        Ok(())
    }

    /// One-time & idempotent opt-in migration: separates curated WeChat directory (`131` opt-in sources)
    /// from the user's sidebar subscriptions by defaulting only `FEATURED_WECHAT_IDS` to `subscribed = 1`,
    /// while leaving all non-WeChat AI curated sources (`博客与资讯`, `Newsletter`, `播客`) subscribed.
    fn migrate_qiaomu_wechat_opt_in(&self) -> Result<()> {
        if self.get_kv("qiaomu_wechat_optin_migrated_v1").as_deref() == Some("1") {
            return Ok(());
        }
        let placeholders = (1..=FEATURED_WECHAT_IDS.len())
            .map(|i| format!("?{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "UPDATE qiaomu_sources SET subscribed = 0
             WHERE divider = '微信公众号' AND id NOT IN ({placeholders})"
        );
        let param_refs: Vec<&dyn rusqlite::ToSql> = FEATURED_WECHAT_IDS
            .iter()
            .map(|id| id as &dyn rusqlite::ToSql)
            .collect();
        self.conn.execute(&sql, param_refs.as_slice())?;
        self.set_kv("qiaomu_wechat_optin_migrated_v1", "1")?;
        Ok(())
    }

    /// One-time & idempotent sanitizer: strips legacy `[color:xxx]` / `[暖黄]` tags out of `highlights.note`,
    /// normalizes `highlights.color` to Sip's canonical 5-color palette (`amber|rose|violet|sky|emerald`),
    /// and removes obsolete bogus duplicate WeRead empty-review rows (`个人书评/想法`).
    fn migrate_clean_highlight_colors(&self) -> Result<()> {
        let _ = self.conn.execute(
            "DELETE FROM highlights
             WHERE external_id LIKE 'weread_rev:%'
               AND (note = '[color:blue] 个人书评/想法' OR note = '个人书评/想法')",
            [],
        );
        let mut stmt = self.conn.prepare(
            "SELECT id, COALESCE(color, 'amber'), COALESCE(note, '')
             FROM highlights
             WHERE note LIKE '[%' OR color NOT IN ('amber','rose','violet','sky','emerald')",
        )?;
        let rows: Vec<(String, String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .filter_map(|r| r.ok())
            .collect();
        for (id, raw_color, raw_note) in rows {
            let (norm_color, clean_note) = clean_highlight_color_and_note(&raw_color, &raw_note);
            if norm_color != raw_color || clean_note != raw_note {
                let _ = self.conn.execute(
                    "UPDATE highlights SET color = ?2, note = ?3 WHERE id = ?1",
                    params![id, norm_color, clean_note],
                );
            }
        }
        Ok(())
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn get_sip_settings(&self) -> SipSettings {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM kv_settings WHERE key = 'sip_settings'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        raw.and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_sip_settings(&self, s: &SipSettings) -> Result<()> {
        let json = serde_json::to_string(s)?;
        self.conn.execute(
            "INSERT INTO kv_settings(key, value) VALUES('sip_settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json],
        )?;
        Ok(())
    }

    pub fn get_kv(&self, key: &str) -> Option<String> {
        self.conn
            .query_row("SELECT value FROM kv_settings WHERE key = ?1", params![key], |r| {
                r.get(0)
            })
            .optional()
            .unwrap_or(None)
    }

    pub fn set_kv(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO kv_settings(key, value) VALUES(?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn delete_kv(&self, key: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM kv_settings WHERE key = ?1", params![key])?;
        Ok(())
    }

    pub fn get_article_chat(&self, article_id: &str) -> Vec<serde_json::Value> {
        let key = format!("article_chat:{article_id}");
        self.get_kv(&key)
            .and_then(|raw| serde_json::from_str::<Vec<serde_json::Value>>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save_article_chat(&self, article_id: &str, turns: &[serde_json::Value]) -> Result<()> {
        let key = format!("article_chat:{article_id}");
        let raw = serde_json::to_string(turns)?;
        self.set_kv(&key, &raw)
    }

    pub fn clear_article_chat(&self, article_id: &str) -> Result<()> {
        let key = format!("article_chat:{article_id}");
        self.delete_kv(&key)
    }

    pub fn upsert_qiaomu_sources(&mut self, sources: &[QiaomuSource]) -> Result<()> {
        let now = chrono::Utc::now().timestamp_millis();
        let tx = self.conn.transaction()?;
        for s in sources {
            let upstream_name = if s.original_name.trim().is_empty() {
                s.name.as_str()
            } else {
                s.original_name.as_str()
            };
            let init_subscribed = default_qiaomu_subscribed(&s.id, &s.divider) as i32;
            tx.execute(
                "INSERT INTO qiaomu_sources(id, name, category, site_url, enabled, divider, updated_at, subscribed)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET
                   name = excluded.name,
                   category = excluded.category,
                   site_url = excluded.site_url,
                   enabled = excluded.enabled,
                   divider = excluded.divider,
                   updated_at = excluded.updated_at",
                params![s.id, upstream_name, s.category, s.site_url, s.enabled as i32, s.divider, now, init_subscribed],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_qiaomu_sources(&self) -> Result<Vec<QiaomuSource>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,
                    COALESCE(NULLIF(custom_name,''), name) AS display_name,
                    name AS original_name,
                    COALESCE(custom_name, '') AS custom_name,
                    COALESCE(group_name, '') AS group_name,
                    category,
                    site_url,
                    enabled,
                    COALESCE(subscribed, 1) AS subscribed,
                    divider
             FROM qiaomu_sources WHERE enabled = 1 ORDER BY divider, display_name",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(QiaomuSource {
                id: r.get(0)?,
                name: r.get(1)?,
                original_name: r.get(2)?,
                custom_name: r.get(3)?,
                group_name: r.get(4)?,
                category: r.get(5)?,
                site_url: r.get(6)?,
                enabled: r.get::<_, i32>(7)? != 0,
                subscribed: r.get::<_, i32>(8)? != 0,
                divider: r.get(9)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn update_qiaomu_source_meta(
        &self,
        id: &str,
        custom_name: Option<&str>,
        group_name: Option<&str>,
        subscribed: Option<bool>,
    ) -> Result<()> {
        if let Some(raw_name) = custom_name {
            let trimmed = raw_name.trim();
            let upstream: Option<String> = self
                .conn
                .query_row(
                    "SELECT name FROM qiaomu_sources WHERE id = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .optional()?;
            let stored = if trimmed.is_empty() || upstream.as_deref().is_some_and(|u| u == trimmed) {
                ""
            } else {
                trimmed
            };
            self.conn.execute(
                "UPDATE qiaomu_sources SET custom_name = ?2 WHERE id = ?1",
                params![id, stored],
            )?;
        }
        if let Some(raw_group) = group_name {
            let trimmed = raw_group.trim();
            self.conn.execute(
                "UPDATE qiaomu_sources SET group_name = ?2 WHERE id = ?1",
                params![id, trimmed],
            )?;
            if !trimmed.is_empty() {
                let _ = self.create_feed_folder(trimmed);
            }
        }
        if let Some(sub) = subscribed {
            self.conn.execute(
                "UPDATE qiaomu_sources SET subscribed = ?2 WHERE id = ?1",
                params![id, sub as i32],
            )?;
        }
        Ok(())
    }

    pub fn batch_update_qiaomu_sources(
        &self,
        ids: &[String],
        group_name: Option<&str>,
        subscribed: Option<bool>,
    ) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let tx = self.conn.unchecked_transaction()?;
        if let Some(raw_group) = group_name {
            let trimmed = raw_group.trim();
            for id in ids {
                tx.execute(
                    "UPDATE qiaomu_sources SET group_name = ?2 WHERE id = ?1",
                    params![id, trimmed],
                )?;
            }
        }
        if let Some(sub) = subscribed {
            for id in ids {
                tx.execute(
                    "UPDATE qiaomu_sources SET subscribed = ?2 WHERE id = ?1",
                    params![id, sub as i32],
                )?;
            }
        }
        tx.commit()?;
        if let Some(raw_group) = group_name {
            let trimmed = raw_group.trim();
            if !trimmed.is_empty() {
                let _ = self.create_feed_folder(trimmed);
            }
        }
        Ok(())
    }

    pub fn batch_update_personal_feeds(
        &self,
        ids: &[String],
        group_name: Option<&str>,
        delete: bool,
    ) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        if delete {
            let tx = self.conn.unchecked_transaction()?;
            for id in ids {
                tx.execute(
                    "DELETE FROM articles WHERE source_id = ?1 AND origin IN ('personal', 'social')
                     AND id NOT IN (SELECT article_id FROM bookmarks)",
                    params![id],
                )?;
                tx.execute("DELETE FROM personal_feeds WHERE id = ?1", params![id])?;
            }
            tx.commit()?;
            return Ok(());
        }
        if let Some(raw_group) = group_name {
            let trimmed = raw_group.trim();
            let tx = self.conn.unchecked_transaction()?;
            for id in ids {
                tx.execute(
                    "UPDATE personal_feeds SET group_name = ?2 WHERE id = ?1",
                    params![id, trimmed],
                )?;
            }
            tx.commit()?;
            if !trimmed.is_empty() {
                let _ = self.create_feed_folder(trimmed);
            }
        }
        Ok(())
    }

    pub fn restore_personal_feeds(&self, feeds: &[PersonalFeed]) -> Result<usize> {
        if feeds.is_empty() {
            return Ok(0);
        }
        let now = chrono::Utc::now().timestamp_millis();
        let tx = self.conn.unchecked_transaction()?;
        let mut restored = 0usize;
        let mut folders_to_create: Vec<String> = Vec::new();
        for feed in feeds {
            if feed.id.trim().is_empty() || feed.url.trim().is_empty() {
                continue;
            }
            let kind = if feed.feed_kind.trim().is_empty() {
                "rss"
            } else {
                feed.feed_kind.as_str()
            };
            let created_at = if feed.created_at > 0 { feed.created_at } else { now };
            tx.execute(
                "INSERT INTO personal_feeds(id, title, url, group_name, site_url, updated_at, last_error, feed_kind, platform, handle, avatar_url, created_at)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                 ON CONFLICT(url) DO UPDATE SET
                   title = excluded.title,
                   group_name = excluded.group_name,
                   site_url = COALESCE(excluded.site_url, personal_feeds.site_url),
                   feed_kind = CASE WHEN excluded.feed_kind != '' THEN excluded.feed_kind ELSE personal_feeds.feed_kind END,
                   platform = CASE WHEN excluded.platform != '' THEN excluded.platform ELSE personal_feeds.platform END,
                   handle = CASE WHEN excluded.handle != '' THEN excluded.handle ELSE personal_feeds.handle END,
                   avatar_url = COALESCE(excluded.avatar_url, personal_feeds.avatar_url),
                   created_at = CASE WHEN personal_feeds.created_at > 0 THEN personal_feeds.created_at ELSE excluded.created_at END",
                params![
                    feed.id,
                    feed.title,
                    feed.url,
                    feed.group_name.trim(),
                    feed.site_url,
                    feed.updated_at,
                    feed.last_error,
                    kind,
                    feed.platform,
                    feed.handle,
                    feed.avatar_url,
                    created_at
                ],
            )?;
            let g = feed.group_name.trim();
            if !g.is_empty() {
                folders_to_create.push(g.to_string());
            }
            restored += 1;
        }
        tx.commit()?;
        for g in folders_to_create {
            let _ = self.create_feed_folder(&g);
        }
        Ok(restored)
    }

    pub fn upsert_personal_feed(&self, feed: &PersonalFeed) -> Result<()> {
        let kind = if feed.feed_kind.trim().is_empty() { "rss" } else { feed.feed_kind.as_str() };
        let created_at = if feed.created_at > 0 {
            feed.created_at
        } else {
            chrono::Utc::now().timestamp_millis()
        };
        self.conn.execute(
            "INSERT INTO personal_feeds(id, title, url, group_name, site_url, updated_at, last_error, feed_kind, platform, handle, avatar_url, created_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(url) DO UPDATE SET
               title = excluded.title,
               group_name = CASE WHEN excluded.group_name != '' THEN excluded.group_name ELSE personal_feeds.group_name END,
               site_url = COALESCE(excluded.site_url, personal_feeds.site_url),
               updated_at = excluded.updated_at,
               last_error = excluded.last_error,
               feed_kind = CASE WHEN excluded.feed_kind != '' THEN excluded.feed_kind ELSE personal_feeds.feed_kind END,
               platform = CASE WHEN excluded.platform != '' THEN excluded.platform ELSE personal_feeds.platform END,
               handle = CASE WHEN excluded.handle != '' THEN excluded.handle ELSE personal_feeds.handle END,
               avatar_url = COALESCE(excluded.avatar_url, personal_feeds.avatar_url),
               created_at = CASE WHEN personal_feeds.created_at > 0 THEN personal_feeds.created_at ELSE excluded.created_at END",
            params![
                feed.id,
                feed.title,
                feed.url,
                feed.group_name,
                feed.site_url,
                feed.updated_at,
                feed.last_error,
                kind,
                feed.platform,
                feed.handle,
                feed.avatar_url,
                created_at
            ],
        )?;
        Ok(())
    }

    pub fn update_personal_feed_meta(&self, id: &str, title: &str, group_name: &str) -> Result<()> {
        let trimmed_title = title.trim();
        let trimmed_group = group_name.trim();
        if trimmed_title.is_empty() {
            self.conn.execute(
                "UPDATE personal_feeds SET group_name = ?2 WHERE id = ?1",
                params![id, trimmed_group],
            )?;
        } else {
            self.conn.execute(
                "UPDATE personal_feeds SET title = ?2, group_name = ?3 WHERE id = ?1",
                params![id, trimmed_title, trimmed_group],
            )?;
        }
        if !trimmed_group.is_empty() {
            let _ = self.create_feed_folder(trimmed_group);
        }
        Ok(())
    }

    pub fn list_feed_folders(&self) -> Vec<String> {
        let mut folders: Vec<String> = self
            .get_kv("feed_folders")
            .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let mut seen: HashSet<String> = folders.iter().cloned().collect();

        for stmt_sql in [
            "SELECT DISTINCT group_name FROM personal_feeds WHERE TRIM(group_name) <> '' ORDER BY group_name",
            "SELECT DISTINCT group_name FROM qiaomu_sources WHERE subscribed = 1 AND TRIM(group_name) <> '' ORDER BY group_name",
            "SELECT DISTINCT group_name FROM obsidian_sources WHERE TRIM(group_name) <> '' ORDER BY group_name",
        ] {
            if let Ok(mut stmt) = self.conn.prepare(stmt_sql) {
                if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
                    for g in rows.flatten() {
                        let t = g.trim().to_string();
                        if !t.is_empty() && seen.insert(t.clone()) {
                            folders.push(t);
                        }
                    }
                }
            }
        }
        for g in self.get_media_show_groups().values() {
            let t = g.trim().to_string();
            if !t.is_empty() && seen.insert(t.clone()) {
                folders.push(t);
            }
        }
        folders
    }

    pub fn move_feed_folder(&self, name: &str, up: bool) -> Result<Vec<String>> {
        let mut folders = self.list_feed_folders();
        let index = folders.iter().position(|f| f == name)
            .ok_or_else(|| anyhow::anyhow!("分组已不存在"))?;
        let target = if up { index.saturating_sub(1) } else { (index + 1).min(folders.len() - 1) };
        folders.swap(index, target);
        self.set_kv("feed_folders", &serde_json::to_string(&folders)?)?;
        Ok(folders)
    }

    pub fn reorder_feed_folders(&self, ordered: &[String]) -> Result<Vec<String>> {
        let current = self.list_feed_folders();
        let current_set: HashSet<&str> = current.iter().map(|s| s.as_str()).collect();
        let mut seen: HashSet<String> = HashSet::new();
        let mut out: Vec<String> = Vec::with_capacity(current.len());
        for name in ordered {
            let trimmed = name.trim();
            if !trimmed.is_empty() && current_set.contains(trimmed) && seen.insert(trimmed.to_string()) {
                out.push(trimmed.to_string());
            }
        }
        for name in current {
            if seen.insert(name.clone()) {
                out.push(name);
            }
        }
        self.set_kv("feed_folders", &serde_json::to_string(&out)?)?;
        Ok(out)
    }

    pub fn get_subscription_order(&self) -> BTreeMap<String, Vec<String>> {
        self.get_kv("subscription_order")
            .and_then(|raw| serde_json::from_str::<BTreeMap<String, Vec<String>>>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn set_subscription_order(
        &self,
        orders: &BTreeMap<String, Vec<String>>,
    ) -> Result<BTreeMap<String, Vec<String>>> {
        let mut clean: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (bucket, keys) in orders {
            let b = bucket.trim();
            if b.is_empty() {
                continue;
            }
            let mut seen = HashSet::new();
            let deduped: Vec<String> = keys
                .iter()
                .map(|k| k.trim().to_string())
                .filter(|k| !k.is_empty() && seen.insert(k.clone()))
                .collect();
            if !deduped.is_empty() {
                clean.insert(b.to_string(), deduped);
            }
        }
        self.set_kv("subscription_order", &serde_json::to_string(&clean)?)?;
        Ok(clean)
    }

    pub fn patch_subscription_order_bucket(
        &self,
        bucket: &str,
        keys: &[String],
    ) -> Result<BTreeMap<String, Vec<String>>> {
        let b = bucket.trim();
        anyhow::ensure!(!b.is_empty(), "排序桶标识不能为空");
        let mut orders = self.get_subscription_order();
        let mut seen = HashSet::new();
        let deduped: Vec<String> = keys
            .iter()
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty() && seen.insert(k.clone()))
            .collect();
        if deduped.is_empty() {
            orders.remove(b);
        } else {
            orders.insert(b.to_string(), deduped);
        }
        self.set_subscription_order(&orders)
    }

    pub fn create_feed_folder(&self, name: &str) -> Result<Vec<String>> {
        let clean = name.trim();
        if clean.is_empty() {
            return Err(anyhow::anyhow!("分组名称不能为空"));
        }
        let mut folders = self.list_feed_folders();
        if !folders.iter().any(|f| f == clean) {
            folders.push(clean.to_string());
        }
        self.set_kv("feed_folders", &serde_json::to_string(&folders)?)?;
        Ok(folders)
    }

    pub fn rename_feed_folder(&self, old_name: &str, new_name: &str) -> Result<Vec<String>> {
        let old = old_name.trim();
        let next = new_name.trim();
        if old.is_empty() || next.is_empty() {
            return Err(anyhow::anyhow!("分组名称不能为空"));
        }
        let mut folders = self.list_feed_folders();
        let mut replaced = false;
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for f in folders.drain(..) {
            let val = if f == old {
                replaced = true;
                next.to_string()
            } else {
                f
            };
            if seen.insert(val.clone()) {
                out.push(val);
            }
        }
        if !replaced && seen.insert(next.to_string()) {
            out.push(next.to_string());
        }
        self.conn.execute(
            "UPDATE personal_feeds SET group_name = ?2 WHERE group_name = ?1",
            params![old, next],
        )?;
        self.conn.execute(
            "UPDATE qiaomu_sources SET group_name = ?2 WHERE group_name = ?1",
            params![old, next],
        )?;
        self.conn.execute(
            "UPDATE obsidian_sources SET group_name = ?2 WHERE group_name = ?1",
            params![old, next],
        )?;
        let mut show_groups = self.get_media_show_groups();
        let mut sg_changed = false;
        for v in show_groups.values_mut() {
            if v == old {
                *v = next.to_string();
                sg_changed = true;
            }
        }
        if sg_changed {
            self.set_kv("media_show_groups", &serde_json::to_string(&show_groups)?)?;
        }
        let mut sub_orders = self.get_subscription_order();
        let old_bucket = format!("folder:{old}");
        let next_bucket = format!("folder:{next}");
        if let Some(old_keys) = sub_orders.remove(&old_bucket) {
            let entry = sub_orders.entry(next_bucket).or_default();
            for k in old_keys {
                if !entry.contains(&k) {
                    entry.push(k);
                }
            }
            let _ = self.set_subscription_order(&sub_orders);
        }
        self.set_kv("feed_folders", &serde_json::to_string(&out)?)?;
        Ok(out)
    }

    pub fn delete_feed_folder(&self, name: &str, delete_feeds: bool) -> Result<Vec<String>> {
        let target = name.trim();
        if target.is_empty() {
            return Ok(self.list_feed_folders());
        }
        if delete_feeds {
            let mut stmt = self
                .conn
                .prepare("SELECT id FROM personal_feeds WHERE group_name = ?1")?;
            let ids: Vec<String> = stmt
                .query_map(params![target], |r| r.get(0))?
                .flatten()
                .collect();
            for fid in ids {
                let _ = self.delete_personal_feed(&fid);
            }
        } else {
            self.conn.execute(
                "UPDATE personal_feeds SET group_name = '' WHERE group_name = ?1",
                params![target],
            )?;
        }
        self.conn.execute(
            "UPDATE qiaomu_sources SET group_name = '' WHERE group_name = ?1",
            params![target],
        )?;
        self.conn.execute(
            "UPDATE obsidian_sources SET group_name = '' WHERE group_name = ?1",
            params![target],
        )?;
        let mut show_groups = self.get_media_show_groups();
        let before_len = show_groups.len();
        show_groups.retain(|_, v| v != target);
        if show_groups.len() != before_len {
            self.set_kv("media_show_groups", &serde_json::to_string(&show_groups)?)?;
        }
        let mut sub_orders = self.get_subscription_order();
        if sub_orders.remove(&format!("folder:{target}")).is_some() {
            let _ = self.set_subscription_order(&sub_orders);
        }
        let folders: Vec<String> = self
            .list_feed_folders()
            .into_iter()
            .filter(|f| f != target)
            .collect();
        self.set_kv("feed_folders", &serde_json::to_string(&folders)?)?;
        Ok(folders)
    }

    pub fn get_media_show_groups(&self) -> BTreeMap<String, String> {
        self.get_kv("media_show_groups")
            .and_then(|raw| serde_json::from_str::<BTreeMap<String, String>>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn set_media_show_group(
        &self,
        show_id: &str,
        group_name: &str,
    ) -> Result<BTreeMap<String, String>> {
        let mut map = self.get_media_show_groups();
        let g = group_name.trim();
        if g.is_empty() {
            map.remove(show_id);
        } else {
            map.insert(show_id.to_string(), g.to_string());
            let _ = self.create_feed_folder(g);
        }
        self.set_kv("media_show_groups", &serde_json::to_string(&map)?)?;
        Ok(map)
    }

    pub fn get_media_show_names(&self) -> BTreeMap<String, String> {
        self.get_kv("media_show_names")
            .and_then(|raw| serde_json::from_str::<BTreeMap<String, String>>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn set_media_show_name(
        &self,
        show_id: &str,
        title: &str,
    ) -> Result<BTreeMap<String, String>> {
        let mut map = self.get_media_show_names();
        let clean = title.trim();
        if clean.is_empty() {
            map.remove(show_id);
        } else {
            map.insert(show_id.to_string(), clean.to_string());
        }
        self.set_kv("media_show_names", &serde_json::to_string(&map)?)?;
        Ok(map)
    }

    pub fn set_personal_feed_error(&self, id: &str, err: Option<&str>) -> Result<()> {
        let now = chrono::Utc::now().timestamp_millis();
        let err = err.map(crate::credential_vault::redact);
        self.conn.execute(
            "UPDATE personal_feeds SET last_error = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, err, now],
        )?;
        Ok(())
    }

    pub fn delete_personal_feed(&self, id: &str) -> Result<()> {
        // Keep bookmarked articles intact; prune non-bookmarked entries of this feed
        self.conn.execute(
            "DELETE FROM articles WHERE source_id = ?1 AND origin IN ('personal', 'social')
             AND id NOT IN (SELECT article_id FROM bookmarks)",
            params![id],
        )?;
        self.conn
            .execute("DELETE FROM personal_feeds WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn list_personal_feeds(&self) -> Result<Vec<PersonalFeed>> {
        let mut stmt = self.conn.prepare(
            "SELECT f.id, f.title, f.url, f.group_name, f.site_url, f.updated_at, f.last_error,
                    COALESCE(s.unread_count, 0) AS unread_count,
                    COALESCE(NULLIF(f.feed_kind,''), 'rss') AS feed_kind,
                    COALESCE(f.platform, '') AS platform,
                    COALESCE(f.handle, '') AS handle,
                    f.avatar_url,
                    COALESCE(NULLIF(f.created_at, 0), f.updated_at, 0) AS created_at,
                    COALESCE(s.article_count, 0) AS article_count,
                    COALESCE(s.latest_ts, 0) AS latest_published_ts
             FROM personal_feeds f
             LEFT JOIN (
               SELECT a.source_id,
                      COUNT(*) AS article_count,
                      COALESCE(MAX(a.published_ts), 0) AS latest_ts,
                      SUM(CASE WHEN r.article_id IS NULL THEN 1 ELSE 0 END) AS unread_count
               FROM articles a
               LEFT JOIN read_state r ON r.article_id = a.id
               WHERE a.origin IN ('personal', 'social')
               GROUP BY a.source_id
             ) s ON s.source_id = f.id
             ORDER BY f.group_name, f.title",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(PersonalFeed {
                id: r.get(0)?,
                title: r.get(1)?,
                url: r.get(2)?,
                group_name: r.get(3)?,
                site_url: r.get(4)?,
                updated_at: r.get(5)?,
                last_error: r.get(6)?,
                unread_count: r.get(7)?,
                feed_kind: r.get(8)?,
                platform: r.get(9)?,
                handle: r.get(10)?,
                avatar_url: r.get(11)?,
                created_at: r.get(12)?,
                article_count: r.get(13)?,
                latest_published_ts: r.get(14)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn get_personal_feed(&self, id: &str) -> Result<Option<PersonalFeed>> {
        let feeds = self.list_personal_feeds()?;
        Ok(feeds.into_iter().find(|f| f.id == id))
    }

    pub fn upsert_articles(&mut self, articles: &[RssArticle]) -> Result<usize> {
        let now = chrono::Utc::now().timestamp_millis();
        let tx = self.conn.transaction()?;
        let mut added = 0usize;
        {
            let mut exists_stmt =
                tx.prepare_cached("SELECT 1 FROM articles WHERE id = ?1 LIMIT 1")?;
            for a in articles {
                let existed = exists_stmt.exists(params![a.id])?;
                tx.execute(
                "INSERT INTO articles(
                    id, source_id, source_name, origin, title, title_zh, summary, link,
                    image, audio_url, video_url, published, published_ts,
                    content_html, rewrite_title, rewrite_body, translation_md, fetched_at,
                    social_meta_json
                 ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)
                 ON CONFLICT(id) DO UPDATE SET
                   source_name = CASE WHEN excluded.source_name != '' THEN excluded.source_name ELSE articles.source_name END,
                   title = CASE
                     WHEN articles.id LIKE 'social:wb:%'
                      AND COALESCE(articles.social_meta_json, '') NOT LIKE '%\"truncated\":true%'
                      AND COALESCE(excluded.social_meta_json, '') LIKE '%\"truncated\":true%'
                      AND length(COALESCE(articles.content_html, '')) > length(COALESCE(excluded.content_html, ''))
                     THEN articles.title
                     ELSE excluded.title
                   END,
                   title_zh = COALESCE(excluded.title_zh, articles.title_zh),
                   summary = CASE
                     WHEN articles.id LIKE 'social:wb:%'
                      AND COALESCE(articles.social_meta_json, '') NOT LIKE '%\"truncated\":true%'
                      AND COALESCE(excluded.social_meta_json, '') LIKE '%\"truncated\":true%'
                      AND length(COALESCE(articles.content_html, '')) > length(COALESCE(excluded.content_html, ''))
                     THEN articles.summary
                     WHEN excluded.summary != '' THEN excluded.summary
                     ELSE articles.summary
                   END,
                   link = CASE WHEN excluded.link != '' THEN excluded.link ELSE articles.link END,
                   image = COALESCE(excluded.image, articles.image),
                   audio_url = COALESCE(excluded.audio_url, articles.audio_url),
                   video_url = COALESCE(excluded.video_url, articles.video_url),
                   published = COALESCE(excluded.published, articles.published),
                   published_ts = CASE WHEN excluded.published_ts > 0 THEN excluded.published_ts ELSE articles.published_ts END,
                   content_html = CASE
                     WHEN articles.id LIKE 'social:wb:%'
                      AND COALESCE(articles.social_meta_json, '') NOT LIKE '%\"truncated\":true%'
                      AND COALESCE(excluded.social_meta_json, '') LIKE '%\"truncated\":true%'
                      AND length(COALESCE(articles.content_html, '')) > length(COALESCE(excluded.content_html, ''))
                     THEN articles.content_html
                     ELSE COALESCE(excluded.content_html, articles.content_html)
                   END,
                   rewrite_title = COALESCE(excluded.rewrite_title, articles.rewrite_title),
                   rewrite_body = COALESCE(excluded.rewrite_body, articles.rewrite_body),
                   translation_md = COALESCE(excluded.translation_md, articles.translation_md),
                   fetched_at = excluded.fetched_at,
                   social_meta_json = CASE
                     WHEN articles.id LIKE 'social:wb:%'
                      AND COALESCE(articles.social_meta_json, '') NOT LIKE '%\"truncated\":true%'
                      AND COALESCE(excluded.social_meta_json, '') LIKE '%\"truncated\":true%'
                      AND length(COALESCE(articles.content_html, '')) > length(COALESCE(excluded.content_html, ''))
                     THEN articles.social_meta_json
                     ELSE COALESCE(excluded.social_meta_json, articles.social_meta_json)
                   END",
                params![
                    a.id,
                    a.source_id,
                    a.source_name,
                    a.origin,
                    a.title,
                    a.title_zh,
                    a.summary,
                    a.link,
                    a.image,
                    a.audio_url,
                    a.video_url,
                    a.published,
                    a.published_ts,
                    a.content_html,
                    a.rewrite_title,
                    a.rewrite_body,
                    a.translation_md,
                    now,
                    a.social_meta_json
                ],
                )?;
                if !existed {
                    added += 1;
                }
            }
        }
        tx.commit()?;
        Ok(added)
    }

    pub fn update_article_versions(
        &self,
        id: &str,
        content_html: Option<&str>,
        rewrite_title: Option<&str>,
        rewrite_body: Option<&str>,
        translation_md: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE articles SET
               content_html = COALESCE(?2, content_html),
               rewrite_title = COALESCE(?3, rewrite_title),
               rewrite_body = COALESCE(?4, rewrite_body),
               translation_md = COALESCE(?5, translation_md)
             WHERE id = ?1",
            params![id, content_html, rewrite_title, rewrite_body, translation_md],
        )?;
        Ok(())
    }

    pub fn list_articles(
        &self,
        origin: Option<&str>,
        source_id: Option<&str>,
        divider: Option<&str>,
        group_name: Option<&str>,
        only_bookmarked: bool,
        only_unread: bool,
        query: Option<&str>,
        limit: i64,
    ) -> Result<Vec<RssArticle>> {
        self.list_articles_paged(
            origin,
            source_id,
            divider,
            group_name,
            only_bookmarked,
            only_unread,
            query,
            limit,
            0,
        )
    }

    pub fn list_articles_paged(
        &self,
        origin: Option<&str>,
        source_id: Option<&str>,
        divider: Option<&str>,
        group_name: Option<&str>,
        only_bookmarked: bool,
        only_unread: bool,
        query: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<RssArticle>> {
        let safe_limit = limit.clamp(1, 501);
        let safe_offset = offset.max(0);
        let parsed = query
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(crate::query_dsl::ParsedQuery::parse);
        let use_dsl = parsed.as_ref().is_some_and(|p| p.has_structured_filters());
        let sql_limit = if use_dsl {
            ((safe_offset + safe_limit) * 4).clamp(200, 4000)
        } else {
            safe_limit
        };
        let mut sql = String::from(
            "SELECT a.id, a.source_id,
                    COALESCE(NULLIF(qs.custom_name,''), NULLIF(pf.title,''), NULLIF(os.name,''), NULLIF(a.source_name,''), qs.name, a.source_id) AS sname,
                    a.origin, a.title, a.title_zh, a.summary, a.link, a.image,
                    a.audio_url, a.video_url, a.published, a.published_ts,
                    a.rewrite_title,
                    (a.rewrite_body IS NOT NULL AND a.rewrite_body != '') AS has_rw,
                    (a.translation_md IS NOT NULL AND a.translation_md != '') AS has_tr,
                    (rs.article_id IS NOT NULL) AS is_read,
                    (bm.article_id IS NOT NULL) AS is_bookmarked,
                    am.local_path,
                    COALESCE(am.labels_json, '[]') AS labels_json,
                    COALESCE(am.doc_note, '') AS doc_note,
                    COALESCE(am.triage_status, '') AS triage_status,
                    COALESCE(am.reading_minutes, 0) AS reading_minutes,
                    0 AS hl_count,
                    a.social_meta_json,
                    CASE WHEN a.origin = 'social' THEN a.content_html ELSE NULL END AS social_html
             FROM articles a
             LEFT JOIN qiaomu_sources qs ON qs.id = a.source_id
             LEFT JOIN personal_feeds pf ON pf.id = a.source_id
             LEFT JOIN obsidian_sources os ON os.id = a.source_id
             LEFT JOIN read_state rs ON rs.article_id = a.id
             LEFT JOIN bookmarks bm ON bm.article_id = a.id
             LEFT JOIN article_meta am ON am.article_id = a.id
             WHERE 1=1",
        );
        let mut bind: Vec<String> = Vec::new();
        let has_explicit_source = source_id.is_some_and(|s| !s.is_empty());
        if let Some(o) = origin.filter(|s| !s.is_empty()) {
            if o == "all" {
                sql.push_str(
                    " AND a.origin IN ('qiaomu', 'personal', 'social', 'obsidian') AND (a.origin != 'qiaomu' OR qs.id IS NULL OR qs.subscribed = 1)",
                );
            } else if o == "article" {
                sql.push_str(
                    " AND a.origin IN ('qiaomu', 'personal', 'obsidian') AND (a.origin != 'qiaomu' OR qs.id IS NULL OR qs.subscribed = 1)",
                );
            } else {
                sql.push_str(" AND a.origin = ?");
                bind.push(o.to_string());
                if o == "qiaomu" && !has_explicit_source {
                    sql.push_str(" AND (qs.id IS NULL OR qs.subscribed = 1)");
                }
            }
        }
        if let Some(sid) = source_id.filter(|s| !s.is_empty()) {
            sql.push_str(" AND a.source_id = ?");
            bind.push(sid.to_string());
        }
        if let Some(div) = divider.filter(|s| !s.is_empty()) {
            sql.push_str(" AND qs.divider = ?");
            bind.push(div.to_string());
        }
        if let Some(grp) = group_name.filter(|s| !s.is_empty()) {
            sql.push_str(" AND (pf.group_name = ? OR (qs.group_name = ? AND qs.subscribed = 1) OR os.group_name = ?)");
            bind.push(grp.to_string());
            bind.push(grp.to_string());
            bind.push(grp.to_string());
        }
        if only_bookmarked {
            sql.push_str(" AND bm.article_id IS NOT NULL");
        }
        if only_unread {
            sql.push_str(" AND rs.article_id IS NULL");
        }
        if !use_dsl {
            if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
                for raw in q.split_whitespace().map(str::trim).filter(|s| !s.is_empty()) {
                    if raw.chars().count() >= 3 {
                        let fts_tok = format!("\"{}\"", raw.replace('"', "\"\""));
                        sql.push_str(
                            " AND (a.id IN (SELECT article_id FROM articles_fts WHERE articles_fts MATCH ?) OR ",
                        );
                        bind.push(fts_tok);
                        append_article_body_and_meta_fallback(&mut sql, &mut bind, raw);
                        sql.push(')');
                    } else {
                        append_article_short_token_clause(&mut sql, &mut bind, raw);
                    }
                }
            }
        }
        if use_dsl || safe_offset == 0 {
            sql.push_str(&format!(
                " ORDER BY a.published_ts DESC, a.fetched_at DESC LIMIT {}",
                sql_limit
            ));
        } else {
            sql.push_str(&format!(
                " ORDER BY a.published_ts DESC, a.fetched_at DESC LIMIT {} OFFSET {}",
                sql_limit, safe_offset
            ));
        }
        let mut stmt = self.conn.prepare(&sql)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            bind.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
        let rows = stmt.query_map(params_refs.as_slice(), |r| {
            let labels_raw: String = r.get(19)?;
            let labels = serde_json::from_str::<Vec<String>>(&labels_raw).unwrap_or_default();
            let note_raw: String = r.get(20)?;
            let art = RssArticle {
                id: r.get(0)?,
                source_id: r.get(1)?,
                source_name: r.get(2)?,
                origin: r.get(3)?,
                title: r.get(4)?,
                title_zh: r.get(5)?,
                summary: r.get(6)?,
                link: r.get(7)?,
                image: r.get(8)?,
                audio_url: r.get(9)?,
                video_url: r.get(10)?,
                published: r.get(11)?,
                published_ts: r.get(12)?,
                content_html: r.get(25)?,
                rewrite_title: r.get(13)?,
                rewrite_body: None,
                translation_md: None,
                has_rewrite: r.get::<_, i32>(14)? != 0,
                has_translation: r.get::<_, i32>(15)? != 0,
                is_read: r.get::<_, i32>(16)? != 0,
                is_bookmarked: r.get::<_, i32>(17)? != 0,
                local_path: r.get(18)?,
                labels,
                doc_note: if note_raw.is_empty() { None } else { Some(note_raw) },
                triage_status: r.get(21)?,
                reading_minutes: r.get(22)?,
                highlight_count: r.get(23)?,
                social_meta_json: r.get(24)?,
            };
            Ok(art)
        })?;
        let mut items: Vec<RssArticle> = Vec::new();
        let mut skipped_dsl = 0_i64;
        for art in rows.flatten() {
            if let Some(ref pq) = parsed {
                if use_dsl && !pq.matches_article(&art) {
                    continue;
                }
            }
            if use_dsl && skipped_dsl < safe_offset {
                skipped_dsl += 1;
                continue;
            }
            items.push(art);
            if items.len() >= safe_limit as usize {
                break;
            }
        }
        if !items.is_empty() {
            let placeholders = (1..=items.len())
                .map(|i| format!("?{i}"))
                .collect::<Vec<_>>()
                .join(",");
            let hl_sql = format!(
                "SELECT source_id, COUNT(*) FROM highlights WHERE deleted_at IS NULL AND source_id IN ({placeholders}) GROUP BY source_id"
            );
            let mut hl_stmt = self.conn.prepare(&hl_sql)?;
            let id_refs: Vec<&dyn rusqlite::ToSql> = items
                .iter()
                .map(|a| &a.id as &dyn rusqlite::ToSql)
                .collect();
            let counts: HashMap<String, i64> = hl_stmt
                .query_map(id_refs.as_slice(), |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
                .flatten()
                .collect();
            for item in &mut items {
                item.highlight_count = counts.get(&item.id).copied().unwrap_or(0);
            }
        }
        Ok(items)
    }

    pub fn get_article(&self, id: &str) -> Result<Option<RssArticle>> {
        let mut res = self.conn
            .query_row(
                "SELECT a.id, a.source_id,
                        COALESCE(NULLIF(qs.custom_name,''), NULLIF(pf.title,''), NULLIF(os.name,''), NULLIF(a.source_name,''), qs.name, a.source_id) AS sname,
                        a.origin, a.title, a.title_zh, a.summary, a.link, a.image,
                        a.audio_url, a.video_url, a.published, a.published_ts,
                        a.content_html, a.rewrite_title, a.rewrite_body, a.translation_md,
                        (rs.article_id IS NOT NULL) AS is_read,
                        (bm.article_id IS NOT NULL) AS is_bookmarked,
                        am.local_path,
                        COALESCE(am.labels_json, '[]') AS labels_json,
                        COALESCE(am.doc_note, '') AS doc_note,
                        COALESCE(am.triage_status, '') AS triage_status,
                        COALESCE(am.reading_minutes, 0) AS reading_minutes,
                        (SELECT COUNT(*) FROM highlights h WHERE h.source_id = a.id AND h.deleted_at IS NULL) AS hl_count,
                        a.social_meta_json
                 FROM articles a
                 LEFT JOIN qiaomu_sources qs ON qs.id = a.source_id
                 LEFT JOIN personal_feeds pf ON pf.id = a.source_id
                 LEFT JOIN obsidian_sources os ON os.id = a.source_id
                 LEFT JOIN read_state rs ON rs.article_id = a.id
                 LEFT JOIN bookmarks bm ON bm.article_id = a.id
                 LEFT JOIN article_meta am ON am.article_id = a.id
                 WHERE a.id = ?1",
                params![id],
                |r| {
                    let rw: Option<String> = r.get(15)?;
                    let tr: Option<String> = r.get(16)?;
                    let labels_raw: String = r.get(20)?;
                    let labels = serde_json::from_str::<Vec<String>>(&labels_raw).unwrap_or_default();
                    let note_raw: String = r.get(21)?;
                    Ok(RssArticle {
                        id: r.get(0)?,
                        source_id: r.get(1)?,
                        source_name: r.get(2)?,
                        origin: r.get(3)?,
                        title: r.get(4)?,
                        title_zh: r.get(5)?,
                        summary: r.get(6)?,
                        link: r.get(7)?,
                        image: r.get(8)?,
                        audio_url: r.get(9)?,
                        video_url: r.get(10)?,
                        published: r.get(11)?,
                        published_ts: r.get(12)?,
                        content_html: r.get(13)?,
                        rewrite_title: r.get(14)?,
                        has_rewrite: rw.as_deref().is_some_and(|s| !s.is_empty()),
                        has_translation: tr.as_deref().is_some_and(|s| !s.is_empty()),
                        rewrite_body: rw,
                        translation_md: tr,
                        is_read: r.get::<_, i32>(17)? != 0,
                        is_bookmarked: r.get::<_, i32>(18)? != 0,
                        local_path: r.get(19)?,
                        labels,
                        doc_note: if note_raw.is_empty() { None } else { Some(note_raw) },
                        triage_status: r.get(22)?,
                        reading_minutes: r.get(23)?,
                        highlight_count: r.get(24)?,
                        social_meta_json: r.get(25)?,
                    })
                },
            )
            .optional()?;
        if let Some(ref mut art) = res {
            crate::x_bookmarks::hydrate_x_bookmark_article(&self.conn, art);
        }
        Ok(res)
    }

    pub fn set_read(&self, id: &str, read: bool) -> Result<()> {
        if read {
            let now = chrono::Utc::now().timestamp_millis();
            self.conn.execute(
                "INSERT OR REPLACE INTO read_state(article_id, read_at) VALUES(?1, ?2)",
                params![id, now],
            )?;
        } else {
            self.conn
                .execute("DELETE FROM read_state WHERE article_id = ?1", params![id])?;
        }
        Ok(())
    }

    pub fn set_bookmark(&self, id: &str, bookmarked: bool) -> Result<()> {
        if bookmarked {
            let now = chrono::Utc::now().timestamp_millis();
            self.conn.execute(
                "INSERT OR REPLACE INTO bookmarks(article_id, saved_at) VALUES(?1, ?2)",
                params![id, now],
            )?;
        } else {
            self.conn
                .execute("DELETE FROM bookmarks WHERE article_id = ?1", params![id])?;
        }
        Ok(())
    }

    pub fn insert_highlight(&self, h: &HighlightItem) -> Result<()> {
        let (color, clean_note) = clean_highlight_color_and_note(&h.color, &h.note);
        let tags_json = serde_json::to_string(&h.tags).unwrap_or_else(|_| "[]".to_string());
        let anchor_json = if h.anchor_json.is_empty() { "{}" } else { h.anchor_json.as_str() };
        self.conn.execute(
            "INSERT OR REPLACE INTO highlights(
                id, source_kind, source_id, source_title, source_author, source_url,
                quote_orig, quote_zh, note, time_label, timestamp_sec, created_at,
                color, tags_json, anchor_json, position_order, external_id, deleted_at
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,NULL)",
            params![
                h.id,
                h.source_kind,
                h.source_id,
                h.source_title,
                h.source_author,
                h.source_url,
                h.quote_orig,
                h.quote_zh,
                clean_note,
                h.time_label,
                h.timestamp_sec,
                h.created_at,
                color,
                tags_json,
                anchor_json,
                h.position_order,
                h.external_id
            ],
        )?;
        Ok(())
    }

    pub fn list_highlights(
        &self,
        kind: Option<&str>,
        query: Option<&str>,
    ) -> Result<Vec<HighlightItem>> {
        let parsed = query
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(crate::query_dsl::ParsedQuery::parse);
        let use_dsl = parsed.as_ref().is_some_and(|p| p.has_structured_filters());
        let mut sql = String::from(
            "SELECT id, source_kind, source_id, source_title, source_author, source_url,
                    quote_orig, quote_zh, note, time_label, timestamp_sec, created_at,
                    COALESCE(color, 'amber'), COALESCE(tags_json, '[]'),
                    COALESCE(anchor_json, '{}'), COALESCE(position_order, 0), COALESCE(external_id, '')
             FROM highlights WHERE deleted_at IS NULL",
        );
        let mut bind: Vec<String> = Vec::new();
        if let Some(k) = kind.filter(|s| !s.is_empty() && *s != "all") {
            sql.push_str(" AND source_kind = ?");
            bind.push(k.to_string());
        }
        if !use_dsl {
            if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
                for raw in q.split_whitespace().map(str::trim).filter(|s| !s.is_empty()) {
                    if raw.chars().count() >= 3 {
                        let fts_tok = format!("\"{}\"", raw.replace('"', "\"\""));
                        sql.push_str(
                            " AND (id IN (SELECT highlight_id FROM highlights_fts WHERE highlights_fts MATCH ?) OR source_author LIKE ?)",
                        );
                        bind.push(fts_tok);
                        bind.push(format!("%{raw}%"));
                    } else {
                        append_highlight_short_token_clause(&mut sql, &mut bind, raw);
                    }
                }
            }
        }
        sql.push_str(" ORDER BY created_at DESC LIMIT 500");
        let mut stmt = self.conn.prepare(&sql)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            bind.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
        let rows = stmt.query_map(params_refs.as_slice(), |r| {
            let tags_raw: String = r.get(13)?;
            let tags = serde_json::from_str::<Vec<String>>(&tags_raw).unwrap_or_default();
            Ok(HighlightItem {
                id: r.get(0)?,
                source_kind: r.get(1)?,
                source_id: r.get(2)?,
                source_title: r.get(3)?,
                source_author: r.get(4)?,
                source_url: r.get(5)?,
                quote_orig: r.get(6)?,
                quote_zh: r.get(7)?,
                note: r.get(8)?,
                time_label: r.get(9)?,
                timestamp_sec: r.get(10)?,
                created_at: r.get(11)?,
                color: r.get(12)?,
                tags,
                anchor_json: r.get(14)?,
                position_order: r.get(15)?,
                external_id: r.get(16)?,
            })
        })?;
        let mut items: Vec<HighlightItem> = Vec::new();
        for h in rows.flatten() {
            if let Some(ref pq) = parsed {
                if use_dsl && !pq.matches_highlight(&h) {
                    continue;
                }
            }
            items.push(h);
        }
        Ok(items)
    }

    pub fn count_highlights_by_kind(&self, source_kind: &str) -> Result<HashMap<String, i64>> {
        let mut stmt = self.conn.prepare(
            "SELECT source_id, COUNT(*) FROM highlights WHERE source_kind = ?1 AND deleted_at IS NULL GROUP BY source_id",
        )?;
        let map = stmt
            .query_map(params![source_kind], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })?
            .flatten()
            .collect();
        Ok(map)
    }

    pub fn list_highlights_limit(&self, limit: i64) -> Result<Vec<HighlightItem>> {
        let cap = limit.clamp(1, 1000);
        let mut stmt = self.conn.prepare(
            "SELECT id, source_kind, source_id, source_title, source_author, source_url,
                    quote_orig, quote_zh, note, time_label, timestamp_sec, created_at,
                    COALESCE(color, 'amber'), COALESCE(tags_json, '[]'),
                    COALESCE(anchor_json, '{}'), COALESCE(position_order, 0), COALESCE(external_id, '')
             FROM highlights WHERE deleted_at IS NULL
             ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![cap], |r| {
            let tags_raw: String = r.get(13)?;
            let tags = serde_json::from_str::<Vec<String>>(&tags_raw).unwrap_or_default();
            Ok(HighlightItem {
                id: r.get(0)?,
                source_kind: r.get(1)?,
                source_id: r.get(2)?,
                source_title: r.get(3)?,
                source_author: r.get(4)?,
                source_url: r.get(5)?,
                quote_orig: r.get(6)?,
                quote_zh: r.get(7)?,
                note: r.get(8)?,
                time_label: r.get(9)?,
                timestamp_sec: r.get(10)?,
                created_at: r.get(11)?,
                color: r.get(12)?,
                tags,
                anchor_json: r.get(14)?,
                position_order: r.get(15)?,
                external_id: r.get(16)?,
            })
        })?;
        Ok(rows.flatten().collect())
    }

    pub fn fts_recall_highlights_by_terms(
        &self,
        terms: &[String],
        limit: i64,
    ) -> Result<Vec<HighlightItem>> {
        let mut or_parts: Vec<String> = Vec::new();
        for t in terms {
            let clean = t.trim();
            if clean.chars().count() >= 3 {
                or_parts.push(format!("\"{}\"", clean.replace('"', "\"\"")));
            }
            if or_parts.len() >= 10 {
                break;
            }
        }
        if or_parts.is_empty() {
            return self.list_highlights_limit(limit);
        }
        let fts_expr = or_parts.join(" OR ");
        let cap = limit.clamp(1, 500);
        let mut stmt = self.conn.prepare(
            "SELECT h.id, h.source_kind, h.source_id, h.source_title, h.source_author, h.source_url,
                    h.quote_orig, h.quote_zh, h.note, h.time_label, h.timestamp_sec, h.created_at,
                    COALESCE(h.color, 'amber'), COALESCE(h.tags_json, '[]'),
                    COALESCE(h.anchor_json, '{}'), COALESCE(h.position_order, 0), COALESCE(h.external_id, '')
             FROM highlights h
             JOIN highlights_fts f ON f.highlight_id = h.id
             WHERE highlights_fts MATCH ?1 AND h.deleted_at IS NULL
             ORDER BY bm25(highlights_fts), h.created_at DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![fts_expr, cap], |r| {
            let tags_raw: String = r.get(13)?;
            let tags = serde_json::from_str::<Vec<String>>(&tags_raw).unwrap_or_default();
            Ok(HighlightItem {
                id: r.get(0)?,
                source_kind: r.get(1)?,
                source_id: r.get(2)?,
                source_title: r.get(3)?,
                source_author: r.get(4)?,
                source_url: r.get(5)?,
                quote_orig: r.get(6)?,
                quote_zh: r.get(7)?,
                note: r.get(8)?,
                time_label: r.get(9)?,
                timestamp_sec: r.get(10)?,
                created_at: r.get(11)?,
                color: r.get(12)?,
                tags,
                anchor_json: r.get(14)?,
                position_order: r.get(15)?,
                external_id: r.get(16)?,
            })
        })?;
        Ok(rows.flatten().collect())
    }

    pub fn get_highlight(&self, id: &str) -> Result<Option<HighlightItem>> {
        self.conn
            .query_row(
                "SELECT id, source_kind, source_id, source_title, source_author, source_url,
                        quote_orig, quote_zh, note, time_label, timestamp_sec, created_at,
                        COALESCE(color, 'amber'), COALESCE(tags_json, '[]'),
                        COALESCE(anchor_json, '{}'), COALESCE(position_order, 0), COALESCE(external_id, '')
                 FROM highlights WHERE id = ?1 AND deleted_at IS NULL",
                params![id],
                |r| {
                    let tags_raw: String = r.get(13)?;
                    let tags = serde_json::from_str::<Vec<String>>(&tags_raw).unwrap_or_default();
                    Ok(HighlightItem {
                        id: r.get(0)?,
                        source_kind: r.get(1)?,
                        source_id: r.get(2)?,
                        source_title: r.get(3)?,
                        source_author: r.get(4)?,
                        source_url: r.get(5)?,
                        quote_orig: r.get(6)?,
                        quote_zh: r.get(7)?,
                        note: r.get(8)?,
                        time_label: r.get(9)?,
                        timestamp_sec: r.get(10)?,
                        created_at: r.get(11)?,
                        color: r.get(12)?,
                        tags,
                        anchor_json: r.get(14)?,
                        position_order: r.get(15)?,
                        external_id: r.get(16)?,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn update_highlight_note(&self, id: &str, note: &str) -> Result<()> {
        let existing_color: String = self
            .conn
            .query_row(
                "SELECT COALESCE(color, 'amber') FROM highlights WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_else(|| "amber".to_string());
        let (norm_color, clean_note) = clean_highlight_color_and_note(&existing_color, note);
        self.conn.execute(
            "UPDATE highlights SET note = ?2, color = ?3 WHERE id = ?1",
            params![id, clean_note, norm_color],
        )?;
        Ok(())
    }

    pub fn delete_highlight(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM highlights WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn mark_all_read(&self, origin: Option<&str>, source_id: Option<&str>) -> Result<usize> {
        let now = chrono::Utc::now().timestamp_millis();
        let count = match (origin, source_id) {
            (_, Some(sid)) if !sid.is_empty() => self.conn.execute(
                "INSERT OR IGNORE INTO read_state(article_id, read_at)
                 SELECT id, ?1 FROM articles WHERE source_id = ?2",
                params![now, sid],
            )?,
            (Some(o), _) if !o.is_empty() => self.conn.execute(
                "INSERT OR IGNORE INTO read_state(article_id, read_at)
                 SELECT id, ?1 FROM articles WHERE origin = ?2",
                params![now, o],
            )?,
            _ => self.conn.execute(
                "INSERT OR IGNORE INTO read_state(article_id, read_at)
                 SELECT id, ?1 FROM articles",
                params![now],
            )?,
        };
        Ok(count)
    }

    pub fn batch_mark_sources_read(&self, source_ids: &[String]) -> Result<usize> {
        if source_ids.is_empty() {
            return Ok(0);
        }
        let now = chrono::Utc::now().timestamp_millis();
        let tx = self.conn.unchecked_transaction()?;
        let mut total = 0usize;
        for sid in source_ids {
            let clean = sid.trim();
            if clean.is_empty() {
                continue;
            }
            total += tx.execute(
                "INSERT OR IGNORE INTO read_state(article_id, read_at)
                 SELECT id, ?1 FROM articles WHERE source_id = ?2",
                params![now, clean],
            )?;
        }
        tx.commit()?;
        Ok(total)
    }

    pub fn record_behavior_event(
        &self,
        item_id: &str,
        item_kind: &str,
        source_id: &str,
        event_type: &str,
        value: f64,
        meta_text: &str,
    ) -> Result<()> {
        let now = chrono::Utc::now().timestamp_millis();
        self.conn.execute(
            "INSERT INTO behavior_events(item_id, item_kind, source_id, event_type, value, meta_text, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![item_id, item_kind, source_id, event_type, value, meta_text, now],
        )?;
        // Prune very old events (> 180 days) lazily to keep SQLite nimble
        let cutoff = now - 180_i64 * 86_400_000;
        let _ = self.conn.execute(
            "DELETE FROM behavior_events WHERE created_at < ?1",
            params![cutoff],
        );
        Ok(())
    }

    pub fn list_recent_behavior_events(&self, days: i64, limit: i64) -> Result<Vec<BehaviorEvent>> {
        let cutoff = chrono::Utc::now().timestamp_millis() - days * 86_400_000;
        let mut stmt = self.conn.prepare(
            "SELECT id, item_id, item_kind, source_id, event_type, value, meta_text, created_at
             FROM behavior_events
             WHERE created_at >= ?1
             ORDER BY created_at DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![cutoff, limit], |r| {
            Ok(BehaviorEvent {
                id: r.get(0)?,
                item_id: r.get(1)?,
                item_kind: r.get(2)?,
                source_id: r.get(3)?,
                event_type: r.get(4)?,
                value: r.get(5)?,
                meta_text: r.get(6)?,
                created_at: r.get(7)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn get_hn_discussion(&self, hn_id: &str) -> Result<Option<HnDiscussionRow>> {
        self.conn
            .query_row(
                "SELECT hn_id, story_json, comments_json, translations_json, best_comments_json, article_json, comments_status, source_mode, fetched_at
                 FROM hn_discussions
                 WHERE hn_id = ?1",
                params![hn_id],
                |r| {
                    Ok(HnDiscussionRow {
                        hn_id: r.get(0)?,
                        story_json: r.get(1)?,
                        comments_json: r.get(2)?,
                        translations_json: r.get(3)?,
                        best_comments_json: r.get(4)?,
                        article_json: r.get(5)?,
                        comments_status: r.get(6)?,
                        source_mode: r.get(7)?,
                        fetched_at: r.get(8)?,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn upsert_hn_discussion(&self, row: &HnDiscussionRow) -> Result<()> {
        self.conn.execute(
            "INSERT INTO hn_discussions(
                hn_id, story_json, comments_json, translations_json, best_comments_json,
                article_json, comments_status, source_mode, fetched_at
             ) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(hn_id) DO UPDATE SET
                story_json = excluded.story_json,
                comments_json = excluded.comments_json,
                translations_json = excluded.translations_json,
                best_comments_json = excluded.best_comments_json,
                article_json = excluded.article_json,
                comments_status = excluded.comments_status,
                source_mode = excluded.source_mode,
                fetched_at = excluded.fetched_at",
            params![
                row.hn_id,
                row.story_json,
                row.comments_json,
                row.translations_json,
                row.best_comments_json,
                row.article_json,
                row.comments_status,
                row.source_mode,
                row.fetched_at,
            ],
        )?;
        Ok(())
    }

    // ── Known English Words (Difficult-Words Threshold Suppression) ─────────
    pub fn list_known_words(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT lemma FROM known_words ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn add_known_word(&self, lemma: &str) -> Result<()> {
        let clean = lemma.trim().to_ascii_lowercase();
        if clean.is_empty() {
            return Ok(());
        }
        let now = chrono::Utc::now().timestamp_millis();
        self.conn.execute(
            "INSERT OR REPLACE INTO known_words (lemma, created_at) VALUES (?1, ?2)",
            params![clean, now],
        )?;
        Ok(())
    }

    pub fn remove_known_word(&self, lemma: &str) -> Result<()> {
        let clean = lemma.trim().to_ascii_lowercase();
        self.conn
            .execute("DELETE FROM known_words WHERE lemma = ?1", params![clean])?;
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HnDiscussionRow {
    pub hn_id: String,
    pub story_json: String,
    pub comments_json: String,
    pub translations_json: String,
    pub best_comments_json: String,
    pub article_json: Option<String>,
    pub comments_status: String,
    pub source_mode: String,
    pub fetched_at: i64,
}

/// Normalizes any color token or Chinese label into Sip's canonical 5-color palette
/// matching WeRead 1:1 (`amber` 黄, `rose` 红, `violet` 紫, `sky` 蓝, `emerald` 绿).
pub fn normalize_highlight_color(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "rose" | "red" | "pink" | "coral" | "crimson" | "柔红" | "柔粉" | "红色" | "红" => "rose",
        "violet" | "purple" | "lavender" | "plum" | "淡紫" | "紫色" | "紫" => "violet",
        "sky" | "blue" | "cyan" | "indigo" | "晴蓝" | "蓝色" | "蓝" => "sky",
        "emerald" | "green" | "olive" | "sage" | "mint" | "浅翠" | "绿色" | "绿" => "emerald",
        "amber" | "yellow" | "orange" | "gold" | "暖黄" | "黄色" | "黄" | "" => "amber",
        _ => "amber",
    }
}

fn parse_note_color_prefix(s: &str) -> Option<(&'static str, &str)> {
    let trimmed = s.trim_start();
    if !trimmed.starts_with('[') {
        return None;
    }
    let end = trimmed.find(']')?;
    let inner = trimmed[1..end].trim();
    let rest = trimmed[end + 1..].trim_start();
    if let Some(code) = inner.strip_prefix("color:") {
        return Some((normalize_highlight_color(code), rest));
    }
    match inner {
        "暖黄" | "黄色" | "黄" => Some(("amber", rest)),
        "柔红" | "柔粉" | "红色" | "红" => Some(("rose", rest)),
        "淡紫" | "紫色" | "紫" => Some(("violet", rest)),
        "晴蓝" | "蓝色" | "蓝" => Some(("sky", rest)),
        "浅翠" | "绿色" | "绿" => Some(("emerald", rest)),
        _ => None,
    }
}

/// Extracts canonical color ID and strips any legacy `[color:xxx]` or `[暖黄]` tag prefix(es) from `note`.
pub fn clean_highlight_color_and_note(raw_color: &str, raw_note: &str) -> (&'static str, String) {
    let mut rest = raw_note.trim();
    let mut inferred: Option<&'static str> = None;
    while let Some((col, next)) = parse_note_color_prefix(rest) {
        if inferred.is_none() {
            inferred = Some(col);
        }
        rest = next;
    }
    let explicit = raw_color.trim();
    let final_color = if !explicit.is_empty() && !(explicit.eq_ignore_ascii_case("amber") && inferred.is_some()) {
        normalize_highlight_color(explicit)
    } else if let Some(col) = inferred {
        col
    } else {
        normalize_highlight_color(explicit)
    };
    (final_color, rest.trim().to_string())
}

#[test]
fn folder_order_survives_rename_and_preserves_membership() {
    let db = RssDb::open(Path::new(":memory:")).unwrap();
    db.create_feed_folder("阅读").unwrap();
    db.create_feed_folder("播客").unwrap();
    db.set_kv("media_show_groups", r#"{"p":"播客"}"#).unwrap();
    assert_eq!(db.move_feed_folder("播客", true).unwrap(), ["播客", "阅读"]);
    assert_eq!(db.list_feed_folders(), ["播客", "阅读"]);
    assert_eq!(db.get_media_show_groups()["p"], "播客");
    assert_eq!(db.rename_feed_folder("播客", "声音").unwrap(), ["声音", "阅读"]);
    assert!(db.move_feed_folder("已删", false).is_err());
    assert_eq!(db.move_feed_folder("声音", false).unwrap(), ["阅读", "声音"]);
}

#[test]
fn subscription_order_and_folder_reorder_survive_rename_and_delete() {
    let db = RssDb::open(Path::new(":memory:")).unwrap();
    db.create_feed_folder("AI").unwrap();
    db.create_feed_folder("设计").unwrap();
    db.create_feed_folder("博客").unwrap();

    let reordered = db
        .reorder_feed_folders(&["博客".into(), "AI".into()])
        .unwrap();
    assert_eq!(reordered, ["博客", "AI", "设计"]);

    let orders = db
        .patch_subscription_order_bucket(
            "folder:AI",
            &["rss:1".into(), "qiaomu:2".into(), "rss:1".into()],
        )
        .unwrap();
    assert_eq!(orders["folder:AI"], ["rss:1", "qiaomu:2"]);

    db.rename_feed_folder("AI", "人工智能").unwrap();
    let after_rename = db.get_subscription_order();
    assert!(!after_rename.contains_key("folder:AI"));
    assert_eq!(after_rename["folder:人工智能"], ["rss:1", "qiaomu:2"]);

    db.delete_feed_folder("人工智能", false).unwrap();
    let after_delete = db.get_subscription_order();
    assert!(!after_delete.contains_key("folder:人工智能"));
}

#[test]
fn opening_library_leaves_retired_tables_untouched() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let retired = ["later_state", "learning_sessions", "highlight_fsrs"];
    {
        let db = RssDb::open(&path)?;
        for name in retired {
            db.conn.execute_batch(&format!("CREATE TABLE {name}(id INTEGER); INSERT INTO {name} VALUES (42);"))?;
        }
    }
    let db = RssDb::open(&path)?;
    for name in retired {
        let id: i64 = db.conn.query_row(&format!("SELECT id FROM {name}"), [], |row| row.get(0))?;
        assert_eq!(id, 42);
    }
    Ok(())
}

#[test]
fn qiaomu_optin_sync_safety_and_cross_modal_groups() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("sub_optin.db");
    {
        let mut db = RssDb::open(&path)?;
        let sources = vec![
            QiaomuSource {
                id: "wechat-qiaomu".into(),
                name: "乔木".into(),
                original_name: "乔木".into(),
                custom_name: String::new(),
                group_name: String::new(),
                category: "wechat".into(),
                site_url: Some("https://mp.weixin.qq.com/1".into()),
                enabled: true,
                subscribed: true,
                divider: "微信公众号".into(),
            },
            QiaomuSource {
                id: "wechat-36kr".into(),
                name: "36氪".into(),
                original_name: "36氪".into(),
                custom_name: String::new(),
                group_name: String::new(),
                category: "wechat".into(),
                site_url: Some("https://mp.weixin.qq.com/2".into()),
                enabled: true,
                subscribed: true,
                divider: "微信公众号".into(),
            },
            QiaomuSource {
                id: "importai".into(),
                name: "Import AI".into(),
                original_name: "Import AI".into(),
                custom_name: String::new(),
                group_name: String::new(),
                category: "newsletter".into(),
                site_url: Some("https://importai.substack.com".into()),
                enabled: true,
                subscribed: true,
                divider: "Newsletter".into(),
            },
        ];
        db.upsert_qiaomu_sources(&sources)?;
        let listed = db.list_qiaomu_sources()?;
        assert!(listed.iter().find(|s| s.id == "wechat-qiaomu").unwrap().subscribed);
        assert!(!listed.iter().find(|s| s.id == "wechat-36kr").unwrap().subscribed);
        assert!(listed.iter().find(|s| s.id == "importai").unwrap().subscribed);

        // User customizes name, group, and toggles subscription -> remote re-sync MUST preserve overrides
        db.update_qiaomu_source_meta("wechat-36kr", Some("36Kr AI"), Some("AI 前沿"), Some(true))?;
        db.upsert_qiaomu_sources(&sources)?;
        let after_resync = db.list_qiaomu_sources()?;
        let kr = after_resync.iter().find(|s| s.id == "wechat-36kr").unwrap();
        assert_eq!(kr.name, "36Kr AI");
        assert_eq!(kr.original_name, "36氪");
        assert_eq!(kr.group_name, "AI 前沿");
        assert!(kr.subscribed);

        // Articles respect subscribed filter in aggregate view & groupName cross-modal query & renamed source name
        db.update_qiaomu_source_meta("wechat-36kr", None, None, Some(false))?;
        db.upsert_articles(&[
            RssArticle {
                id: "art-kr".into(),
                source_id: "wechat-36kr".into(),
                source_name: "36氪".into(),
                origin: "qiaomu".into(),
                title: "KR Post".into(),
                title_zh: None,
                summary: "".into(),
                link: "".into(),
                image: None,
                audio_url: None,
                video_url: None,
                published: None,
                published_ts: 100,
                content_html: None,
                rewrite_title: None,
                rewrite_body: None,
                translation_md: None,
                is_read: false,
                is_bookmarked: false,
                has_rewrite: false,
                has_translation: false,
                local_path: None,
                labels: vec![],
                doc_note: None,
                triage_status: String::new(),
                reading_minutes: 0,
                highlight_count: 0,
                social_meta_json: None,
            },
            RssArticle {
                id: "art-qm".into(),
                source_id: "wechat-qiaomu".into(),
                source_name: "乔木".into(),
                origin: "qiaomu".into(),
                title: "QM Post".into(),
                title_zh: None,
                summary: "".into(),
                link: "".into(),
                image: None,
                audio_url: None,
                video_url: None,
                published: None,
                published_ts: 90,
                content_html: None,
                rewrite_title: None,
                rewrite_body: None,
                translation_md: None,
                is_read: false,
                is_bookmarked: false,
                has_rewrite: false,
                has_translation: false,
                local_path: None,
                labels: vec![],
                doc_note: None,
                triage_status: String::new(),
                reading_minutes: 0,
                highlight_count: 0,
                social_meta_json: None,
            },
        ])?;

        let agg = db.list_articles(Some("qiaomu"), None, None, None, false, false, None, 20)?;
        assert_eq!(agg.len(), 1);
        assert_eq!(agg[0].id, "art-qm");

        // Re-subscribe wechat-36kr -> now appears in aggregate AND cross-modal group_name query with custom name
        db.update_qiaomu_source_meta("wechat-36kr", None, None, Some(true))?;
        let by_grp = db.list_articles(None, None, None, Some("AI 前沿"), false, false, None, 20)?;
        assert_eq!(by_grp.len(), 1);
        assert_eq!(by_grp[0].source_name, "36Kr AI");

        // Rename & delete folder propagate to qiaomu_sources and custom show names persist
        db.rename_feed_folder("AI 前沿", "精选洞察")?;
        assert!(db.list_feed_folders().contains(&"精选洞察".to_string()));
        db.set_media_show_name("show-1", "我的播客别名")?;
        assert_eq!(db.get_media_show_names()["show-1"], "我的播客别名");
        db.delete_feed_folder("精选洞察", false)?;
        let post_del = db.list_qiaomu_sources()?;
        assert_eq!(post_del.iter().find(|s| s.id == "wechat-36kr").unwrap().group_name, "");

        // Simulate legacy DB re-opening without opt-in flag: non-featured WeChat converges to unsubscribed
        db.conn.execute("UPDATE qiaomu_sources SET subscribed = 1 WHERE divider = '微信公众号'", [])?;
        db.conn.execute("DELETE FROM kv_settings WHERE key = 'qiaomu_wechat_optin_migrated_v1'", [])?;
    }

    let db2 = RssDb::open(&path)?;
    let migrated = db2.list_qiaomu_sources()?;
    assert!(migrated.iter().find(|s| s.id == "wechat-qiaomu").unwrap().subscribed);
    assert!(!migrated.iter().find(|s| s.id == "wechat-36kr").unwrap().subscribed);
    assert!(migrated.iter().find(|s| s.id == "importai").unwrap().subscribed);
    Ok(())
}

#[test]
fn fts5_trigram_search_readonly_pool_and_batch_highlights() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("fts5.db");
    let mut db = RssDb::open(&path)?;

    let make_art = |id: &str, title: &str, summary: &str, ts: i64| RssArticle {
        id: id.into(),
        source_id: "src-1".into(),
        source_name: "测试专栏".into(),
        origin: "personal".into(),
        title: title.into(),
        title_zh: None,
        summary: summary.into(),
        link: format!("https://example.com/{id}"),
        image: None,
        audio_url: None,
        video_url: None,
        published: None,
        published_ts: ts,
        content_html: None,
        rewrite_title: None,
        rewrite_body: None,
        translation_md: None,
        is_read: false,
        is_bookmarked: false,
        has_rewrite: false,
        has_translation: false,
        local_path: None,
        labels: vec![],
        doc_note: None,
        triage_status: String::new(),
        reading_minutes: 0,
        highlight_count: 0,
        social_meta_json: None,
    };

    let mut batch = Vec::new();
    for i in 0..250 {
        batch.push(make_art(
            &format!("art-{i}"),
            &format!("Ordinary post #{i}"),
            "General tech roundup",
            1000 + i,
        ));
    }
    batch.push(make_art(
        "art-hit",
        "Deep dive into SQLite FTS5 trigram indexing",
        "高效检索中文与英文长文本的实战记录",
        5000,
    ));
    db.upsert_articles(&batch)?;

    db.insert_highlight(&HighlightItem {
        id: "hl-1".into(),
        source_kind: "article".into(),
        source_id: "art-hit".into(),
        source_title: "Deep dive into SQLite FTS5".into(),
        source_author: "Joe".into(),
        source_url: "https://example.com/art-hit".into(),
        quote_orig: "Trigram tokenization makes substring search instantaneous.".into(),
        quote_zh: "三元组分词让中英文子串检索瞬间完成。".into(),
        note: "核心笔记".into(),
        time_label: String::new(),
        timestamp_sec: None,
        created_at: 5000,
        color: "amber".into(),
        tags: vec!["sqlite".into()],
        anchor_json: "{}".into(),
        position_order: 1.0,
        external_id: String::new(),
    })?;
    db.insert_highlight(&HighlightItem {
        id: "hl-book".into(),
        source_kind: "book".into(),
        source_id: "book-42".into(),
        source_title: "Designing Data-Intensive Applications".into(),
        source_author: "Martin".into(),
        source_url: String::new(),
        quote_orig: "Indexes trade write overhead for read speed.".into(),
        quote_zh: String::new(),
        note: String::new(),
        time_label: String::new(),
        timestamp_sec: None,
        created_at: 4000,
        color: "sky".into(),
        tags: vec![],
        anchor_json: "{}".into(),
        position_order: 1.0,
        external_id: String::new(),
    })?;

    let ro = RssDb::open_readonly(&path)?;
    assert_eq!(build_fts5_trigram_query("AI"), None);
    assert!(build_fts5_trigram_query("SQLite 中文检索").is_some());

    let t0 = std::time::Instant::now();
    let en_hits = ro.list_articles(None, None, None, None, false, false, Some("trigram"), 20)?;
    let zh_hits = ro.list_articles(None, None, None, None, false, false, Some("中文与英文"), 20)?;
    let short_hits = ro.list_articles(None, None, None, None, false, false, Some("SQL"), 20)?;
    let elapsed = t0.elapsed();
    assert_eq!(en_hits.len(), 1);
    assert_eq!(en_hits[0].id, "art-hit");
    assert_eq!(en_hits[0].highlight_count, 1);
    assert_eq!(zh_hits.len(), 1);
    assert_eq!(zh_hits[0].id, "art-hit");
    assert_eq!(short_hits.len(), 1);
    assert!(elapsed.as_millis() < 50, "FTS5 queries took {:?}", elapsed);

    let hl_hits = ro.list_highlights(None, Some("三元组分词"))?;
    assert_eq!(hl_hits.len(), 1);
    assert_eq!(hl_hits[0].id, "hl-1");

    let counts = ro.count_highlights_by_kind("book")?;
    assert_eq!(counts.get("book-42").copied(), Some(1));
    Ok(())
}

#[test]
fn upsert_articles_guards_weibo_fulltext_against_truncated_downgrade() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("wb_guard.db");
    let mut db = RssDb::open(&path)?;

    let make_wb = |html: &str, truncated: bool| RssArticle {
        id: "social:wb:888001".into(),
        source_id: "social:wb".into(),
        source_name: "水晶苍蝇拍".into(),
        origin: "social".into(),
        title: if truncated { "截断标题".into() } else { "完整标题".into() },
        title_zh: None,
        summary: html.chars().take(60).collect(),
        link: "https://weibo.com/12345/Abc".into(),
        image: None,
        audio_url: None,
        video_url: None,
        published: None,
        published_ts: 1000,
        content_html: Some(html.into()),
        rewrite_title: None,
        rewrite_body: None,
        translation_md: None,
        is_read: false,
        is_bookmarked: false,
        has_rewrite: false,
        has_translation: false,
        local_path: None,
        labels: vec!["微博".into()],
        doc_note: None,
        triage_status: String::new(),
        reading_minutes: 1,
        highlight_count: 0,
        social_meta_json: Some(if truncated {
            r#"{"platform":"weibo","author":"水晶苍蝇拍","handle":"uid:12345","images":[],"likes":0,"reposts":0,"replies":0,"isRepost":false,"truncated":true}"#.into()
        } else {
            r#"{"platform":"weibo","author":"水晶苍蝇拍","handle":"uid:12345","images":[],"likes":0,"reposts":0,"replies":0,"isRepost":false,"longtextChecked":true}"#.into()
        }),
    };

    let full_html = "<p>这是非常完整的微博长文内容，包含第一段、第二段以及第三段的全部细节，不会被后续失败的刷新覆盖。</p>";
    let short_html = "<p>这是被截断的摘要</p>";

    // 1. Insert full version, then try to upsert truncated version -> full must be preserved
    db.upsert_articles(&[make_wb(full_html, false)])?;
    db.upsert_articles(&[make_wb(short_html, true)])?;
    let stored = db.get_article("social:wb:888001")?.unwrap();
    assert_eq!(stored.content_html.as_deref(), Some(full_html));
    assert!(!stored.social_meta_json.as_deref().unwrap().contains("\"truncated\":true"));

    // 2. Insert truncated version first (new id), then upgrade with full version -> full must win
    let mut trunc_first = make_wb(short_html, true);
    trunc_first.id = "social:wb:888002".into();
    let mut full_second = make_wb(full_html, false);
    full_second.id = "social:wb:888002".into();
    db.upsert_articles(&[trunc_first])?;
    db.upsert_articles(&[full_second])?;
    let upgraded = db.get_article("social:wb:888002")?.unwrap();
    assert_eq!(upgraded.content_html.as_deref(), Some(full_html));
    assert!(upgraded.social_meta_json.as_deref().unwrap().contains("\"longtextChecked\":true"));
    Ok(())
}

#[test]
fn two_char_cjk_ascii_and_mixed_queries_recall_body_and_use_fts_narrowing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("short_search.db");
    let mut db = RssDb::open(&path)?;

    let body_only_article = RssArticle {
        id: "art-body-only-1".into(),
        source_id: "wechat-qiaomu".into(),
        source_name: "向阳乔木".into(),
        origin: "qiaomu".into(),
        title: "周末复盘随笔".into(),
        summary: "记录本周工作与休息".into(),
        link: "https://blog.qiaomu.ai/weekend".into(),
        published_ts: 1_700_000_500_000,
        content_html: Some("<p>清晨去水库玩了半天路亚，回来实测了 Agent 记忆架构与 ai 编程流。</p>".into()),
        ..Default::default()
    };
    db.upsert_articles(&[body_only_article])?;

    db.insert_highlight(&HighlightItem {
        id: "hl-short-1".into(),
        source_kind: "book".into(),
        source_id: "book-naval".into(),
        source_title: "纳瓦尔宝典".into(),
        source_author: "Naval Ravikant".into(),
        source_url: "sip://book/book-naval".into(),
        quote_orig: "Productize yourself with code and media leverage.".into(),
        quote_zh: "用代码和媒体杠杆将自己产品化。".into(),
        note: "核心财富洞察".into(),
        time_label: "第 1 章".into(),
        timestamp_sec: None,
        created_at: 1_700_000_600_000,
        color: "amber".into(),
        tags: vec!["杠杆".into()],
        anchor_json: "{}".into(),
        position_order: 1.0,
        external_id: String::new(),
    })?;

    // 1. 2-char CJK body-only recall ("路亚" is ONLY in content_html, not title/summary)
    let hit_cjk = db.list_articles(None, None, None, None, false, false, Some("路亚"), 20)?;
    assert_eq!(hit_cjk.len(), 1);
    assert_eq!(hit_cjk[0].id, "art-body-only-1");

    // 2. 2-char uppercase ASCII body-only recall ("AI" matches lowercase "ai" in content_html)
    let hit_ascii = db.list_articles(None, None, None, None, false, false, Some("AI"), 20)?;
    assert_eq!(hit_ascii.len(), 1);
    assert_eq!(hit_ascii[0].id, "art-body-only-1");

    // 3. Mixed FTS (>=3 chars "Agent") + short CJK ("架构") narrows via FTS5 AND verifies short token in body
    let (fts_q, short_toks) = split_fts_and_short_tokens("Agent 架构");
    assert_eq!(fts_q.as_deref(), Some("\"Agent\""));
    assert_eq!(short_toks, vec!["架构".to_string()]);
    let hit_mixed = db.list_articles(None, None, None, None, false, false, Some("Agent 架构"), 20)?;
    assert_eq!(hit_mixed.len(), 1);
    assert_eq!(hit_mixed[0].id, "art-body-only-1");

    let miss_mixed = db.list_articles(None, None, None, None, false, false, Some("Agent 台钓"), 20)?;
    assert!(miss_mixed.is_empty());

    // 4. Highlights mixed FTS ("Naval") + 2-char CJK ("杠杆")
    let hl_hits = db.list_highlights(None, Some("Naval 杠杆"))?;
    assert_eq!(hl_hits.len(), 1);
    assert_eq!(hl_hits[0].id, "hl-short-1");
    Ok(())
}

#[test]
fn list_articles_paged_returns_disjoint_pages_and_reaches_deep_archive() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("paged_articles.db");
    let mut db = RssDb::open(&path)?;

    let total = 265usize;
    let mut items = Vec::with_capacity(total);
    for i in 0..total {
        items.push(RssArticle {
            id: format!("bm-art-{i:03}"),
            source_id: "wechat-qiaomu".into(),
            source_name: "向阳乔木".into(),
            origin: "qiaomu".into(),
            title: format!("收藏长文 #{i}"),
            summary: "分页归档校验".into(),
            link: format!("https://blog.qiaomu.ai/p/{i}"),
            published_ts: 1_700_000_000_000 + (i as i64) * 1000,
            is_bookmarked: true,
            ..Default::default()
        });
    }
    db.upsert_articles(&items)?;

    // Fetch 3 consecutive 120-item pages (+1 probe pattern used by /rss/articles)
    let p1 = db.list_articles_paged(None, None, None, None, false, true, None, 121, 0)?;
    assert_eq!(p1.len(), 121);
    let page1 = &p1[..120];

    let p2 = db.list_articles_paged(None, None, None, None, false, true, None, 121, 120)?;
    assert_eq!(p2.len(), 121);
    let page2 = &p2[..120];

    let p3 = db.list_articles_paged(None, None, None, None, false, true, None, 121, 240)?;
    assert_eq!(p3.len(), 25); // 265 - 240 = 25 (hasMore = false)

    let mut seen = std::collections::HashSet::new();
    for a in page1.iter().chain(page2.iter()).chain(p3.iter()) {
        assert!(seen.insert(a.id.clone()), "duplicate id across pages: {}", a.id);
    }
    assert_eq!(seen.len(), total);
    // Earliest article (#0) previously truncated beyond 120/200 cap is now reachable on page 3!
    assert_eq!(p3.last().unwrap().id, "bm-art-000");
    Ok(())
}

#[test]
fn upsert_articles_returns_exact_newly_inserted_count() -> Result<()> {
    let dir = std::env::temp_dir().join(format!(
        "sip-upsert-added-{}",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    let mut db = RssDb::open(&dir)?;
    let make = |id: &str, title: &str| RssArticle {
        id: id.into(),
        source_id: "src-qiaomu".into(),
        source_name: "今日精选".into(),
        origin: "qiaomu".into(),
        title: title.into(),
        summary: "测试".into(),
        link: format!("https://example.com/{id}"),
        published_ts: 1_700_000_000_000,
        ..Default::default()
    };

    // First batch with duplicate inside the same slice -> 2 distinct newly inserted
    let first = db.upsert_articles(&[
        make("a-1", "标题 1"),
        make("a-2", "标题 2"),
        make("a-1", "标题 1 更新"),
    ])?;
    assert_eq!(first, 2);

    // Second batch with only existing IDs -> 0 newly inserted
    let second = db.upsert_articles(&[
        make("a-1", "标题 1 再更新"),
        make("a-2", "标题 2 更新"),
    ])?;
    assert_eq!(second, 0);

    // Mixed batch (1 existing + 1 brand new) -> 1 newly inserted
    let third = db.upsert_articles(&[
        make("a-2", "标题 2"),
        make("a-3", "标题 3"),
    ])?;
    assert_eq!(third, 1);

    Ok(())
}
