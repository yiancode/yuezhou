# Sip 第三方声明 / Third-party notices

> **派生版本说明 / Modified version**：本仓库「阅舟」（YueZhou）基于 [Sip · 细品 v0.3.7](https://github.com/joeseesun/sip/tree/v0.3.7)（commit 82eb15a）修改，修改部分同样按 AGPL-3.0-only 授权。主要修改：品牌集中到 `brand/`（不使用 Sip 名称与标志）、AI 与翻译只走用户自配的 OpenAI 兼容接口、凭据改存系统钥匙串、社区共享默认关闭、新增 WordPress 与知识星球订阅、移除在线更新通道。完整记录见 git 历史。以下上游版权与第三方声明保持原样。
> This repository is a modified version of Sip v0.3.7 by 向阳乔木, licensed AGPL-3.0-only like the original. Upstream copyright and third-party notices below are kept unchanged.
>
> 本分支新增的平台图标 `assets/platforms/zsxq.png`、`assets/platforms/wordpress.png` 由脚本生成（`scripts/make-platform-glyphs.py`），不含第三方商标。`brand/app-icon.png` 是本分支「阅舟」图标，由本分支维护者提供；`brand/logo.png` 由 `scripts/derive-logo.py` 从它等比缩放生成。二者均不使用上游 Sip 的名称或标志。「WordPress」「知识星球」为其各自权利人的名称，本软件仅用于标示可连接的服务。

Copyright © 2026 向阳乔木。Sip 自有代码按 [AGPL-3.0-only](LICENSE) 授权。下列组件与内容保留原许可。Sip’s source license does not relicense third-party code, books, typefaces, artwork, services or user content.

## 应用与阅读引擎

- [Native Shell](https://github.com/longbridge/nsh) 提供宿主与原生组件。Rust 版本见 [Cargo.lock](ext/sip-native/Cargo.lock)，原生模块见 [nsh.lock](nsh.lock)。
- [SubCast 04af3af](https://github.com/joeseesun/subcast/tree/04af3af12764cc13dba8cc901d5ee5a9df2b1f41) 提供 subcast-core 和词典。核心库使用 AGPL-3.0-only，构建时读取相邻仓库。
- [乔木阅读器 44c04ed](https://github.com/joeseesun/qiaomu-reader/tree/44c04ed3c501ffc5616e184530d0574174e9b4b9) 提供 PDF 资源、查词、主题及 Kindle 转换模块。保留 [GPL-3.0-only](licenses/reader-GPL-3.0.txt)、[Elton Reader](licenses/elton-reader-MIT.txt) 与 [Lyceum](licenses/lyceum-MIT.txt) 声明。Sip 自行接入 WKWebView，沿用上游对 PDF 文本标点的修补，并在阅读页面标记 Calibre 空段。
- Foliate.js、Marked、xmldom、PostCSS 见[阅读引擎许可](licenses/book-engine.txt)。JSZip、pako 等见[压缩组件许可](licenses/zip.txt)。PDF.js 见 [Apache 2.0](licenses/pdfjs-Apache-2.0.txt) 和 [CMap、JBIG2、OpenJPEG、QCMS 声明](licenses/pdfjs-data.txt)。
- [Joka 197c1fc](https://github.com/joeseesun/joka/tree/197c1fc65b9122d73fca1409db4b3b77f7887150) 的画布与主题用于金句海报。保留 [Joka](licenses/joka-MIT.txt) 和 [uqr](licenses/uqr-MIT.txt) 的 MIT 许可。Sip 调整了文字、标志和模板组合。
- 本地转写动态库来自 transcribe.cpp 0.6.0。见 [transcribe.cpp、ggml、Silero VAD 和 miniz 声明](ext/sip-native/assets/transcribe-macos-arm64/NOTICES.txt)。模型权重另行下载，适用各自的模型条款。

## 字体和内容

字体子集与字体文件适用 [SIL Open Font License 1.1](ext/sip-native/assets/fonts/zhuque-OFL.txt)。以下版权信息与该许可正文一并适用。

| 字体 | 版权 |
| --- | --- |
| [霞鹜文楷](https://github.com/lxgw/LxgwWenKai) | Copyright 2021–2025 LXGW, Copyright 2020 The Klee Project Authors |
| [Noto Sans CJK SC 与 Noto Serif SC](https://github.com/notofonts/noto-cjk) | © 2014–2021 and 2017–2024 Adobe |
| [得意黑](https://github.com/atelier-anchor/smiley-sans) | Copyright © 2022–2024 atelierAnchor |
| [朱雀仿宋](https://github.com/TrionesType/zhuque) | Copyright 2023 JadeFoci |

- 6 本 EPUB 来自 Project Gutenberg，书内保留原声明。见[版本与校验值](ext/sip-native/assets/starter-books/editions.json)及[封面来源与许可](ext/sip-native/assets/starter-books/covers/catalog.json)。各地版权期限不同，请按所在地规定使用。
- 独立博客目录由 [Tim Qian 等人的列表](https://github.com/timqian/chinese-independent-blogs/tree/4fbded82114fc10f16770d53f287e3af951678cd) 筛选整理，保留 [MIT 许可](licenses/blogs-MIT.txt)。文章由各站点提供。
- 示例书目取自 [Hacker Books 中文站](https://github.com/joeseesun/hackerbooks-cn) 的 6 条书目信息和统计值。仓库不包含完整数据快照、相关封面或 Hacker News 书评。
- 词卡与生词闪卡的单词插画、英美发音、例句朗读及词条辨析数据来自 [词光 · Word Atlas](https://github.com/designfuchen/word-atlas)，按 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) 授权，署名 `Word Atlas contributors — CC BY 4.0`。Sip 通过自有静态镜像按需缓存并用于离线词典的富媒体增强，未修改原始音画内容。
- README 的工作区与伴读截图来自 [Sip 官网](https://github.com/joeseesun/sip-website)，海报样张取自 [JokaThemes.ts](src/components/JokaThemes.ts)。项目名称和图标不表示对衍生产品的背书。
