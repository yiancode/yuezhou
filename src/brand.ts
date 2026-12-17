/**
 * [INPUT]: brand/brand.json via scripts/apply-brand.py（生成文件，勿手改）
 * [OUTPUT]: exports BRAND（产品名、中文名、窗口标题、bundle id、上游信息）、BRAND_NAME（中文界面文案用名）与 BRAND_LOGO
 * [POS]: TSX 端唯一品牌来源。界面文案引用这里，不再写死产品名。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import brandLogoAsset from "../brand/logo.png";

export const BRAND = {
  name: "YueZhou",
  nameZh: "阅舟",
  windowTitle: "阅舟",
  bundleId: "app.yuezhou.reader",
  slug: "yuezhou",
  sourceUrl: "https://github.com/yiancode/yuezhou",
  upstream: {
    name: "Sip · 细品",
    version: "0.3.7",
    author: "向阳乔木",
    url: "https://github.com/joeseesun/sip",
    license: "AGPL-3.0-only",
  },
} as const;

/** Product name used inside Chinese UI copy. */
export const BRAND_NAME: string = BRAND.nameZh;
/** Product name used inside English UI copy. */
export const BRAND_NAME_EN: string = BRAND.name;
/** In-app logo (sidebar, about page, posters). */
export const BRAND_LOGO = brandLogoAsset;
