/**
 * [INPUT]: depends on expect, test from "nsh/test", ttsText, and ttsCatalog
 * [OUTPUT]: verifies Markdown/HTML speech cleaning, adaptive engine chunking, fingerprint progress resume, recent-8 deduplication, word-timing estimation, and voice label formatting
 * [POS]: Automated regression suite guarding Sip's unified read-aloud TTS architecture
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { expect, test } from "nsh/test";
import {
  cleanTtsChoice,
  formatTtsVoiceLabel,
  normalizeRecentChoices,
  prependRecentChoice,
} from "../src/utils/ttsCatalog";
import {
  chunkingForEngine,
  cleanHtmlForSpeech,
  cleanMarkdownForSpeech,
  estimateWordMarks,
  extractArticleSpeechSentences,
  getSavedTtsIndex,
  markIndexAtTime,
  rememberTtsProgress,
  speechFingerprint,
  splitSpeechSentences,
} from "../src/utils/ttsText";

test("cleanMarkdownForSpeech strips frontmatter, code, math, comments, URLs, and keeps link labels", () => {
  const md = [
    "---",
    "title: Secret Meta",
    "---",
    "# 标题一",
    "这是[乔木博客](https://blog.qiaomu.ai)和[[内部笔记|别名]]的内容。",
    "行内公式 $E = mc^2$ 不应读出。",
    "```ts",
    "const hidden = 42;",
    "```",
    "%% 隐藏注释 %%",
    "访问 https://example.com/foo 查看。",
    "| 列一 | 列二 |",
    "| --- | --- |",
    "| 苹果 | 香蕉 |",
  ].join("\n");

  const cleaned = cleanMarkdownForSpeech(md);
  expect(cleaned).not.toContain("Secret Meta");
  expect(cleaned).not.toContain("hidden = 42");
  expect(cleaned).not.toContain("mc^2");
  expect(cleaned).not.toContain("隐藏注释");
  expect(cleaned).not.toContain("https://");
  expect(cleaned).toContain("标题一");
  expect(cleaned).toContain("乔木博客");
  expect(cleaned).toContain("别名");
  expect(cleaned).toContain("苹果，香蕉");
});

test("cleanHtmlForSpeech strips scripts/styles/pre/URLs and preserves block breaks", () => {
  const html = `
    <style>.a { color: red; }</style>
    <p>第一段话 &amp; 测试。</p>
    <pre>code_block()</pre>
    <p>第二段话 https://example.com 结束。</p>
  `;
  const cleaned = cleanHtmlForSpeech(html);
  expect(cleaned).not.toContain("color: red");
  expect(cleaned).not.toContain("code_block");
  expect(cleaned).not.toContain("https://");
  expect(cleaned).toContain("第一段话 & 测试。");
  expect(cleaned).toContain("第二段话");
});

test("adaptive chunking splits local model into shorter clauses and cloud into full sentences", () => {
  const text =
    "这是一段很长的中文句子，包含多个逗号分句，用来验证本机离线模型是否会被拆成更短的分句，从而降低首字延迟。";
  const localChunks = splitSpeechSentences(text, chunkingForEngine("local"));
  const edgeChunks = splitSpeechSentences(text, chunkingForEngine("edge"));
  expect(localChunks.length).toBeGreaterThan(edgeChunks.length);
  expect(localChunks.every((c) => c.length <= 40)).toBe(true);
  expect(edgeChunks.length).toBe(1);
});

test("extractArticleSpeechSentences handles long articles beyond 900 chars without truncation", () => {
  const body = Array.from(
    { length: 40 },
    (_, i) => `<p>这是第 ${i + 1} 段用于验证全文完整朗读不被截断的测试内容。</p>`
  ).join("");
  const sentences = extractArticleSpeechSentences(body, {
    isHtml: true,
    title: "长文测试",
    engine: "edge",
  });
  expect(sentences[0]).toBe("长文测试");
  expect(sentences.length).toBe(41);
  expect(sentences[40]).toContain("第 40 段");
});

test("speechFingerprint + progress resume matches exact content and resets when ended", () => {
  const fp = speechFingerprint("句子一\n句子二\n句子三");
  rememberTtsProgress("test:doc1", fp, 2, false);
  expect(getSavedTtsIndex("test:doc1", fp, 3)).toBe(2);
  expect(getSavedTtsIndex("test:doc1", speechFingerprint("已修改内容"), 3)).toBe(0);
  rememberTtsProgress("test:doc1", fp, 0, true);
  expect(getSavedTtsIndex("test:doc1", fp, 3)).toBe(0);
});

test("estimateWordMarks spreads duration across CJK/Latin tokens and binary searches accurately", () => {
  const marks = estimateWordMarks("慢慢品读，Hello world。", 4.0);
  expect(marks.length).toBeGreaterThan(4);
  expect(marks[0].from).toBe(0);
  expect(Math.abs(marks[marks.length - 1].to - 4.0)).toBeLessThan(0.001);
  expect(markIndexAtTime(marks, 0.01)).toBe(0);
  expect(markIndexAtTime(marks, 3.99)).toBe(marks.length - 1);
});

test("ttsCatalog deduplicates and caps recent choices at 8 without credentials", () => {
  let list: unknown[] = [];
  for (let i = 0; i < 10; i++) {
    const res = prependRecentChoice(list, {
      engine: "edge",
      voice: `voice-${i}`,
    });
    list = res.list;
  }
  const normalized = normalizeRecentChoices(list);
  expect(normalized.length).toBe(8);
  expect(normalized[0].voice).toBe("voice-9");
  expect(cleanTtsChoice({ engine: "openai", voice: "coral", key: "sk-secret" })).toEqual({
    engine: "openai",
    voice: "coral",
  });
});

test("formatTtsVoiceLabel reflects actual voice instead of hardcoded label", () => {
  expect(formatTtsVoiceLabel("edge", "zh-CN-YunxiNeural")).toBe("Edge · 云希");
  expect(formatTtsVoiceLabel("edge", "zh-CN-XiaoxiaoNeural")).toBe("Edge · 晓晓");
  expect(formatTtsVoiceLabel("doubao", "zh_female_vv_uranus_bigtts")).toBe("豆包 · Vivi 2.0");
});
