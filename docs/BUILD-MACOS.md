# 在 Apple 芯片 Mac 上构建与安装

本分支 v1 只支持 **macOS · Apple 芯片（arm64）**。安装包需要在 Mac 上构建：本仓库的开发环境是 Linux，无法生成 `.app` / `.dmg`。

> 名称与图标目前是占位：**ReaderNext**，bundle id `app.readernext.desktop`。改名只需修改 `brand/brand.json` 并替换 `brand/app-icon.png`、`brand/logo.png`，然后运行 `python3 scripts/apply-brand.py`。

## 1. 准备环境（一次）

1. macOS 14 或更新版本，Apple 芯片。
2. Xcode 命令行工具：`xcode-select --install`
3. CMake 与 Python 3（例如 `brew install cmake python`）。
4. Rust 1.99.1：
   ```sh
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   rustup toolchain install 1.99.1
   ```
5. Native Shell（NSH）**0.9.0**，按 [nsh.dev](https://nsh.dev/) 的说明安装，确认 `nsh --version` 输出 0.9.0。

## 2. 构建 DMG

```sh
cd sip                      # 本仓库根目录
bash scripts/package-macos.sh
```

脚本依次执行：品牌一致性检查 → `scripts/prepare.sh` → `nsh check` → `nsh test`（使用临时数据目录，凭据只在内存中，不会读写钥匙串）→ `nsh package --target macos --arch arm64` → 去除调试符号并签名 → 生成 DMG。

产物：

- `dist/ReaderNext-0.1.0-macos-arm64.dmg`
- `dist/ReaderNext-0.1.0-macos-arm64.dmg.sha256`

可选环境变量：

| 变量 | 作用 |
| --- | --- |
| `SKIP_TESTS=1` | 跳过 `nsh test`（不推荐） |
| `SIGN_ID="Developer ID Application: …"` | 使用你自己钥匙串里的 Developer ID 证书签名（默认 ad-hoc 签名）。脚本**不做公证**，也不上传任何东西。 |

### 常见问题

- **`nsh check` 报 “multiple different versions of crate nsh_core” 或 “mismatched types Registry”**：NSH 生成的工程把 `nsh-core` 解析到了 0.10.x。脚本会自动运行 `scripts/pin-nsh-core.sh` 钉回 0.9.0 后重试；手动处理时也是先跑这个脚本，再重跑 `nsh check`。
- **TypeScript 报 `target/` 下的 `.ts` 文件出错**：这是 CMake 生成的文件，`tsconfig.json` 已排除 `target/`、`**/target/`；如仍出现，删除仓库内的 `target/` 后重试。
- **缺少 `hackerbooks.bin`**：先运行 `bash scripts/prepare.sh`（打包脚本已包含这一步）。

不要使用 `scripts/release.sh` 和 `docs/RELEASING.md`：它们是上游 Sip 的发布流程，绑定上游作者的签名身份和 GitHub 仓库。

## 3. 安装

1. 双击打开 DMG，把 **ReaderNext** 拖进「应用程序」。
2. 首次打开：
   - 在**构建它的那台 Mac** 上直接打开即可。
   - 从别的电脑拷贝过来的 DMG（ad-hoc 签名、未公证）会被 Gatekeeper 拦下。请在「应用程序」里**右键 → 打开 → 打开**，或在「系统设置 → 隐私与安全性」里点「仍要打开」。也可以在终端执行：
     ```sh
     xattr -dr com.apple.quarantine /Applications/ReaderNext.app
     ```
3. 校验安装包（可选）：`shasum -a 256 -c ReaderNext-0.1.0-macos-arm64.dmg.sha256`

### 钥匙串提示

所有凭据（AI API Key、各平台登录凭证、WordPress 应用密码、知识星球登录 token、WebDAV 密码等）保存在登录钥匙串的一个条目里：服务名 `app.readernext.desktop.credentials`，账户 `vault`。

- 首次保存凭据时，macOS 可能询问是否允许 ReaderNext 访问钥匙串，请选择「始终允许」。
- ad-hoc 签名的应用**每次重新构建后签名都会变化**，macOS 会再次询问，同样选择「始终允许」即可。改用固定的 Developer ID 证书（`SIGN_ID`）签名可以避免反复询问。
- 可以在「钥匙串访问」里搜索 `app.readernext.desktop.credentials` 查看或删除该条目；删除后应用里的所有登录都会失效。

## 4. 数据位置

| 内容 | 位置 |
| --- | --- |
| 阅读数据、订阅、笔记、设置（SQLite） | `~/Library/Application Support/app.readernext.desktop/` |
| 音视频 / 字幕 / 生词核心数据 | 同目录下 `media-core/` |
| 凭据 | 登录钥匙串，服务名 `app.readernext.desktop.credentials` |

本应用与上游 Sip 的数据目录和钥匙串条目相互独立：不会读取上游 Sip 的订阅和登录信息。如果同一目录里存在旧版明文 `keys.local.json`，首次启动时会导入钥匙串、校验后删除（见 [SECURITY.md](../SECURITY.md)）。

首次启动时，如果本机有上游 SubCast 的数据目录（`~/Library/Application Support/ai.qiaomu.subcast`），应用会沿用上游逻辑一次性导入：数据库以快照方式复制到 `media-core/`，模型和缓存等大文件用硬链接共享（跨磁盘时复制），不修改原目录。是否保留这一导入，见 PROGRESS 中「需要用户决定的事」。

## 5. 卸载

1. 删除 `/Applications/ReaderNext.app`。
2. 删除数据目录 `~/Library/Application Support/app.readernext.desktop/`。
3. 在「钥匙串访问」中删除 `app.readernext.desktop.credentials`。
