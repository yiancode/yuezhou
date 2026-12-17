/**
 * [INPUT]: appStore 提供本机 AI、转写模型、主题与明暗模式状态；SIP_THEMES 与 SIP_ACCENT 提供五套四字主题与品牌橙；createMotion 提供丝滑入场动效；SipDialog 提供统一弹窗壳。
 * [OUTPUT]: OnboardingOverlay 提供参考 RockShot 动效节奏的 4 步交互式欢迎引导（全模态精读、实时主题定调、AI 与离线转写就绪、效率快捷键）。
 * [POS]: 设置「关于与更新」页「使用指南」入口打开，支持键盘 ←/→ 与 Esc 控制。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { colorScheme, createMotion, effect, signal, Text, View } from "nsh";
import {
  activeColorMode,
  activeThemeId,
  agentsScanning,
  downloadGuideModel,
  hasAiReady,
  onboardingOpen,
  openSettingsPage,
  setAppColorMode,
  setAppTheme,
  unifiedSettings,
} from "../store/appStore";
import type { SipColorMode } from "../types";
import { SIP_ACCENT, SIP_THEMES } from "../utils/tokens";
import {
  BookOpen,
  Check,
  ChevronLeft,
  ChevronRight,
  Cpu,
  FolderOpen,
  Headphones,
  Ico,
  Keyboard,
  Link2,
  Mic,
  Monitor,
  Moon,
  Palette,
  Rss,
  Sun,
} from "./Icons";
import { SipBrewLogo } from "./SipArt";
import { SipButton } from "./SipButton";
import { SipDialog } from "./SipDialog";
import { BRAND_NAME } from "../brand";

const STEPS = [
  { id: 0, label: "全模态精读", icon: BookOpen },
  { id: 1, label: "主题定调", icon: Palette },
  { id: 2, label: "AI 与离线转写", icon: Cpu },
  { id: 3, label: "效率快捷键", icon: Keyboard },
] as const;

const HEADLINE_WORDS = ["慢读信息，", "沉淀所思。"] as const;

const FEATURES = [
  {
    icon: Rss,
    title: "三层正文智能提取",
    desc: "RSS、独立博客与 HN 原文自动去除广告与噪声，完整还原配图与排版。",
  },
  {
    icon: Link2,
    title: "右键外链一键「抓取」",
    desc: "文章内任意外部链接右键点击抓取，自动保存图文 Markdown 至「网页剪藏」。",
  },
  {
    icon: Headphones,
    title: "视频播客双语精听",
    desc: "支持字幕同步、英文难词标注、长难句解析与本机离线语音转写。",
  },
  {
    icon: FolderOpen,
    title: "电子书与本地文件夹",
    desc: "EPUB、PDF 与本地 Markdown 仓库无缝统一阅读，⌘K 秒搜全库知识。",
  },
] as const;

const QUICK_KEYS = [
  { keys: "⌘K", title: "跨模态全库搜索", desc: "秒搜文章、播客字幕、电子书与金句" },
  { keys: "T", title: "双语 / 原文切换", desc: "外文文章与评论一键中英对照" },
  { keys: "⌘V", title: "剪贴板链接直读", desc: "复制任意网页链接直接预览或剪藏" },
  { keys: "右键", title: "外链抓取剪藏", desc: "保存图文 Markdown 至本地文件夹" },
  { keys: "j / k", title: "流式翻篇", desc: "键盘快速浏览上一篇 / 下一篇" },
  { keys: "Space", title: "播放 / 暂停", desc: "播客视频精听与随机漫步快捷控场" },
] as const;

export function OnboardingOverlay() {
  const step = signal(0);
  const revealedWords = signal(0);
  let revealTimer: ReturnType<typeof setInterval> | null = null;

  effect(() => {
    if (!onboardingOpen()) {
      if (revealTimer) {
        clearInterval(revealTimer);
        revealTimer = null;
      }
      return;
    }
    step.set(0);
    revealedWords.set(1);
    if (revealTimer) clearInterval(revealTimer);
    revealTimer = setInterval(() => {
      const cur = revealedWords();
      if (cur >= HEADLINE_WORDS.length) {
        if (revealTimer) clearInterval(revealTimer);
        revealTimer = null;
        return;
      }
      revealedWords.set(cur + 1);
    }, 260);
  });

  const close = () => onboardingOpen.set(false);
  const modelInstalled = () =>
    unifiedSettings()?.localModels?.some((model) => model.id === "qwen3-asr" && model.installed);
  const asrReady = () => Boolean(modelInstalled() && unifiedSettings()?.crispasrInstalled);

  return (
    <If when={onboardingOpen()}>
      <SipDialog
        width={740}
        title={`欢迎使用 ${BRAND_NAME}`}
        titleLeading={<SipBrewLogo size={24} />}
        testID="onboarding-overlay"
        closeTestID="onboarding-close"
        onClose={close}
        bodyClass="px-0 py-0 gap-0"
        footerLeft={
          <View class="flex-row items-center gap-2">
            <View class="flex-row items-center gap-1.5 pr-1">
              <Each of={STEPS}>
                {(s) => (
                  <View
                    role="button"
                    style={{
                      width: step() === s().id ? 18 : 6,
                      height: 6,
                      borderRadius: 99,
                      cursor: "pointer",
                      backgroundColor:
                        step() === s().id ? SIP_ACCENT.mark : "rgba(128, 128, 128, 0.32)",
                    }}
                    onPress={() => step.set(s().id)}
                  />
                )}
              </Each>
            </View>
            <If when={step() > 0}>
              <SipButton
                label="上一步"
                icon={ChevronLeft}
                size="sm"
                variant="ghost"
                onPress={() => step.update((v) => Math.max(0, v - 1))}
              />
            </If>
          </View>
        }
        footerRight={
          <View class="flex-row items-center gap-2">
            <SipButton
              testID="onboarding-skip-btn"
              label={step() === STEPS.length - 1 ? "完成" : "跳过"}
              size="sm"
              variant="ghost"
              onPress={close}
            />
            <If
              when={step() < STEPS.length - 1}
              else={
                <SipButton
                  label={`开始使用 ${BRAND_NAME}`}
                  size="sm"
                  variant="primary"
                  onPress={close}
                />
              }
            >
              <SipButton
                label="下一步"
                icon={ChevronRight}
                size="sm"
                variant="primary"
                onPress={() => step.update((v) => Math.min(STEPS.length - 1, v + 1))}
              />
            </If>
          </View>
        }
      >
        {/* RockShot-Inspired Luminous Amber Hero Header + Interactive Step Rail */}
        <View
          class="px-6 pt-5 pb-4 gap-4 relative overflow-hidden"
          style={{
            backgroundColor: "#141210",
            borderBottomWidth: 1,
            borderBottomColor: "rgba(245, 158, 86, 0.16)",
          }}
        >
          {/* Ambient Warm Copper-Amber Glow Orbs */}
          <View
            style={{
              position: "absolute",
              right: -40,
              top: -48,
              width: 220,
              height: 220,
              borderRadius: 999,
              backgroundColor: "rgba(217, 104, 20, 0.22)",
              pointerEvents: "none",
            }}
          />
          <View
            style={{
              position: "absolute",
              left: -50,
              bottom: -70,
              width: 190,
              height: 190,
              borderRadius: 999,
              backgroundColor: "rgba(245, 158, 86, 0.11)",
              pointerEvents: "none",
            }}
          />

          <View class="flex-row items-center gap-4">
            <View
              class="items-center justify-center rounded-2xl"
              style={{
                width: 56,
                height: 56,
                backgroundColor: "rgba(217, 104, 20, 0.16)",
                borderWidth: 1,
                borderColor: "rgba(245, 158, 86, 0.35)",
              }}
            >
              <SipBrewLogo size={38} />
            </View>
            <View class="flex-1 gap-1">
              <View class="flex-row items-center">
                <Text
                  class="text-[20px] font-semibold tracking-tight"
                  style={{ color: "#FAF6F0" }}
                >
                  {HEADLINE_WORDS.slice(0, revealedWords()).join("")}
                </Text>
              </View>
              <Text
                class="text-[12.5px] leading-[18px]"
                style={{ color: "rgba(245, 238, 228, 0.72)" }}
              >
                RSS 精读 · 视频播客 · 电子书 · 本地文件夹与 AI 伴读合一
              </Text>
            </View>
          </View>

          {/* Interactive Step Rail */}
          <View class="flex-row items-center gap-1.5">
            <Each of={STEPS}>
              {(s) => {
                const active = () => step() === s().id;
                return (
                  <View
                    role="button"
                    style={{
                      cursor: "pointer",
                      backgroundColor: active()
                        ? "rgba(217, 104, 20, 0.24)"
                        : "rgba(255, 255, 255, 0.05)",
                      borderColor: active()
                        ? "rgba(245, 158, 86, 0.55)"
                        : "rgba(255, 255, 255, 0.08)",
                      borderWidth: 1,
                    }}
                    class="flex-1 flex-row items-center justify-center gap-1.5 rounded-xl px-2.5 py-2 active:opacity-80"
                    onPress={() => step.set(s().id)}
                  >
                    <Ico
                      icon={s().icon}
                      size={12.5}
                      class={active() ? "text-[#F59E56]" : "text-[#F5EEE4]/60"}
                    />
                    <Text
                      class="text-[11.5px] font-medium line-clamp-1"
                      style={{
                        color: active() ? "#FAF6F0" : "rgba(245, 238, 228, 0.65)",
                      }}
                    >
                      {s().label}
                    </Text>
                  </View>
                );
              }}
            </Each>
          </View>
        </View>

        {/* Step Stage Body */}
        <View class="px-6 py-5" style={{ minHeight: 288 }}>
          {/* STEP 0: 全模态精读概览 */}
          <If when={step() === 0}>
            {() => {
              const motion = createMotion({ enter: "fadeInUp", duration: 220 });
              return (
                <View style={motion.style} class="gap-3.5">
                  <View class="flex-row flex-wrap gap-3">
                    <Each of={FEATURES}>
                      {(f) => (
                        <View
                          class="rounded-2xl border border-border bg-secondary/60 p-4 gap-2"
                          style={{ width: "48.8%" }}
                        >
                          <View class="flex-row items-center gap-2">
                            <View
                              class="w-7 h-7 rounded-lg items-center justify-center"
                              style={{ backgroundColor: "rgba(217, 104, 20, 0.12)" }}
                            >
                              <Ico icon={f().icon} size={14} class={SIP_ACCENT.icon} />
                            </View>
                            <Text class="text-[13.5px] font-semibold text-foreground flex-1">
                              {f().title}
                            </Text>
                          </View>
                          <Text class="text-[12px] leading-[18px] text-muted-foreground">
                            {f().desc}
                          </Text>
                        </View>
                      )}
                    </Each>
                  </View>
                </View>
              );
            }}
          </If>

          {/* STEP 1: 实时主题与明暗定调 */}
          <If when={step() === 1}>
            {() => {
              const motion = createMotion({ enter: "fadeInUp", duration: 220 });
              const modes: readonly { id: SipColorMode; label: string; icon: string }[] = [
                { id: "system", label: "跟随系统", icon: Monitor },
                { id: "light", label: "浅色模式", icon: Sun },
                { id: "dark", label: "深色模式", icon: Moon },
              ];
              return (
                <View style={motion.style} class="gap-4">
                  <View class="gap-1">
                    <Text class="text-[14px] font-semibold text-foreground">
                      挑选顺眼的纸色与明暗氛围
                    </Text>
                    <Text class="text-[12px] text-muted-foreground">
                      点击即刻预览，随时可在「设置 → 外观与界面」微调。
                    </Text>
                  </View>

                  <View class="flex-row flex-wrap gap-2.5">
                    <Each of={SIP_THEMES}>
                      {(t) => {
                        const selected = () => activeThemeId() === t().id;
                        const swatch = () =>
                          colorScheme() === "dark" ? t().dark : t().light;
                        return (
                          <View
                            role="button"
                            style={{ cursor: "pointer", width: "31.8%" }}
                            onPress={() => void setAppTheme(t().id)}
                            class={
                              selected()
                                ? "rounded-xl border-2 border-sip-dot bg-card p-3 gap-2 active:opacity-80"
                                : "rounded-xl border border-border bg-secondary/50 hover:bg-accent p-3 gap-2 active:opacity-80"
                            }
                          >
                            <View class="flex-row items-center justify-between">
                              <View class="flex-row items-center gap-1.5">
                                <View
                                  style={{
                                    width: 14,
                                    height: 14,
                                    borderRadius: 99,
                                    backgroundColor: swatch().paper,
                                    borderWidth: 1,
                                    borderColor: swatch().border,
                                  }}
                                />
                                <View
                                  style={{
                                    width: 14,
                                    height: 14,
                                    borderRadius: 99,
                                    backgroundColor: swatch().accentDot,
                                  }}
                                />
                              </View>
                              <If when={selected()}>
                                <Ico icon={Check} size={13} class={SIP_ACCENT.icon} />
                              </If>
                            </View>
                            <Text class="text-[12.5px] font-semibold text-foreground">
                              {t().name}
                            </Text>
                          </View>
                        );
                      }}
                    </Each>
                  </View>

                  <View class="flex-row items-center gap-2 pt-1">
                    <Each of={modes}>
                      {(m) => {
                        const selected = () => activeColorMode() === m().id;
                        return (
                          <View
                            role="button"
                            style={{ cursor: "pointer" }}
                            onPress={() => void setAppColorMode(m().id)}
                            class={
                              selected()
                                ? "flex-1 flex-row items-center justify-center gap-1.5 rounded-xl border border-sip-dot bg-card py-2.5 active:opacity-80"
                                : "flex-1 flex-row items-center justify-center gap-1.5 rounded-xl border border-border bg-secondary/50 hover:bg-accent py-2.5 active:opacity-80"
                            }
                          >
                            <Ico
                              icon={m().icon}
                              size={13}
                              class={selected() ? SIP_ACCENT.icon : "text-muted-foreground"}
                            />
                            <Text
                              class={
                                selected()
                                  ? "text-[12px] font-semibold text-foreground"
                                  : "text-[12px] text-muted-foreground"
                              }
                            >
                              {m().label}
                            </Text>
                          </View>
                        );
                      }}
                    </Each>
                  </View>
                </View>
              );
            }}
          </If>

          {/* STEP 2: AI 伴读与离线转写 */}
          <If when={step() === 2}>
            {() => {
              const motion = createMotion({ enter: "fadeInUp", duration: 220 });
              return (
                <View style={motion.style} class="gap-3.5">
                  <View class="rounded-2xl border border-border bg-secondary/50 p-4 flex-row items-center gap-4">
                    <View
                      class="w-10 h-10 rounded-xl items-center justify-center"
                      style={{ backgroundColor: "rgba(217, 104, 20, 0.12)", flexShrink: 0 }}
                    >
                      <Ico icon={Cpu} size={18} class={SIP_ACCENT.icon} />
                    </View>
                    <View class="flex-1 gap-1">
                      <View class="flex-row items-center gap-2">
                        <Text class="text-[14px] font-semibold text-foreground">AI 伴读与精读</Text>
                        <View class="rounded-full bg-muted px-2 py-0.5">
                          <Text class="text-[10.5px] font-medium text-sip-accent">
                            {hasAiReady() ? "已就绪" : agentsScanning() ? "检测中…" : "待配置"}
                          </Text>
                        </View>
                      </View>
                      <Text class="text-[12px] leading-[18px] text-muted-foreground">
                        {hasAiReady()
                          ? "已检测到可用 AI 引擎，可在文章、电子书与视频中直接提问、精读、做卡片和生成信息图。"
                          : "支持 Claude / Codex / Gemini 本机 CLI 与主流云端 API，配置后解锁全模态 AI 伴读。"}
                      </Text>
                    </View>
                    <SipButton
                      label="AI 设置"
                      size="sm"
                      variant="secondary"
                      onPress={() => {
                        close();
                        openSettingsPage("ai");
                      }}
                    />
                  </View>

                  <View class="rounded-2xl border border-border bg-secondary/50 p-4 flex-row items-center gap-4">
                    <View
                      class="w-10 h-10 rounded-xl items-center justify-center"
                      style={{ backgroundColor: "rgba(217, 104, 20, 0.12)", flexShrink: 0 }}
                    >
                      <Ico icon={Mic} size={18} class={SIP_ACCENT.icon} />
                    </View>
                    <View class="flex-1 gap-1">
                      <View class="flex-row items-center gap-2">
                        <Text class="text-[14px] font-semibold text-foreground">离线转写</Text>
                        <View class="rounded-full bg-muted px-2 py-0.5">
                          <Text class="text-[10.5px] font-medium text-sip-accent">
                            {asrReady() ? "已就绪" : modelInstalled() ? "缺识别引擎" : "按需下载"}
                          </Text>
                        </View>
                      </View>
                      <Text class="text-[12px] leading-[18px] text-muted-foreground">
                        {asrReady()
                          ? "本机离线语音识别已就绪，视频与播客无需联网即可生成高精度字幕。"
                          : modelInstalled()
                            ? "还需下载约 20 MB 的本机识别引擎即可离线生成字幕。"
                            : "下载约 960 MB 的本机语音模型，即可为视频和播客免费离线生成字幕。"}
                      </Text>
                    </View>
                    <If when={!asrReady()}>
                      <SipButton
                        label={modelInstalled() ? "下载引擎" : "下载模型"}
                        size="sm"
                        variant="secondary"
                        onPress={() => void downloadGuideModel()}
                      />
                    </If>
                  </View>
                </View>
              );
            }}
          </If>

          {/* STEP 3: 效率快捷键 */}
          <If when={step() === 3}>
            {() => {
              const motion = createMotion({ enter: "fadeInUp", duration: 220 });
              return (
                <View style={motion.style} class="gap-3">
                  <Text class="text-[13px] text-muted-foreground">
                    记住这几个高频操作，阅读和沉淀效率立刻翻倍：
                  </Text>
                  <View class="flex-row flex-wrap gap-2.5">
                    <Each of={QUICK_KEYS}>
                      {(item) => (
                        <View
                          class="rounded-xl border border-border bg-secondary/50 p-3 gap-1.5"
                          style={{ width: "48.8%" }}
                        >
                          <View class="flex-row items-center justify-between gap-2">
                            <Text class="text-[12.5px] font-semibold text-foreground">
                              {item().title}
                            </Text>
                            <View class="rounded-md border border-border bg-card px-2 py-0.5">
                              <Text class="text-[11px] font-mono font-semibold text-sip-accent">
                                {item().keys}
                              </Text>
                            </View>
                          </View>
                          <Text class="text-[11.5px] text-muted-foreground">
                            {item().desc}
                          </Text>
                        </View>
                      )}
                    </Each>
                  </View>
                </View>
              );
            }}
          </If>
        </View>
      </SipDialog>
    </If>
  );
}
