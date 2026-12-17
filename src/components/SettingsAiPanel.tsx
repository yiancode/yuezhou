/**
 * [INPUT]: SIP_ACCENT 提供品牌橙。SettingsAiScenarios 按场景指定同一接口上的模型。normalizeModelId 归一化模型 ID。depends on nsh primitives, Input from "nsh/base", sipApi, appStore, Icons, SipButton, ProviderModelCatalog, SettingsPrimitives
 * [OUTPUT]: exports SettingsAiPanel：唯一的「OpenAI 兼容接口」配置（Base URL + API Key + 模型名 + 生图模型）、连接测试、按场景分配模型、快捷指令与自动生成偏好
 * [POS]: AI section inside the standalone SettingsView。本分支的 AI 与翻译只使用这里配置的接口，不提供免费机翻、账号登录、本机 CLI Agent 或厂商预设。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { SIP_ACCENT } from "../utils/tokens";
import { computed, effect, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import { sipApi } from "../api/client";
import {
  notify,
  settingsSubTab,
  sipSettings,
  switchChatModel,
  unifiedSettings,
  updateSipTypography,
} from "../store/appStore";
import { Check, Cpu, Feather, Ico, ImageIcon, SlidersHorizontal } from "./Icons";
import { MagpieEffortPicker } from "./MagpieModelPicker";
import { normalizeModelId, ProviderModelCatalog } from "./ProviderModelCatalog";
import { SettingsAiScenarios } from "./SettingsAiScenarios";
import { SettingsQuickPrompts } from "./SettingsQuickPrompts";
import {
  SettingsSecretField,
  SettingsSegmentedTabs,
  SettingsSwitchRow,
  splitModelId,
} from "./SettingsPrimitives";
import { SipButton } from "./SipButton";
import { getAiMemoryMarkdown, openAiMemoryModal } from "../store/aiMemory";

/** The only AI service: the user's own OpenAI-compatible endpoint (matches subcast-core USER_PROVIDER_ID). */
export const USER_AI_PROVIDER_ID = "custom";

