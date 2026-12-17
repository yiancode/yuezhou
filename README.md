<p align="center">
  <img src="brand/logo.png" width="84" alt="阅舟标志">
</p>
<h1 align="center">阅舟 YueZhou</h1>
<p align="center">
  RSS、社交动态、视频播客与电子书的 AI 学习阅读客户端 · macOS（Apple 芯片）
</p>

> **本项目基于 [Sip · 细品](https://github.com/joeseesun/sip) v0.3.7（作者：向阳乔木，AGPL-3.0-only）修改。**
> 界面与功能以 Sip v0.3.7 为基准。上游版权与许可声明完整保留：见 [LICENSE](LICENSE)、[NOTICE.md](NOTICE.md) 与 [licenses/](licenses/)。
> 本分支是独立的派生版本，与上游作者无关，请不要向上游反馈本分支的问题。上游原始说明保存在 [docs/UPSTREAM-README.md](docs/UPSTREAM-README.md)。

产品名「阅舟」（英文 YueZhou），bundle id `app.yuezhou.reader`。名称、窗口标题、bundle id 与图标集中在 [brand/brand.json](brand/brand.json) 和 `brand/` 下的两张 PNG，修改后运行 `python3 scripts/apply-brand.py` 即可同步到 `nsh.json`、`src/brand.ts` 和 `ext/sip-native/src/brand.rs`；应用内标志由 `python3 scripts/derive-logo.py` 从应用图标生成。

## 与上游 Sip v0.3.7 的区别

| 方面 | 本分支 |
| --- | --- |
| 平台 | 只发布 macOS Apple 芯片（arm64）版本。在线更新通道已移除，不会被上游 Sip 的安装包覆盖。 |
| AI 与翻译 | 只调用你在「设置 → AI」填写的 **OpenAI 兼容接口**（Base URL + API Key + 模型名）。不再内置免费机器翻译，也不调用本机 Codex / Claude Code 等命令行工具。未配置时会提示去设置；查单个英文单词可回落到内置离线词典。 |
| 凭据 | API Key、各平台 Cookie / Token、WordPress 应用密码、WebDAV 密码等全部存入 **macOS 钥匙串**，不再写入明文 `keys.local.json`，也不导出为环境变量；旧文件在首次启动时导入、校验后删除。界面错误信息会打码。详见 [SECURITY.md](SECURITY.md)。 |
| 社区共享 | 上游 SubCast 社区库的上传和查询**默认关闭**，可在「设置 → AI → 自动生成」开启。 |
| 登录平台 | 保留上游的 X、微博、即刻、知乎、YouTube、B 站、微信读书（API Key）；小红书代码保留、入口按上游默认隐藏。**新增「知识星球」与「WordPress」**，方案与风险见 [docs/PLATFORMS-WORDPRESS-ZSXQ.md](docs/PLATFORMS-WORDPRESS-ZSXQ.md)。 |
| 品牌 | 名称、窗口标题、bundle id、图标集中在 `brand/`；数据目录与钥匙串条目与上游 Sip 相互独立。 |

## 构建与安装

见 [docs/BUILD-MACOS.md](docs/BUILD-MACOS.md)。简要步骤（在 Apple 芯片 Mac 上，已安装 Xcode 命令行工具、CMake、Python 3、Rust 1.99.1、NSH 0.9.0）：

```sh
bash scripts/package-macos.sh
# 产物：dist/YueZhou-<版本>-macos-arm64.dmg 及 .sha256
```

打开 DMG，把「阅舟」（YueZhou.app）拖进「应用程序」。安装包默认是 ad-hoc 签名、未经 Apple 公证：从其他电脑拷贝来的安装包首次打开时，请右键 → 打开。

开发时可直接运行：

```sh
bash scripts/prepare.sh
export RUSTUP_TOOLCHAIN=1.99.1
nsh check            # 若报 nsh_core 版本冲突：bash scripts/pin-nsh-core.sh 后重试
SIP_DATA_DIR="$(mktemp -d)" SUBCAST_DATA_DIR="$(mktemp -d)" nsh test
bash scripts/dev.sh
```

设置了 `SIP_DATA_DIR` 时，凭据只保存在内存中（不读写钥匙串），适合测试和隔离开发；需要时可用 `SIP_CREDENTIAL_STORE=keychain` 强制使用钥匙串。

## 首次使用

1. 「设置 → AI」：填写 OpenAI 兼容接口的 Base URL、API Key 和模型名，点「测试连接」。AI 解读、知识卡片、字幕与正文翻译都会使用它，会消耗你自己的额度。
2. 「设置 → 社交平台」：按需登录各平台。知识星球只能读取你已加入的星球；WordPress 用站点后台生成的「应用密码」登录，公开站点可直接订阅。
3. 导入 OPML 或粘贴链接订阅 RSS、播客、YouTube 频道等。

## 许可

- 本分支的修改与上游 Sip 自有代码一样，按 [AGPL-3.0-only](LICENSE) 授权。分发本软件（包括安装包）时，须同时提供对应的完整源代码。
- 第三方组件、字体、书籍与数据沿用各自的许可，见 [NOTICE.md](NOTICE.md)。
- 「Sip」「细品」及其标志属于上游作者，本分支不使用它们作为产品名称或图标。
