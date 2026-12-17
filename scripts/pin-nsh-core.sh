#!/usr/bin/env bash
# [INPUT]: NSH 生成的 Rust 工作区锁文件（.nsh/rust-describe/Cargo.lock 与 ~/.nsh/builds/*/Cargo.lock）。
# [OUTPUT]: 把 nshm（nsh-icon ">=0.7"）解析出的 nsh-core / nsh-macros 0.10.x 钉回与 v0.3.7 匹配的 0.9.0。
# [POS]: `nsh check`/`nsh package` 首次报 “multiple different versions of crate nsh_core / mismatched types Registry” 时运行，之后重跑原命令。
# [PROTOCOL]: Update this header on change, then check AGENTS.md
set -euo pipefail
cd "$(dirname "$0")/.."
PIN="${NSH_CORE_PIN:-0.9.0}"
pinned=0
for lock in .nsh/rust-describe/Cargo.lock "$HOME"/.nsh/builds/*/Cargo.lock; do
  [[ -f "$lock" ]] || continue
  manifest="$(dirname "$lock")/Cargo.toml"
  for crate in nsh-core nsh-macros; do
    for v in $(awk -v c="$crate" '$0=="name = \""c"\""{getline; gsub(/version = |"/,""); print}' "$lock" | sort -u); do
      [[ "$v" == "$PIN" ]] && continue
      echo "pin $crate $v -> $PIN in $lock"
      cargo update --manifest-path "$manifest" -p "$crate@$v" --precise "$PIN"
      pinned=1
    done
  done
done
if [[ $pinned == 0 ]]; then
  echo "nsh-core already at $PIN (or no generated workspace yet: run nsh check once first)"
fi