export function SettingsAiPanel() {
  const pid = USER_AI_PROVIDER_ID;
  const apiKeyInput = signal("");
  const editingApiKey = signal(false);
  const baseUrl = signal("");
  const model = signal("");
  const effort = signal("");
  const imageModel = signal("");
  const saving = signal(false);
  const savedDone = signal(false);
  const testing = signal(false);
  const testResult = signal<{ ok: boolean; text: string } | null>(null);

  const sub = computed(() => (unifiedSettings()?.subcast ?? {}) as Record<string, unknown>);
  const savedEntry = computed(
    () => ((sub().providers as Record<string, Record<string, unknown>> | undefined) ?? {})[pid] ?? {}
  );
  const prov = computed(() => unifiedSettings()?.providers?.find((p) => p.id === pid));
  const hasKey = computed(() => Boolean(prov()?.hasKey));
  const savedBaseUrl = computed(() =>
    typeof savedEntry().baseUrl === "string" ? String(savedEntry().baseUrl).trim() : ""
  );
  const savedModel = computed(() =>
    typeof savedEntry().model === "string" ? String(savedEntry().model).trim() : ""
  );
  const configured = computed(() => hasKey() && Boolean(savedBaseUrl()) && Boolean(savedModel()));
  const modelEfforts = computed<string[]>(() => {
    const effModel = normalizeModelId(pid, model().trim() || savedModel());
    if (!effModel) return [];
    for (const src of [savedEntry().modelEfforts, prov()?.modelEfforts]) {
      if (src && typeof src === "object" && !Array.isArray(src)) {
        const list = (src as Record<string, unknown>)[effModel];
        if (Array.isArray(list)) {
          const clean = list.filter((x): x is string => typeof x === "string" && x.trim().length > 0);
          if (clean.length > 0) return clean;
        }
      }
    }
    return [];
  });

  let hydrated = false;
  effect(() => {
    const u = unifiedSettings();
    if (hydrated || !u) return;
    hydrated = true;
    baseUrl.set(savedBaseUrl());
    model.set(savedModel());
    effort.set(typeof savedEntry().effort === "string" ? String(savedEntry().effort) : "");
    imageModel.set(typeof sub().imageModel === "string" ? String(sub().imageModel) : "");
  });

  const credentialNote = computed(() => {
    const store = unifiedSettings()?.credentialStore;
    if (store?.problem) return `无法访问系统钥匙串，密钥不会被保存：${store.problem}`;
    if (store && !store.persistent) return "当前为隔离的开发/测试数据目录：密钥只保存在内存中，退出后清除。";
    return "API Key 保存在系统钥匙串（macOS 钥匙串），不写入设置文件、日志或导出内容。";
  });

  const activeTab = () => {
    const cur = settingsSubTab();
    return cur === "scenarios" || cur === "prompts" || cur === "automation" ? cur : "engines";
  };

  const summary = computed(() => {
    if (!configured()) return "未配置：AI 问答、精读、卡片、翻译与生图都需要先填写下方接口";
    let host = savedBaseUrl();
    try {
      host = new URL(savedBaseUrl()).host || host;
    } catch {
      // keep raw value
    }
    return `已就绪 · ${splitModelId(savedModel()).shortName} · ${host}`;
  });

  let doneTimer: ReturnType<typeof setTimeout> | null = null;
  function flashDone() {
    savedDone.set(true);
    if (doneTimer) clearTimeout(doneTimer);
    doneTimer = setTimeout(() => savedDone.set(false), 2600);
  }

  function buildSubcast(models?: string[], current?: string): Record<string, unknown> | null {
    const u = unifiedSettings();
    if (!u) return null;
    const prevProvs = (u.subcast.providers as Record<string, Record<string, unknown>>) ?? {};
    const prevOne = prevProvs[pid] ?? {};
    const chosen = normalizeModelId(pid, current ?? model().trim());
    const prevModels = Array.isArray(prevOne.models)
      ? (prevOne.models as unknown[]).filter((x): x is string => typeof x === "string" && x.trim().length > 0)
      : [];
    const base = models ?? prevModels;
    const nextModels = Array.from(
      new Set([...base, ...(chosen ? [chosen] : [])].map((m) => normalizeModelId(pid, m)).filter(Boolean))
    );
    return {
      ...u.subcast,
      defaultProvider: pid,
      chatProvider: pid,
      chatModel: chosen,
      imageProvider: pid,
      imageModel: imageModel().trim(),
      providers: {
        ...prevProvs,
        [pid]: {
          ...prevOne,
          id: pid,
          name: "OpenAI 兼容接口",
          protocol: "openai",
          baseUrl: baseUrl().trim().replace(/\/+$/, ""),
          model: chosen,
          effort: modelEfforts().includes(effort()) ? effort() : "",
          models: nextModels,
        },
      },
    };
  }

  function validate(): string | null {
    const url = baseUrl().trim();
    if (!url) return "请填写 Base URL，例如 https://api.openai.com/v1";
    if (!/^https?:\/\//i.test(url)) return "Base URL 需要以 https:// 或 http:// 开头";
    if (!model().trim()) return "请填写模型名";
    if (!hasKey() && !apiKeyInput().trim()) return "请填写 API Key";
    return null;
  }

  async function save(): Promise<boolean> {
    if (saving()) return false;
    const problem = validate();
    if (problem) {
      notify(problem, "error");
      return false;
    }
    const nextSubcast = buildSubcast();
    if (!nextSubcast) return false;
    saving.set(true);
    try {
      const payload: Parameters<typeof sipApi.saveSettings>[0] = { subcast: nextSubcast };
      if (apiKeyInput().trim() !== "") {
        payload.apiKey = { provider: pid, key: apiKeyInput().trim() };
      }
      const saved = await sipApi.saveSettings(payload);
      unifiedSettings.set(saved);
      apiKeyInput.set("");
      editingApiKey.set(false);
      await switchChatModel(pid, model().trim());
      flashDone();
      notify("已保存 AI 服务配置");
      return true;
    } catch (e) {
      notify(`保存失败：${String(e)}`, "error");
      return false;
    } finally {
      saving.set(false);
    }
  }

  async function updateProviderModels(nextModels: string[], setAsCurrentModel?: string) {
    const nextSubcast = buildSubcast(nextModels, setAsCurrentModel);
    if (!nextSubcast) return;
    try {
      const saved = await sipApi.saveSettings({ subcast: nextSubcast });
      unifiedSettings.set(saved);
      if (setAsCurrentModel) {
        model.set(setAsCurrentModel);
        notify(`已选用模型：${setAsCurrentModel}`);
      } else {
        notify(`已更新常用模型列表（${nextModels.length} 个）`);
      }
    } catch (e) {
      notify(`保存模型列表失败：${String(e)}`, "error");
    }
  }

  async function toggleCommunitySharing() {
    const u = unifiedSettings();
    if (!u) return;
    const next = sub().shareTranscripts !== true;
    try {
      const saved = await sipApi.saveSettings({ subcast: { ...u.subcast, shareTranscripts: next } });
      unifiedSettings.set(saved);
      notify(next ? "已开启社区共享" : "已关闭社区共享");
    } catch (e) {
      notify(`保存失败：${String(e)}`, "error");
    }
  }

  async function runConnectionTest() {
    if (testing()) return;
    testResult.set(null);
    const dirty =
      apiKeyInput().trim() !== "" || baseUrl().trim() !== savedBaseUrl() || model().trim() !== savedModel();
    if (dirty && !(await save())) return;
    if (!configured()) {
      testResult.set({ ok: false, text: "请先填写并保存 Base URL、API Key 和模型名" });
      return;
    }
    testing.set(true);
    try {
      const res = await sipApi.testLlm(pid, model().trim() || undefined);
      const outcome = {
        ok: res.ok,
        text: `${res.ok ? "连接成功" : "需检查"} · ${res.model} (${res.ms} ms)${res.reply ? ` — ${res.reply}` : ""}`,
      };
      testResult.set(outcome);
      notify(res.ok ? `测试连通成功（${res.ms} ms）` : outcome.text, res.ok ? "info" : "error");
    } catch (e) {
      const outcome = { ok: false, text: `连接失败：${String(e)}` };
      testResult.set(outcome);
      notify(outcome.text, "error");
    } finally {
      testing.set(false);
    }
  }

  return (
    <View class="gap-4">
      <View
        testID="ai-endpoint-summary"
        class="rounded-2xl border border-border bg-card px-5 py-3.5 flex-row flex-wrap items-center justify-between gap-3"
      >
        <View class="flex-1 min-w-0 gap-1">
          <View class="flex-row items-center gap-2">
            <Ico icon={Cpu} size={14} class={SIP_ACCENT.icon} />
            <Text class="text-[13px] font-semibold text-foreground">AI 服务：{summary()}</Text>
          </View>
          <Text class="text-[11.5px] text-muted-foreground">
            问答、精读、导读、卡片、字幕与标题翻译、双语对照、划词翻译和生图，都只调用你填写的 OpenAI 兼容接口。
          </Text>
        </View>
      </View>

      <SettingsSegmentedTabs
        tabs={[
          { id: "engines", label: "AI 服务" },
          { id: "scenarios", label: "按场景选模型" },
          { id: "prompts", label: "快捷指令" },
          { id: "automation", label: "自动生成" },
        ]}
        value={activeTab}
        onChange={(id) => settingsSubTab.set(id)}
      />

      <If when={activeTab() === "engines"}>
        <View testID="ai-endpoint-card" class="rounded-2xl border border-border bg-card p-5 gap-4">
          <View class="flex-row items-center justify-between gap-2">
            <View class="flex-1 min-w-0 gap-0.5">
              <Text class="text-[14px] font-semibold text-foreground">OpenAI 兼容接口</Text>
              <Text class="text-[12px] text-muted-foreground">
                支持任何兼容 OpenAI Chat Completions 的服务：OpenAI、DeepSeek、OpenRouter、自建网关或本机 Ollama（http://localhost:11434/v1）等。
              </Text>
            </View>
            <If
              when={configured()}
              else={
                <View class="rounded-full bg-muted px-2.5 py-0.5">
                  <Text class="text-[11px] font-medium text-muted-foreground">未配置</Text>
                </View>
              }
            >
              <View class="flex-row items-center gap-1 rounded-full bg-emerald-50 dark:bg-emerald-950/50 px-2.5 py-0.5">
                <Ico icon={Check} size={11} class="text-emerald-600 dark:text-emerald-400" />
                <Text class="text-[11px] font-medium text-emerald-700 dark:text-emerald-400">已就绪</Text>
              </View>
            </If>
          </View>

          <View class="gap-1">
            <Text class="text-[11px] font-medium text-muted-foreground">Base URL</Text>
            <View class="rounded-lg border border-border bg-sidebar px-3 py-1.5">
              <Input
                testID="ai-endpoint-base-url"
                value={baseUrl()}
                placeholder="https://api.openai.com/v1"
                onChange={(e) => baseUrl.set(e.value)}
                class="text-[12px] text-foreground"
              />
            </View>
          </View>

          <SettingsSecretField
            testID="ai-provider-api-key"
            label="API Key"
            hasSavedKey={() => hasKey()}
            editing={() => editingApiKey()}
            onToggleEdit={(v) => editingApiKey.set(v)}
            value={() => apiKeyInput()}
            onChange={(v) => apiKeyInput.set(v)}
            placeholder={() => "sk-..."}
          />

          <View class="flex-row gap-3">
            <View class="flex-1 gap-1">
              <Text class="text-[11px] font-medium text-muted-foreground">模型名</Text>
              <View class="rounded-lg border border-border bg-sidebar px-3 py-1.5">
                <Input
                  testID="ai-endpoint-model"
                  value={model()}
                  placeholder="如 gpt-4o-mini、deepseek-chat"
                  onChange={(e) => model.set(e.value)}
                  class="text-[12px] text-foreground"
                />
              </View>
            </View>
            <View class="flex-1 gap-1">
              <View class="flex-row items-center gap-1">
                <Ico icon={ImageIcon} size={11} class="text-muted-foreground" />
                <Text class="text-[11px] font-medium text-muted-foreground">生图模型（可选）</Text>
              </View>
              <View class="rounded-lg border border-border bg-sidebar px-3 py-1.5">
                <Input
                  testID="ai-endpoint-image-model"
                  value={imageModel()}
                  placeholder="如 gpt-image-1；留空则不使用生图"
                  onChange={(e) => imageModel.set(e.value)}
                  class="text-[12px] text-foreground"
                />
              </View>
            </View>
          </View>

          <ProviderModelCatalog
            providerId={() => pid}
            providerName={() => "OpenAI 兼容接口"}
            baseUrl={() => baseUrl()}
            apiKeyDraft={() => apiKeyInput()}
            selectedModel={() => model()}
            savedModels={() => prov()?.models ?? []}
            onSelectModel={(m) => {
              model.set(m);
              if (!modelEfforts().includes(effort())) effort.set("");
            }}
            onUpdateSavedModels={updateProviderModels}
          />

          <If when={modelEfforts().length > 0}>
            <View class="flex-row flex-wrap items-center gap-2 pt-0.5">
              <Text class="text-[11px] font-medium text-muted-foreground">推理强度：</Text>
              <MagpieEffortPicker
                levels={modelEfforts}
                value={effort}
                onChange={(lvl) => effort.set(lvl)}
                label="effort"
                testIDPrefix="cloud-effort-chip-custom"
              />
            </View>
          </If>

          <If when={testResult()}>
            {(res) => (
              <View
                class={
                  res().ok
                    ? "rounded-lg bg-emerald-50 dark:bg-emerald-950/50 border border-emerald-200 dark:border-emerald-900 px-3 py-2"
                    : "rounded-lg bg-red-50 dark:bg-red-950/50 border border-red-200 dark:border-red-900 px-3 py-2"
                }
              >
                <Text
                  class={
                    res().ok
                      ? "text-[12px] text-emerald-800 dark:text-emerald-300"
                      : "text-[12px] text-red-700 dark:text-red-300"
                  }
                >
                  {res().text}
                </Text>
              </View>
            )}
          </If>

          <Text testID="ai-endpoint-key-storage" class="text-[11px] text-muted-foreground">
            {credentialNote()}
          </Text>

          <View class="flex-row items-center justify-between pt-1">
            <SipButton
              testID="ai-endpoint-test"
              label="测试连接"
              loadingLabel="测试连接中…"
              size="sm"
              variant="secondary"
              loading={() => testing()}
              onPress={() => void runConnectionTest()}
            />
            <SipButton
              testID="ai-endpoint-save"
              label="保存"
              loadingLabel="保存中…"
              doneLabel="已保存"
              size="sm"
              variant="primary"
              loading={() => saving()}
              done={() => savedDone()}
              onPress={() => void save()}
            />
          </View>
        </View>
      </If>

      {/* Tab 2: Per-Scenario Model Assignment */}
      <If when={activeTab() === "scenarios"}>
        <SettingsAiScenarios />
      </If>

      {/* Tab 3: Quick Prompts CRUD Management */}
      <If when={activeTab() === "prompts"}>
        <SettingsQuickPrompts />
      </If>

      {/* Tab 4: AI Auto-Generation & Background Automation Preferences */}
      <If when={activeTab() === "automation"}>
        <View class="gap-5">
          <View class="rounded-2xl border border-border bg-card p-5 gap-3.5">
            <View class="flex-row items-center gap-2">
              <Ico icon={SlidersHorizontal} size={14} class={SIP_ACCENT.icon} />
              <Text class="text-[14px] font-semibold text-foreground">AI 内容生成</Text>
              <Text class="text-[12px] text-muted-foreground">· 打开单集或阅读页时自动运行</Text>
            </View>
            <View class="rounded-xl border border-border bg-sidebar overflow-hidden">
              <SettingsSwitchRow
                title="打开卡片自动生成"
                desc="关闭后仍可查看已有卡片或手动生成"
                checked={() => Boolean(sipSettings().autoGenerateCards)}
                onToggle={() =>
                  void updateSipTypography({ autoGenerateCards: !sipSettings().autoGenerateCards })
                }
              />
              <SettingsSwitchRow
                borderedTop
                title="打开精读自动生成"
                desc="没有精读时，打开单集自动生成"
                checked={() => Boolean(sipSettings().autoGenerateDeep)}
                onToggle={() =>
                  void updateSipTypography({ autoGenerateDeep: !sipSettings().autoGenerateDeep })
                }
              />
              <SettingsSwitchRow
                borderedTop
                title="打开导读自动生成"
                desc="打开单集时补全要点和时间轴"
                checked={() => Boolean(sipSettings().autoGenerateGuide)}
                onToggle={() =>
                  void updateSipTypography({ autoGenerateGuide: !sipSettings().autoGenerateGuide })
                }
              />
            </View>
          </View>

          <View class="rounded-2xl border border-border bg-card p-5 gap-3.5">
            <View class="flex-row items-center gap-2">
              <Ico icon={SlidersHorizontal} size={14} class={SIP_ACCENT.icon} />
              <Text class="text-[14px] font-semibold text-foreground">外语与字幕自动化</Text>
              <Text class="text-[12px] text-muted-foreground">· 控制外语内容与字幕获取</Text>
            </View>
            <View class="rounded-xl border border-border bg-sidebar overflow-hidden">
              <SettingsSwitchRow
                title="外语字幕自动翻译"
                desc="打开英文视频或播客字幕时自动生成中文对照"
                checked={() => sipSettings().autoTranslateSubtitles !== false}
                onToggle={() =>
                  void updateSipTypography({
                    autoTranslateSubtitles: !(sipSettings().autoTranslateSubtitles !== false),
                  })
                }
              />
              <SettingsSwitchRow
                borderedTop
                title="外语标题自动双语"
                desc="翻译信息流与节目标题，以及随机漫步的标题和简介"
                checked={() => sipSettings().autoTranslateTitles !== false}
                onToggle={() =>
                  void updateSipTypography({
                    autoTranslateTitles: !(sipSettings().autoTranslateTitles !== false),
                  })
                }
              />
              <SettingsSwitchRow
                borderedTop
                title="打开节目自动获取字幕"
                desc="查找官方字幕（开启社区共享后也查找社区字幕），关闭后可手动获取"
                checked={() => sipSettings().autoFetchSubtitles !== false}
                onToggle={() =>
                  void updateSipTypography({
                    autoFetchSubtitles: !(sipSettings().autoFetchSubtitles !== false),
                  })
                }
              />
              <SettingsSwitchRow
                borderedTop
                testID="share-community-toggle"
                title="社区共享（默认关闭）"
                desc="开启后会把字幕、精读、导读、章节与卡片上传到上游 SubCast 社区库（subcast.qiaomu.ai），并从中查找他人分享的结果；关闭时既不上传也不查询"
                checked={() => sub().shareTranscripts === true}
                onToggle={() => void toggleCommunitySharing()}
              />
            </View>
          </View>

          <View class="rounded-2xl border border-border bg-card p-5 gap-3">
            <View class="flex-row items-center justify-between gap-3">
              <View class="flex-1 min-w-0 gap-0.5">
                <View class="flex-row items-center gap-2">
                  <Ico icon={Feather} size={14} class={SIP_ACCENT.icon} />
                  <Text class="text-[14px] font-semibold text-foreground">AI 阅读记忆（MEMORY.md）</Text>
                </View>
                <Text class="text-[12px] text-muted-foreground">
                  {() => {
                    const len = getAiMemoryMarkdown().length;
                    return len > 0
                      ? `已启用透明 Markdown 记忆（${len} 字），伴读追问时自动遵循。`
                      : "用 Markdown 写下关注领域与伴读口吻，所有精读与追问自动遵循。";
                  }}
                </Text>
              </View>
              <SipButton
                label="编辑记忆"
                icon={Feather}
                variant="secondary"
                size="sm"
                testID="settings-edit-ai-memory-btn"
                onPress={() => openAiMemoryModal()}
              />
            </View>
          </View>
        </View>
      </If>
    </View>
  );
}
