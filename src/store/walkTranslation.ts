/**
 * [INPUT]: walk 条目、appStore 的标题缓存与翻译偏好、sipApi.translateWalk。
 * [OUTPUT]: createWalkTranslation 提供查词原文、中文、原文、双语对照和按缺失字段重试。
 * [POS]: 每个漫步条目独享展示状态。离开条目时取消等待，丢弃迟到的响应。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { cleanup, signal, Storage } from "nsh";
import { sipApi } from "../api/client";
import { sipSettings, translatedTitles } from "./appStore";
import type { Encounter } from "./walk";

export const walkLanguages = [
  {id:"zh",label:"中文"}, {id:"original",label:"原文"}, {id:"both",label:"对照"},
] as const;
type Language = typeof walkLanguages[number]["id"];
const language = signal<Language>("zh");
const key = "walk.language.v1";
let edited = false;
void Storage.getItem(key).then(value => {
  if (!edited && (value === "original" || value === "both")) language.set(value);
}).catch(() => {});

function preview(raw: string) {
  const text = raw.replace(/<[^>]*>/g, " ").replace(/&nbsp;/gi, " ").replace(/&amp;/gi, "&")
    .replace(/&#39;|&apos;/gi, "'").replace(/&quot;/gi, '"').replace(/\s+/g, " ").trim();
  if (text.length <= 280) return text;
  const part = Array.from(text).slice(0, 278).join("");
  const boundary = Math.max(part.lastIndexOf(". "), part.lastIndexOf("。"));
  return (boundary > 160 ? part.slice(0, boundary + 1) : part.replace(/\s\S{1,20}$/, "") + "…");
}

function needsChinese(text: string) {
  const prose = text.replace(/https?:\/\/\S+/gi, "");
  const letters = prose.match(/[a-z]/gi)?.length || 0;
  return letters >= 2 && letters > 4 * (prose.match(/[\u3400-\u9fff]/g)?.length || 0);
}

export function createWalkTranslation(e: Extract<Encounter, { kind: "article" | "podcast" }>) {
  const article = e.kind === "article";
  const id = article ? e.articleId : e.episode.id;
  const title = article ? e.title : e.episode.title;
  const summary = preview(article ? e.summary : e.episode.notes || "");
  const cached = (article && e.titleZh) || translatedTitles()[id] || "";
  const titleZh = signal(cached !== title && /[\u3400-\u9fff]/.test(cached) ? cached : "");
  const summaryZh = signal("");
  const original = () => language() === "original";
  const busy = signal(false);
  const tried = signal(false);
  const missingTitle = () => !titleZh() && needsChinese(title);
  const missingSummary = () => !summaryZh() && needsChinese(summary);
  const missing = () => missingTitle() || missingSummary();
  let disposed = false;
  async function translate() {
    if (original() || !missing() || busy() || disposed) return;
    busy.set(true);
    tried.set(true);
    try {
      const res = await sipApi.translateWalk({
        id, title: missingTitle() ? title : undefined, summary: missingSummary() ? summary : undefined,
      });
      if (disposed) return;
      if (res.title) {
        titleZh.set(res.title);
        translatedTitles.update(prev => ({ ...prev, [id]: res.title! }));
      }
      if (res.summary) summaryZh.set(res.summary);
    } catch {
      // 保留原文。未成功的字段留给手动重试。
    } finally {
      if (!disposed) busy.set(false);
    }
  }
  const auto = sipSettings().autoTranslateTitles === true && !id.startsWith("obsdoc:");
  const timer = auto && missing() ? setTimeout(() => void translate(), 200) : null;
  cleanup(() => {
    disposed = true;
    if (timer !== null) clearTimeout(timer);
  });
  return {
    originalText: [title,summary].filter(Boolean).join("\n"),
    title: () => original() ? title : titleZh() || title,
    summary: () => original() ? summary : summaryZh() || summary,
    language,
    foreign: !!titleZh() || missing(),
    titleOriginal: () => language() === "both" && titleZh() ? title : "",
    summaryOriginal: () => language() === "both" && summaryZh() ? summary : "",
    select: (value: Language) => {
      edited = true;
      language.set(value);
      void Storage.setItem(key, value).catch(() => {});
      if (!original() && auto) void translate();
    },
    original, translate, busy, tried, missing,
  };
}
