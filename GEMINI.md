# 阅舟 YueZhou（基于 Sip · 细品 v0.3.7 修改）- Native AI Information Learning Client (RSS + Video/Podcast + Ebooks + Transcription)
Native Shell (nsh 0.9) + TSX (Solid Signals) + Embedded WKWebView Book Engine (`foliate-js` + `pdfjs-dist` + `marked`) + Rust (`ext/sip-native` + `subcast-core`) + SQLite + Lucide (`nsh-icon-lucide`)

<directory>
brand/ - 本分支的品牌唯一来源：brand.json（产品名 YueZhou / 阅舟、窗口标题、bundle id app.yuezhou.reader、slug、图标路径、上游署名）与「阅舟」图标 app-icon.png（1024×1024）/ logo.png（由 scripts/derive-logo.py 从图标生成）。改名或换图标只改这里，再运行 scripts/apply-brand.py。
.github/ - 缺陷、建议与 PR 模板。
docs/ - 本分支构建安装手册（BUILD-MACOS.md）、上游原始 README（UPSTREAM-README.md）、上游发布手册（RELEASING.md，本分支勿用）、WordPress 与知识星球方案及风险（PLATFORMS-WORDPRESS-ZSXQ.md）及 README 使用的界面截图和海报样张。
licenses/ - 随源码分发的第三方许可。NOTICE.md 说明来源。
tests/ - 本地订阅、播放器、大书架、随机漫步、选文工具与核心数据可靠性（退出刷盘串行、短文零阻塞、分页与短词召回）回归测试。使用独立合成数据。
design-previews/ - 本地设计样机及选型记录。客户端不打包样机。
assets/ - 像素书友图集和橙色折带 S 图标。AppIcon.icon 保存原图与系统遮罩。app-icon.png 供 NSH 打包。sip-logo.png 供应用内显示。
book-engine/ - 构建 Joka 离线画布和海报样张。Offline esbuild bundler compiling Foliate.js, PDF.js (44 CMaps + WASM), Text-Book, and Kindle EPUB→AZW3 converter into `ext/sip-native/assets/book-engine/`
ext/subcast-core/ - Vendored standalone media/podcast/YouTube/ASR/TTS/AI/vocab core crate (synced with SubCast v0.3.28 + QuickJS-ng/BgUtil PO-Token YouTube extraction, cloud+local shadowing, dynamic proxy refresh; 本分支把 AI 服务商收敛为唯一的用户自配 OpenAI 兼容接口（settings::USER_PROVIDER_ID / AI_NOT_CONFIGURED），translate.rs 改为调用该接口逐行翻译（不再使用免费机翻），社区共享默认关闭且关闭时不上传也不查询, with `assets/logo.png` so Sip builds with zero sibling-repo dependencies)
ext/sip-native/ - Native Rust backend engine (凭据统一存入系统钥匙串单条目 credential_vault.rs（旧明文 keys.local.json 导入校验后删除、不导出环境变量、错误文本打码）, RSS/Atom/OPML, 5s-TTL dynamic proxy-aware `http_client`, WAL 读写分离与 FTS5 trigram 全文检索, Qiaomu RSS API with opt-in WeChat catalog & unified 5-modality subscription management, X/微博/Bluesky/即刻/知乎/Hacker News 双轨云端+本机引擎/RSSHub 可扩展社交连接器、WordPress（REST API + 应用密码，wordpress.rs）与知识星球（网页登录 token、串行限速，zsxq.rs）订阅与统一三栏/卡片精读工作台 + Readwise X 高被引榜 + 原生 WebKit 一键登录 + X Cookie 中文搜人与书签原生直连同步 + 防盗链图片与 Range 视频代理, 跨模态学习统计与 AI 学习画像, Discovery catalog, bundled subcast-core media/ASR/shadowing/AI bridge + optional on-demand Cohere Nano on Apple Silicon + macOS offscreen WKWebView A4 PDF export, Markdown 文件夹订阅与可选写回、搜索、压缩 SQLite 词典 `assets/dict/en.sqlite.gz`、选文/漫步/段落批量双语翻译（仅用户 AI 接口，单词可回落离线词典）、卡片与海报渲染 + 微信读书逐书同步与本地书关联 + WebDAV 书籍双向云同步与按需下载 + Offline Web Archiver + Cross-Modal Hybrid Search/Ambient Connections + embedded sip-mcp Server, Ebook SQLite/Loopback HTTP Server/AI/Lookup/AnkiConnect/HackerBooks/Gutenberg/Qiaomu-Ebook/Calibre/Kindle/TTS)
src/ - Native TSX UI application (4 subdirectories: api/, store/, components/, utils/) with 5 four-character light/dark themes, adaptive media gallery, bookstore-style Discover, Spotlight Cmd+K search, 3-wave startup, delta AI streaming, Magpie/keyless AI readiness, 单一 OpenAI 兼容 AI 接口设置（无免费翻译引擎选择）, Walk/Article bilingualOrder (`orig-first` / `zh-first`), live bilingual subtitle color/scene stage & balanced CJK word-timed overlays, cloud+local shadowing coaching bar, native A4 PDF export, 5-tap Labs unlock, on-demand font caching, Windows native titleBar & OTA guard, and configurable sidebar visibility toggles
scripts/ - package-macos.sh 在 Apple 芯片 Mac 上本机构建并生成 DMG（不公证、不发布）。make-platform-glyphs.py 生成知识星球/WordPress 中性占位平台图标。apply-brand.py 把 brand/brand.json 写入 nsh.json、src/brand.ts 与 ext/sip-native/src/brand.rs（--check 只校验）。derive-logo.py 从应用图标生成应用内标志。make-placeholder-icon.py 是定名前的占位图标生成器（保留备查）。pin-nsh-core.sh 把 NSH 生成工程里被 nshm 解析到 0.10.x 的 nsh-core 钉回 0.9.0。prepare.sh 核验内嵌 subcast-core 与压缩词典并补齐示例书目。pack-hackerbooks.py 从站点数据生成精简离线书目。pack-dict.py 编译只读词典索引。Local launch helper (`dev.sh`) and GitHub Releases dual-track OTA/diff-patch release script (`release.sh`)
</directory>

