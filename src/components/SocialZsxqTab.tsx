/**
 * [INPUT]: depends on nsh primitives (signal, Text, View), nsh/base (Input), nsh/desktop (Menu), sipApi (zsxqGroups), appStore (notify, personalFeeds, subscribeSmart), SocialConfigStatus / ZsxqGroup, PlatformIcon, SipButton, SocialPlatformSubsCard, and Icons
 * [OUTPUT]: exports SocialZsxqTab 知识星球工作区：网页一键登录（WebKit）、读取并订阅已加入的星球、星球订阅列表、风险说明与手动粘贴 token
 * [POS]: Settings › 社交平台 › 知识星球，由 SettingsSocialPanel 挂载；登录弹层复用 SocialLoginDialog（platform "zsxq"）
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import { Menu } from "nsh/desktop";
import { sipApi } from "../api/client";
import { notify, personalFeeds, subscribeSmart } from "../store/appStore";
import type { SocialConfigStatus, ZsxqGroup } from "../types";
import { ChevronDown, ChevronRight, Ellipsis, Ico } from "./Icons";
import { PlatformIcon } from "./PlatformIcon";
import { SipButton } from "./SipButton";
import { SocialPlatformSubsCard } from "./SocialPlatformSubsCard";

export function SocialZsxqTab(props: {
  cfg: () => SocialConfigStatus | null;
  saving: () => boolean;
  loggingOut: () => string;
  testingPlatform: () => string;
  testResults: () => Record<string, { ok: boolean; text: string }>;
  onOpenLogin: () => void;
  onLogout: () => Promise<void>;
  onRunTest: () => Promise<void>;
  onSavePatch: (patch: Parameters<typeof sipApi.saveSocialConfig>[0], label: string) => Promise<void>;
}) {
  const groups = signal<ZsxqGroup[] | null>(null);
  const loadingGroups = signal(false);
  const subscribingId = signal("");
  const advancedOpen = signal(false);
  const manualToken = signal("");

  const isConnected = () => Boolean(props.cfg()?.zsxqTokenConfigured);
  const isSubscribed = (g: ZsxqGroup) =>
    personalFeeds().some((f) => f.feedKind === "social" && f.platform === "zsxq" && f.url === g.url);

  async function loadGroups() {
    if (loadingGroups()) return;
    loadingGroups.set(true);
    try {
      const res = await sipApi.zsxqGroups();
      groups.set(res.groups);
      if (res.groups.length === 0) notify("这个账号还没有加入任何星球");
    } catch (e) {
      notify(`读取星球失败：${String(e)}`, "error");
    } finally {
      loadingGroups.set(false);
    }
  }

  async function subscribe(g: ZsxqGroup) {
    if (subscribingId()) return;
    subscribingId.set(g.groupId);
    try {
      await subscribeSmart(g.subscribeInput, "social", undefined, false);
    } catch (e) {
      notify(`订阅失败：${String(e)}`, "error");
    } finally {
      subscribingId.set("");
    }
  }

  function saveManual() {
    const val = manualToken().trim();
    if (!val) return;
    void props.onSavePatch({ zsxqToken: val }, "知识星球登录凭证").then(() => manualToken.set(""));
  }

  function openAccountMenu() {
    void Menu.popup([
      {
        label: props.testingPlatform() === "zsxq" ? "正在测试连接…" : "测试连接",
        onSelect: () => void props.onRunTest(),
      },
      { label: "重新登录", onSelect: () => props.onOpenLogin() },
      { label: "退出当前账号", onSelect: () => void props.onLogout() },
    ]);
  }

  return (
    <View testID="social-tab-zsxq" class="gap-4">
      <View class="rounded-2xl border border-border bg-card p-5 gap-3">
        <View class="flex-row items-center justify-between gap-3">
          <View class="flex-row items-center gap-3 flex-1 min-w-0">
            <PlatformIcon platform="zsxq" size={30} variant="badge" />
            <View class="flex-1 min-w-0 gap-0.5">
              <View class="flex-row items-center gap-2">
                <Text class="text-[14px] font-semibold text-foreground">知识星球</Text>
                <If
                  when={isConnected()}
                  else={
                    <View class="rounded-full bg-secondary px-2 py-0.5">
                      <Text class="text-[10.5px] font-medium text-muted-foreground">未登录</Text>
                    </View>
                  }
                >
                  <View class="flex-row items-center gap-1.5 rounded-full bg-emerald-50 dark:bg-emerald-950/40 px-2 py-0.5">
                    <View class="rounded-full bg-emerald-500" style={{ width: 6, height: 6 }} />
                    <Text class="text-[10.5px] font-medium text-emerald-700 dark:text-emerald-300">已连接</Text>
                  </View>
                </If>
              </View>
              <Text class="text-[12px] text-muted-foreground">
                订阅你已加入的星球的最新主题（含问答与长文链接）。只读取本人账号可见的内容。
              </Text>
            </View>
          </View>
          <View class="flex-row items-center gap-1.5" style={{ flexShrink: 0 }}>
            <If
              when={isConnected()}
              else={
                <SipButton
                  testID="social-zsxq-login-btn"
                  size="sm"
                  variant="primary"
                  label="扫码登录"
                  onPress={() => props.onOpenLogin()}
                />
              }
            >
              <SipButton
                testID="zsxq-load-groups"
                size="sm"
                variant="primary"
                label="读取我的星球"
                loadingLabel="读取中…"
                loading={loadingGroups}
                onPress={() => void loadGroups()}
              />
              <SipButton
                size="sm"
                variant="ghost"
                icon={Ellipsis}
                label="更多"
                loading={() => props.loggingOut() === "zsxq" || props.testingPlatform() === "zsxq"}
                onPress={openAccountMenu}
              />
            </If>
          </View>
        </View>
        <If when={Boolean(props.testResults().zsxq)}>
          <Text
            class={
              props.testResults().zsxq?.ok
                ? "text-[11.5px] text-emerald-700 dark:text-emerald-400"
                : "text-[11.5px] text-rose-600 dark:text-rose-400"
            }
          >
            {props.testResults().zsxq?.text}
          </Text>
        </If>
      </View>

      <If when={groups() !== null && (groups() ?? []).length > 0}>
        <View testID="zsxq-groups-card" class="rounded-2xl border border-border bg-card p-5 gap-2">
          <Text class="text-[13px] font-medium text-foreground">已加入的星球</Text>
          <Each of={groups() ?? []}>
            {(g) => (
              <View class="flex-row items-center justify-between gap-3 py-1.5 border-t border-border">
                <View class="flex-1 min-w-0 gap-0.5">
                  <Text class="text-[12.5px] text-foreground truncate">
                    {g().name}
                  </Text>
                  <Text class="text-[11px] text-muted-foreground truncate">
                    {[g().owner ? `星主 ${g().owner}` : "", g().kind === "pay" ? "付费星球" : g().kind === "free" ? "免费星球" : ""]
                      .filter(Boolean)
                      .join(" · ")}
                  </Text>
                </View>
                <If
                  when={!isSubscribed(g())}
                  else={
                    <Text testID={`zsxq-subscribed-${g().groupId}`} class="text-[11.5px] text-muted-foreground">
                      已订阅
                    </Text>
                  }
                >
                  <SipButton
                    testID={`zsxq-subscribe-${g().groupId}`}
                    size="xs"
                    variant="secondary"
                    label="订阅"
                    loading={() => subscribingId() === g().groupId}
                    onPress={() => void subscribe(g())}
                  />
                </If>
              </View>
            )}
          </Each>
        </View>
      </If>

      <SocialPlatformSubsCard
        platforms={["zsxq"]}
        title="已订阅的星球"
        addPlaceholder="https://wx.zsxq.com/group/星球ID"
        addHint="只能订阅当前账号已加入的星球。"
        emptyTitle="还没有订阅星球"
        emptyHint="登录后点「读取我的星球」，或粘贴星球链接。"
        managerPlatformFilter="zsxq"
      />

      <View
        testID="zsxq-risk-note"
        class="rounded-xl border border-amber-200/80 dark:border-amber-800/50 bg-amber-50/70 dark:bg-amber-950/30 px-3.5 py-3 gap-1"
      >
        <Text class="text-[12px] font-medium text-amber-900 dark:text-amber-200">使用前请了解</Text>
        <Text class="text-[11.5px] leading-[18px] text-amber-900/90 dark:text-amber-200/90">
          知识星球没有开放 API，这里使用网页版接口和你自己的登录凭证。请求之间至少间隔 1.5 秒，每个星球最多 20
          分钟自动刷新一次；即便如此，频繁访问仍可能触发风控或账号限制，接口变化也可能导致暂时无法读取。付费星球内容受版权保护，仅供本人阅读，请勿导出或传播。
        </Text>
      </View>

      <View class="rounded-2xl border border-border bg-card p-5 gap-3">
        <View
          onPress={() => advancedOpen.update((v) => !v)}
          role="button"
          style={{ cursor: "pointer" }}
          class="flex-row items-center justify-between gap-2 active:opacity-75"
        >
          <View class="flex-row items-center gap-2">
            <Ico icon={advancedOpen() ? ChevronDown : ChevronRight} size={13} class="text-muted-foreground" />
            <Text class="text-[13px] font-medium text-foreground">手动粘贴登录凭证</Text>
          </View>
          <Text class="text-[11px] text-muted-foreground">{advancedOpen() ? "收起" : "展开"}</Text>
        </View>
        <If when={advancedOpen()}>
          <View class="gap-2 pt-2 border-t border-border">
            <Text class="text-[11.5px] text-muted-foreground">
              在浏览器登录 wx.zsxq.com 后，复制 Cookie 中 zsxq_access_token 的值（或整段 Cookie）。凭证存入系统钥匙串。
            </Text>
            <View class="flex-row items-center gap-2">
              <Input
                testID="zsxq-manual-token"
                class="flex-1 h-8 px-2.5 rounded-lg border border-border bg-sidebar text-[12px] text-foreground"
                masked
                value={manualToken()}
                placeholder="zsxq_access_token=…"
                onChange={(e) => manualToken.set(e.value)}
                onSubmit={saveManual}
              />
              <SipButton
                testID="zsxq-manual-save"
                size="xs"
                label="保存"
                loading={props.saving}
                disabled={() => !manualToken().trim()}
                onPress={saveManual}
              />
            </View>
          </View>
        </If>
      </View>
    </View>
  );
}
