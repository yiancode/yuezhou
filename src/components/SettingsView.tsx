/**
 * [INPUT]: SIP_ACCENT 提供品牌橙。SipTooltip 提供侧栏按钮自定义悬停提示。depends on nsh primitives (computed, Scroll, signal, Text, View), Input from "nsh/base", appStore (navigateSettings, settingsSection, sidebarVisible), SettingsAppearanceSection, SettingsReadingSection, SettingsFeedsSection, SettingsObsidianSection, SettingsSocialPanel, SettingsBooksSection, SettingsAiPanel, SettingsVoicePanel, SettingsIntegrationsPanel, SettingsGeneralSection, SettingsAboutSection, Icons
 * [OUTPUT]: exports SettingsView full-page settings center with 4-group 10-item navigation rail, instant settings search index, and unified sub-tab routing
 * [POS]: Full-width Studio View inside SipShell when activeChannel().mode === "settings"
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { computed, Scroll, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import {
  navigateSettings,
  returnFromSettings,
  settingsReturnTarget,
  settingsSection,
  sidebarVisible,
} from "../store/appStore";
import type { SettingsPrimarySectionId } from "../types";
import { SHOW_XHS_UI_ENTRY } from "../utils/socialMeta";
import { SIP_ACCENT, SIP_LAYOUT } from "../utils/tokens";
import {
  ArrowLeft,
  BookOpen,
  Cpu,
  Folder,
  Globe,
  Ico,
  Info,
  Link2,
  MessageCircle,
  Mic,
  Palette,
  PanelLeftClose,
  PanelLeftOpen,
  Rss,
  Search,
  SlidersHorizontal,
  X,
} from "./Icons";
import { SettingsAboutSection, SettingsGeneralSection } from "./SettingsAboutPanel";
import { SettingsAiPanel } from "./SettingsAiPanel";
import { SettingsAppearanceSection } from "./SettingsAppearancePanel";
import { SettingsBooksSection } from "./SettingsBooksPanel";
import { SettingsFeedsSection } from "./SettingsFeedsPanel";
import { SettingsIntegrationsPanel } from "./SettingsIntegrationsPanel";
import { SettingsObsidianSection } from "./SettingsObsidianPanel";
import { SettingsReadingSection } from "./SettingsReadingPanel";
import { SettingsSocialPanel } from "./SettingsSocialPanel";
import { SettingsVoicePanel } from "./SettingsVoicePanel";
import { SipTooltip } from "./SipTooltip";
import { BRAND_NAME } from "../brand";

interface NavItem {
  id: SettingsPrimarySectionId;
  label: string;
  icon: string;
  groupTitle?: string;
}

const NAV_ITEMS: NavItem[] = [
  { id: "appearance", label: "外观与界面", icon: Palette, groupTitle: "外观与阅读" },
  { id: "reading", label: "阅读、双语与输出", icon: SlidersHorizontal },
  { id: "feeds", label: "订阅管理", icon: Rss, groupTitle: "内容与书库" },
  { id: "folders", label: "本地文件夹", icon: Folder },
  { id: "social", label: "社交平台", icon: MessageCircle },
  { id: "books", label: "书库与同步", icon: BookOpen },
  { id: "ai", label: "AI 服务", icon: Cpu, groupTitle: "AI 与连接" },
  { id: "voice", label: "语音与朗读", icon: Mic },
  { id: "integrations", label: "外部连接", icon: Link2 },
  { id: "general", label: "网络与通用", icon: Globe, groupTitle: "系统" },
  { id: "about", label: "关于与更新", icon: Info },
];

interface SearchEntry {
  section: SettingsPrimarySectionId;
  subTab?: string;
  title: string;
  desc: string;
  keywords: string;
}

const SETTINGS_SEARCH_INDEX: SearchEntry[] = [
  {
    section: "appearance",
    title: "外观与界面主题",
    desc: "5 套四字主题（霜银琥珀/素纸纯墨等）、浅色/深色/跟随系统",
    keywords: "theme dark light appearance 主题 浅色 深色 皮肤 霜银 素纸",
  },
  {
    section: "appearance",
    title: "侧栏功能模块显隐",
    desc: "金句、生词本、X 书签、学习统计、动态开关与列表密度",
    keywords: "sidebar modules highlights vocab stats social 侧栏 金句 生词 统计 缩略图 摘要 密度",
  },
  {
    section: "reading",
    title: "正文与字幕排版",
    desc: "中英文字体搭配（霞鹜文楷/思源/Charter/Georgia/本机字体等）、字号与英文偏移、字幕与视频布局",
    keywords: "font size typography subtitle layout english 字体 英文字体 字号 偏移 排版 字幕 布局 霞鹜 本机字体 系统字体",
  },
  {
    section: "reading",
    title: "双语对照与划词翻译",
    desc: "外文默认显示模式、译文排印样式、Google/AI 划词翻译与目标语言",
    keywords: "bilingual translate lookup google ai 双语 翻译 译文 划词 英文 字幕顺序",
  },
  {
    section: "reading",
    title: "选文工具栏",
    desc: "自定义划词工具栏常用/更多/隐藏按钮",
    keywords: "selection toolbar quote 选文 工具栏 划线 查词",
  },
  {
    section: "reading",
    title: "金句海报与卡片导出",
    desc: `海报默认比例、${BRAND_NAME} 标志、自动保存、海报与知识卡片导出目录`,
    keywords: "poster card export ratio 海报 卡片 导出 目录 比例 logo",
  },
  {
    section: "folders",
    title: "本地文件夹与网页剪藏位置",
    desc: "添加与编辑本地 Markdown 文件夹、设置网页剪藏位置与导出笔记",
    keywords: "obsidian markdown folder local clip 本地文件夹 笔记 导出 网页剪藏 抓取",
  },
  {
    section: "feeds",
    title: "订阅分组与全类型清单",
    desc: "管理分组、批量移动/静默/标已读/退订、OPML 导入导出与添加 RSS",
    keywords: "feeds rss opml group subscription batch bulk clean mute 订阅 分组 退订 导入 批量 清理 整理 静默 误导入",
  },
  {
    section: "social",
    subTab: "x",
    title: "X 账号、书签与官方 API",
    desc: "登录 X、管理已订阅博主、X 书签同步与官方 X API 优先开关",
    keywords: "x twitter bookmarks oauth clipper json api 书签 推文 社交",
  },
  {
    section: "social",
    subTab: "weibo",
    title: "微博登录与关注管理",
    desc: "登录微博、一键导入关注与超话、管理已订阅微博博主",
    keywords: "weibo 微博 超话 关注 导入",
  },
  {
    section: "social",
    subTab: "jike",
    title: "即刻登录与圈子管理",
    desc: "扫码登录即刻、一键导入关注与圈子、管理已订阅即友",
    keywords: "jike okjike 即刻 圈子 即友 关注",
  },
  {
    section: "social",
    subTab: "zhihu",
    title: "知乎答主与专栏",
    desc: "扫码登录知乎、管理已订阅的答主与专栏长文",
    keywords: "zhihu 知乎 答主 专栏",
  },
  {
    section: "social",
    subTab: "youtube",
    title: "YouTube 账号与频道订阅",
    desc: "登录 YouTube、一键导入订阅频道与管理已订阅频道",
    keywords: "youtube yt 油管 频道 视频 订阅 登录",
  },
  {
    section: "social",
    subTab: "bilibili",
    title: "B 站账号与 UP 主订阅",
    desc: "扫码登录 B 站、一键导入关注列表与管理已订阅 UP 主",
    keywords: "bilibili b站 哔哩哔哩 up主 视频 关注 登录",
  },
  ...(SHOW_XHS_UI_ENTRY
    ? [
        {
          section: "social" as const,
          subTab: "xiaohongshu",
          title: "小红书笔记直读",
          desc: "扫码登录小红书、粘贴单篇笔记链接直读图文与视频",
          keywords: "xiaohongshu xhs 小红书 笔记",
        },
      ]
    : []),
  {
    section: "social",
    subTab: "zsxq",
    title: "知识星球登录与星球订阅",
    desc: "扫码登录知识星球、读取并订阅已加入的星球、手动粘贴登录凭证",
    keywords: "zsxq 知识星球 星球 星主 付费社群 登录 订阅",
  },
  {
    section: "social",
    subTab: "wordpress",
    title: "WordPress 站点与应用密码",
    desc: "用应用密码（Application Password）登录 WordPress 站点，订阅公开、私密与会员文章",
    keywords: "wordpress wp 博客 blog application password 应用密码 rest api 站点 订阅",
  },
  {
    section: "social",
    subTab: "more",
    title: "更多开放平台与扩展",
    desc: "Bluesky、GitHub、Hacker News 加速模式、Substack、Mastodon、V2EX 与 RSSHub",
    keywords: "bluesky github hn hacker news substack mastodon v2ex reddit rsshub bilibili threads 开放平台",
  },
  {
    section: "books",
    subTab: "library",
    title: "本地书库与云同步",
    desc: "iCloud / 坚果云 / WebDAV、监控文件夹、书籍存储、Calibre 与 Kindle 同步",
    keywords: "webdav icloud nutstore watch calibre kindle koreader 书库 云同步 坚果云 书籍 字体",
  },
  {
    section: "books",
    subTab: "weread",
    title: "微信读书同步",
    desc: "配置 API Key、同步书架笔记、单书暂停/隐藏与本地书关联",
    keywords: "weread 微信读书 书架 笔记 密钥",
  },
  {
    section: "ai",
    subTab: "engines",
    title: "AI 服务（OpenAI 兼容接口）",
    desc: "填写 Base URL、API Key 和模型名，AI 与翻译都只走这一个接口",
    keywords: "ai llm openai base url api key model 模型 接口 翻译 生图",
  },
  {
    section: "ai",
    subTab: "scenarios",
    title: "按场景选模型",
    desc: "全局默认、AI 问答、深度精读、AI 导读与速读、知识卡片生成、双语对照翻译、字幕翻译与章节切分分别用哪个模型",
    keywords: "scenario routing chat deep guide translate cards bilingual chapters 场景 路由 问答 精读 导读 卡片生成 双语对照翻译 字幕翻译 章节切分 讨论速读",
  },
  {
    section: "ai",
    subTab: "automation",
    title: "AI 自动生成与后台任务",
    desc: "自动生成卡片/精读/导读、外语字幕与标题自动翻译",
    keywords: "auto generate cards deep guide subtitle 自动 生成 后台 翻译",
  },
  {
    section: "voice",
    subTab: "asr",
    title: "语音识别（转写）",
    desc: "本机离线模型（Cohere/Whisper）下载与云端加速识别（豆包/Groq 等）",
    keywords: "asr whisper cohere transcribe 转写 语音识别 离线 模型",
  },
  {
    section: "voice",
    subTab: "tts",
    title: "朗读与音色（TTS）",
    desc: "Edge / 豆包 / OpenAI 朗读引擎、音色选择、默认语速与在线试听",
    keywords: "tts voice edge doubao openai read aloud 朗读 音色 语速 试听",
  },
  {
    section: "integrations",
    title: "连接 AI 助手（MCP）",
    desc: "一键复制本机 Streamable HTTP MCP 安装说明与提问示例",
    keywords: "mcp claude codex antigravity assistant 连接 助手",
  },
  {
    section: "integrations",
    title: "同步生词到 Anki",
    desc: "配置 AnkiConnect 地址与牌组名，测试连接并批量推送生词",
    keywords: "anki ankiconnect vocab 生词 牌组 同步",
  },
  {
    section: "general",
    title: "网络与代理",
    desc: "HTTP 代理、乔木 RSS 服务地址与一键网络诊断测速",
    keywords: "network proxy diagnostic rss origin 网络 代理 诊断 测速",
  },
  {
    section: "general",
    title: "YouTube 账号（可选）",
    desc: "当代理节点触发 YouTube 机器人验证时，在本机登录 YouTube 用于播放与转写",
    keywords: "youtube login account cookie bot 油管 登录 账号 验证 机器人",
  },
  {
    section: "general",
    title: "快捷键与本地缓存",
    desc: "全局与播放快捷键、图片/微信读书缓存清理、数据目录在访达打开",
    keywords: "shortcut cache clear data dir finder 快捷键 缓存 清理 目录 访达",
  },
  {
    section: "about",
    title: `关于 ${BRAND_NAME}`,
    desc: "版本、更新日志、使用指南、开源许可与上游署名",
    keywords: "about changelog onboarding guide license upstream 关于 版本 日志 指南 许可 开源",
  },
];

export function SettingsView() {
  const searchQuery = signal("");
  const currentMeta = () => NAV_ITEMS.find((n) => n.id === settingsSection()) ?? NAV_ITEMS[0];

  const searchHits = computed(() => {
    const q = searchQuery().trim().toLowerCase();
    if (!q) return [];
    const tokens = q.split(/\s+/).filter(Boolean);
    return SETTINGS_SEARCH_INDEX.filter((item) => {
      const hay = `${item.title} ${item.desc} ${item.keywords}`.toLowerCase();
      return tokens.every((t) => hay.includes(t));
    });
  });

  function jumpTo(entry: SearchEntry) {
    searchQuery.set("");
    navigateSettings(entry.section, entry.subTab);
  }

  return (
    <View class="flex-1 bg-background flex-col overflow-hidden">
      {/* Top Drag-Safe Page Header */}
      <View
        desktop={{ windowDrag: true }}
        class="flex-row items-center justify-between px-6 border-b border-border bg-background"
        style={{
          height: SIP_LAYOUT.TOP_BAR_H,
          paddingLeft: sidebarVisible() ? 24 : SIP_LAYOUT.TRAFFIC_LIGHT_SAFE_LEFT,
        }}
      >
        <View class="flex-row items-center gap-2.5">
          <View
            onPress={() => sidebarVisible.update((v) => !v)}
            role="button"
            accessibilityLabel={sidebarVisible() ? "收起侧栏" : "展开侧栏"}
            tooltip={<SipTooltip label={() => (sidebarVisible() ? "收起侧栏" : "展开侧栏")} />}
            style={{ cursor: "pointer" }}
            class="p-1.5 rounded-md hover:bg-accent active:opacity-75"
          >
            <Ico
              icon={sidebarVisible() ? PanelLeftClose : PanelLeftOpen}
              size={15}
              class="text-muted-foreground"
            />
          </View>
          <Text class="text-[15px] font-semibold text-foreground">设置</Text>
          <Text class="text-[12px] text-muted-foreground">· {currentMeta().label}</Text>
        </View>
        <If when={() => Boolean(settingsReturnTarget())}>
          <View
            testID="settings-back-btn"
            role="button"
            onPress={() => void returnFromSettings()}
            tooltip={
              <SipTooltip
                label={() => {
                  const t = settingsReturnTarget();
                  const label = t?.preview?.title || t?.article?.title || t?.channel.label || "原页面";
                  return `返回「${label}」`;
                }}
              />
            }
            style={{ cursor: "pointer", height: SIP_LAYOUT.TOOLBAR_BTN_H }}
            class="flex-row items-center gap-1.5 rounded-lg border border-border bg-card hover:bg-accent active:opacity-75 px-2.5"
          >
            <Ico icon={ArrowLeft} size={13.5} class="text-foreground" />
            <Text class="text-[12px] font-medium text-foreground">返回浏览</Text>
          </View>
        </If>
      </View>

      {/* 2-Column Settings Body: Searchable 4-Group Rail + Clean White Canvas */}
      <View class="flex-1 flex-row overflow-hidden">
        {/* Left Category Rail */}
        <View
          class="border-r border-border bg-sidebar flex-col"
          style={{ width: 214, flexShrink: 0 }}
        >
          {/* Rail Search Box */}
          <View class="px-3 pt-3 pb-2">
            <View class="flex-row items-center gap-1.5 rounded-lg border border-border bg-card px-2.5 py-1.5">
              <Ico icon={Search} size={12} class="text-muted-foreground" />
              <View class="flex-1 min-w-0">
                <Input
                  testID="settings-search-input"
                  value={searchQuery()}
                  placeholder="搜索设置项…"
                  onChange={(e) => searchQuery.set(e.value)}
                  class="text-[12px] text-foreground"
                />
              </View>
              <If when={searchQuery().length > 0}>
                <View
                  onPress={() => searchQuery.set("")}
                  role="button"
                  accessibilityLabel="清空搜索"
                  style={{ cursor: "pointer" }}
                  class="rounded p-0.5 hover:bg-accent active:opacity-75"
                >
                  <Ico icon={X} size={11} class="text-muted-foreground" />
                </View>
              </If>
            </View>
          </View>

          <Scroll class="flex-1" contentClass="px-3 pb-8 gap-0.5">
            <If
              when={searchQuery().trim().length === 0}
              else={
                <View class="gap-1 pt-1">
                  <If
                    when={searchHits().length > 0}
                    else={
                      <View class="px-2 py-6 items-center">
                        <Text class="text-[11.5px] text-muted-foreground text-center">
                          未找到匹配「{searchQuery()}」的设置项
                        </Text>
                      </View>
                    }
                  >
                    <Each of={searchHits()}>
                      {(hit, idx) => (
                        <View
                          testID={`settings-search-hit-${idx()}`}
                          onPress={() => jumpTo(hit())}
                          role="button"
                          style={{ cursor: "pointer" }}
                          class="rounded-lg border border-transparent hover:bg-accent px-2.5 py-2 gap-0.5 active:opacity-80"
                        >
                          <Text class="text-[12.5px] font-medium text-foreground line-clamp-1">
                            {hit().title}
                          </Text>
                          <Text class="text-[10.5px] text-muted-foreground line-clamp-2">
                            {hit().desc}
                          </Text>
                        </View>
                      )}
                    </Each>
                  </If>
                </View>
              }
            >
              <Each of={NAV_ITEMS}>
                {(item) => {
                  const active = () => settingsSection() === item().id;
                  return (
                    <View>
                      <If when={Boolean(item().groupTitle)}>
                        <Text
                          class="px-3 pb-1 text-[10.5px] font-semibold tracking-wider text-muted-foreground"
                          style={{ paddingTop: item().id === "appearance" ? 2 : 12 }}
                        >
                          {item().groupTitle}
                        </Text>
                      </If>
                      <View
                        testID={`settings-nav-${item().id}`}
                        onPress={() => navigateSettings(item().id)}
                        role="button"
                        style={{ height: 34, cursor: "pointer" }}
                        class={
                          active()
                            ? "flex-row items-center gap-2.5 rounded-lg bg-card border border-border px-3 active:opacity-80"
                            : "flex-row items-center gap-2.5 rounded-lg border border-transparent px-3 hover:bg-accent active:opacity-80"
                        }
                      >
                        <Ico
                          icon={item().icon}
                          size={14}
                          class={active() ? SIP_ACCENT.text : "text-muted-foreground"}
                        />
                        <Text
                          class={
                            active()
                              ? "text-[13px] font-medium text-foreground"
                              : "text-[13px] font-medium text-muted-foreground"
                          }
                        >
                          {item().label}
                        </Text>
                      </View>
                    </View>
                  );
                }}
              </Each>
            </If>
          </Scroll>
        </View>

        {/* Right Scrollable Settings Content */}
        <Scroll class="flex-1 bg-background" contentClass="px-8 py-6 items-center">
          <View class="w-full gap-5" style={{ maxWidth: 760 }}>
            <If when={settingsSection() === "appearance"}>
              <SettingsAppearanceSection />
            </If>
            <If when={settingsSection() === "reading"}>
              <SettingsReadingSection />
            </If>
            <If when={settingsSection() === "feeds"}>
              <SettingsFeedsSection />
            </If>
            <If when={settingsSection() === "folders"}>
              <SettingsObsidianSection />
            </If>
            <If when={settingsSection() === "social"}>
              <SettingsSocialPanel />
            </If>
            <If when={settingsSection() === "books"}>
              <SettingsBooksSection />
            </If>
            <If when={settingsSection() === "ai"}>
              <SettingsAiPanel />
            </If>
            <If when={settingsSection() === "voice"}>
              <SettingsVoicePanel />
            </If>
            <If when={settingsSection() === "integrations"}>
              <SettingsIntegrationsPanel />
            </If>
            <If when={settingsSection() === "general"}>
              <SettingsGeneralSection />
            </If>
            <If when={settingsSection() === "about"}>
              <SettingsAboutSection />
            </If>
          </View>
        </Scroll>
      </View>
    </View>
  );
}