<config>
.gitattributes - 保留离线阅读脚本内嵌数据的原始字节。
README.md - 本派生版本说明（基于 Sip v0.3.7 修改、与上游的区别、构建安装入口、许可）。上游原始 README 移至 docs/UPSTREAM-README.md。
scripts/sync-release.py - 正式发布后同步官网与 README。
LICENSE - 上游 Sip 及本分支自有代码使用 AGPL-3.0-only。
NOTICE.md - 外部组件、字体、书籍和数据来源。
CONTRIBUTING.md - 复现开发环境和离线引擎构建。
SECURITY.md - 私密反馈、令牌、存储与社区上传边界。
CODE_OF_CONDUCT.md - 社区参与和反馈约定。
DESIGN.md - 空状态插画、书架布局、随机漫步、排版与动效约定。
nsh.json - NSH app identity (name/id/icon/window.title 由 scripts/apply-brand.py 从 brand/brand.json 写入，当前为 阅舟 YueZhou / app.yuezhou.reader), desktop window config, and nshm dependencies。本分支删除了上游 updater 通道（避免被上游 Sip 安装包覆盖），在线更新关闭。
tsconfig.json - TypeScript config extending .nsh/tsconfig.json，排除 target/ 等构建目录（CMake 会在其中生成 .ts）
App.tsx - Application entry mounting the main desktop Window and SipShell
App.test.tsx - 验证全部音视频、启动直达阅读、字标、手动指南和弹层操作。Headless NSH UI verification tests
</config>

<delivery>
每次功能开发或修复完成并通过 `nsh check && nsh test` 后，自动执行 Release 打包（`nsh package --target macos`），覆盖安装到 `/Applications/YueZhou.app`、刷新 LaunchServices 并自动启动供用户直接测试；Windows 桌面端由 `.github/workflows/build-windows.yml` 在 `windows-latest` 上自动构建。
</delivery>

[PROTOCOL]: Update this header on change, then check AGENTS.md
