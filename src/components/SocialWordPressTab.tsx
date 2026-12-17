/**
 * [INPUT]: depends on nsh primitives (signal, Text, View), nsh/base (Input), sipApi (wordpressConnect / wordpressDisconnect), appStore (notify, personalFeeds, subscribeSmart), SocialConfigStatus / WordPressSite, PlatformIcon, SipButton, SocialPlatformSubsCard
 * [OUTPUT]: exports SocialWordPressTab WordPress 工作区：站点地址 + 用户名 + 应用密码（Application Password）登录并自动订阅、已登录站点列表与退出、站点订阅列表（公开站点免登录）
 * [POS]: Settings › 社交平台 › WordPress，由 SettingsSocialPanel 挂载。应用密码校验后只存入系统钥匙串，界面只回显站点与用户名。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import { sipApi } from "../api/client";
import { notify, personalFeeds, subscribeSmart } from "../store/appStore";
import type { SocialConfigStatus, WordPressSite } from "../types";
import { PlatformIcon } from "./PlatformIcon";
import { SipButton } from "./SipButton";
import { SocialPlatformSubsCard } from "./SocialPlatformSubsCard";

const PREFIX = "wordpress:";

/** Lets users paste a bare site address in the WordPress tab; the backend normalizes and validates it. */
export function toWordPressInput(raw: string): string {
  const t = raw.trim();
  return t.toLowerCase().startsWith(PREFIX) ? t : `${PREFIX}${t}`;
}

