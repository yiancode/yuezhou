#!/usr/bin/env bash
# [INPUT]: macOS（Apple 芯片）、Xcode 命令行工具、Rust 1.99.1、NSH 0.9.0、python3；brand/brand.json 与 nsh.json 提供名称、bundle id 与版本。可选 SIGN_ID（本机钥匙串里的 Developer ID Application 身份）。
# [OUTPUT]: dist/<名称>-<版本>-macos-arm64.dmg（内含 .app 与「应用程序」快捷方式）及同名 .sha256。
# [POS]: 本分支的本机打包入口：只构建、签名（默认 ad-hoc）并生成 DMG，不公证、不上传、不发布。上游 release.sh 绑定上游的签名身份与发布仓库，本分支不要使用。
# [PROTOCOL]: Update this header on change, then check AGENTS.md
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "只能在 macOS 上打包（当前：$(uname -s)）" >&2
  exit 1
fi
if [[ "$(uname -m)" != "arm64" ]]; then
  echo "提示：当前不是 Apple 芯片 Mac，将尝试交叉编译 arm64。" >&2
fi

export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-1.99.1}"

python3 scripts/apply-brand.py --check
read -r NAME BUNDLE_ID VERSION < <(python3 - <<'PY'
import json
b = json.load(open("brand/brand.json"))
n = json.load(open("nsh.json"))
print(b["name"].replace(" ", ""), b["bundleId"], n["version"])
PY
)

echo "==> 1/5 准备内置资源"
bash scripts/prepare.sh

echo "==> 2/5 类型与编译检查"
if ! nsh check; then
  echo "nsh check 失败，尝试把 nsh-core 钉回 0.9.0 后重试…" >&2
  bash scripts/pin-nsh-core.sh
  nsh check
fi

if [[ "${SKIP_TESTS:-0}" != "1" ]]; then
  echo "==> 3/5 运行测试（隔离数据目录，凭据只在内存中）"
  SIP_DATA_DIR="$(mktemp -d)" SUBCAST_DATA_DIR="$(mktemp -d)" nsh test
else
  echo "==> 3/5 已按 SKIP_TESTS=1 跳过测试"
fi

echo "==> 4/5 打包 ${NAME}.app（arm64）"
OUT=".nsh/out-arm64"
rm -rf "$OUT"
mkdir -p "$OUT" dist
SIGN_ARGS=()
if [[ -n "${SIGN_ID:-}" ]]; then
  SIGN_ARGS=(--sign "$SIGN_ID")
fi
nsh package --target macos --arch arm64 -o "$OUT" ${SIGN_ARGS[@]+"${SIGN_ARGS[@]}"}

APP="$(find "$OUT" -maxdepth 1 -name '*.app' -print -quit)"
if [[ -z "$APP" ]]; then
  echo "没有在 $OUT 找到 .app" >&2
  exit 1
fi
PLIST="$APP/Contents/Info.plist"
EXE="$APP/Contents/MacOS/$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$PLIST")"
ACTUAL_ID="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$PLIST")"
if [[ "$ACTUAL_ID" != "$BUNDLE_ID" ]]; then
  echo "bundle id 不一致：Info.plist=$ACTUAL_ID，brand.json=$BUNDLE_ID" >&2
  exit 1
fi
lipo -archs "$EXE" | grep -qw arm64 || { echo "$EXE 不含 arm64" >&2; exit 1; }

strip -x "$EXE"
if [[ -n "${SIGN_ID:-}" ]]; then
  codesign --force --options runtime --timestamp --sign "$SIGN_ID" "$APP"
else
  codesign --force --sign - "$APP"
fi
codesign --verify --deep --strict "$APP"

echo "==> 5/5 生成 DMG"
DMG="dist/${NAME}-${VERSION}-macos-arm64.dmg"
STAGE="$(mktemp -d)"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname "$NAME" -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null
rm -rf "$STAGE"
if [[ -n "${SIGN_ID:-}" ]]; then
  codesign --force --sign "$SIGN_ID" --timestamp "$DMG"
fi
(cd dist && shasum -a 256 "$(basename "$DMG")" > "$(basename "$DMG").sha256")

echo ""
echo "完成：$DMG"
cat "$DMG.sha256"
echo "签名：${SIGN_ID:-ad-hoc（未公证，仅供本机或自用安装，见 docs/BUILD-MACOS.md）}"
