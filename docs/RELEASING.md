# 发布 Sip · 细品 / Releasing Sip

> ⚠️ 本文件是**上游 Sip** 的发布手册，签名身份、公证配置和 GitHub 仓库都属于上游作者。本分支（ReaderNext 占位名）**不要**按本文发布，也不要运行 `scripts/release.sh`；本机打包请看 [BUILD-MACOS.md](BUILD-MACOS.md)。


Sip 的正式发布与 Apple 公证（Notarization）操作手册。发布前先对照本手册核对签名、公证、增量包与线上校验，流程变更时同步更新本文与 [scripts/release.sh](../scripts/release.sh)。

## 选择发布通道

| 改动范围 | 通道 | 触达用户 | 命令 |
| --- | --- | --- | --- |
| 仅 `src/`（TSX 界面、文案、交互、CSS），未改 `ext/sip-native/` Rust 代码或原生权限 | **TSX 增量热更新（OTA）** | 客户端启动或「检查增量更新」后秒级拉取 | `./scripts/release.sh ota "更新说明"` |
| 改动 `ext/sip-native/`、Rust 依赖、`ext/subcast-core/`、图标或 NSH Runtime | **完整应用发版（App + DMG + 差分补丁）** | 应用内 zstd 差分更新 + DMG 全新安装 | `./scripts/release.sh app <版本号> "更新说明"` |

拿不准时一律走 **`app` 完整发版**。

## 环境与凭据前提

执行发布前确认以下本机凭据已就绪（切勿把私钥或密码写入仓库）：

1. **NSH 更新与热更新签名密钥**（`~/.config/sip-release-keys/`）：
   - `release.secret` / `release.cert`：签名 `.nshpkg` 热更新包。
   - `update.secret`：签名 `latest.json`（生成 `latest.json.sig`）。
   - `archives/`：存放上一版本 `Sip-<ver>-macos-aarch64.tar.gz`，用于自动生成 `zstd` 差分补丁。
2. **Apple Developer ID 签名证书**：本机登录钥匙串中存在 `"Developer ID Application: xiangyang qiao (BRCU3DPFH4)"`（Team `BRCU3DPFH4`）。
3. **Apple 公证 Keychain Profile**：名称固定为 **`notary`**（与 SubCast 共用）。确认命令：
   ```sh
   xcrun notarytool history --keychain-profile "notary"
   ```
   若新机器尚未录入，一次性配置：
   ```sh
   xcrun notarytool store-credentials "notary" \
     --apple-id "<apple-id>" \
     --team-id "BRCU3DPFH4" \
     --password "<app-specific-password>"
   ```
4. **GitHub CLI**：`gh auth status` 已登录 `joeseesun` 且屏幕保持解锁（确保可以无阻塞访问钥匙串签名）。

## 一键发布步骤

### 1. 发布前测试与提交

```sh
export RUSTUP_TOOLCHAIN=1.99.1
nsh check
SIP_DATA_DIR="$(mktemp -d)" SUBCAST_DATA_DIR="$(mktemp -d)" nsh test
```

确认全部通过后提交代码并推送 `main`。先执行一次干跑核对版本与产物列表：

```sh
./scripts/release.sh app 0.3.1 "发布说明" --dry-run
```

### 2. 执行完整发布（自动签名 + 公证 + 装订 + 差分补丁 + 上传）

```sh
./scripts/release.sh app 0.3.1 "更新说明 Markdown"
```

`scripts/release.sh` 在 `app` 模式下默认对 macOS 双架构（`SIP_MACOS_ARCHES="arm64 x86_64"`）严格按以下顺序执行（若证书或 `notary` profile 不可用则立即失败中止，绝不静默跳过公证）：

1. 更新 `nsh.json` 的 `version` 与 `build`（若当前提交已提前递增为目标版本，则保留现有 `build`）。
2. 运行 `nsh publish` 构建并签名 `.nshpkg` 增量热更新包。
3. 依次对 `arm64`（Apple Silicon）与 `x86_64`（Intel）执行 `nsh package --target macos --arch <arch> --sign ...` 产出开启 Hardened Runtime 的 `.nsh/out-<arch>/Sip.app`（`strip -x` 后重签并校验二进制架构）。
4. **公证并装订各架构 `Sip.app`**：
   - `codesign --verify --deep --strict .nsh/out-<arch>/Sip.app`
   - `ditto -c -k --keepParent .nsh/out-<arch>/Sip.app Sip-<arch>.zip`
   - `xcrun notarytool submit Sip-<arch>.zip --keychain-profile "notary" --wait`
   - `xcrun stapler staple .nsh/out-<arch>/Sip.app` + `spctl -a -t exec -vv .nsh/out-<arch>/Sip.app`
   - **装订完成后**用 `COPYFILE_DISABLE=1 tar -czf` 生成 `Sip-<ver>-macos-aarch64.tar.gz` 与 `Sip-<ver>-macos-x86_64.tar.gz`，确保应用内自动更新与差分补丁包含已装订票据；同时将已装订的 `arm64` `Sip.app` 同步到 `.nsh/out/Sip.app` 供本机安装。
