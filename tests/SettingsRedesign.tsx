/**
 * [INPUT]: 真实启动接口与内存中的设置持久化；用户 OpenAI 兼容接口预置 30 个常用模型，本机 Agent 检测恒为空。
 * [OUTPUT]: 为 SettingsRedesign.test.tsx 提供隔离的设置中心测试窗口。
 * [POS]: 验证单一 AI 接口表单、按场景选模型搜索与设置左栏全局搜索跳转。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { sipApi } from "../src/api/client";
import { SipShell } from "../src/components/SipShell";
import type { UnifiedSettings } from "../src/types";

const OPENCODE_MODELS = [
  "alibaba-token-plan-cn/deepseek-v4-flash-0731",
  "alibaba-token-plan-cn/deepseek-v4-flash-0731-low",
  "alibaba-token-plan-cn/deepseek-v4-flash-0731-high",
  "alibaba-token-plan-cn/deepseek-v4-flash-0731-max",
  "alibaba-token-plan-cn/deepseek-v4-flash-0731-default",
  "alibaba-token-plan-cn/deepseek-v4-pro",
  "alibaba-token-plan-cn/deepseek-v4-pro-low",
  "alibaba-token-plan-cn/deepseek-v4-pro-high",
  "alibaba-token-plan-cn/deepseek-v4-pro-max",
  "alibaba-token-plan-cn/deepseek-v4-pro-default",
  "alibaba-token-plan-cn/deepseek-v4-pro-0813",
  "alibaba-token-plan-cn/deepseek-v4-pro-0813-low",
  "alibaba-token-plan-cn/deepseek-v4-pro-0813-high",
  "alibaba-token-plan-cn/deepseek-v4-pro-0813-max",
  "alibaba-token-plan-cn/deepseek-v4-pro-0813-default",
  "alibaba-token-plan-cn/deepseek-v4.1-flash",
  "alibaba-token-plan-cn/deepseek-v4.1-flash-low",
  "alibaba-token-plan-cn/deepseek-v4.1-flash-high",
  "alibaba-token-plan-cn/deepseek-v4.1-flash-max",
  "alibaba-token-plan-cn/deepseek-v4.1-flash-default",
  "alibaba-token-plan-cn/deepseek-v4.1-flash-1017",
  "alibaba-token-plan-cn/deepseek-v4.1-flash-1017-low",
  "alibaba-token-plan-cn/deepseek-v4.1-flash-1017-high",
  "alibaba-token-plan-cn/deepseek-v4.1-flash-1017-max",
  "alibaba-token-plan-cn/deepseek-v4.1-flash-1017-default",
  "alibaba-token-plan-cn/glm-5.1",
  "alibaba-token-plan-cn/glm-5.1-low",
  "alibaba-token-plan-cn/glm-5.1-high",
  "anthropic/claude-sonnet-4-5",
  "anthropic/claude-opus-4-1",
];

let memSettings: UnifiedSettings | null = null;
let memInitPromise: Promise<UnifiedSettings> | null = null;
const origBootstrap = sipApi.bootstrap;
const origGetSettings = sipApi.getSettings;

function patchSettings(u: UnifiedSettings): UnifiedSettings {
  const prevSub = (u.subcast ?? {}) as Record<string, unknown>;
  const prevProvs = (prevSub.providers as Record<string, Record<string, unknown>> | undefined) ?? {};
  return {
    ...u,
    subcast: {
      ...prevSub,
      defaultProvider: "custom",
      providers: {
        ...prevProvs,
        custom: { ...(prevProvs.custom ?? {}), id: "custom", protocol: "openai", model: "", models: OPENCODE_MODELS },
      },
    },
  };
}

function ensureMemSettings(seed?: UnifiedSettings): Promise<UnifiedSettings> {
  if (memSettings) return Promise.resolve(memSettings);
  if (seed) {
    memSettings = patchSettings(seed);
    return Promise.resolve(memSettings);
  }
  if (!memInitPromise) {
    memInitPromise = origGetSettings().then((raw) => {
      if (!memSettings) memSettings = patchSettings(raw);
      return memSettings;
    });
  }
  return memInitPromise;
}

sipApi.bootstrap = async () => {
  const res = await origBootstrap();
  const s = await ensureMemSettings(res.settings);
  return { ...res, settings: s };
};
sipApi.getSettings = async () => ensureMemSettings();
sipApi.saveSettings = async (payload) => {
  const cur = await ensureMemSettings();
  memSettings = {
    ...cur,
    sip: payload.sip ? { ...cur.sip, ...payload.sip } : cur.sip,
    subcast: payload.subcast ? { ...cur.subcast, ...payload.subcast } : cur.subcast,
    useCohere: payload.useCohere ?? cur.useCohere,
  };
  return memSettings;
};
sipApi.detectAgents = async () => ({ agents: [] });
sipApi.getAgentPoolStatus = async () => ({ pools: [], maxConcurrency: 3 });

mount(() => (
  <Window id="main" title="Sip" defaultSize={{ width: 1380, height: 860 }} titleBar={{ style: "hidden", height: 36 }}>
    <SipShell />
  </Window>
));
