/**
 * [INPUT]: SIP_ACCENT 提供品牌橙。depends on ArtControls, nsh primitives (Image, openUrl, signal, Text, View), Input from "nsh/base", nsh/updater (runningPackage, shellInfo 仅读版本), BRAND（src/brand.ts）, sipApi, appStore, Icons
 * [OUTPUT]: 分类查看和清理磁盘缓存。列出阅读与播放快捷键。 关于页提供使用指南入口。exports SettingsGeneralSection (海报偏好, proxy, RSS origin, network check, shortcuts, data paths) and SettingsAboutSection (版本、更新日志、上游 Sip 署名与 AGPL 许可说明；在线更新在本分支关闭)
 * [POS]: Network/General and About/Update sections inside standalone SettingsView
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { SIP_ACCENT } from "../utils/tokens";
import { effect, openUrl, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import { runningPackage, shellInfo } from "nsh/updater";
import { BRAND, BRAND_NAME } from "../brand";
import { clearWalkPopular } from "../store/walk";
import { sipApi } from "../api/client";
import { notify, openReadingGuide, unifiedSettings } from "../store/appStore";
import type { NetworkCheckItem } from "../types";
import {
  BookOpen,
  Check,
  FolderOpen,
  Globe,
  History,
  Ico,
  Keyboard,
  RefreshCw,
  Wifi,
} from "./Icons";
import { SipBrewLogo } from "./SipArt";
import { SipButton } from "./SipButton";
import { bilibiliAuth, openBilibiliLogin, refreshBilibiliAuthStatus } from "./BilibiliLoginDialog";
import { openYouTubeLogin, refreshYouTubeAuthStatus, youtubeSignedIn } from "./YouTubeLoginDialog";
import { isLabEnabled, LAB_ITEMS, labsUnlocked, setLabEnabled, unlockLabs } from "../utils/labs";

const SHORTCUTS = [
  ["⌘,", "打开设置"],
  ["⌘K", "命令面板"],
  ["⌘V", "剪贴板链接直读或预览"],
  ["⌘F", "字幕内搜索"],
  ["T", "切换双语 / 中文 / 原文"],
  ["j / k", "下一篇 / 上一篇（含漫步）"],
  ["e", "归档并切下一篇"],
  ["s / m", "收藏 / 已读"],
  ["F / Esc", "视频全屏 / 退出全屏"],
  ["J / K / L", "后退 15 秒 / 播放暂停 / 前进 30 秒"],
  ["↑ / ↓", "上一句 / 下一句"],
  ["C / M", "切换字幕 / 静音"],
  ["r / o", "朗读 / 打开原文"],
  ["1 / 2 / 3", "改写 / 翻译 / 原文"],
  ["[ / ]", "切换侧栏 / AI 助手"],
  ["← / →", "图片灯箱 / 卡片翻页 / 漫步上下条"],
  ["= / - / 0", "灯箱缩放 / 还原大小"],
  ["Space / Esc", "播放暂停 / 漫步换条 / 关闭弹层"],
] as const;

const CHANGELOG_ITEMS = [
  {
    ver: "v0.1.0",
    date: "2026-12",
    notes: [
      `首个版本，基于开源项目 ${BRAND.upstream.name} v${BRAND.upstream.version} 修改，界面沿用上游。`,
      "AI 与翻译统一使用你在「设置 → AI」填写的 OpenAI 兼容接口（Base URL、API Key、模型名），不再默认调用免费机翻。",
      "API Key、平台 Cookie 与登录凭据改存 macOS 钥匙串，旧版明文 keys.local.json 首次启动时自动迁移并删除。",
      "新增 WordPress（应用密码）与知识星球（网页登录）订阅；社区共享与云端上传默认关闭。",
    ],
  },
];

function ReadingCache(){
  const sizes=signal<{images:number;books:number}|null>(null);
  const busy=signal("loading");
  async function refresh(kind?:"images"|"books"){
    busy.set(kind??"loading");
    try {
      sizes.set(await sipApi.readingCache(kind));
      if(kind==="books")clearWalkPopular();
      if(kind)notify("已清理缓存");
    }catch{notify(kind?"清理失败，请重试":"无法读取缓存大小","error");}
    finally{busy.set("");}
  }
  void refresh();
  function row(kind:"images"|"books",title:string,detail:string){
    const bytes=()=>sizes()?.[kind]??0;
    return <View class="flex-row items-center gap-3">
      <View class="flex-1 min-w-0 gap-1">
        <Text class="text-[13px] font-medium text-foreground">{title}</Text>
        <Text class="text-[11.5px] text-muted-foreground">{detail}</Text>
      </View>
      <Text class="text-[12px] tabular-nums text-muted-foreground">{!sizes()?"—":bytes()>=1048576?(bytes()/1048576).toFixed(1)+" MB":Math.ceil(bytes()/1024)+" KB"}</Text>
      <SipButton size="xs" testID={"clear-"+kind} label="清理" loading={()=>busy()===kind} loadingLabel="清理中"
        disabled={()=>!!busy()||!bytes()} onPress={()=>refresh(kind)}/>
    </View>
  }
  return <View class="rounded-2xl border border-border bg-card p-5 gap-3">
    <View class="flex-row items-center justify-between">
      <Text class="text-[14px] font-semibold text-foreground">本地缓存</Text>
      <SipButton label="刷新" size="xs" variant="ghost" icon={RefreshCw} disabled={()=>!!busy()} onPress={()=>refresh()}/>
    </View>
    {row("images","图片","频道头像、书籍封面和文章配图，按来源更新。")}
    {row("books","微信读书","简介和目录每 7 天按需更新，热门划线每 3 天更新。")}
    <Text class="text-[11.5px] text-muted-foreground">清理后按需重新加载。已下载的书、字幕和个人笔记会保留。</Text>
  </View>
}

export function SettingsGeneralSection() {
  const proxyInput = signal(
    typeof unifiedSettings()?.subcast?.proxy === "string"
      ? String(unifiedSettings()!.subcast.proxy)
      : ""
  );
  const rssOriginInput = signal(unifiedSettings()?.sip.rssOrigin || "https://rss.qiaomu.ai");
  const saving = signal(false);
  const savedDone = signal(false);
  const checkingNet = signal(false);
  const netResults = signal<NetworkCheckItem[]>([]);
  const ytSigningOut = signal(false);
  const biliSigningOut = signal(false);
  let hydratedGeneral = Boolean(unifiedSettings());

  void refreshYouTubeAuthStatus();
  void refreshBilibiliAuthStatus();

  async function handleBilibiliSignOut() {
    if (biliSigningOut()) return;
    biliSigningOut.set(true);
    try {
      await sipApi.bilibiliSignOut();
      bilibiliAuth.set({ signedIn: false });
      notify("已退出 B 站登录");
    } catch (e) {
      notify(`退出失败：${String(e)}`, "error");
    } finally {
      biliSigningOut.set(false);
    }
  }

  async function handleYouTubeSignOut() {
    if (ytSigningOut()) return;
    ytSigningOut.set(true);
    try {
      await sipApi.youtubeSignOut();
      youtubeSignedIn.set(false);
      notify("已退出 YouTube 登录");
    } catch (e) {
      notify(`退出失败：${String(e)}`, "error");
    } finally {
      ytSigningOut.set(false);
    }
  }

  effect(() => {
    const u = unifiedSettings();
    if (!u || hydratedGeneral) return;
    hydratedGeneral = true;
    if (!proxyInput()) {
      proxyInput.set(typeof u.subcast?.proxy === "string" ? String(u.subcast.proxy) : "");
    }
    if (rssOriginInput() === "https://rss.qiaomu.ai" && u.sip.rssOrigin) {
      rssOriginInput.set(u.sip.rssOrigin);
    }
  });

  async function saveGeneral() {
    const u = unifiedSettings();
    if (!u || saving()) return;
    saving.set(true);
    try {
      const saved = await sipApi.saveSettings({
        sip: { ...u.sip, rssOrigin: rssOriginInput().trim() || "https://rss.qiaomu.ai" },
        subcast: {
          ...u.subcast,
          proxy: proxyInput().trim(),
        },
      });
      unifiedSettings.set(saved);
      savedDone.set(true);
      setTimeout(() => savedDone.set(false), 2400);
      notify("网络与服务设置已保存");
    } catch (e) {
      notify(`保存失败：${String(e)}`, "error");
    } finally {
      saving.set(false);
    }
  }

  async function runNetworkDiag() {
    if (checkingNet()) return;
    checkingNet.set(true);
    try {
      const { checks } = await sipApi.networkCheck();
      netResults.set(checks);
    } catch (e) {
      notify(`网络诊断失败：${String(e)}`, "error");
    } finally {
      checkingNet.set(false);
    }
  }

  function labelForCheck(id: string): string {
    switch (id) {
      case "qiaomuRss":
        return "乔木精选 RSS (rss.qiaomu.ai)";
      case "proxy":
        return "当前代理通道";
      case "youtube":
        return "YouTube 访问";
      case "video":
        return "YouTube 视频流 (googlevideo)";
      case "ytdlpSource":
        return "yt-dlp 下载源";
      case "ytdlp":
        return "本机 yt-dlp 组件";
      default:
        return id;
    }
  }

  return (
    <View class="gap-5">
      {/* Proxy & RSS Origin */}
      <View class="rounded-2xl border border-border bg-card p-5 gap-4">
        <View class="flex-row items-center gap-2">
          <Ico icon={Globe} size={15} class={SIP_ACCENT.icon} />
          <Text class="text-[14px] font-semibold text-foreground">
            网络与代理
          </Text>
        </View>
        <View class="gap-1.5">
          <Text class="text-[11.5px] font-medium text-muted-foreground">
            代理（留空跟随系统）
          </Text>
          <View class="rounded-xl border border-border bg-sidebar px-3 py-2">
            <Input
              value={proxyInput()}
              placeholder="例如 http://127.0.0.1:7890"
              onChange={(e) => proxyInput.set(e.value)}
              class="text-[13px] text-foreground"
            />
          </View>
        </View>
        <View class="gap-1.5">
          <Text class="text-[11.5px] font-medium text-muted-foreground">乔木 RSS 服务地址</Text>
          <View class="rounded-xl border border-border bg-sidebar px-3 py-2">
            <Input
              value={rssOriginInput()}
              placeholder="https://rss.qiaomu.ai"
              onChange={(e) => rssOriginInput.set(e.value)}
              class="text-[13px] text-foreground"
            />
          </View>
        </View>
        <View class="flex-row items-center justify-between">
          <SipButton
            label="一键网络诊断"
            loadingLabel="诊断测速中…"
            icon={Wifi}
            size="md"
            variant="secondary"
            loading={checkingNet}
            onPress={runNetworkDiag}
          />
          <SipButton
            testID="general-save" label="保存网络设置"
            loadingLabel="保存中…"
            doneLabel="已保存"
            size="md"
            variant="primary"
            loading={saving}
            done={savedDone}
            onPress={saveGeneral}
          />
        </View>

        <If when={netResults().length > 0}>
          <View class="rounded-xl border border-border bg-sidebar p-3.5 gap-2">
            <Each of={netResults()}>
              {(c) => (
                <View class="flex-row items-center justify-between gap-2">
                  <View class="flex-row items-center gap-2 flex-1">
                    <View
                      class={
                        c().ok
                          ? "w-2 h-2 rounded-full bg-emerald-500"
                          : "w-2 h-2 rounded-full bg-red-500"
                      }
                    />
                    <Text class="text-[12px] text-foreground">
                      {labelForCheck(c().id)}
                    </Text>
                  </View>
                  <Text class="text-[11px] font-mono text-muted-foreground">
                    {[c().ms != null ? `${c().ms}ms` : "", c().detail].filter(Boolean).join(" · ")}
                  </Text>
                </View>
              )}
            </Each>
          </View>
        </If>
      </View>

      {/* Optional YouTube Account (for datacenter proxy bot-check fallback) */}
      <View class="rounded-2xl border border-border bg-card p-5 gap-3">
        <View class="flex-row items-center justify-between gap-3">
          <View class="flex-1 min-w-0 gap-1">
            <View class="flex-row items-center gap-2">
              <Text class="text-[14px] font-semibold text-foreground">YouTube 账号（可选）</Text>
              <If when={youtubeSignedIn() !== null}>
                <View
                  class={
                    youtubeSignedIn()
                      ? "rounded-full px-2 py-0.5 bg-emerald-500/12"
                      : "rounded-full px-2 py-0.5 bg-muted"
                  }
                >
                  <Text
                    class={
                      youtubeSignedIn()
                        ? "text-[11px] font-medium text-emerald-600 dark:text-emerald-400"
                        : "text-[11px] text-muted-foreground"
                    }
                  >
                    {youtubeSignedIn() ? "已登录" : "未登录"}
                  </Text>
                </View>
              </If>
            </View>
            <Text class="text-[12px] leading-[18px] text-muted-foreground">
              登录后可在「发现 → 视频与播客」一键导入已订阅频道、搜索频道与单条视频，并在代理节点触发机器人验证时自动复用会话。凭证仅保存在本机。
            </Text>
          </View>
          <If
            when={Boolean(youtubeSignedIn())}
            else={
              <SipButton
                testID="youtube-settings-login-btn"
                size="sm"
                variant="secondary"
                label="登录 YouTube"
                onPress={() => openYouTubeLogin()}
              />
            }
          >
            <SipButton
              testID="youtube-settings-logout-btn"
              size="sm"
              variant="secondary"
              label="退出登录"
              loadingLabel="退出中…"
              loading={ytSigningOut}
              onPress={() => void handleYouTubeSignOut()}
            />
          </If>
        </View>
      </View>

      {/* Optional Bilibili Account (for search, followings import, 1080p stream & subtitles) */}
      <View class="rounded-2xl border border-border bg-card p-5 gap-3">
        <View class="flex-row items-center justify-between gap-3">
          <View class="flex-1 min-w-0 gap-1">
            <View class="flex-row items-center gap-2">
              <Text class="text-[14px] font-semibold text-foreground">B 站账号（可选）</Text>
              <If when={bilibiliAuth() !== null}>
                <View
                  class={
                    bilibiliAuth()?.signedIn
                      ? "rounded-full px-2 py-0.5 bg-emerald-500/12"
                      : "rounded-full px-2 py-0.5 bg-muted"
                  }
                >
                  <Text
                    class={
                      bilibiliAuth()?.signedIn
                        ? "text-[11px] font-medium text-emerald-600 dark:text-emerald-400"
                        : "text-[11px] text-muted-foreground"
                    }
                  >
                    {bilibiliAuth()?.signedIn
                      ? bilibiliAuth()?.uname
                        ? `已登录 · ${bilibiliAuth()?.uname}`
                        : "已登录"
                      : "未登录"}
                  </Text>
                </View>
              </If>
            </View>
            <Text class="text-[12px] leading-[18px] text-muted-foreground">
              登录后可在「发现 → 视频与播客」搜索 UP 主与视频、一键导入关注列表，并解锁 B 站高清播放流与官方/AI 字幕。凭证仅保存在本机 WebKit 沙盒内。
            </Text>
          </View>
          <If
            when={Boolean(bilibiliAuth()?.signedIn)}
            else={
              <SipButton
                testID="bilibili-settings-login-btn"
                size="sm"
                variant="secondary"
                label="登录 B 站"
                onPress={() => openBilibiliLogin()}
              />
            }
          >
            <SipButton
              testID="bilibili-settings-logout-btn"
              size="sm"
              variant="secondary"
              label="退出登录"
              loadingLabel="退出中…"
              loading={biliSigningOut}
              onPress={() => void handleBilibiliSignOut()}
            />
          </If>
        </View>
      </View>

      {/* Keyboard Shortcuts Reference (compact 2-column grid) */}
      <View class="rounded-2xl border border-border bg-card p-5 gap-3">
        <View class="flex-row items-center gap-2">
          <Ico icon={Keyboard} size={14} class={SIP_ACCENT.icon} />
          <Text class="text-[14px] font-semibold text-foreground">
            快捷键
          </Text>
        </View>
        <View class="flex-row flex-wrap gap-x-6 gap-y-1">
          <Each of={[...SHORTCUTS]}>
            {(row) => (
              <View
                class="flex-row items-center justify-between py-1.5 border-b border-[#F2EFE8] dark:border-[#22201C]"
                style={{ width: "47%" }}
              >
                <Text class="text-[12px] text-muted-foreground">{row()[1]}</Text>
                <View class="rounded-md bg-muted px-2 py-0.5">
                  <Text class="text-[11px] font-mono text-foreground">
                    {row()[0]}
                  </Text>
                </View>
              </View>
            )}
          </Each>
        </View>
      </View>

      <ReadingCache/>
      <View class="rounded-2xl border border-border bg-card p-5 gap-2.5">
        <View class="flex-row items-center gap-2">
          <Ico icon={FolderOpen} size={15} class={SIP_ACCENT.icon} />
          <Text class="text-[14px] font-semibold text-foreground">
            本机数据存储位置
          </Text>
        </View>
        <View class="flex-row items-center justify-between gap-3">
          <Text class="flex-1 min-w-0 line-clamp-1 text-[11px] font-mono text-muted-foreground">
            {BRAND_NAME} 数据与 RSS 库：{unifiedSettings()?.dataDir || `~/Library/Application Support/${BRAND.bundleId}`}
          </Text>
          <View
            onPress={() =>
              void sipApi.openSystemPath(
                unifiedSettings()?.dataDir || `~/Library/Application Support/${BRAND.bundleId}`
              )
            }
            role="button"
            style={{ cursor: "pointer", flexShrink: 0 }}
            class="rounded-md px-2 py-0.5 hover:bg-accent"
          >
            <Text class="text-[11px] font-medium text-sip-accent">在访达中打开</Text>
          </View>
        </View>
        <View class="flex-row items-center justify-between gap-3">
          <Text class="flex-1 min-w-0 line-clamp-1 text-[11px] font-mono text-muted-foreground">
            媒体与模型库：{unifiedSettings()?.subcastDataDir || `~/Library/Application Support/${BRAND.bundleId}/media-core`}
          </Text>
          <View
            onPress={() =>
              void sipApi.openSystemPath(
                unifiedSettings()?.subcastDataDir || `~/Library/Application Support/${BRAND.bundleId}/media-core`
              )
            }
            role="button"
            style={{ cursor: "pointer", flexShrink: 0 }}
            class="rounded-md px-2 py-0.5 hover:bg-accent"
          >
            <Text class="text-[11px] font-medium text-sip-accent">在访达中打开</Text>
          </View>
        </View>
      </View>
    </View>
  );
}

