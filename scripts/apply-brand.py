#!/usr/bin/env python3
# [INPUT]: brand/brand.json（产品名、中文名、窗口标题、bundle id、图标路径、上游信息）。
# [OUTPUT]: 改写 nsh.json 的 name/id/icon/window.title，生成 src/brand.ts 与 ext/sip-native/src/brand.rs（含 SOURCE_URL）。
# [POS]: 品牌唯一替换入口。定名后只改 brand.json（及 brand/ 下两张 PNG），再运行本脚本。--check 只校验不写入。
# [PROTOCOL]: Update this header on change, then check AGENTS.md
"""Apply brand/brand.json to every place the build reads a product name, id or icon."""
import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BRAND_JSON = os.path.join(ROOT, "brand", "brand.json")
NSH_JSON = os.path.join(ROOT, "nsh.json")
TS_OUT = os.path.join(ROOT, "src", "brand.ts")
RS_OUT = os.path.join(ROOT, "ext", "sip-native", "src", "brand.rs")

REQUIRED = ("name", "nameZh", "windowTitle", "bundleId", "slug", "appIcon", "logo")


def load_brand():
    with open(BRAND_JSON, encoding="utf-8") as f:
        brand = json.load(f)
    missing = [k for k in REQUIRED if not str(brand.get(k, "")).strip()]
    if missing:
        sys.exit(f"brand.json is missing: {', '.join(missing)}")
    if not re.fullmatch(r"[a-z][a-z0-9-]*(\.[a-z0-9-]+){2,}", brand["bundleId"]):
        sys.exit("bundleId must look like reverse DNS, e.g. app.example.reader")
    if not re.fullmatch(r"[a-z][a-z0-9-]*", brand["slug"]):
        sys.exit("slug must be lowercase ascii, digits or '-'")
    for key in ("appIcon", "logo"):
        path = os.path.join(ROOT, brand[key])
        if not os.path.isfile(path) or not path.endswith(".png"):
            sys.exit(f"{key} must point to an existing PNG: {brand[key]}")
    return brand


def lit(value):
    # JSON string literals are valid TS and (for these ASCII/CJK values without escapes) Rust literals.
    return json.dumps(value, ensure_ascii=False)


def render_ts(b):
    logo = os.path.relpath(os.path.join(ROOT, b["logo"]), os.path.join(ROOT, "src")).replace(os.sep, "/")
    up = b.get("upstream", {})
    return f'''/**
 * [INPUT]: brand/brand.json via scripts/apply-brand.py（生成文件，勿手改）
 * [OUTPUT]: exports BRAND（产品名、中文名、窗口标题、bundle id、上游信息）、BRAND_NAME（中文界面文案用名）与 BRAND_LOGO
 * [POS]: TSX 端唯一品牌来源。界面文案引用这里，不再写死产品名。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import brandLogoAsset from "{logo}";

export const BRAND = {{
  name: {lit(b["name"])},
  nameZh: {lit(b["nameZh"])},
  windowTitle: {lit(b["windowTitle"])},
  bundleId: {lit(b["bundleId"])},
  slug: {lit(b["slug"])},
  sourceUrl: {lit(b.get("sourceUrl", ""))},
  upstream: {{
    name: {lit(up.get("name", ""))},
    version: {lit(up.get("version", ""))},
    author: {lit(up.get("author", ""))},
    url: {lit(up.get("url", ""))},
    license: {lit(up.get("license", ""))},
  }},
}} as const;

/** Product name used inside Chinese UI copy. */
export const BRAND_NAME: string = BRAND.nameZh;
/** Product name used inside English UI copy. */
export const BRAND_NAME_EN: string = BRAND.name;
/** In-app logo (sidebar, about page, posters). */
export const BRAND_LOGO = brandLogoAsset;
'''


def render_rs(b):
    logo = "../../../" + b["logo"].replace(os.sep, "/")
    up = b.get("upstream", {})
    return f'''/**
 * [INPUT]: brand/brand.json via scripts/apply-brand.py（生成文件，勿手改）
 * [OUTPUT]: exports APP_NAME/APP_NAME_ZH/WINDOW_TITLE/BUNDLE_ID/SLUG/KEYCHAIN_SERVICE/LOGO_PNG/SOURCE_URL 与上游声明常量
 * [POS]: sip-native 端唯一品牌来源：数据目录、钥匙串服务名、用户可见文案与导出文件名都引用这里。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */

pub const APP_NAME: &str = {lit(b["name"])};
pub const APP_NAME_ZH: &str = {lit(b["nameZh"])};
pub const WINDOW_TITLE: &str = {lit(b["windowTitle"])};
pub const BUNDLE_ID: &str = {lit(b["bundleId"])};
pub const SLUG: &str = {lit(b["slug"])};
/// macOS Keychain service that holds this app's credential vault.
pub const KEYCHAIN_SERVICE: &str = {lit(b["bundleId"] + ".credentials")};
pub const LOGO_PNG: &[u8] = include_bytes!({lit(logo)});
/// Where this build's source is published (AGPL); empty until decided.
pub const SOURCE_URL: &str = {lit(b.get("sourceUrl", ""))};

pub const UPSTREAM_NAME: &str = {lit(up.get("name", ""))};
pub const UPSTREAM_VERSION: &str = {lit(up.get("version", ""))};
pub const UPSTREAM_URL: &str = {lit(up.get("url", ""))};
'''


def apply_nsh_json(b, text):
    data = json.loads(text)
    data["name"] = b["name"]
    data["id"] = b["bundleId"]
    data["icon"] = b["appIcon"]
    data.setdefault("window", {})["title"] = b["windowTitle"]
    return json.dumps(data, ensure_ascii=False, indent=2) + "\n"


def main():
    check = "--check" in sys.argv[1:]
    b = load_brand()
    with open(NSH_JSON, encoding="utf-8") as f:
        nsh_old = f.read()
    outputs = {NSH_JSON: apply_nsh_json(b, nsh_old), TS_OUT: render_ts(b), RS_OUT: render_rs(b)}
    stale = []
    for path, body in outputs.items():
        old = open(path, encoding="utf-8").read() if os.path.exists(path) else None
        if old != body:
            stale.append(os.path.relpath(path, ROOT))
            if not check:
                with open(path, "w", encoding="utf-8") as f:
                    f.write(body)
    if check and stale:
        sys.exit("brand files out of date, run scripts/apply-brand.py: " + ", ".join(stale))
    print(("checked" if check else "applied") + f" brand {b['name']} ({b['bundleId']})"
          + (f"; updated {', '.join(stale)}" if stale and not check else ""))


if __name__ == "__main__":
    main()
