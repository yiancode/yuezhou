# ext/sip-native/
> L2 | Parent: ../../AGENTS.md

Member list
Cargo.toml: libloading 加载本机引擎。tempfile 隔离临时目录。链接仓库内嵌的 `ext/subcast-core` 核心库，彻底摆脱外部兄弟目录依赖。 Native nshm crate manifest linking nsh-core 0.9.0, bundled subcast-core, SQLite, HTTP, XML, notify FSEvents watcher, and Tokio runtime.
build.rs: 在 macOS 编译链接 src/macos_cookies.m 与 src/macos_pdf.m 并链接系统 WebKit/AppKit/Foundation 框架，支持原生读取 WKHTTPCookieStore 与离屏 A4 PDF 渲染。
assets/hackerbooks.bin: 由打包脚本生成，不提交。默认保留全量 15,362 本书目、榜单与话题索引；单本详情与封面首次浏览按需缓存。
assets/starter-books/covers/catalog.json: 记录六张封面的来源、许可与哈希。
src/hackerbooks.rs: 离线读取精简目录与榜单；单本详情（`fetch_detail`）与封面（`fetch_cover`）首次浏览按需拉取并永久缓存本地磁盘。
assets/independent-blogs.json.gz: Gzip-compressed offline catalog of 1,342 Chinese independent blogs with RSS URLs and tags.
src/font_assets.rs: 内嵌压缩默认霞鹜文楷（`wenkai.ttf.gz`），并提供四套可选内置字体的按需镜像下载、SHA-256 校验与本地缓存，供原生界面与阅读器共用单副本。
src/lib.rs: 声明 activity_history、card_ai、system_fonts、study、http_client、shadow_rpc、pdf_export、credential_vault、wordpress/wordpress_api、zsxq/zsxq_api 与 hn/hn_discussion/weibo/xiaohongshu/zhihu 模块；`SipEngine.request` 返回的错误先经 `credential_vault::redact` 打码。 转写子进程在窗口启动前分流至各自引擎。 NSH #[native_module("sip-native")] entry exporting SipEngine.request(route, body).
src/activity_history.rs: 基于 SQLite `activity_history` 表的跨重启后台任务与 AI 产出持久化历史 store（`/activity/{history,upsert,clear-completed,rescan,open-outputs}`），自动记录完成的转写/翻译/模型任务，并扫描 `generated-videos/` 与 `generated-images/` 回填本地历史产出（支持清理水位与手动找回）。
src/bilibili.rs: 原生 B 站视听引擎（WBI 签名与纯 Rust MD5、WebKit `SESSDATA` 登录态校验、我的关注列表分页导入、UP 主与单视频 WBI 搜索、UP 主投稿 Feed 订阅/刷新、单视频导入、本地代理 MP4 播放流、B 站官方/AI 字幕拉取与 DASH 音频下载供 ASR 转写）。
src/youtube.rs: 原生 YouTube 账号与搜索扩展（复用 WebKit Cookie 会话与离屏兜底实现「我的 YouTube 订阅频道」一键导入，以及频道/单条视频双模式搜索直达 MediaWorkspace）。
src/system_fonts.rs: 使用 `cosmic_text::fontdb` 扫描本机已安装字体，解析中/英家族名、按用户自装与 CJK 支持度分级缓存，并提供受白名单约束的本地路径查询供 WKWebView 安全加载。
src/http_client.rs: 5 秒 TTL 动态系统代理感知 HTTP 客户端中心（对接 `subcast_core::net::effective_proxy`，`socks5`→`socks5h` 远端 DNS、`NoProxy` 与失效缓存刷新），供 RSS、社交、WebDAV、书籍刮削与卡片绘制共用。
src/shadow_rpc.rs: 暴露 `/media/shadow/{status,start,level,clear,hear,stop,open-mic-settings}` 接口，桥接 `subcast_core::shadow` 本地与云端（DeepSeek/豆包/OpenAI）跟读打分。
src/macos_pdf.m: macOS Objective-C 离屏 `WKWebView` + `NSPrintOperation` A4 PDF 渲染桥接（禁用脚本、44pt 页边距、主队列安全释放与 30s 超时保护）。
src/macos_video_render.m: macOS Objective-C 离屏 `WKWebView` 确定性逐帧抓图桥接（`sip_render_html_video_frames`，步进 `window.__sipVideoSeek(t)` 截帧并流式回调精确 RGBA 像素至 FFmpeg 管道，零磁盘 PNG I/O）。
src/video_prompt.rs: AI 讲解视频创意导演提示词引擎、叙事原型多样性防重复记忆（规避最近 5 条结构/色调/隐喻）、HTML/SVG 自由舞台契约与双语字幕确定性运行时注入器。
src/video_gen.rs: 纯客户端 AI 讲解视频生成编排器（`/ai/video-{start,status,cancel,export,reveal}`），集成原图本地化、Astra 6.3 / Agent CLI 统一调度、Sip TTS 逐镜配音时间轴对齐、离屏截帧与 FFmpeg `h264_videotoolbox` 硬件 MP4 封装。
src/pdf_export.rs: 暴露 `/export/pdf` 串行化生成并保存 A4 PDF 至下载文件夹。
src/router.rs: `/rss/article` 移除短摘要个人 RSS 的同步整源重拉阻塞以保障本地亚毫秒直出；`/rss/articles` 支持 `offset`+`hasMore` 分页；`/rss/personal/refresh` 与 `/social/refresh` 直接返回 `personalFeeds`。暴露 `/fonts/system`、`/fonts/builtin/{status,ensure}` 与 `/books/font/{import,delete}` 字体端点；将高并发只读查询切至 `state.rss_read()` 只读池。将 /media/study 交给 study 模块。注册 `/media/shadow/*` 跟读打分与 `/export/pdf` 原生 A4 PDF 导出端点。 恢复字幕时排除同一集的转写和翻译。分派缓存读写与转写控制。接收分组排序（含 `/rss/folders/reorder` 与 `/rss/subscriptions/order`）与分页参数。注册 `/article/bilingual-translate` 段落批量双语翻译端点、`/rss/personal/restore` 订阅撤销恢复与 `/rss/sources/batch-read` 批量标已读、`/social/jike-following`、`/social/jike-video`、`/social/weibo-following`、`/social/weibo-video`、`/social/weibo-hydrate`（及 `/rss/article` 微博截断长文自动按需水合）、`/social/zhihu-following`、`/wordpress/{status,connect,disconnect}`、`/zsxq/{status,groups}`、`/social/xhs-hydrate`（及 `/rss/article` 小红书存根按需水合）与 `/hn/*`（榜单、讨论缓存、AI 总结、评论翻译）端点。提供 `/ai/stream`（支持 `offset` 增量 delta）队列状态、`/ai/cancel` 任务取消与 `/agents/models`、`/agents/pool/{status,reset}` 路由。 JSON-RPC route dispatcher connecting TSX UI calls to RSS, HN, Discovery, and Media/AI handlers. 微信读书按 bookId 取简介与目录，按 chapterUid 取热门榜。
src/state.rs: 打开单集库后注册快照触发器。Process-global Tokio runtime, SipRssDb WAL 读写分离连接池（`rss_db` + 3 只读连接 `rss_read()`）, SubCast CoreCtx, 0600 local API key store (`keys.local.json`), bounded 512-entry in-memory preview article cache & unified `resolve_article`/`resolve_article_or_cache` resolver, live LLM delta（`read_stream_from`）& queue status stream hub (`LlmStreamSink` / `streams` / `stream_statuses`), translation abort registry, and background task progress registry.
src/rss_db.rs: 配置 SQLite `cache_size`/`mmap_size`/`temp_store=MEMORY` 与 `open_readonly` 只读工厂，维护 `articles_fts` / `highlights_fts` FTS5 trigram 全文索引与触发器、`list_articles_paged` 偏移分页及零 Schema 迁移的 `FTS5 + 零分配 INSTR/LIKE 正文与作者短词/混合词融合召回`、批量高亮聚合查询、`upsert_articles` 微博已水合长文防降级保护，并持久化 `english_font_family` / `english_font_size_offset`、分组顺序、订阅桶手动排序（`subscription_order`）、侧栏排序与展开记忆（`sidebar_sort_mode`/`sidebar_expanded_folders`）、各频道倍速和精读语速、外文默认双语模式/排印顺序/样式配置，以及 `hn_origin`/`hn_source_mode` 与 `hn_discussions` 讨论缓存表，并聚合 `PersonalFeed` 入库时间与内容活跃度及支持事务级批量退订/恢复/标已读。 Local SQLite persistence for personal RSS feeds, cached Qiaomu/personal/Obsidian articles, unified article_meta (labels/docNote/triage), read/bookmark markers, W3C-extended highlights, local `behavior_events` signals, persisted article AI chat histories (`article_chat:{id}`), article XHS card caches, and SipSettings.
src/obsidian_db.rs: 保存本地文件夹、划线和笔记。重命名只更新数据库。取消订阅保留笔记。
src/obsidian_source.rs: 读取 Obsidian 目录建议。确认后索引 Markdown 与划线。监听文件变化，按偏好写回。
src/query_dsl.rs: 解析文章搜索、划线筛选和导出条件。
src/readability.rs: 统一三层网页正文提取引擎（Layer 0 微信/GitHub/Substack/arXiv 站点特化提取器 → Layer 1 纯 Rust HTML5 DOM `dom_smoothie` 评分与懒图/相对链接归一化 → Layer 2 macOS 离屏 `WKWebView` 注入离线打包 `Defuddle` 兜底），供 RSS/HN 原文正文、社交链接剪藏与 X 书签外链归档共用。
src/web_clipper.rs: 本地优先网页剪藏器（`/clip/url-to-folder`、`/clip/folder/{get,set}`），抓取外部链接为 Obsidian Web Clipper 格式图文 Markdown（含 YAML frontmatter 与本地化下载图片至 `assets/<slug>/`），自动挂载为本地文件夹源并即时索引。
assets/sip-defuddle.js.gz: Gzip 预压缩的离线 Obsidian Web Clipper `Defuddle` 浏览器引擎（由 `book-engine/build-defuddle.mjs` 生成）。
src/weread_sync.rs: 同步书架、进度和笔记。唯一书名匹配到本地书。按章节获取热门划线。
src/web_archive.rs: Pure-Rust Monolith-inspired single-file offline HTML archiver with bounded Base64 image inlining served via `/archive/{id}`.
src/ambient_brain.rs: Local privacy-first bilingual CJK/EN cross-modal hybrid search across highlights, full-history articles, books, Obsidian notes, and ALL SubCast media episodes (including `tr_cache`/`title-zh` Chinese translated titles and transcript/guide/deep-read bodies, with exact + multi-token + bigram IDF cosine + RRF fusion) and Ambient Connections recommender while reading.
src/mcp_server.rs: Embedded local MCP 2025-03-26 JSON-RPC 2.0 Streamable HTTP server (`127.0.0.1:41937/mcp`, Bearer-authenticated) exposing 5 knowledge tools for Claude Code / Codex / Antigravity / Cursor.
src/rss_api.rs: Qiaomu RSS public API client (https://rss.qiaomu.ai), priority-ordered full-text RSS 2.0/Atom 1.0 XML parser (content before summary + multi-node CDATA/XHTML), non-mutating RSS feed preview, and OPML 2.0 import/export.
src/discovery.rs: Offline/online discovery catalog unifying Qiaomu featured feeds, WeChat RSS, 1,342 independent blogs, and SubCast video/podcast picks.
src/english_study.rs: 英语学习后端引擎（`/study/scan-words` 100% 离线 SQLite 词典 8 级考试标签+词频+FSRS 生词本回显扫描、`/study/known-words/*` 已认识词表维护、`/study/analyze-sentence` 长难句主干/意群/从句/阅读难点结构化剖析、`/study/word-tips` 去幻觉 AI 词根/辨析/CEFR 记忆技巧）。
src/knowledge.rs: 汇总文章、书籍和媒体划线。内嵌预编译 SQLite 只读词典索引 `assets/dict/en.sqlite.gz`（零 JSON 启动解析、mmap 亚毫秒查词）。生词与原句出处一起保存。
src/card_ai.rs: 小红书知识卡片统一 AI 提炼引擎（`cardsProvider`/`cardsModel` 场景路由、固定系统提示词复用 Claude 温进程、本机 CLI Agent 180s 协作式超时取消、容错流式 JSON 解析与历史机械切片缓存自动识别自愈）。
src/cards.rs: 将文章、社交动态、预览剪藏、电子书和播客分页绘制为小红书 3:4 知识卡片（委托 `card_ai` 执行 AI 提炼并杜绝机械回退切片污染持久化缓存，支持结构化社交引用/外链/多图提取与防盗链 Referer 下载）。复用 card_art 字体与绘图函数。
src/models_catalog.rs: Remote LLM catalog fetcher (`/settings/fetch-models`) querying Google Gemini native `/v1beta/models` (with `models/` normalization, pagination, filtering & Gemini 4 newest-first ranking), OpenRouter, OpenAI-compatible gateways, Anthropic, and Ollama `/api/tags`.
src/recommend_pool.rs: External discovery candidate pool (unsubscribed Featured/WeChat/1,342 Independent Blogs, 62 SubCast Video/Podcast picks, and embedded Hacker Books rankings) backing infinite "换一批" rotation.
src/reading_cache.rs: 按账号和书籍隔离资料、目录与热门划线。汇总并清理原生缓存。
src/transcript_history.rs: 保存字幕来源选择、时间映射和手动偏移。 字幕覆盖前保存每集上一版。事务交换字幕、译文、导读与精读。随单集删除快照。
src/transcription.rs: 约束单集任务并发。按阶段上报进度与剩余时间。转发停止和分段暂停。
src/media.rs: 返回字幕版本和离线路径，并在单集迁移后经 `resolve_episode_id` 自动跟随规范 ID 防止孤儿写入。补译时只合并同版目标行。 单集详情返回上一版标识。同一单集共用转写任务。重新识别跳过共享字幕。按发布时间混排节目。分开本地模型与云端配置。精读长文按 articleProvider 路由并归一化 Gemini 设置，支持本地 Agent 模型拉取、真实对话级连通性测试（`test_llm_provider`）、`resolve_scenario_provider` 未就绪服务商自动降级默认引擎、`translate_titles` 支持 `titleTranslateMode`/`titleProvider` 可配置 AI 批量标题翻译与谷歌回退、池状态/重置与任务取消；`ask_article` 自动注入 `hn_discussions` 社区讨论与精选评论上下文；`resolve_video_stream` 支持 `native-hls`/`proxy-hls`/`mp4` 分级解析。 SubCast bridge for live YouTube/Apple Podcasts search, show preview (keep_preview), two-way community shared transcripts/translations/deep-read articles/guides, progressive batch subtitle translation & single-line retranslate, cached bilingual list titles, multi-engine ASR (with qwen3-asr default + CrispASR prewarm), AI deep-read/guide/Q&A, local CLI agents, TTS preview, and unified settings (merging user-added custom provider models + crispasrInstalled).
src/book_db.rs: 新增 `english_font_family` / `english_font_size_offset`、WebDAV 同步字段、同步墓碑表与释放本地缓存。Local SQLite persistence (`sip-books.db`) for Bookshelf items (including rich metadata & attached audio paths), reading progress/timer, named bookmarks, per-book AI chat sessions & drafts, 20 custom quick prompts, appearance/watch-folder preferences KV, and 6 bundled public-domain starter EPUB seeding with deletion guard.
src/webdav_client.rs: 统一同步传输层（SyncTransport），封装纯 Rust RFC 4918 WebDAV 客户端（含并发限流与坚果云 429 退避）、零配置本机云盘文件夹驱动（LocalSyncClient 原子写入）与 macOS 云盘目录自动探测（iCloud/坚果云本地盘/OneDrive/Dropbox）。
src/book_webdav.rs: 书籍云同步双向引擎（同时支持本机云盘文件夹与 WebDAV 且数据格式 100% 互通），合并原件、封面、进度、书签、划线、伴读对话与草稿，支持按需下载、可选递归子文件夹扫描、云端目录浏览挑书导入与单书指纹跳读优化。
src/webdav_tests.rs: 本机 Mock WebDAV 服务集成测试，覆盖双端无冲突合并、按需下载、网盘新书发现、墓碑删除与 1 请求 ETag 快路径。
src/book_meta.rs: 查找作者和封面。按目录及子文件夹递归检查新书（跳过隐藏目录与包目录），以文件指纹和内容去重。
src/book_read_along.rs: Local audiobook attachment (`mp3`/`m4b`/`m4a`/`wav`/`ogg`/`flac`) and companion `.srt`/`.vtt`/`.lrc` timestamp cue parser backing Read-Along sync.
src/kindle_sync.rs: Bidirectional Kindle/KOReader synchronization engine parsing KOReader `.sdr/metadata.*.lua` and bilingual Kindle `My Clippings.txt` via SSH, USB, or local file with highlight deduplication and KOReader progress pushback.
assets/sip-joka.js.gz: Gzip 预压缩的内嵌 Joka 渲染器和授权声明。由 book-engine/build-joka.mjs 生成。
src/book_server.rs: /joka/ 为海报提供本机页面、预压缩脚本和共享标志。/fonts/ 与 /fonts/system/ 提供默认文楷、按需缓存内置字体及本机白名单字体直出。/hackerbooks/{id} 按需拉取并永久缓存封面缩略图。/yt-embed 提供含 `strict-origin-when-cross-origin` 与 `YT.Player` 双向桥接的 YouTube 内嵌播放器宿主页。Zero-CORS Tokio HTTP/1.1 loopback asset server (`127.0.0.1:0` + random session token) serving gzip-precompressed Foliate/PDF.js/TextBook engine, fonts, cover images, HTTP Range-streamed book & audiobook files, allowlisted `/img-proxy`（含知识星球图片，Referer wx.zsxq.com） and Safari-header/HLS `.m3u8` URI-rewriting/streaming `Range`/`206` `/media-proxy/*` (weibo/x/wechat/bluesky/jike/xiaohongshu/bilibili/threads/pixiv/zhihu/reddit/github/v2ex), and root-allowlisted `/vault-asset` local Obsidian images.
src/book_ai.rs: translateOnly 区分短选文翻译与查词；Google 翻译采用「动态代理直连重试 → SubCast/Relay 双轨兜底 → 内嵌离线词典兜底」三级容灾，AI 划词翻译遵循 `bilingualProvider` 场景路由。Book AI Companion streaming Q&A, local smart note-title extraction, Google Translate + AI context-aware lookup/translation, AnkiConnect (`127.0.0.1:8765`) live sync, and Obsidian-compatible `type: reading-note` Markdown exporter.
src/book_discovery.rs: Three-source book discovery client for personal Hacker Books lists, Project Gutenberg OPDS search & EPUB import, and Qiaomu Ebook Library (`ebook-mcp.qiaomu.ai`) with 0600 refresh token & SHA-256 verification.
src/book_tools.rs: Local book/cover/font importers & font deletion (`import_custom_font`/`delete_custom_font`), native read-only `rusqlite` Calibre `metadata.db` searcher/importer, wireless Kindle delivery (KOReader & Native with USB pairing & offline EPUB→AZW3 conversion), and macOS native `say` + unified TTS synthesis.
src/recommender.rs: Pure-local privacy-first cross-media recommender (`/recommend/feed`, `/recommend/event`) with bilingual CJK+EN tokenizer, TF-IDF cosine similarity, Bayesian source affinity, media-aware decay, MMR diversity reranking, 15% serendipity exploration slots, and explainable local reason tags.

src/weread_policy.rs: 按书记录暂停或隐藏。恢复时保留旧笔记。
src/walk_translation.rs: 缓存标题与摘要译文、列表标题批量 AI 翻译（`translate_titles_with_llm`）及文章/HN 评论逐段上下文 AI 优先双语翻译（支持独立 `bilingualProvider`/`bilingualModel` 与 `bilingualTranslateMode` 场景路由、独立 `bilingual-ai-v2` 缓存键、严格 1:1 JSON 阵列对齐及 Google 翻译兜底）。
src/card_art.rs: 共用字体、颜色、文字度量、绘图与 PNG 编码。
src/quote_poster.rs: 为无浏览器测试提供原生图片渲染。独立保存接口按用户选择写入图片。

src/cohere.rs: 复用音频缓存。按语音段暂停和继续。按需下载并 SHA-256 校验运行库及权重。获取音频，启动识别并写入字幕。

src/cohere_worker.rs: 直接从本地引擎目录加载签名的 transcribe.cpp 动态库（零临时写盘）。切分语音，把词时间换算到整期时间轴。

assets/transcribe-macos-arm64/: 保存 Apple 芯片引擎声明（NOTICES.txt），动态库按需下载缓存至用户数据目录。

src/study.rs: 复用 SubCast 的字幕轨、章节、自动校准、离线下载和片段识别。按版本写入单句校订，按播放时间提取原声。
src/social.rs: 全平台连接器注册表（X / 微博 / Bluesky / 即刻 / 知乎 / Reddit / GitHub / Hacker News / Mastodon / Substack / V2EX / 小红书 / Threads / B 站 / 知识星球 / WordPress / RSSHub），`wordpress:` 前缀与 `wx.zsxq.com/group/<id>` 解析为 `SocialTarget::{WordPress, Zsxq}`，知识星球自动刷新每星球 ≥20 分钟，含微博/知乎/小红书原生引擎委托、小红书 30 分钟全量刷新冷却、即刻 `api.ruguoapp.com` Token 直连与自动刷新、即刻全站搜即友与圈子、`/topic/:id` 圈子订阅、关注列表导入（`/social/jike-following`）及 `/1.0/mediaMeta/interactive` 视频地址解析（`/social/jike-video`）与转发媒体提取、`zhihu:column:` 专栏解析、Reddit/GitHub/V2EX/Substack 免登录原生解析、`SocialPostMeta.hn` 扩展字段、HN 委托 `hn`/`hn_discussion` 双轨引擎与单篇剪藏、`/social/clip-url` 单篇正文抓取、统一社交/文章 AI 上下文格式化（`format_article_content_with_social` / `build_article_ai_material`）、全平台精选推荐及 `social_filter` 安全过滤、搬运/粉丝标注、跨平台本尊混排与可扩展 `limit` 深搜支持。
src/weibo.rs: 微博原生引擎，支持 Cookie 登录态真实校验（`fetch_weibo_current_user`）、桌面/移动与 `$render_data` 四级兜底长文水合及单篇按需展开（`weibo_obj_needs_longtext` / `hydrate_weibo_article`）、微博超话时间线（`fetch_weibo_supertopic`）、桌面全站搜博主与超话（`/ajax/side/search`，识别认证状态并支持可配置抓取条数）、关注与超话分页批量导入（`list_weibo_following`）、单条微博结构化剪藏（`clip_weibo_single_post`）及过期视频地址按需刷新（`resolve_weibo_video_for_post`）。
src/xiaohongshu.rs: 小红书原生 WKWebView 引擎，提供 2.5s 串行请求门禁、15 分钟验证码熔断器、6 小时 `xsec_token` 缓存、登录态博主搜索（`search_xiaohongshu_live`）、主页笔记存根流（`fetch_xiaohongshu_user`，未登录保留 RSSHub 兜底）、单篇笔记按需水合（`hydrate_xiaohongshu_article`）与剪藏解析。
src/zhihu/: 知乎原生与 WKWebView 双轨引擎目录模块（3 个子文件：`mod.rs`、`feeds.rs`、`social.rs`，详见 `src/zhihu/GEMINI.md`）。
src/social_filter.rs: 非 AI 确定性社交安全过滤与跨平台排序引擎（Unicode 数学花体/全角/繁简归一、Bluesky ATProto `labels` 识别、X 原生 `possibly_sensitive`/媒体警告识别、NSFW 账号/帖子分层规则打分、X 随机数字垃圾小号过滤，以及粉丝量解析、搬运/后援会降权与跨平台 Top-1 保底混排）。
src/hn.rs: Hacker News 双轨引擎核心模型、主题元数据、升温榜/产品雷达/最佳评论启发式算法，以及云端快照（`hn.qiaomu.ai`）+ 本机 Algolia/Firebase 兜底榜单拉取。
src/hn_discussion.rs: Hacker News 讨论与前 24 条评论双轨拉取、SQLite `hn_discussions` 持久化缓存、本机 AI 中文讨论速读生成、批量评论中文翻译、单帖剪藏及 AI 伴读上下文格式化。
src/x_client.rs: X Cookie 直连 GraphQL 引擎（UserByScreenName、UserTweets、Bookmarks、DeleteBookmark、TweetResultByRestId）与单帖结构化剪藏（FxTwitter → 官方 Syndication → GraphQL 三级提取 MP4 视频流/多图/引用/外链卡片），适配 2026 `/core/` 用户资料与 `/avatar/image_url` 头像路径、`video_info/variants` MP4 视频流提取、`t.co` 外链与 Link Card 展开，内置动态 queryId 自愈、四道防风控护栏（缺失头像或过期代理缓存自动跳过冷却）及 `social_filter` 敏感推文/账号元数据过滤。
src/credential_vault.rs: 凭据库。全部凭据存为系统钥匙串的一条 JSON（服务名 `<bundle id>.credentials`，Windows 超长时分片），内存缓存即 `SipState.local_keys`；启动时导入、读回校验并零覆写删除旧 `keys.local.json`；钥匙串不可用时只读且不碰旧文件；`SIP_DATA_DIR` 或 `SIP_CREDENTIAL_STORE=memory` 时只用内存；`redact` 给错误文本打码。
src/wordpress_api.rs: WordPress 协议层纯函数（站点地址规范化与 https 约束、`/wp-json/` 与 `?rest_route=` 两种 REST 根、Link 头发现、应用密码 Basic 头、文章/用户/错误解析），附离线单测。
src/wordpress.rs: WordPress 网络层：REST 根发现与缓存、应用密码经 `/wp/v2/users/me` 校验后按站点存入钥匙串、仅向同源 REST 地址发送凭证、拉取文章（已登录时含 private 与会员正文，失效时回落公开文章并提示）。
src/zsxq_api.rs: 知识星球协议层纯函数（token 与星球 ID 提取、响应信封与 1059 限流分类、星球/主题解析、`<e type=…/>` 富文本安全渲染、分页时间），附合成数据单测。
src/zsxq.rs: 知识星球网络层：用钥匙串中的网页登录 token 读取已加入星球与主题；全部请求串行、间隔 ≥1.5 秒，1059 指数退避重试，不伪造签名。
src/wk_cookies.rs: 封装 macOS 原生 WKWebView 会话（Cookie 读取清理与离屏 `fetch_page_via_wkwebview` 提取），自动提取 X / 微博 / 即刻 / 知乎 / 小红书 / 知识星球（`zsxq_access_token`）登录态，并向 `subcast-core` 提供 YouTube 临时 Netscape `cookies.txt` 桥接与登出清理。
src/word_atlas.rs: 词光（Word Atlas）富媒体词典增强层，通过 `https://words.qiaomu.ai` 懒加载并持久化缓存轻量索引、批量缩略图元信息查询（`/vocab/atlas/batch`）、词条分块、512px WebP 插画、英美/例句 MP3 音频及交互音效（`/vocab/atlas/sfx`），结合本地 SQLite 词典做词形还原匹配。
src/macos_cookies.m: macOS Objective-C WebKit 桥接，主队列安全读取/清理 `WKWebsiteDataStore.defaultDataStore` Cookie 与存储，并提供按目标站点动态设置 `Referer`（小红书/知乎等）的 `sip_wk_fetch_page_json` 离屏 SPA 页面提取。
src/stats.rs: 聚合播客视频、电子书、微信读书、文章、动态、金句与生词数据。记录跨模态学习心跳并生成 AI 学习画像。

src/x_bookmarks.rs: X 书签 SQLite 持久化（元数据、墓碑防复活、待取消队列、多账号状态）、多格式 JSON 标准化解析、推文/X Article 富文本渲染与结构化 SocialPostMeta（含旧书签图片兜底补全）。

src/x_sync_sources.rs: 零外部 CLI 依赖的 X 书签同步引擎（Sip 原生 X GraphQL 书签拉取与取消收藏、官方 X API v2 OAuth 2.0 PKCE 本机回调、JSON 文件导入、外链正文抓取离线归档）。

[PROTOCOL]: Update this header on change, then check AGENTS.md
