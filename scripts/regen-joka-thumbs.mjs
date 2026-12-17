/**
 * Regenerate src/components/JokaThemes.ts preview thumbnails with current brand logo/name.
 * Reuses ext/sip-native/assets/sip-joka.js.gz (no adjacent joka-mobile / esbuild required).
 * Usage: node scripts/regen-joka-thumbs.mjs
 */
import playwright from "/Users/mac/code/sip-replica/tooling-joka/node_modules/playwright/index.js";
const { chromium } = playwright;
import { readFile, writeFile, access } from "node:fs/promises";
import { gunzipSync } from "node:zlib";
import { fileURLToPath } from "node:url";
import { constants as fsConstants } from "node:fs";

process.chdir(fileURLToPath(new URL("..", import.meta.url)));
const brand = JSON.parse(await readFile("brand/brand.json", "utf8"));
const gz = await readFile("ext/sip-native/assets/sip-joka.js.gz");
const js = gunzipSync(gz).toString("utf8");
const brandLabel = brand.nameZh || brand.name;
const fontRoot = "/tmp/joka-fonts";

async function exists(path) {
  try { await access(path, fsConstants.R_OK); return true; } catch { return false; }
}

const browser = await chromium.launch({ channel: "chrome", headless: true });
try {
  const page = await browser.newPage();
  await page.route("**/*", async (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/") {
      return route.fulfill({
        contentType: "text/html",
        body: '<!doctype html><meta charset="utf-8"><script src="/joka.js"></script>',
      });
    }
    if (path === "/joka.js") {
      return route.fulfill({ contentType: "application/javascript", body: js });
    }
    if (path === "/joka/logo.png") {
      return route.fulfill({ path: brand.logo });
    }
    if (/^\/fonts\/[\w.-]+\.(ttf|otf|woff2)$/.test(path)) {
      const name = path.split("/").pop();
      const candidates = [
        fontRoot + "/" + name,
        fontRoot + "/wenkai.ttf",
        "ext/sip-native/assets/fonts/" + name,
      ];
      for (const c of candidates) {
        if (await exists(c)) return route.fulfill({ path: c });
      }
      return route.abort();
    }
    return route.abort();
  });
  page.on("pageerror", (e) => console.error("pageerror", e.message));
  await page.goto("http://localhost/");
  const themes = await page.evaluate(async (brandName) => {
    const result = [];
    for (const t of window.sipJoka.themes) {
      const art = await window.sipJoka.render({
        theme: t.id,
        quoteOrig: "风吹过树梢，\n光落在书页上。",
        quoteZh: "",
        episodeTitle: "林间笔记",
        showTitle: "Reading Notes",
        ratio: "3:4",
        fontId: "wenkai",
        showLogo: true,
        brandName,
      });
      const small = document.createElement("canvas");
      small.width = 162;
      small.height = 216;
      const ctx = small.getContext("2d");
      ctx.imageSmoothingQuality = "high";
      ctx.drawImage(art, 0, 0, 162, 216);
      result.push({ ...t, image: small.toDataURL("image/jpeg", 0.83) });
      art.width = 0;
    }
    return result;
  }, brandLabel);
  if (new Set(themes.map((t) => t.id)).size !== themes.length) {
    throw new Error("模板编号重复");
  }
  const header = `/**
 * [INPUT]: book-engine/build-joka.mjs 读取 Joka 目录并渲染示例。
 * [OUTPUT]: 海报模板名、ID 和预览图。
 * [POS]: 构建生成，供 PosterModal 离线显示。请修改生成器。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */`;
  await writeFile(
    "src/components/JokaThemes.ts",
    header + "\nexport const jokaThemes = [\n" + themes.map((t) => JSON.stringify(t)).join(",\n") + "\n];\n"
  );
  console.log(themes.length, "themes; brandLabel=", brandLabel, "logo=", brand.logo);
} finally {
  await browser.close();
}
