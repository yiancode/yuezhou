# book-engine/
> L2 | Parent: ../AGENTS.md

build-joka.mjs: 执行 `node book-engine/build-joka.mjs`。读取相邻 joka-mobile 的渲染器，复用 qiaomu-reader 的 esbuild 编译并 Gzip 预压缩输出 `ext/sip-native/assets/sip-joka.js.gz` 与 48 款模板样张（样张的标志与署名取自 brand/brand.json）。当前提交的 sip-joka.js.gz 对署名一行做过等价手工修补、48 款样张仍是上游渲染，重建后即与源码一致。
build-defuddle.mjs: 执行 `node book-engine/build-defuddle.mjs`。将 `defuddle/full`（Obsidian Web Clipper 核心）与 `src/sip-defuddle.js` 编译并 Gzip 预压缩输出 `ext/sip-native/assets/sip-defuddle.js.gz`，供离屏 WKWebView 零依赖调用。
src/sip-defuddle.js: 浏览器端 Defuddle 提取入口（含懒加载图片还原与 SPA 就绪检测），挂载 `window.__sipDefuddleExtract`。
src/sip-joka.js: 对接 Joka 主题、灵感画廊与组合生成器。加载本机字体与标志（可选字体离线或拉取失败时自动清理失败 Promise 缓存并回退内嵌霞鹜文楷出图）。用同一画布生成预览和导出图。
build.mjs: 复用相邻 qiaomu-reader 的依赖。校验阅读脚本语法。将离线资源输出至 ext/sip-native/assets/book-engine。
生成的 book-engine.js 含内嵌数据。保留原始字节。提交前执行 node --check ext/sip-native/assets/book-engine/book-engine.js。
src/index.html: 载入阅读画布与本地脚本。
src/book-engine.css: 宿主页面样式。区分品牌橙和错误红。
src/sip-book-engine.js: 桥接原生阅读器、Foliate 与 PDF.js。同步清理已删除 EPUB CFI 高亮批注，分片让步式提取 PDF AI 上下文并按页释放未渲染 PDF 页缓存。标记空白段落。按纸色渲染链接，并支持 `unicode-range` 中英文字体分离与 `size-adjust`/字号偏移排版。

[PROTOCOL]: Update this header on change, then check AGENTS.md