export function SettingsAboutSection() {
  const changelogOpen = signal(false);

  const shell = (() => {
    try {
      return shellInfo();
    } catch {
      return { version: "0.1.0", build: 1, nshVersion: "0.9.0", packages: false };
    }
  })();

  const pkg = (() => {
    try {
      return runningPackage();
    } catch {
      return null;
    }
  })();

  const LINKS = [
    { label: `上游项目 ${BRAND.upstream.name}`, url: BRAND.upstream.url },
    ...(BRAND.sourceUrl ? [{ label: "本应用源代码", url: BRAND.sourceUrl }] : []),
    { label: "AGPL-3.0 许可", url: "https://www.gnu.org/licenses/agpl-3.0.html" },
  ];

  let tapCount = 0;
  let tapResetAt = 0;
  function handleLogoTap() {
    const now = Date.now();
    if (now > tapResetAt) tapCount = 0;
    tapResetAt = now + 3000;
    tapCount += 1;
    if (tapCount >= 5) {
      tapCount = 0;
      if (!labsUnlocked()) {
        unlockLabs();
        notify("已开启实验功能（Labs）");
      } else {
        notify("实验功能已处于开启状态");
      }
    }
  }

  return (
    <View class="gap-5">
      {/* Brand + version card. Online updates stay off until this fork has its own signed update channel. */}
      <View class="rounded-2xl border border-border bg-card p-6 gap-4">
        <View class="flex-row items-center gap-4">
          <View
            testID="about-logo-tap"
            role="button"
            style={{ cursor: "pointer" }}
            onPress={handleLogoTap}
            class="active:opacity-80"
          >
            <SipBrewLogo size={54} />
          </View>
          <View class="flex-1 gap-1">
            <View class="flex-row items-center gap-2">
              <Text class="text-[20px] font-semibold text-foreground">
                {BRAND.windowTitle}
              </Text>
              <View class="rounded-full bg-muted px-2.5 py-0.5">
                <Text class="text-[11px] font-mono text-sip-accent">
                  v{pkg?.version || shell.version || "0.1.0"}
                  {pkg ? ` · 增量包 #${pkg.build}` : ` · NSH ${shell.nshVersion}`}
                </Text>
              </View>
            </View>
            <Text class="text-[12.5px] text-muted-foreground">
              RSS 精读、视频播客、电子书与 AI 伴读合一。
            </Text>
          </View>
        </View>

        <View class="flex-row flex-wrap items-center gap-2 pt-1">
          <SipButton
            label={() => (changelogOpen() ? "收起更新日志" : "更新日志")}
            icon={History}
            size="md"
            variant="secondary"
            onPress={() => changelogOpen.update((v) => !v)}
          />
          <SipButton
            testID="about-replay-onboarding-btn"
            label="使用指南"
            icon={BookOpen}
            size="md"
            variant="secondary"
            onPress={() => void openReadingGuide()}
          />
        </View>

        <View class="flex-row items-center gap-2 rounded-xl bg-muted/60 border border-border px-3.5 py-2.5">
          <Ico icon={Check} size={13} class="text-muted-foreground" />
          <Text class="text-[12px] text-muted-foreground flex-1">
            当前版本不提供在线更新。获取新版本时，请重新下载安装包并覆盖安装。
          </Text>
        </View>

        {/* Collapsible Changelog */}
        <If when={changelogOpen()}>
          <View class="rounded-xl bg-sidebar border border-border p-4 gap-2.5">
            <Each of={CHANGELOG_ITEMS}>
              {(item) => (
                <View class="gap-1.5">
                  <Text class="text-[12px] font-semibold text-foreground">
                    {item().ver} · {item().date}
                  </Text>
                  <Each of={item().notes}>
                    {(n) => (
                      <Text class="text-[12px] text-muted-foreground">• {n()}</Text>
                    )}
                  </Each>
                </View>
              )}
            </Each>
          </View>
        </If>
      </View>

      {/* Experimental Labs Card (unlocked by tapping the logo 5 times) */}
      <If when={labsUnlocked()}>
        <View testID="about-labs-card" class="rounded-2xl border border-border bg-card p-5 gap-3">
          <View class="flex-row items-center justify-between">
            <Text class="text-[14px] font-semibold text-foreground">实验功能（Labs）</Text>
            <View class="rounded-full bg-sip-dot/10 px-2.5 py-0.5">
              <Text class="text-[11px] font-medium text-sip-accent">已解锁</Text>
            </View>
          </View>
          <View class="gap-2.5">
            {LAB_ITEMS.map((item) => {
              const on = () => isLabEnabled(item.id);
              return (
                <View class="flex-row items-center justify-between gap-3 pt-2 border-t border-border/70">
                  <View class="flex-1 gap-0.5">
                    <Text class="text-[13px] font-medium text-foreground">{item.title}</Text>
                    <Text class="text-[11.5px] text-muted-foreground">{item.desc}</Text>
                  </View>
                  <SipButton
                    size="xs"
                    variant={() => (on() ? "primary" : "secondary")}
                    label={() => (on() ? "已开启" : "已关闭")}
                    onPress={() => {
                      const next = !on();
                      setLabEnabled(item.id, next);
                      notify(`${item.title}已${next ? "开启" : "关闭"}`);
                    }}
                  />
                </View>
              );
            })}
          </View>
        </View>
      </If>

      {/* Upstream attribution and license (AGPL-3.0-only, see LICENSE and NOTICE.md) */}
      <View testID="about-upstream-card" class="rounded-2xl border border-border bg-card p-5 gap-2">
        <Text class="text-[14px] font-semibold text-foreground">开源与许可</Text>
        <Text class="text-[12px] text-muted-foreground leading-relaxed">
          {`${BRAND_NAME} 基于开源项目 ${BRAND.upstream.name} v${BRAND.upstream.version}（作者 ${BRAND.upstream.author}）修改，按 ${BRAND.upstream.license} 发布，并保留上游版权与许可声明。第三方组件、字体与书籍的许可见随附的 NOTICE.md。`}
        </Text>
        <Text class="text-[12px] text-muted-foreground leading-relaxed">
          上游项目与其作者不为本应用背书，问题请向本应用反馈。
        </Text>
      </View>

      <View class="flex-row flex-wrap items-center justify-between px-1 pt-1 gap-3">
        <View class="flex-row flex-wrap items-center gap-4">
          <Each of={LINKS}>
            {(lnk) => (
              <View
                onPress={() => void openUrl(lnk().url)}
                role="button"
                style={{ cursor: "pointer" }}
                class="active:opacity-75"
              >
                <Text class="text-[12px] text-muted-foreground hover:text-sip-accent">
                  {lnk().label}
                </Text>
              </View>
            )}
          </Each>
        </View>
        <Text class="text-[11px] text-muted-foreground">{`© 2026 ${BRAND.upstream.author}（上游 ${BRAND.upstream.name}）· 修改部分 © 2026 ${BRAND_NAME} 贡献者`}</Text>
      </View>
    </View>
  );
}