export function SocialWordPressTab(props: {
  cfg: () => SocialConfigStatus | null;
  onReloadConfig: () => void;
}) {
  const site = signal("");
  const username = signal("");
  const appPassword = signal("");
  const connecting = signal(false);
  const error = signal<string | null>(null);
  const busySite = signal("");

  const sites = (): WordPressSite[] => props.cfg()?.wordpressSites ?? [];
  const isSubscribed = (s: string) =>
    personalFeeds().some((f) => f.feedKind === "social" && f.platform === "wordpress" && f.url === `${PREFIX}${s}`);
  const canSubmit = () => Boolean(site().trim() && username().trim() && appPassword().trim()) && !connecting();

  async function connect() {
    if (!canSubmit()) return;
    connecting.set(true);
    error.set(null);
    try {
      const res = await sipApi.wordpressConnect(site().trim(), username().trim(), appPassword().trim());
      appPassword.set("");
      props.onReloadConfig();
      notify(`已登录 ${res.siteName || res.site}（${res.user.name || res.user.username}）`);
      if (!isSubscribed(res.site)) {
        try {
          await subscribeSmart(res.subscribeInput, "social", undefined, false);
        } catch (e) {
          notify(`已登录，但订阅失败：${String(e)}`, "error");
        }
      }
      site.set("");
      username.set("");
    } catch (e) {
      error.set(String(e));
    } finally {
      connecting.set(false);
    }
  }

  async function disconnect(s: string) {
    if (busySite()) return;
    busySite.set(s);
    try {
      await sipApi.wordpressDisconnect(s);
      props.onReloadConfig();
      notify(`已退出 ${s}，之后只读取公开文章`);
    } catch (e) {
      notify(`退出失败：${String(e)}`, "error");
    } finally {
      busySite.set("");
    }
  }

  async function subscribe(s: string) {
    if (busySite()) return;
    busySite.set(s);
    try {
      await subscribeSmart(`${PREFIX}${s}`, "social", undefined, false);
    } catch (e) {
      notify(`订阅失败：${String(e)}`, "error");
    } finally {
      busySite.set("");
    }
  }

  return (
    <View testID="social-tab-wordpress" class="gap-4">
      <View class="rounded-2xl border border-border bg-card p-5 gap-3">
        <View class="flex-row items-center gap-3">
          <PlatformIcon platform="wordpress" size={30} variant="badge" />
          <View class="flex-1 min-w-0 gap-0.5">
            <Text class="text-[14px] font-semibold text-foreground">WordPress</Text>
            <Text class="text-[12px] text-muted-foreground">
              订阅任意 WordPress 站点的文章。公开文章无需登录；用「应用密码」登录后，还能读取私密文章和会员可见内容。
            </Text>
          </View>
        </View>

        <View class="gap-2 pt-2 border-t border-border">
          <Input
            testID="wordpress-site"
            class="h-8 px-2.5 rounded-lg border border-border bg-sidebar text-[12px] text-foreground"
            value={site()}
            placeholder="站点地址，例如 https://example.com 或 https://example.com/blog"
            onChange={(e) => site.set(e.value)}
          />
          <View class="flex-row items-center gap-2">
            <Input
              testID="wordpress-username"
              class="flex-1 h-8 px-2.5 rounded-lg border border-border bg-sidebar text-[12px] text-foreground"
              value={username()}
              placeholder="用户名"
              onChange={(e) => username.set(e.value)}
            />
            <Input
              testID="wordpress-app-password"
              class="flex-1 h-8 px-2.5 rounded-lg border border-border bg-sidebar text-[12px] text-foreground"
              masked
              value={appPassword()}
              placeholder="应用密码（xxxx xxxx xxxx xxxx xxxx xxxx）"
              onChange={(e) => appPassword.set(e.value)}
              onSubmit={() => void connect()}
            />
            <SipButton
              testID="wordpress-connect"
              size="sm"
              variant="primary"
              label="登录并订阅"
              loadingLabel="验证中…"
              loading={connecting}
              disabled={() => !canSubmit()}
              onPress={() => void connect()}
            />
          </View>
          <If when={Boolean(error())}>
            <Text testID="wordpress-error" class="text-[11.5px] text-rose-600 dark:text-rose-400">
              {error()}
            </Text>
          </If>
          <Text class="text-[11px] leading-[17px] text-muted-foreground">
            应用密码在站点后台「用户 → 个人资料 → 应用密码」生成（WordPress 5.6 及以上，站点需 HTTPS）。它只能用于接口访问，可随时在后台撤销；请不要填写你的登录密码。验证通过后只保存在系统钥匙串。
          </Text>
        </View>
      </View>

      <If when={sites().length > 0}>
        <View testID="wordpress-sites-card" class="rounded-2xl border border-border bg-card p-5 gap-2">
          <Text class="text-[13px] font-medium text-foreground">已登录的站点</Text>
          <Each of={sites()}>
            {(s) => (
              <View class="flex-row items-center justify-between gap-3 py-1.5 border-t border-border">
                <View class="flex-1 min-w-0 gap-0.5">
                  <Text class="text-[12.5px] text-foreground truncate">{s().site}</Text>
                  <Text class="text-[11px] text-muted-foreground truncate">用户 {s().username}</Text>
                </View>
                <View class="flex-row items-center gap-1.5" style={{ flexShrink: 0 }}>
                  <If when={!isSubscribed(s().site)}>
                    <SipButton
                      size="xs"
                      variant="secondary"
                      label="订阅"
                      loading={() => busySite() === s().site}
                      onPress={() => void subscribe(s().site)}
                    />
                  </If>
                  <SipButton
                    testID={`wordpress-disconnect-${s().site}`}
                    size="xs"
                    variant="ghost"
                    label="退出登录"
                    loading={() => busySite() === s().site}
                    onPress={() => void disconnect(s().site)}
                  />
                </View>
              </View>
            )}
          </Each>
        </View>
      </If>

      <SocialPlatformSubsCard
        platforms={["wordpress"]}
        title="已订阅的站点"
        addPlaceholder="https://example.com（公开文章，无需登录）"
        addHint="粘贴站点地址即可订阅公开文章；需要读取私密或会员内容时，请先在上方登录。"
        emptyTitle="还没有订阅 WordPress 站点"
        emptyHint="在上方登录，或直接粘贴站点地址订阅公开文章。"
        managerPlatformFilter="wordpress"
        normalizeInput={toWordPressInput}
      />
    </View>
  );
}
