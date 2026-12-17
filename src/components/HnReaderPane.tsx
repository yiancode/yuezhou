/**
 * [INPUT]: depends on nsh primitives (openUrl, signal, computed, effect, View, Text, Each, If), TextView/TextViewProps from "nsh/base", sipApi from ../api/client, appStore (notify, openPosterForQuote, patchArticleContentHtml, saveHighlight, sipSettings), articleImages (prepareDocumentImages, openDocumentImageLightbox), BilingualArticleBody, SipButton, SipArt, Icons, and formatRelativeTime
 * [OUTPUT]: exports HnReaderPane dual-core Hacker News reader (`原文正文` default tab with auto-fulltext, bilingual & image Lightbox support + `讨论速读` + `评论区 (N)`)
 * [POS]: Specialized reading stage mounted inside ArticleReader when active article's socialMeta.platform === "hn"
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { computed, effect, openUrl, signal, Text, View } from "nsh";
import { TextView, type TextViewProps } from "nsh/base";
import { sipApi } from "../api/client";
import {
  notify,
  openPosterForQuote,
  patchArticleContentHtml,
  saveHighlight,
  sipSettings,
} from "../store/appStore";
import type {
  BilingualDisplayMode,
  HighlightItem,
  HnComment,
  HnDiscussionBundle,
  RssArticle,
  SocialPostMeta,
} from "../types";
import { formatRelativeTime } from "../utils/format";
import { openDocumentImageLightbox, prepareDocumentImages } from "../utils/articleImages";
import { auxiliaryModelHealth } from "../utils/auxiliaryModelHealth";
import { resolveEnglishFontFamily, resolveEnglishFontSize } from "../utils/fonts";
import { SIP_ACCENT } from "../utils/tokens";
import { BilingualArticleBody } from "./BilingualArticleBody";
import {
  BookOpen,
  Check,
  ExternalLink,
  Feather,
  FileText,
  Highlighter,
  Ico,
  ImageIcon,
  Languages,
  MessageSquare,
  RefreshCw,
} from "./Icons";
import { SipArticleSkeleton, SipSpinner } from "./SipArt";
import { SipButton } from "./SipButton";
import { SipTooltip } from "./SipTooltip";

export type HnReaderTab = "original" | "summary" | "comments";

export interface HnReaderPaneProps {
  article: () => RssArticle;
  meta: () => SocialPostMeta;
  displayTitle: () => string;
  rawOriginalHtml: () => string;
  isForeignBody: () => boolean;
  bilingualMode: () => BilingualDisplayMode;
  bilingualMap: () => Record<string, string>;
  bilingualBusy: () => boolean;
  activeFontFamily: () => string;
  articleHighlights: () => HighlightItem[];
  highlightedDoc: () => ReturnType<typeof TextView.parseHtml> | null;
  editorialTextStyles: () => TextViewProps["styles"];
  articleContextMenu: () => TextViewProps["contextMenu"];
  onSelectionChange: TextViewProps["onSelectionChange"];
  onContextMenuSelect: TextViewProps["onContextMenuSelect"];
  onImagePress?: TextViewProps["onImagePress"];
}

function extractHnId(art: RssArticle, meta: SocialPostMeta): string {
  if (meta.hn?.hnId) return meta.hn.hnId;
  const idx = art.id.lastIndexOf(":hn:");
  if (idx >= 0) return art.id.slice(idx + 4);
  const m = (meta.hn?.commentsUrl || art.link || "").match(/id=(\d+)/);
  return m?.[1] || "";
}

export function HnReaderPane(props: HnReaderPaneProps) {
  const activeTab = signal<HnReaderTab>("original");
  const fulltextBusy = signal(false);
  const fulltextError = signal<string | null>(null);
  const discussionBusy = signal(false);
  const discussionError = signal<string | null>(null);
  const discussion = signal<HnDiscussionBundle | null>(null);
  const summaryGenerating = signal(false);
  const commentsTranslating = signal(false);
  const commentFilter = signal<"all" | "best">("all");
  const commentLang = signal<BilingualDisplayMode>(
    (sipSettings().bilingualDefaultMode as BilingualDisplayMode) || "bilingual"
  );
  const focusedAuthor = signal<string | null>(null);

  let fulltextReqId = 0;
  let discussionReqId = 0;
  let lastArtId = "";
  let autoTranslatedKey = "";

  async function fetchFulltextForArticle(art: RssArticle) {
    if (!art.link || !art.link.startsWith("http")) return;
    const req = ++fulltextReqId;
    fulltextBusy.set(true);
    fulltextError.set(null);
    try {
      const res = await sipApi.fetchArticleFulltext(art.link, art.id);
      if (req !== fulltextReqId) return;
      const html = (res?.contentHtml || "").trim();
      if (html.length > 0) {
        patchArticleContentHtml(art.id, html);
      } else {
        fulltextError.set("未能提取该链接正文，可直接在浏览器打开原文或查看 HN 讨论速读。");
      }
    } catch (e) {
      if (req !== fulltextReqId) return;
      fulltextError.set(`抓取原文失败：${String(e)}`);
    } finally {
      if (req === fulltextReqId) fulltextBusy.set(false);
    }
  }

  async function loadDiscussion(hnId: string, forceRefresh = false) {
    if (!hnId) return;
    const req = ++discussionReqId;
    discussionBusy.set(true);
    discussionError.set(null);
    try {
      const bundle = await sipApi.fetchHnDiscussion(hnId, forceRefresh);
      if (req !== discussionReqId) return;
      discussion.set(bundle);
    } catch (e) {
      if (req !== discussionReqId) return;
      discussionError.set(String(e));
    } finally {
      if (req === discussionReqId) discussionBusy.set(false);
    }
  }

  effect(() => {
    const art = props.article();
    const meta = props.meta();
    if (!art || art.id === lastArtId) return;
    lastArtId = art.id;
    autoTranslatedKey = "";
    activeTab.set("original");
    fulltextError.set(null);
    discussion.set(null);
    discussionError.set(null);
    commentFilter.set("all");
    focusedAuthor.set(null);
    commentLang.set((sipSettings().bilingualDefaultMode as BilingualDisplayMode) || "bilingual");

    const hnId = extractHnId(art, meta);
    const isSelf = Boolean(meta.hn?.isSelfPost);
    if (!isSelf && (!art.contentHtml || art.contentHtml.trim().length < 180)) {
      void fetchFulltextForArticle(art);
    } else {
      fulltextBusy.set(false);
    }
    if (hnId) {
      void loadDiscussion(hnId, false);
    }
  });

  const hnId = computed(() => extractHnId(props.article(), props.meta()));
  const commentsUrl = computed(
    () =>
      props.meta().hn?.commentsUrl ||
      (hnId() ? `https://news.ycombinator.com/item?id=${hnId()}` : props.article().link)
  );
  const domain = computed(
    () => props.meta().hn?.domain || props.meta().linkCard?.domain || ""
  );
  const summaryArticle = computed(() => discussion()?.article ?? null);
  const summaryReady = computed(() => {
    const a = summaryArticle();
    return Boolean(
      a &&
        (a.status === "generated" || a.status === "cached") &&
        (a.lead?.trim() || a.highlights?.length)
    );
  });
  const totalComments = computed(
    () => discussion()?.comments.length ?? props.meta().hn?.commentsCount ?? props.meta().replies ?? 0
  );
  const bestList = computed(() => discussion()?.bestComments ?? []);
  const bestIdSet = computed(() => new Set(bestList().map((b) => b.id)));
  const commentLimit = signal(50);
  const savingCommentId = signal<string | null>(null);
  const savedCommentIds = signal<Record<string, boolean>>({});
  effect(() => {
    void props.article().id;
    void commentFilter();
    commentLimit.set(50);
  });
  const visibleComments = computed<HnComment[]>(() => {
    const d = discussion();
    if (!d) return [];
    const list = commentFilter() === "best" && d.bestComments.length > 0 ? d.bestComments : d.comments;
    const focus = focusedAuthor();
    if (!focus) return list;
    const match = list.filter((c) => c.author.toLowerCase() === focus.toLowerCase());
    const rest = list.filter((c) => c.author.toLowerCase() !== focus.toLowerCase());
    return [...match, ...rest];
  });
  const pagedComments = computed<HnComment[]>(() => visibleComments().slice(0, commentLimit()));
  const remainingComments = computed(() => Math.max(0, visibleComments().length - commentLimit()));
  const hasUntranslatedComments = computed(() => {
    const d = discussion();
    if (!d || d.comments.length === 0) return false;
    return d.comments.some((c) => !d.translations[c.id]?.textZh?.trim());
  });

  async function handleGenerateSummary(force = false) {
    const id = hnId();
    if (!id || summaryGenerating()) return;
    summaryGenerating.set(true);
    try {
      const bundle = await sipApi.generateHnDiscussion(id, force);
      auxiliaryModelHealth.reportSuccess("hnSummary");
      discussion.set(bundle);
      notify("已生成中文讨论速读");
    } catch (e) {
      auxiliaryModelHealth.reportFailure("hnSummary", e);
      notify(String(e), "error");
    } finally {
      summaryGenerating.set(false);
    }
  }

  async function handleTranslateComments(force = false, silent = false) {
    const id = hnId();
    if (!id || commentsTranslating()) return;
    commentsTranslating.set(true);
    try {
      const bundle = await sipApi.translateHnComments(id, force);
      auxiliaryModelHealth.reportSuccess("hnSummary");
      if (hnId() === id) {
        discussion.set(bundle);
      }
      if (!silent) {
        notify("已完成评论中文翻译");
      }
    } catch (e) {
      auxiliaryModelHealth.reportFailure("hnSummary", e);
      if (!silent) {
        notify(`翻译失败：${String(e)}`, "error");
      }
    } finally {
      commentsTranslating.set(false);
    }
  }

  // Auto-translate HN comments whenever the user opens 评论区 in 双语 or 中文 mode!
  effect(() => {
    if (activeTab() !== "comments") return;
    if (commentLang() === "orig") return;
    const d = discussion();
    const id = hnId();
    if (!d || !id || d.comments.length === 0 || !hasUntranslatedComments() || commentsTranslating()) {
      return;
    }
    const attemptKey = `${id}:${d.comments.length}`;
    if (autoTranslatedKey === attemptKey) return;
    autoTranslatedKey = attemptKey;
    void handleTranslateComments(false, true);
  });

  function jumpToAuthorComment(author: string) {
    focusedAuthor.set(author);
    commentFilter.set("all");
    activeTab.set("comments");
  }

  function hasValidBody() {
    const html = props.article().contentHtml?.trim() || "";
    return html.length >= 40;
  }

  return (
    <View testID="hn-reader-pane" class="gap-4">
      {/* Segmented 3-Tab Switcher + Compact Refresh Button (Default: 原文正文) */}
      <View class="flex-row items-center gap-2">
        <View class="flex-1 flex-row items-center gap-1.5 rounded-xl bg-muted p-1">
          <View
            testID="hn-tab-original"
            role="button"
            style={{ cursor: "pointer", flex: 1 }}
            onPress={() => activeTab.set("original")}
            class={
              activeTab() === "original"
                ? "flex-row items-center justify-center gap-1.5 rounded-lg bg-card border border-border px-3 py-1.5"
                : "flex-row items-center justify-center gap-1.5 rounded-lg border border-transparent px-3 py-1.5 hover:bg-black/[0.04] dark:hover:bg-white/[0.05] active:opacity-75"
          }
        >
          <Ico
            icon={FileText}
            size={13}
            class={activeTab() === "original" ? SIP_ACCENT.icon : "text-muted-foreground"}
          />
          <Text
            class={
              activeTab() === "original"
                ? "text-[12.5px] font-semibold text-foreground"
                : "text-[12.5px] text-muted-foreground"
            }
          >
            原文正文
          </Text>
        </View>

        <View
          testID="hn-tab-summary"
          role="button"
          style={{ cursor: "pointer", flex: 1 }}
          onPress={() => activeTab.set("summary")}
          class={
            activeTab() === "summary"
              ? "flex-row items-center justify-center gap-1.5 rounded-lg bg-card border border-border px-3 py-1.5"
              : "flex-row items-center justify-center gap-1.5 rounded-lg border border-transparent px-3 py-1.5 hover:bg-black/[0.04] dark:hover:bg-white/[0.05] active:opacity-75"
          }
        >
          <Ico
            icon={BookOpen}
            size={13}
            class={activeTab() === "summary" ? SIP_ACCENT.icon : "text-muted-foreground"}
          />
          <Text
            class={
              activeTab() === "summary"
                ? "text-[12.5px] font-semibold text-foreground"
                : "text-[12.5px] text-muted-foreground"
            }
          >
            讨论速读
          </Text>
          <If when={summaryReady() || props.meta().hn?.articleReady}>
            <View class="rounded bg-[#FFF3EB] dark:bg-[#2F2117] px-1.5 py-0.5">
              <Text class="text-[9.5px] font-medium text-[#C85A17] dark:text-[#FFA266]">
                已就绪
              </Text>
            </View>
          </If>
        </View>

        <View
          testID="hn-tab-comments"
          role="button"
          style={{ cursor: "pointer", flex: 1 }}
          onPress={() => activeTab.set("comments")}
          class={
            activeTab() === "comments"
              ? "flex-row items-center justify-center gap-1.5 rounded-lg bg-card border border-border px-3 py-1.5"
              : "flex-row items-center justify-center gap-1.5 rounded-lg border border-transparent px-3 py-1.5 hover:bg-black/[0.04] dark:hover:bg-white/[0.05] active:opacity-75"
          }
          >
            <Ico
              icon={MessageSquare}
              size={13}
              class={activeTab() === "comments" ? SIP_ACCENT.icon : "text-muted-foreground"}
            />
            <Text
              class={
                activeTab() === "comments"
                  ? "text-[12.5px] font-semibold text-foreground"
                  : "text-[12.5px] text-muted-foreground"
              }
            >
              {`评论区 (${totalComments()})`}
            </Text>
          </View>
        </View>

        <View
          testID="hn-refresh-discussion-btn"
          role="button"
          tooltip={<SipTooltip label="刷新讨论与评论" placement="top" />}
          style={{
            cursor: discussionBusy() ? "default" : "pointer",
            width: 32,
            height: 32,
            flexShrink: 0,
          }}
          onPress={() => {
            if (!discussionBusy()) void loadDiscussion(hnId(), true);
          }}
          class="items-center justify-center rounded-xl border border-border bg-card hover:bg-accent active:opacity-75"
        >
          <If
            when={discussionBusy()}
            else={<Ico icon={RefreshCw} size={13} class="text-muted-foreground" />}
          >
            <SipSpinner size={13} color={SIP_ACCENT.mark} />
          </If>
        </View>
      </View>

      {/* TAB 1: 原文正文 (Default) */}
      <If when={activeTab() === "original"}>
        <View class="gap-4">
          <If when={summaryReady()}>
            <View
              role="button"
              style={{ cursor: "pointer" }}
              onPress={() => activeTab.set("summary")}
              class="rounded-xl border border-border bg-[#FAF7F2] dark:bg-[#1B1915] px-3.5 py-2.5 flex-row items-center justify-between gap-3 hover:bg-[#F4EFE6] dark:hover:bg-[#23201B] active:opacity-80"
            >
              <View class="flex-row items-center gap-2 flex-1 min-w-0">
                <Ico icon={BookOpen} size={13} class={SIP_ACCENT.icon} />
                <Text class="line-clamp-1 text-[12px] text-foreground flex-1 min-w-0">
                  {`讨论速读已就绪：${summaryArticle()?.lead || "查看社区核心观点与分歧"}`}
                </Text>
              </View>
              <Text class={`text-[11.5px] font-medium ${SIP_ACCENT.text}`} style={{ flexShrink: 0 }}>
                查看速读 →
              </Text>
            </View>
          </If>

          <If
            when={fulltextBusy() && !hasValidBody()}
            else={
              <If
                when={hasValidBody()}
                else={
                  <View class="rounded-2xl border border-border bg-card p-5 gap-3">
                    <Text class="text-[14px] font-semibold text-foreground">
                      {fulltextError() ? "正文自动提取受限" : "等待抓取原文正文"}
                    </Text>
                    <Text class="text-[12.5px] leading-[20px] text-muted-foreground">
                      {fulltextError() ||
                        props.article().summary ||
                        "该目标站点可能启用了反爬验证或为 PDF/交互式页面，可直接打开浏览器阅读或先看 HN 社区讨论速读。"}
                    </Text>
                    <View class="flex-row items-center flex-wrap gap-2 pt-1">
                      <SipButton
                        size="sm"
                        variant="primary"
                        icon={ExternalLink}
                        label="在浏览器打开原文"
                        onPress={() => void openUrl(props.article().link)}
                      />
                      <SipButton
                        size="sm"
                        variant="secondary"
                        icon={RefreshCw}
                        label="重试抓取"
                        loadingLabel="抓取中…"
                        loading={() => fulltextBusy()}
                        onPress={() => void fetchFulltextForArticle(props.article())}
                      />
                      <SipButton
                        size="sm"
                        variant="accent"
                        icon={BookOpen}
                        label="先看讨论速读"
                        onPress={() => activeTab.set("summary")}
                      />
                    </View>
                  </View>
                }
              >
                <If
                  when={props.isForeignBody() && props.bilingualMode() !== "orig"}
                  else={
                    <TextView
                      document={props.highlightedDoc()}
                      selectable
                      links="open"
                      contextMenu={props.articleContextMenu()}
                      onSelectionChange={props.onSelectionChange}
                      onContextMenuSelect={props.onContextMenuSelect}
                      onImagePress={props.onImagePress}
                      styles={props.editorialTextStyles()}
                      class="text-foreground"
                    />
                  }
                >
                  <BilingualArticleBody
                    rawHtml={props.rawOriginalHtml}
                    baseUrl={() => props.article().link}
                    translations={props.bilingualMap}
                    mode={props.bilingualMode}
                    order={() => sipSettings().bilingualOrder ?? "orig-first"}
                    style={() => sipSettings().bilingualStyle ?? "subtle"}
                    busy={props.bilingualBusy}
                    fontFamily={props.activeFontFamily}
                    fontSize={() => sipSettings().fontSize}
                    lineHeight={() => sipSettings().lineHeight}
                    highlights={props.articleHighlights}
                    textStyles={props.editorialTextStyles}
                    contextMenu={props.articleContextMenu}
                    onSelectionChange={props.onSelectionChange}
                    onContextMenuSelect={props.onContextMenuSelect}
                  />
                </If>
              </If>
            }
          >
            <View class="gap-2">
              <View class="flex-row items-center gap-2">
                <SipSpinner size={13} color={SIP_ACCENT.mark} />
                <Text class="text-[12px] text-muted-foreground">
                  正在抓取并解析原文正文…
                </Text>
              </View>
              <SipArticleSkeleton />
            </View>
          </If>
        </View>
      </If>

      {/* TAB 2: 讨论速读 */}
      <If when={activeTab() === "summary"}>
        <View class="gap-5">
          <If
            when={discussionBusy() && !discussion()}
            else={
              <If
                when={summaryReady()}
                else={
                  <View class="rounded-2xl border border-border bg-card p-6 gap-3.5">
                    <Text class="text-[15px] font-semibold text-foreground">
                      暂无云端讨论速读
                    </Text>
                    <Text class="text-[13px] leading-[21px] text-muted-foreground">
                      {discussionError()
                        ? `拉取讨论失败：${discussionError()}`
                        : totalComments() > 0
                          ? `已获取 ${totalComments()} 条评论，你可以用已配置的 AI 立即整理一份结构化中文讨论速读。`
                          : "该帖子暂时还没有可用评论，可以打开评论区刷新或前往 HN 原讨论。"}
                    </Text>
                    <View class="flex-row items-center flex-wrap gap-2 pt-1">
                      <If when={totalComments() > 0}>
                        <SipButton
                          size="sm"
                          variant="primary"
                          icon={Feather}
                          label="用 AI 生成中文讨论速读"
                          loadingLabel="AI 整理中…"
                          loading={() => summaryGenerating()}
                          onPress={() => void handleGenerateSummary(false)}
                        />
                      </If>
                      <SipButton
                        size="sm"
                        variant="secondary"
                        icon={MessageSquare}
                        label={`直接看评论区 (${totalComments()})`}
                        onPress={() => activeTab.set("comments")}
                      />
                    </View>
                  </View>
                }
              >
                {(() => {
                  const a = summaryArticle()!;
                  return (
                    <View class="gap-5">
                      <If when={Boolean(a.lead)}>
                        <View class="rounded-2xl border border-[#E8E2D6] dark:border-[#2C2923] bg-[#FAF7F2] dark:bg-[#1A1815] p-4 gap-1.5">
                          <Text class={`text-[11px] font-semibold tracking-wide ${SIP_ACCENT.text}`}>
                            核心导语
                          </Text>
                          <Text
                            class="text-[15px] leading-[25px] text-foreground"
                            style={{ fontFamily: props.activeFontFamily() }}
                          >
                            {a.lead}
                          </Text>
                        </View>
                      </If>

                      <If when={(a.highlights?.length ?? 0) > 0}>
                        <View class="rounded-2xl border border-border bg-card p-4 gap-2.5">
                          <Text class="text-[12.5px] font-semibold text-foreground">
                            讨论要点
                          </Text>
                          <View class="gap-2">
                            <Each of={a.highlights}>
                              {(item) => (
                                <View class="flex-row items-start gap-2">
                                  <Text class={`text-[13px] font-bold ${SIP_ACCENT.text}`}>•</Text>
                                  <Text class="flex-1 text-[13.5px] leading-[22px] text-foreground">
                                    {item()}
                                  </Text>
                                </View>
                              )}
                            </Each>
                          </View>
                        </View>
                      </If>

                      <If when={(a.sections?.length ?? 0) > 0}>
                        <View class="gap-3.5">
                          <Each of={a.sections}>
                            {(sec) => (
                              <View class="rounded-2xl border border-border bg-card p-4 gap-1.5">
                                <Text class="text-[14px] font-semibold text-foreground">
                                  {sec().heading}
                                </Text>
                                <Text class="text-[13.5px] leading-[23px] text-foreground/90">
                                  {sec().body}
                                </Text>
                              </View>
                            )}
                          </Each>
                        </View>
                      </If>

                      <If when={(a.disagreements?.length ?? 0) > 0}>
                        <View class="rounded-2xl border border-[#EFE2D2] dark:border-[#34291E] bg-[#FDF8F2] dark:bg-[#1E1914] p-4 gap-2">
                          <Text class="text-[12.5px] font-semibold text-foreground">
                            主要分歧与争议
                          </Text>
                          <Each of={a.disagreements}>
                            {(d) => (
                              <View class="flex-row items-start gap-2">
                                <Text class="text-[12.5px] text-[#C85A17] dark:text-[#FFA266]">◆</Text>
                                <Text class="flex-1 text-[13px] leading-[21px] text-foreground/90">
                                  {d()}
                                </Text>
                              </View>
                            )}
                          </Each>
                        </View>
                      </If>

                      <If when={(a.commentQuotes?.length ?? 0) > 0}>
                        <View class="gap-2.5">
                          <Text class="text-[12.5px] font-semibold text-foreground">
                            精选评论观点（点击定位原评论）
                          </Text>
                          <Each of={a.commentQuotes}>
                            {(q) => (
                              <View
                                role="button"
                                style={{ cursor: "pointer" }}
                                onPress={() => jumpToAuthorComment(q().author)}
                                class="rounded-2xl border border-border bg-secondary hover:bg-accent active:opacity-80 p-3.5 gap-1.5"
                              >
                                <View class="flex-row items-center justify-between gap-2">
                                  <Text class="text-[12px] font-semibold text-foreground">
                                    {`@${q().author} · ${q().point}`}
                                  </Text>
                                  <Text class={`text-[11px] ${SIP_ACCENT.text}`}>定位评论 →</Text>
                                </View>
                                <Text class="text-[13px] leading-[21px] text-muted-foreground">
                                  {`“${q().quote}”`}
                                </Text>
                              </View>
                            )}
                          </Each>
                        </View>
                      </If>

                      <If when={(a.takeaways?.length ?? 0) > 0}>
                        <View class="rounded-2xl border border-border bg-card p-4 gap-2">
                          <Text class="text-[12.5px] font-semibold text-foreground">
                            启发与结论
                          </Text>
                          <Each of={a.takeaways}>
                            {(tk) => (
                              <View class="flex-row items-start gap-2">
                                <Text class="text-[12px] text-emerald-600 dark:text-emerald-400">✓</Text>
                                <Text class="flex-1 text-[13px] leading-[21px] text-foreground">
                                  {tk()}
                                </Text>
                              </View>
                            )}
                          </Each>
                        </View>
                      </If>

                      <View class="flex-row items-center justify-between gap-3 pt-1">
                        <Text class="text-[11px] text-muted-foreground">
                          {`基于 ${a.sourceCommentCount || totalComments()} 条评论 · ${a.model || "AI"}`}
                        </Text>
                        <SipButton
                          size="xs"
                          variant="secondary"
                          icon={Feather}
                          label="用 AI 重新总结"
                          loadingLabel="总结中…"
                          loading={() => summaryGenerating()}
                          onPress={() => void handleGenerateSummary(true)}
                        />
                      </View>
                    </View>
                  );
                })()}
              </If>
            }
          >
            <SipArticleSkeleton />
          </If>
        </View>
      </If>

      {/* TAB 3: 评论区 (N) */}
      <If when={activeTab() === "comments"}>
        <View class="gap-4">
          <View class="flex-row items-center justify-between flex-wrap gap-2">
            <View class="flex-row items-center gap-1.5">
              <View
                role="button"
                style={{ cursor: "pointer" }}
                onPress={() => commentFilter.set("all")}
                class={
                  commentFilter() === "all"
                    ? "rounded-lg bg-card border border-border px-2.5 py-1"
                    : "rounded-lg border border-transparent px-2.5 py-1 hover:bg-accent"
                }
              >
                <Text class={commentFilter() === "all" ? "text-[11.5px] font-medium text-foreground" : "text-[11.5px] text-muted-foreground"}>
                  {`全部评论 (${discussion()?.comments.length ?? 0})`}
                </Text>
              </View>
              <If when={bestList().length > 0}>
                <View
                  role="button"
                  style={{ cursor: "pointer" }}
                  onPress={() => commentFilter.set("best")}
                  class={
                    commentFilter() === "best"
                      ? "rounded-lg bg-card border border-border px-2.5 py-1"
                      : "rounded-lg border border-transparent px-2.5 py-1 hover:bg-accent"
                  }
                >
                  <Text class={commentFilter() === "best" ? "text-[11.5px] font-medium text-foreground" : "text-[11.5px] text-muted-foreground"}>
                    {`最佳评论 (${bestList().length})`}
                  </Text>
                </View>
              </If>
            </View>

            <View class="flex-row items-center gap-1.5">
              <Each of={[{ id: "bilingual", label: "双语" }, { id: "zh", label: "中文" }, { id: "orig", label: "原文" }] as const}>
                {(m) => (
                  <View
                    role="button"
                    style={{ cursor: "pointer" }}
                    onPress={() => commentLang.set(m().id)}
                    class={
                      commentLang() === m().id
                        ? "rounded-md bg-card border border-border px-2 py-0.5"
                        : "rounded-md border border-transparent px-2 py-0.5 hover:bg-accent"
                    }
                  >
                    <Text class={commentLang() === m().id ? "text-[11px] font-medium text-foreground" : "text-[11px] text-muted-foreground"}>
                      {m().label}
                    </Text>
                  </View>
                )}
              </Each>
              <If
                when={commentsTranslating()}
                else={
                  <SipButton
                    size="xs"
                    variant={hasUntranslatedComments() ? "accent" : "ghost"}
                    icon={hasUntranslatedComments() ? Languages : RefreshCw}
                    label={hasUntranslatedComments() ? "翻译评论" : "重译"}
                    onPress={() => void handleTranslateComments(!hasUntranslatedComments(), false)}
                  />
                }
              >
                <View class="flex-row items-center gap-1.5 px-2 py-0.5">
                  <SipSpinner size={11} color={SIP_ACCENT.mark} />
                  <Text class="text-[11px] text-muted-foreground">正在翻译评论…</Text>
                </View>
              </If>
            </View>
          </View>

          <If when={Boolean(focusedAuthor())}>
            <View class="flex-row items-center justify-between rounded-xl border border-border bg-muted px-3 py-1.5">
              <Text class="text-[11.5px] text-foreground">
                {`已优先置顶 @${focusedAuthor()} 的评论`}
              </Text>
              <View
                role="button"
                style={{ cursor: "pointer" }}
                onPress={() => focusedAuthor.set(null)}
                class="px-1.5 py-0.5 rounded hover:bg-card"
              >
                <Text class="text-[11px] text-muted-foreground">恢复排序</Text>
              </View>
            </View>
          </If>

          <If
            when={discussionBusy() && !discussion()}
            else={
              <If
                when={visibleComments().length > 0}
                else={
                  <View class="rounded-2xl border border-border bg-card p-5 gap-3">
                    <Text class="text-[13.5px] font-medium text-foreground">
                      暂无缓存评论
                    </Text>
                    <Text class="text-[12.5px] text-muted-foreground">
                      {discussionError() || "这条帖子暂时还没有收到评论，或者仍在等待 HN 同步。"}
                    </Text>
                    <View class="flex-row items-center gap-2">
                      <SipButton
                        size="sm"
                        variant="secondary"
                        icon={RefreshCw}
                        label="刷新评论"
                        loadingLabel="刷新中…"
                        loading={() => discussionBusy()}
                        onPress={() => void loadDiscussion(hnId(), true)}
                      />
                      <SipButton
                        size="sm"
                        variant="secondary"
                        icon={ExternalLink}
                        label="前往 HN 查看"
                        onPress={() => void openUrl(commentsUrl())}
                      />
                    </View>
                  </View>
                }
              >
                <View class="gap-3">
                  <Each of={pagedComments()}>
                    {(c) => {
                      const isBest = () => bestIdSet().has(c().id);
                      const isFocused = () =>
                        Boolean(focusedAuthor()) &&
                        c().author.toLowerCase() === focusedAuthor()!.toLowerCase();
                      const zh = () => discussion()?.translations[c().id]?.textZh?.trim() || "";
                      const showZh = () => Boolean(zh()) && commentLang() !== "orig";
                      const showOrig = () => commentLang() !== "zh" || !zh();
                      const publishedMs = () => {
                        const raw = c().publishedAt;
                        const p = raw ? Date.parse(raw) : NaN;
                        return Number.isFinite(p) ? p : 0;
                      };
                      const origPrepared = computed(() =>
                        prepareDocumentImages(
                          TextView.parseHtml(c().textHtml || `<p>${c().textPlain}</p>`),
                          { baseUrl: c().url || commentsUrl() }
                        )
                      );
                      return (
                        <View
                          class={
                            isFocused()
                              ? "rounded-2xl border border-sip-dot/50 bg-accent/65 p-4 gap-2.5"
                              : "rounded-2xl border border-border bg-card p-4 gap-2.5"
                          }
                        >
                          <View class="flex-row items-center justify-between gap-2">
                            <View class="flex-row items-center gap-2 flex-1 min-w-0">
                              <Text class="text-[12.5px] font-semibold text-foreground">
                                {c().author}
                              </Text>
                              <If when={isBest()}>
                                <View class="rounded bg-sip-dot/12 px-1.5 py-0.5">
                                  <Text class={`text-[10px] font-medium ${SIP_ACCENT.text}`}>
                                    精选观点
                                  </Text>
                                </View>
                              </If>
                              <If when={publishedMs() > 0}>
                                <Text class="text-[11px] text-muted-foreground">
                                  {formatRelativeTime(publishedMs())}
                                </Text>
                              </If>
                            </View>
                            <View class="flex-row items-center gap-1" style={{ flexShrink: 0 }}>
                              <View
                                role="button"
                                style={{ cursor: savingCommentId() === c().id ? "default" : "pointer" }}
                                onPress={async () => {
                                  if (savingCommentId() === c().id) return;
                                  savingCommentId.set(c().id);
                                  try {
                                    const saved = await saveHighlight(
                                      {
                                        sourceKind: "article",
                                        sourceId: props.article().id,
                                        sourceTitle: props.displayTitle(),
                                        sourceAuthor: `HN @${c().author}`,
                                        sourceUrl: c().url || commentsUrl(),
                                        quoteOrig: c().textPlain,
                                        quoteZh: zh(),
                                        note: "",
                                        color: "amber",
                                        positionOrder: 0,
                                      },
                                      "已收藏该评论为金句"
                                    );
                                    if (saved) {
                                      savedCommentIds.update((m) => ({ ...m, [c().id]: true }));
                                    }
                                  } finally {
                                    if (savingCommentId() === c().id) savingCommentId.set(null);
                                  }
                                }}
                                class="rounded-md px-2 py-0.5 flex-row items-center gap-1 hover:bg-accent active:opacity-75"
                              >
                                <If
                                  when={savingCommentId() === c().id}
                                  else={
                                    <Ico
                                      icon={savedCommentIds()[c().id] ? Check : Highlighter}
                                      size={11}
                                      class={savedCommentIds()[c().id] ? SIP_ACCENT.icon : "text-muted-foreground"}
                                    />
                                  }
                                >
                                  <SipSpinner size={10} color={SIP_ACCENT.mark} />
                                </If>
                                <Text
                                  class={
                                    savedCommentIds()[c().id]
                                      ? `text-[11px] font-medium ${SIP_ACCENT.text}`
                                      : "text-[11px] text-muted-foreground"
                                  }
                                >
                                  {savingCommentId() === c().id
                                    ? "收藏中…"
                                    : savedCommentIds()[c().id]
                                      ? "已收金句"
                                      : "收金句"}
                                </Text>
                              </View>
                              <View
                                role="button"
                                style={{ cursor: "pointer" }}
                                onPress={() =>
                                  openPosterForQuote({
                                    quoteOrig: c().textPlain,
                                    quoteZh: zh(),
                                    showTitle: `Hacker News · @${c().author}`,
                                    episodeTitle: props.displayTitle(),
                                    timeLabel: domain(),
                                    shareUrl: c().url || commentsUrl(),
                                  })
                                }
                                class="rounded-md px-2 py-0.5 flex-row items-center gap-1 hover:bg-accent active:opacity-75"
                              >
                                <Ico icon={ImageIcon} size={11} class="text-muted-foreground" />
                                <Text class="text-[11px] text-muted-foreground">做海报</Text>
                              </View>
                            </View>
                          </View>

                          <If when={showZh()}>
                            <Text
                              class="text-[14px] leading-[23px] text-foreground"
                              style={{ fontFamily: props.activeFontFamily() }}
                            >
                              {zh()}
                            </Text>
                          </If>

                          <If when={showOrig()}>
                            <View class={showZh() ? "pt-1.5 border-t border-border/60" : ""}>
                              <TextView
                                document={origPrepared().doc}
                                selectable
                                links="open"
                                contextMenu={props.articleContextMenu()}
                                onSelectionChange={props.onSelectionChange}
                                onContextMenuSelect={props.onContextMenuSelect}
                                onImagePress={({ image }) =>
                                  openDocumentImageLightbox(
                                    origPrepared().images,
                                    image.src,
                                    c().url || commentsUrl()
                                  )
                                }
                                styles={{
                                  root: {
                                    fontFamily: resolveEnglishFontFamily(
                                      sipSettings().englishFontFamily,
                                      sipSettings().fontFamily
                                    ),
                                    fontSize: resolveEnglishFontSize(
                                      showZh()
                                        ? Math.max(12.5, sipSettings().fontSize - 2.5)
                                        : Math.max(13.5, sipSettings().fontSize - 1.5),
                                      sipSettings().englishFontSizeOffset,
                                      11,
                                      32
                                    ),
                                    lineHeight: Math.round(
                                      resolveEnglishFontSize(
                                        showZh()
                                          ? Math.max(12.5, sipSettings().fontSize - 2.5)
                                          : Math.max(13.5, sipSettings().fontSize - 1.5),
                                        sipSettings().englishFontSizeOffset,
                                        11,
                                        32
                                      ) * 1.65
                                    ),
                                  },
                                }}
                                class={showZh() ? "text-muted-foreground" : "text-foreground"}
                              />
                            </View>
                          </If>
                        </View>
                      );
                    }}
                  </Each>
                  <If when={remainingComments() > 0}>
                    <View class="pt-1 items-center">
                      <SipButton
                        size="sm"
                        variant="secondary"
                        label={() => `显示更多评论（剩余 ${remainingComments()} 条）`}
                        onPress={() => commentLimit.update((n) => n + 50)}
                      />
                    </View>
                  </If>
                </View>
              </If>
            }
          >
            <SipArticleSkeleton />
          </If>

          <View class="pt-2 items-center">
            <SipButton
              size="sm"
              variant="secondary"
              icon={ExternalLink}
              label="在 Hacker News 查看完整讨论"
              onPress={() => void openUrl(commentsUrl())}
            />
          </View>
        </View>
      </If>
    </View>
  );
}
