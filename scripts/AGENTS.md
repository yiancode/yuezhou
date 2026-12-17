# scripts/
> L2 | Parent: ../AGENTS.md

prepare.sh: 核验相邻 SubCast 的提交和压缩词典资产。缺少书目时才生成示例。
sample-books.json: 仅提供六条书目与统计值。不含书评与封面。
dev.sh: 使用指定 Rust 工具链运行本地应用。
test-sync-release.py: 离线测试完整包、热更新和缺失文件。
sync-release.py: 校验 GitHub 产物，更新相邻官网并核对线上内容，再提交 README。
release.sh: （上游专用，本分支勿用）生成剥离本地符号 (`strip -x`)、Developer ID 签名并经 Apple notarization 公证装订的应用、DMG 安装包（含 Sip-macos-arm64.dmg）、zstd 差分更新、latest.json(.sig) 并附 SHA-256 发布到 GitHub Releases。仅发布时执行。
pack-hackerbooks.py: 将站点数据转换为内置快照（支持 `--slim` / `--slim-existing` 仅保留全量目录与榜单，封面与单本详情首次浏览按需缓存）。更新时运行 python3 scripts/pack-hackerbooks.py ../hackerbook/site。
pack-dict.py: 将 `en.json` 编译为 `WITHOUT ROWID` 只读 SQLite 索引并 gzip 压缩为 `en.sqlite.gz`。
package-macos.sh: 本分支本机打包入口：品牌检查 → prepare → nsh check（必要时钉 nsh-core）→ nsh test → arm64 打包、strip、签名（默认 ad-hoc，可选 SIGN_ID）→ dist/ 下 DMG 与 SHA-256。不公证、不上传。
make-platform-glyphs.py: 生成知识星球与 WordPress 的 64×64 中性占位字形图标（纯 Python，无第三方商标）。
apply-brand.py: 把 ../brand/brand.json 写入 nsh.json、src/brand.ts 与 ext/sip-native/src/brand.rs（含 SOURCE_URL）；--check 只校验不写入。
derive-logo.py: 从应用图标（brand.json 的 appIcon）裁去透明边距、等比缩放生成 512×512 应用内标志 brand/logo.png（纯 Python，无 PIL）。
make-placeholder-icon.py: 定名前使用的中性占位图标生成器；现已由「阅舟」图标取代，保留备查。
pin-nsh-core.sh: 把 NSH 生成工程里被 nshm 解析到 0.10.x 的 nsh-core / nsh-macros 钉回 0.9.0。
check-sip-guards.mjs: 自动化工程与设计守卫脚本（校验设置搜索索引全覆盖、禁用 AI 星星图标、禁用左竖线装饰、禁用原生弹窗、最小字号下限与 `font-mono`/`tabular-nums` 分离）。

公开构建使用 --sample。完整快照留在本机。完整快照来源为 Hacker Books 站点 2026-11-02 数据。包括 15,362 本书与 13,591 张封面。更新后校验源数据总数，并更新 hackerbooks.rs 的快照测试。

[PROTOCOL]: Update this header on change, then check AGENTS.md