5. **制作、签名、公证并装订双架构 DMG**：
   - 基于各自已装订的 `Sip.app` 与 `/Applications` 软链生成 `Sip-<ver>-macos-arm64.dmg` 与 `Sip-<ver>-macos-x86_64.dmg`。
   - `codesign --force --sign ... --timestamp` 签名 DMG。
   - `xcrun notarytool submit` → `xcrun stapler staple` → `spctl -a -t open --context context:primary-signature -v`。
   - 分别复制稳定直链文件名 `Sip-macos-arm64.dmg` 与 `Sip-macos-x86_64.dmg`（供对应完整版本的下载链接使用）。
6. 结合 `~/.config/sip-release-keys/archives/` 中的旧版双架构归档运行 `nsh update-manifest`，生成 `zstd` 差分补丁、签名 `latest.json` 与 `latest.json.sig`，并在 Release 说明末尾追加 `### SHA-256`。
7. 先提交并推送 `nsh.json` 到 `main`，再上传到 `joeseesun/sip` GitHub Release（**先上传安装包、归档和补丁，最后上传 `latest.json` 与 `latest.json.sig`**）。

> 临时调试如需跳过耗时数分钟的 Apple 联网公证，可设置 `SIP_SKIP_NOTARIZE=1`，但公开发版严禁跳过。

## 手动补公证排查（遇到中断时）

如果发布脚本在某一步中断，需要手动验证或重传：

```sh
# 1. 查看最近公证提交状态与失败日志
xcrun notarytool history --keychain-profile "notary"
xcrun notarytool log <submission-id> --keychain-profile "notary"

# 2. 验证本地 App / DMG 是否真正被 Gatekeeper 认可为已公证
spctl -a -t exec -vv .nsh/out/Sip.app
spctl -a -t open --context context:primary-signature -v .nsh/release-out/Sip-0.3.1-macos-arm64.dmg
```

两项均应打印 `accepted` 与 `source=Notarized Developer ID`。重打已装订 `.app` 的 `.tar.gz` 后，务必删掉旧 `.patch` 重新运行 `nsh update-manifest`，再用 `gh release upload <tag> --clobber` 先覆盖大文件、最后覆盖 `latest.json` 与 `latest.json.sig`。

## 发布后线上实测门禁（缺一不可）

每次发版完成后立即执行端到端线上校验：

```sh
curl -fsSL https://github.com/joeseesun/sip/releases/latest/download/latest.json
```

确认以下全部通过才算发版完成：

1. `latest.json`、`latest.json.sig`、`Sip-macos-arm64.dmg`、`Sip-macos-x86_64.dmg` 及 `latest.json` 中列出的双架构 `.tar.gz`、每个 `.patch` 和 `.nshpkg` 使用 `curl -fsSLI` 均返回 `HTTP/2 200`。
2. `content-length` 与 `latest.json` 中的 `size` 及本地产物的字节数逐字节一致。
3. 本机按 `GEMINI.md` 将已公证的 `.nsh/out/Sip.app` 覆盖安装到 `/Applications/Sip.app`，刷新 LaunchServices（`lsregister -f /Applications/Sip.app`）并启动验证。

## 常见陷阱

- **Pipefail SIGPIPE 141**：不要写 `xcrun notarytool ... | grep -q "status: Accepted"`，先用变量捕获完整输出 `out=$(xcrun notarytool ... 2>&1) || true`，再对 `$out` 做匹配。
- **公证顺序颠倒**：必须在 `stapler staple Sip.app` 之后再打 `.tar.gz` 与 `.dmg`，否则应用内更新收到的包或镜像里的 `.app` 离线无票据。
- **清单抢跑**：不要把 `latest.json` 放在大文件之前上传，否则在线客户端检查更新时会因为 `.tar.gz` / `.patch` 尚未就绪而 404。

## 官网与 README 同步

正式仓库的 app 和 ota 发布在签名清单上传后运行 scripts/sync-release.py。dry-run 和其他仓库跳过同步。
在同级目录保留 sip-website。两仓使用 main。官网工作区和客户端 README 须干净。
准备 Python 3.9+、Node.js 20+、npm、Chrome 与两个仓库的推送权限。保留 .nsh/release-out 直到核验完成。

脚本对照 GitHub 最新正式版校验本地产物。完整版本需要双架构 DMG。热更新沿用对应完整版本的 DMG 和校验值。
官网提交 src/release.json 和 public/og.png。部署通过后更新 README 的 sip:version、sip:notes 标记与三个位置的双架构链接。
保留标记和截图。发布说明写入 GitHub Release，页面链接到该版本。

失败后先核对 git status 和官网部署记录。推送失败时先补推本次提交。部署失败时重跑对应 Actions 任务。
运行 `python3 scripts/sync-release.py <已发布标签>` 重试。加 `--check` 只读验证。不要重跑打包命令。
