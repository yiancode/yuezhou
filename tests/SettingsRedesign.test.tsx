/**
 * [INPUT]: depends on expect, open, test from "nsh/test"
 * [OUTPUT]: verifies the single OpenAI-compatible AI endpoint form, searchable model-only ScenarioPicker, and left-rail instant Settings Search navigation
 * [POS]: Regression suite for redesigned Sip Settings architecture & large model catalog UX
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { expect, open, test } from "nsh/test";
import { detectImageIntent } from "../src/components/AiChatPrimitives";
import { resolveProviderEfforts } from "../src/components/BrandIcon";
import {
  DEFAULT_QUICK_PROMPTS,
  expandSlashQuickPrompt,
  filterQuickPrompts,
  listQuickPromptCategories,
} from "../src/utils/quickPrompts";

test("resolveProviderEfforts 确保 Codex CLI 即使未拉取远端模型或使用自定义模型也始终可设推理强度", () => {
  const fallback = resolveProviderEfforts({}, [], "cli-codex", "");
  expect(fallback).toEqual(["minimal", "low", "medium", "high", "xhigh"]);
  const customMdl = resolveProviderEfforts({}, [], "cli-codex", "gpt-5.6-codex");
  expect(customMdl).toEqual(["minimal", "low", "medium", "high", "xhigh"]);
  const claudeNone = resolveProviderEfforts({}, [], "cli-claude", "sonnet");
  expect(claudeNone).toEqual([]);
});

test("quickPrompts 默认不强制分类，支持用户自定义分类筛选与 /slash 展开，且不干扰 /画图", () => {
  expect(DEFAULT_QUICK_PROMPTS.length).toBeGreaterThanOrEqual(8);
  expect(listQuickPromptCategories(DEFAULT_QUICK_PROMPTS)).toEqual([]);
  const custom = [
    { id: "c1", title: "拆商业模式", category: "商业", scope: "all" as const, body: "分析商业模式" },
    { id: "c2", title: "润色标题", category: "写作", scope: "all" as const, body: "优化标题" },
  ];
  expect(listQuickPromptCategories(custom)).toEqual(["商业", "写作"]);
  expect(filterQuickPrompts(custom, { category: "写作" }).map((x) => x.id)).toEqual(["c2"]);
  expect(expandSlashQuickPrompt("/feynman")).toContain("费曼学习法");
  expect(expandSlashQuickPrompt("/redteam 重点看商业模式")).toContain("补充要求：重点看商业模式");
  expect(expandSlashQuickPrompt("/画图 一只小狗")).toBeNull();
});

test("detectImageIntent 精准识别自然语言生图、图文并茂配图，并排除文本总结与原理提问", () => {
  expect(detectImageIntent("生成一个小狗")).toEqual({ mode: "direct", prompt: "生成一个小狗" });
  expect(detectImageIntent("调用图片模型生成一个小狗")).toEqual({
    mode: "direct",
    prompt: "调用图片模型生成一个小狗",
  });
  expect(detectImageIntent("/画图 一只柴犬在草地奔跑")).toEqual({
    mode: "direct",
    prompt: "一只柴犬在草地奔跑",
  });
  expect(detectImageIntent("帮我画一张极简信息图")).toEqual({
    mode: "direct",
    prompt: "帮我画一张极简信息图",
  });
  expect(detectImageIntent("生成漂亮信息图")).toEqual({
    mode: "direct",
    prompt: "生成漂亮信息图",
  });
  expect(detectImageIntent("生成 SVG 信息图")).toEqual({ mode: "none" });
  expect(detectImageIntent("解释一下量子纠缠原理并配一张图")).toEqual({
    mode: "with_answer",
    promptHint: "解释一下量子纠缠原理并配一张图",
  });
  expect(detectImageIntent("生成一个总结")).toEqual({ mode: "none" });
  expect(detectImageIntent("为什么 AI 对话不能生成图片")).toEqual({ mode: "none" });
  expect(detectImageIntent("如何用 Codex 生图？")).toEqual({ mode: "none" });
});

test("单一 AI 接口表单、按场景选模型搜索与全局设置搜索跳转", async () => {
  using app = await open("./SettingsRedesign.tsx", { locale: "zh-CN" });
  await app.setViewport(1380, 860);

  await app.keyboard.press("mod+,");
  await app.waitFor("id:settings-nav-ai");

  // 1. AI 服务只有一个 OpenAI 兼容接口：没有本机 Agent、厂商芯片、账号登录或「一键切 DeepSeek」
  await app.press("id:settings-nav-ai");
  await app.waitFor("id:ai-endpoint-card");
  await app.waitFor("text:OpenAI 兼容接口");
  expect(app.shows("text:Claude Code")).toBe(false);
  expect(app.shows("text:Codex CLI")).toBe(false);
  expect(app.shows("text:一键切 DeepSeek")).toBe(false);

  // 2. 没有 API Key 时保存给出明确提示，不会静默写入半套配置
  await app.type("id:ai-endpoint-base-url", "https://llm.example.invalid/v1");
  await app.type("id:ai-endpoint-model", "test-model-a");
  await app.press("id:ai-endpoint-save");
  await app.waitFor("text:请填写 API Key");

  // 3. 按场景选模型：只有模型（与推理档）选择器，没有服务商选择器，也没有免费谷歌翻译选项
  await app.press("id:settings-tab-scenarios");
  await app.waitFor("id:scenario-model-default");
  expect(app.shows("id:scenario-provider-default")).toBe(false);
  expect(app.shows("text:谷歌翻译（免费）")).toBe(false);
  await app.press("id:scenario-model-default");
  await app.waitFor("id:scenario-model-search-default");
  const modelPopupBox = app.layout("id:popup-content");
  expect(modelPopupBox?.height ?? 0).toBeGreaterThan(160);
  await app.type("id:scenario-model-search-default", "glm-5.1-high");
  await app.waitFor("id:scenario-model-opt-default-0");
  await app.press("id:scenario-model-opt-default-0");
  await app.waitFor("text:已更新「全局默认」模型配置");
  await app.waitFor("id:scenario-model-bilingual");
  await app.waitFor("id:scenario-model-cards");

  // 5. 左栏设置搜索：搜 Anki -> 外部连接；搜 海报 -> 阅读、双语与输出；搜 微信读书 -> 书库与同步(微信读书)；搜 朗读 -> 语音与朗读(TTS)
  await app.type("id:settings-search-input", "Anki");
  await app.waitFor("id:settings-search-hit-0");
  await app.press("id:settings-search-hit-0");
  await app.waitFor("text:同步生词到 Anki");

  await app.type("id:settings-search-input", "海报");
  await app.waitFor("id:settings-search-hit-0");
  await app.press("id:settings-search-hit-0");
  await app.waitFor("text:金句海报与卡片导出");

  await app.type("id:settings-search-input", "微信读书");
  await app.waitFor("id:settings-search-hit-0");
  await app.press("id:settings-search-hit-0");
  await app.waitFor("id:weread-options");

  await app.type("id:settings-search-input", "朗读");
  await app.waitFor("id:settings-search-hit-0");
  await app.press("id:settings-search-hit-0");
  await app.waitFor("text:朗读引擎");
});
