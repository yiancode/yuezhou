/**
 * [INPUT]: study 定义单集时间和章节。 (pure domain types matching ext/sip-native JSON serialization)
 * [OUTPUT]: previousTranscript 表示可交换的上一版标识。showRates 与 readRate 分开记录倍速。useCohere 是 Sip 独有的转写偏好。包含 SidebarSortMode/sidebarExpandedFolders、SocialVideoMeta/SocialLinkCard/HnMeta/HnDiscussionBundle/BilingualDisplayMode/BilingualOrder/BilingualStyle/autoBilingual、PersonalFeed 入库时间与内容活跃度字段（createdAt/articleCount/latestPublishedTs）、本地文件夹预览、多目录导入、单书同步策略、海报预览（含离线回退 `PosterResult.fallbackFont`）与偏好、漫步来源标记。exports TypeScript interfaces for RSS, HN, SubCast Media, Transcripts, AI, Highlights, Posters, Vocab, Discovery, Tasks, and Settings
 * [POS]: Shared type contract between src/api/client.ts, src/store/appStore.ts, and all UI components
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */

export type BilingualDisplayMode = "bilingual" | "zh" | "orig";
export type BilingualOrder = "orig-first" | "zh-first";
export type BilingualStyle = "subtle" | "tint" | "paper" | "blur";
export type BilingualTranslateStyle = "standard" | "precision";
export type EnglishLevel =
  | "off"
  | "vocab_only"
  | "gaokao"
  | "cet4"
  | "cet6"
  | "kaoyan"
  | "toefl_ielts"
  | "gre";

export interface ScannedWordItem {
  surface: string;
  lemma: string;
  kind: "vocab" | "difficult";
  ipa: string;
  meaning: string;
  tagLabel: string;
  rank: number;
}

export interface SentenceAnalysisChunk {
  text: string;
  role: string;
  clause?: string;
  isTrunk?: boolean;
  note?: string;
}

export interface SentenceAnalysisObstacle {
  span: string;
  kind: string;
  explanation: string;
  restore?: string;
}

export interface SentenceAnalysisResult {
  sentence: string;
  translation: string;
  trunk: string;
  trunkZh: string;
  chunks: SentenceAnalysisChunk[];
  obstacles: SentenceAnalysisObstacle[];
  summary: string;
  engineLabel?: string;
  cached?: boolean;
}

export interface WordMemoryTip {
  kind: string;
  content: string;
}

export interface WordMemoryTipsResult {
  word: string;
  cefr: string;
  contextMeaning: string;
  tips: WordMemoryTip[];
  engineLabel?: string;
  cached?: boolean;
}
export type SipThemeId = "frost-amber" | "pure-ink" | "cloud-indigo" | "bone-seal" | "celadon-rain";
export type SipColorMode = "system" | "light" | "dark";
export type SidebarSortMode = "manual" | "unread" | "name" | "recent";

export interface QiaomuSource {
  id: string;
  name: string;
  originalName?: string;
  customName?: string;
  groupName?: string;
  category: string;
  siteUrl?: string | null;
  enabled: boolean;
  subscribed?: boolean;
  divider: string;
}

export interface PersonalFeed {
  id: string;
  title: string;
  url: string;
  groupName: string;
  siteUrl?: string | null;
  updatedAt: number;
  lastError?: string | null;
  unreadCount: number;
  feedKind?: "rss" | "social";
  platform?: string;
  handle?: string;
  avatarUrl?: string | null;
  createdAt?: number;
  articleCount?: number;
  latestPublishedTs?: number;
}

export interface SocialVideoMeta {
  url: string;
  poster?: string | null;
  durationSec?: number | null;
  durationMs?: number | null;
  width?: number | null;
  height?: number | null;
  isGif?: boolean;
}

export interface SocialQuotedPost {
  author: string;
  handle: string;
  text: string;
  url?: string | null;
  images: string[];
  video?: SocialVideoMeta | null;
  truncated?: boolean;
}

export interface SocialLinkCard {
  url: string;
  title: string;
  description: string;
  thumb?: string | null;
  domain: string;
}

export interface SocialPlatformSpec {
  id: string;
  name: string;
  shortLabel: string;
  authKind: "webkit_login" | "public" | "rsshub" | string;
  loginUrl?: string | null;
  placeholder: string;
  connected: boolean;
  accountMask: string;
  supportsSearch: boolean;
}

export type HnTopicId =
  | "frontpage"
  | "rising"
  | "productRadar"
  | "active"
  | "show"
  | "launches"
  | "claude"
  | "gpt"
  | "skill";

export interface HnMeta {
  hnId: string;
  commentsUrl: string;
  domain: string;
  topicId: string;
  topicLabel: string;
  articleReady: boolean;
  commentsCount: number;
  bestCount: number;
  reason?: string | null;
  sourceMode: "cloud" | "local" | string;
  isSelfPost: boolean;
}

export interface HnStory {
  id: string;
  hnId?: string | null;
  title: string;
  titleZh?: string;
  summaryZh?: string;
  url: string;
  commentsUrl: string;
  domain: string;
  author: string;
  points?: number | null;
  comments?: number | null;
  publishedAt?: string | null;
  publishedTs: number;
  topicId: string;
  topicLabel: string;
  storyText?: string;
  reason?: string | null;
}

export interface HnComment {
  id: string;
  author: string;
  textHtml: string;
  textPlain: string;
  url: string;
  publishedAt?: string | null;
}

export interface HnBestComment extends HnComment {
  score: number;
}

export interface HnCommentTranslation {
  id: string;
  textZh: string;
  status: string;
  model?: string | null;
}

export interface HnDiscussionQuote {
  author: string;
  point: string;
  quote: string;
}

export interface HnDiscussionSection {
  heading: string;
  body: string;
}

export interface HnDiscussionArticle {
  storyId: string;
  status: "generated" | "cached" | "fallback" | "disabled" | "error" | string;
  title: string;
  lead: string;
  sections: HnDiscussionSection[];
  highlights: string[];
  commentQuotes: HnDiscussionQuote[];
  disagreements: string[];
  takeaways: string[];
  sourceCommentCount: number;
  model: string;
  updatedAt: string;
  signature: string;
  error?: string | null;
}

export interface HnDiscussionBundle {
  hnId: string;
  story: HnStory;
  comments: HnComment[];
  translations: Record<string, HnCommentTranslation>;
  bestComments: HnBestComment[];
  article: HnDiscussionArticle | null;
  commentsStatus: string;
  sourceMode: "cloud" | "local" | string;
  fetchedAt: number;
}

export interface SocialPostMeta {
  platform: "x" | "weibo" | "bluesky" | "jike" | "mastodon" | "rsshub" | "hn" | string;
  author: string;
  handle: string;
  avatar?: string | null;
  images: string[];
  video?: SocialVideoMeta | null;
  quoted?: SocialQuotedPost | null;
  linkCard?: SocialLinkCard | null;
  links?: SocialLinkCard[];
  repostBy?: string | null;
  likes: number;
  reposts: number;
  replies: number;
  isRepost: boolean;
  truncated?: boolean;
  longtextChecked?: boolean;
  hn?: HnMeta | null;
}

export interface SocialSearchPerson {
  id: string;
  platform: "x" | "weibo" | "bluesky" | "jike" | "rsshub" | string;
  name: string;
  handle: string;
  bio: string;
  avatar?: string | null;
  followers?: string | null;
  inputUrl: string;
  category: string;
  curated: boolean;
  subscribed: boolean;
}

export interface SocialFollowingResult {
  loggedIn: boolean;
  authExpired?: boolean;
  accountName?: string | null;
  accountAvatar?: string | null;
  users: SocialSearchPerson[];
  topics: SocialSearchPerson[];
  totalUsers: number;
  totalTopics: number;
  hasMoreUsers?: boolean;
  hasMoreTopics?: boolean;
}

export type JikeFollowingResult = SocialFollowingResult;
export type WeiboFollowingResult = SocialFollowingResult;
export type ZhihuFollowingResult = SocialFollowingResult;

/** Platforms with an in-app WebKit login whose cookie is captured into the keychain. */
export type SocialLoginPlatform = "x" | "weibo" | "jike" | "zhihu" | "xiaohongshu" | "zsxq";

export interface WordPressSite {
  site: string;
  username: string;
}

export interface ZsxqGroup {
  groupId: string;
  name: string;
  avatar?: string | null;
  owner: string;
  kind: string;
  url: string;
  subscribeInput: string;
}

export interface SocialConfigStatus {
  showSocial: boolean;
  rsshubBaseUrl: string;
  weiboCookieConfigured: boolean;
  weiboCookieMask: string;
  twitterApiConfigured: boolean;
  twitterApiMask: string;
  xCookieConfigured: boolean;
  xCookieMask: string;
  xOfficialApiConnected?: boolean;
  xOfficialApiUsername?: string;
  xTimelinePreferOfficialApi?: boolean;
  jikeCookieConfigured?: boolean;
  jikeCookieMask?: string;
  zhihuCookieConfigured?: boolean;
  zhihuCookieMask?: string;
  xhsCookieConfigured?: boolean;
  xhsCookieMask?: string;
  xhsCircuitOpen?: boolean;
  xhsCircuitReason?: string | null;
  xCircuitOpen?: boolean;
  xCircuitRemainingSecs?: number;
  xCircuitReason?: string;
  rsshubKeyConfigured: boolean;
  rsshubKeyMask: string;
  /** 知识星球网页登录 token（钥匙串中，界面只拿到打码后的掩码）。 */
  zsxqTokenConfigured?: boolean;
  zsxqTokenMask?: string;
  /** 已保存应用密码的 WordPress 站点（不含密码）。 */
  wordpressSites?: WordPressSite[];
  platforms?: SocialPlatformSpec[];
  presets: { label: string; url: string }[];
}

export interface SocialPreviewResult {
  feedUrl: string;
  title: string;
  platform: string;
  handle: string;
  avatar?: string | null;
  siteUrl?: string | null;
  fetchMode?: string;
  notice?: string | null;
  articles: RssArticle[];
}

export interface ClipSingleUrlResult {
  article: RssArticle;
  authorFeedUrl?: string | null;
  authorName?: string | null;
  platform?: string | null;
}

export interface RssArticle {
  id: string;
  sourceId: string;
  sourceName: string;
  origin: "qiaomu" | "personal" | "obsidian" | "x_bookmark" | "social";
  title: string;
  titleZh?: string | null;
  summary: string;
  link: string;
  image?: string | null;
  audioUrl?: string | null;
  videoUrl?: string | null;
  published?: string | null;
  publishedTs: number;
  contentHtml?: string | null;
  rewriteTitle?: string | null;
  rewriteBody?: string | null;
  translationMd?: string | null;
  isRead: boolean;
  isBookmarked: boolean;
  hasRewrite: boolean;
  hasTranslation: boolean;
  localPath?: string | null;
  labels?: string[];
  docNote?: string | null;
  triageStatus?: string;
  readingMinutes?: number;
  highlightCount?: number;
  socialMetaJson?: string | null;
}

export interface MediaShow {
  id: string;
  kind: string; // youtube | podcast | xiaoyuzhou | qiaomu | single
  title: string;
  author?: string | null;
  cover?: string | null;
  feedUrl: string;
  link?: string | null;
  description?: string | null;
  updatedAt: number;
  unplayed: number;
  newCount: number;
}

export interface MediaEpisode {
  id: string;
  showId: string;
  guid: string;
  title: string;
  published?: number | null;
  duration?: number | null;
  audioUrl?: string | null;
  videoId?: string | null;
  link?: string | null;
  cover?: string | null;
  notes?: string | null;
  transcriptUrl?: string | null;
  transcriptType?: string | null;
  progress: number;
  hasTranscript: boolean;
  showTitle?: string | null;
  deep: boolean;
  watchedOverride?: string | null;
}

export interface WordTiming {
  s: number;
  e: number;
  w: string;
  score?: number | null;
  sb?: number | null;
  eb?: number | null;
}

export interface TranscriptSegment {
  start: number;
  end: number;
  text: string;
  words?: WordTiming[] | null;
  speaker?: string | null;
}

export interface ShadowStatus {
  kind: "local" | "cloud" | "none";
  id?: string | null;
  name?: string | null;
}

export interface Transcript {
  episodeId: string;
  source: string;
  language: string;
  segments: TranscriptSegment[];
}

export interface ChatTurn {
  role: "user" | "assistant";
  content: string;
  model?: string | null;
}

export interface EpisodeDetail {
  study?:import("./store/study").Timing;
  previousTranscript?: string | null;
  episode: MediaEpisode;
  show?: MediaShow | null;
  transcript?: Transcript | null;
  zh?: (string | null)[] | null;
  zhEngine?: string | null;
  guide?: string | null;
  deepArticle?: string | null;
  chat: ChatTurn[];
  isFavorite: boolean;
}

export interface HighlightItem {
  id: string;
  sourceKind: "article" | "media" | "book" | "obsidian" | "web_clip" | "weread";
  sourceId: string;
  sourceTitle: string;
  sourceAuthor: string;
  sourceUrl: string;
  quoteOrig: string;
  quoteZh: string;
  note: string;
  timeLabel: string;
  timestampSec?: number | null;
  createdAt: number;
  color?: string;
  tags?: string[];
  anchorJson?: string;
  positionOrder?: number;
  externalId?: string;
}

export interface ObsidianSource {
  id: string;
  name: string;
  folderPath: string;
  vaultRoot: string;
  recursive: boolean;
  writebackMode: "managed_block" | "readonly";
  groupName?: string;
  enabled: boolean;
  fileCount: number;
  unreadCount: number;
  lastScanAt: number;
  createdAt: number;
}

export interface SuggestedFolder {
  name: string;
  path: string;
  mdCount: number;
  sample?: string;
}

export interface DiscoveredVault {
  name: string;
  path: string;
  suggestedFolders: SuggestedFolder[];
}

export interface ObsidianExportResult {
  ok: boolean;
  targetDir: string;
  exportedFiles: number;
  exportedHighlights: number;
  mode: "highlights" | "full";
  queryDsl: string;
}

export interface WeReadBook {
  bookId: string;
  title: string;
  author: string;
  cover: string;
  category: string;
  readerLink: string;
  deepLink: string;
  noteCount: number;
  reviewCount: number;
  bookmarkCount: number;
  readingProgress: number;
  finishReading: boolean;
  readUpdateTime: number;
  localBookId?: string | null;
  syncedAt: number;
}

export interface WeReadStatus {
  configured: boolean;
  keySource: "saved" | "env" | "none";
  maskedKey: string;
  cliTools: {
    wereadCli?: string | null;
    wereadExporter?: string | null;
    python3?: string | null;
  };
  booksCount: number;
  highlightsCount: number;
  matchedLocalCount: number;
  lastSyncAt: number;
  books: WeReadBook[];
  bookModes?: Record<string, "paused" | "hidden">;
}

export interface WeReadPopularItem {
  bookmarkId: string;
  markText: string;
  totalCount: number;
  chapterTitle: string;
  range: string;
}

export interface ArticleArchiveStatus {
  archived: boolean;
  filePath?: string | null;
  bytes: number;
  archiveUrl?: string | null;
  inlinedImages?: number;
}

export interface AmbientConnection {
  highlightId: string;
  sourceKind: string;
  sourceId: string;
  sourceTitle: string;
  sourceAuthor: string;
  sourceUrl: string;
  quoteOrig: string;
  quoteZh: string;
  note: string;
  timeLabel: string;
  score: number;
  matchedTerms: string[];
  createdAt: number;
}

export interface BrainSearchHit {
  kind: "highlight" | "article" | "book" | "obsidian" | "episode";
  id: string;
  title: string;
  subtitle: string;
  snippet: string;
  url: string;
  sourceKind: string;
  score: number;
  matchedTerms: string[];
}

export interface McpStatusPayload {
  running: boolean;
  port: number;
  endpointUrl: string;
  token: string;
  configFile: string;
  tools: { name: string; description: string }[];
  brainStats: {
    highlights: number;
    articles: number;
    books: number;
  };
}

export interface PosterDraft {
  quoteOrig: string;
  quoteZh: string;
  showTitle: string;
  episodeTitle: string;
  timeLabel: string;
  shareUrl: string;
}

export interface PosterResult {
  width: number;
  height: number;
  dataUri: string;
  bytes: number;
  fallbackFont?: boolean;
}

export interface VocabCardState {
  due: number;
  stability: number;
  difficulty: number;
  reps: number;
  lapses: number;
  state: number;
}

export interface VocabWord {
  id: string;
  word: string;
  ipa: string;
  meaning: string;
  ctx?: string | null;
  tag: string;
  sentence: string;
  sentenceZh?: string | null;
  episodeId: string;
  episodeTitle: string;
  showTitle?: string | null;
  start: number;
  end: number;
  added: number;
  card: VocabCardState;
}

export interface VocabBookResponse {
  words: VocabWord[];
  due: VocabWord[];
  stats: {
    total: number;
    dueCount: number;
    masteredCount: number;
    todayReviewed: number;
  };
}

export interface VocabLookupResult {
  word: string;
  ipa: string;
  meaning: string;
  tag: string;
  source: "dict" | "ai" | "manual";
}

export interface WordAtlasSense {
  pos: string;
  zh: string;
  en: string;
}

export interface WordAtlasExample {
  en: string;
  zh: string;
}

export interface WordAtlasEntry {
  found: boolean;
  id?: string;
  word?: string;
  zh?: string;
  uk?: string;
  us?: string;
  cefr?: string;
  topic?: string;
  topicZh?: string;
  imagePath?: string | null;
  hasUk?: boolean;
  hasUs?: boolean;
  hasEx?: boolean;
  hasEx2?: boolean;
  senses?: WordAtlasSense[];
  examples?: WordAtlasExample[];
  collocations?: string[];
  family?: string[];
  tip?: string;
}

export interface WordAtlasBrief {
  id: string;
  word: string;
  cefr: string;
  topicZh: string;
  thumbUrl?: string | null;
  hasUk: boolean;
  hasUs: boolean;
  hasEx: boolean;
  hasEx2: boolean;
}

export type WordAtlasSfxName = "key" | "tap" | "correct" | "streak" | "flip" | "complete";

export interface DiscoveryItem {
  id: string;
  name: string;
  subtitle: string;
  description: string;
  collection: "featured" | "wechat" | "blogs" | "media";
  kind: "rss" | "media";
  url: string;
  site?: string | null;
  tags: string[];
  cover?: string | null;
  isVideo: boolean;
  hasDeep: boolean;
}

export interface MediaSearchResult {
  title: string;
  origTitle: string;
  author: string;
  intro: string;
  cover?: string | null;
  feedUrl: string;
  genre?: string | null;
  episodes?: number | null;
  source: "youtube" | "podcast" | "bilibili";
  isVideo: boolean;
  hasDeep: boolean;
  curated: boolean;
  subscribed: boolean;
}

export interface MediaPreviewResult {
  show: MediaShow | null;
  episodes: MediaEpisode[];
  fetchedAt: number;
  cached: boolean;
  isSingle?: boolean;
}

export interface RssPreviewResult {
  feedUrl: string;
  title: string;
  siteUrl?: string | null;
  articles: RssArticle[];
}

export type DiscoverPreviewTarget =
  | {
      kind: "media";
      input: string;
      title: string;
      subtitle?: string;
      intro?: string;
      cover?: string | null;
      isVideo?: boolean;
      hasDeep?: boolean;
    }
  | {
      kind: "rss";
      url: string;
      title: string;
      subtitle?: string;
      description?: string;
    }
  | {
      kind: "social";
      input: string;
      title: string;
      platform?: string;
      handle?: string;
      avatar?: string | null;
      bio?: string;
    }
  | {
      kind: "qiaomu";
      sourceId: string;
      title: string;
      divider: string;
      siteUrl?: string | null;
    };

export interface TaskStatus {
  id: string;
  kind: string;
  stage: string;
  progress: number;
  message: string;
  done: boolean;
  error?: string | null;
  updatedAt: number;
}

export interface ActivityHistoryRecord {
  id: string;
  kind: string;
  title: string;
  message: string;
  status: "done" | "error";
  targetKey?: string | null;
  openLabel?: string | null;
  artifactPath?: string | null;
  revealLabel?: string | null;
  updatedAt: number;
}

export interface SipSettings {
  rssOrigin: string;
  fontFamily: string;
  englishFontFamily?: string;
  englishFontSizeOffset?: number;
  fontSize: number;
  lineHeight: number;
  maxWidth: number;
  showImages: boolean;
  showHighlights: boolean;
  showVocab: boolean;
  showSocial?: boolean;
  showStats?: boolean;
  showXBookmarks?: boolean;
  socialViewMode?: "split" | "cards";
  rsshubBaseUrl?: string;
  listDensity: "comfortable" | "compact";
  showThumbnails: boolean;
  showSummary: boolean;
  subtitleMode: "bilingual" | "zh" | "en";
  subtitleOrder: "zh-first" | "orig-first";
  mediaLayout: "side" | "below";
  subtitleFontSize: number;
  videoSubtitleOverlay: boolean;
  sidebarWidth: number;
  streamWidth: number;
  mediaPanelWidth: number;
  inspectorWidth: number;
  onboardingCompleted?: boolean;
  autoGenerateCards?: boolean;
  autoGenerateDeep?: boolean;
  autoGenerateGuide?: boolean;
  autoTranslateSubtitles?: boolean;
  autoTranslateTitles?: boolean;
  autoBilingual?: boolean;
  bilingualDefaultMode?: BilingualDisplayMode;
  bilingualOrder?: BilingualOrder;
  bilingualStyle?: BilingualStyle;
  bilingualTranslateStyle?: BilingualTranslateStyle;
  englishLevel?: EnglishLevel;
  posterAutoSave?: boolean;
  posterShowLogo?: boolean;
  posterDirectory?: string;
  clipFolderPath?: string;
  posterRatio?: string;
  showRates?: Record<string,number>;
  readRate?: number|null;
  autoFetchSubtitles?: boolean;
  themeId?: SipThemeId;
  colorMode?: SipColorMode;
  socialSidebarView?: "people" | "platform" | "group";
  socialOriginalOnly?: boolean;
  mutedSocialFeedIds?: string[];
  hnOrigin?: string;
  hnSourceMode?: "hybrid" | "local";
  sidebarSortMode?: SidebarSortMode;
  sidebarExpandedFolders?: string[];
  sidebarPinnedKeys?: string[];
  cardAspectRatio?: "3:4" | "4:5" | "1:1" | "16:9" | "9:16";
  cardBrandMode?: "auto" | "custom" | "hidden";
  cardBrandText?: string;
  aiMemoryMarkdown?: string;
  dismissedTips?: string[];
}

export interface ProviderPreset {
  id: string;
  name: string;
  group: string;
  protocol: string;
  baseUrl: string;
  model: string;
  effort?: string;
  needsKey: boolean;
  models: string[];
  modelEfforts?: Record<string, string[]>;
  hasKey: boolean;
  oauthSupported?: boolean;
  oauthEmail?: string | null;
}

export interface RemoteModelInfo {
  id: string;
  name: string;
  contextLength?: number;
  isFree: boolean;
}

export interface AsrPreset {
  id: string;
  name: string;
  protocol: string;
  baseUrl: string;
  model: string;
  needsKey: boolean;
  models: string[];
  hasKey: boolean;
}

export interface LocalAsrModel {
  id: string;
  name: string;
  sizeMb: number;
  note: string;
  installed: boolean;
  from?: string | null;
}

export interface TtsPreset {
  id: string;
  name: string;
  group: "local" | "cloud";
  protocol: string;
  baseUrl: string;
  model: string;
  voice: string;
  resource?: string | null;
  needsKey: boolean;
  hasKey: boolean;
}

export interface LocalAgentInfo {
  id: string; // e.g. "cli-claude", "cli-codex", "cli-gemini"
  kind: string;
  name: string;
  path: string;
  version: string;
  login: "ready" | "needsLogin" | "unknown";
}

export interface AgentModelOption {
  id: string;
  name: string;
  efforts?: string[];
  defaultEffort?: string;
}

export interface AgentPoolStatus {
  kind: string;
  active: number;
  queued: number;
  idle: number;
  maxParallel: number;
}

export interface NetworkCheckItem {
  id: string;
  ok: boolean;
  ms?: number | null;
  detail: string;
}

export interface UnifiedSettings {
  sip: SipSettings;
  subcast: Record<string, unknown>;
  providers: ProviderPreset[];
  asrPresets: AsrPreset[];
  ttsPresets: TtsPreset[];
  localModels: LocalAsrModel[];
  useCohere?: boolean;
  localTts?: Record<string, unknown>;
  crispasrInstalled?: boolean;
  hasImageCustomKey?: boolean;
  /** Where credentials live: "keychain" (system keychain vault) or "memory" (isolated dev/test run). */
  credentialStore?: { backend: string; persistent: boolean; problem?: string | null };
  dataDir?: string;
  subcastDataDir?: string;
}

export type SettingsPrimarySectionId =
  | "appearance"
  | "reading"
  | "feeds"
  | "folders"
  | "social"
  | "books"
  | "ai"
  | "voice"
  | "integrations"
  | "general"
  | "about";

export type SettingsSectionId =
  | SettingsPrimarySectionId
  | "weread"
  | "x_bookmarks"
  | "asr"
  | "tts"
  | "mcp";

export interface BookServerInfo {
  baseUrl: string;
  engineUrl: string;
  token: string;
}

export interface BookItem {
  id: string;
  filePath: string;
  fileName: string;
  format: string;
  fileSize: number;
  fileHash: string;
  title: string;
  author: string;
  language: string;
  coverPath?: string | null;
  status: "unread" | "reading" | "finished";
  progressFraction: number;
  lastCfi: string;
  lastPage: number;
  totalPages: number;
  currentChapter: string;
  readingSeconds: number;
  isStarter: boolean;
  starterId?: string | null;
  linkedOnly: boolean;
  sourceTag: string;
  addedAt: number;
  lastReadAt: number;
  highlightCount: number;
  description?: string;
  tags?: string;
  publisher?: string;
  isbn?: string;
  rating?: number;
  audioPath?: string;
  syncStatus?: "" | "local" | "synced" | "cloud_only";
  remotePath?: string;
  metaUpdatedAt?: number;
}

export type WebDavPresetId = "nutstore" | "nextcloud" | "synology" | "alist" | "custom";
export type BookSyncMode = "folder" | "webdav";

export interface DetectedCloudFolder {
  id: string;
  label: string;
  path: string;
  exists: boolean;
  bookCount: number;
}

export interface WebDavConfig {
  enabled: boolean;
  mode: BookSyncMode | string;
  localFolder: string;
  localFolderLabel: string;
  preset: WebDavPresetId | string;
  url: string;
  remoteDir: string;
  username: string;
  autoSync: boolean;
  onDemandDownload: boolean;
  scanSubfolders?: boolean;
  lastSyncAt: number;
  lastRemoteScanAt: number;
  lastSyncSummary: string;
  lastSyncError: string;
  lastIndexEtag: string;
}

export interface WebDavStatus {
  configured: boolean;
  hasPassword: boolean;
  syncing: boolean;
  cloudOnlyCount: number;
  syncedCount: number;
  detectedFolders: DetectedCloudFolder[];
  config: WebDavConfig;
}

export interface WebDavSyncReport {
  upToDate: boolean;
  uploadedBooks: number;
  downloadedBooks: number;
  cloudAdded: number;
  discoveredRemote: number;
  updatedStates: number;
  deletedBooks: number;
  syncedAt: number;
  summary: string;
}

export interface WebDavTestResponse {
  ok: boolean;
  latencyMs: number;
  rootCreated: boolean;
  remoteBookCount: number;
  message: string;
}

export interface RemoteBrowseItem {
  name: string;
  relPath: string;
  isDir: boolean;
  format: string;
  size: number;
  inLibrary: boolean;
  localBookId?: string | null;
}

export interface RemoteBrowseResponse {
  path: string;
  parentPath?: string | null;
  rootLabel: string;
  items: RemoteBrowseItem[];
}

export interface BookTocItem {
  label: string;
  href: string;
  subitems: BookTocItem[];
}

export interface BookBookmark {
  id: string;
  bookId: string;
  label: string;
  cfi: string;
  page: number;
  fraction: number;
  chapter: string;
  createdAt: number;
}

export interface BookChatTurn {
  role: "user" | "assistant";
  content: string;
  model?: string | null;
  sourceQuote?: string | null;
  sourceLabel?: string | null;
  sourceCfi?: string | null;
  sourcePage?: number | null;
  interrupted?: boolean;
  createdAt: number;
}

export interface BookChatSession {
  id: string;
  bookId: string;
  title: string;
  turns: BookChatTurn[];
  updatedAt: number;
}

export interface BookQuickPrompt {
  id: string;
  name: string;
  prompt: string;
}

export interface CustomFontEntry {
  id: string;
  name: string;
  filePath: string;
}

export interface SystemFontEntry {
  id: string;
  family: string;
  label: string;
  source: "user" | "system";
  supportsCjk: boolean;
  webServable: boolean;
}

export interface BookAppearance {
  theme: string;
  fontFamily: string;
  englishFontFamily?: string;
  englishFontSizeOffset?: number;
  fontSize: number;
  lineHeight: number;
  textAlign: "left" | "justify" | "center" | "right";
  columns: "1" | "2";
  readMode: "paginated" | "scroll";
  compactEpubSpacers: boolean;
  eink: boolean;
  showImages: boolean;
  translateTo: string;
  translateEngine: "auto" | "microsoft" | "google" | "google2" | "yandex" | "deepl" | "ai";
  importMode: "copy" | "link";
  customLibraryDir: string;
  customFonts: CustomFontEntry[];
  selectionToolbar: string[];
  watchFolder?: string;
  watchFolders?: string[];
  watchAutoScrape?: boolean;
}

export interface BookAudioCue {
  startSec: number;
  endSec: number;
  text: string;
}

export interface BookAudioState {
  attached: boolean;
  missing?: boolean;
  audioPath: string;
  audioUrl: string;
  fileName: string;
  cueFile?: string | null;
  cues: BookAudioCue[];
}

export interface BookMetadataCandidate {
  source: "douban" | "google" | "openlibrary" | string;
  sourceLabel: string;
  title: string;
  author: string;
  publisher: string;
  year: string;
  isbn: string;
  description: string;
  tags: string[];
  coverUrl: string;
  rating: number;
  detailUrl: string;
}

export interface KindleSyncResult {
  ok: boolean;
  source: string;
  mode?: string;
  filesScanned: number;
  progressUpdated: number;
  progressPushed: number;
  highlightsAdded: number;
  highlightsSkipped: number;
  matchedBooks: string[];
}

export interface BookDetailPayload {
  book: BookItem;
  bookUrl: string;
  engineUrl: string;
  coverUrl: string;
  audioState?: BookAudioState;
  bookmarks: BookBookmark[];
  chats: BookChatSession[];
  draft: string;
  prompts: BookQuickPrompt[];
  appearance: BookAppearance;
}

export interface BookLookupResponse {
  mode: "lookup" | "translate";
  engine: string;
  engineLabel: string;
  target: string;
  detected?: string;
  term?: string;
  lemma?: string;
  phonetic?: string;
  meaning?: string;
  senses?: { pos: string; def: string }[];
  note?: string;
  example?: string;
  exampleTranslation?: string;
  original?: string;
  translation?: string;
  sentence?: string;
}

export interface HackerBookEntry {
  id: string;
  t: string;
  tz?: string;
  st?: string;
  sz?: string;
  w?: string;
  a: string[];
  tp: string[];
  y?: number;
  c?: number;
  u: number;
  ru: number;
  cu: number;
  lr: number;
  q?: number | null;
  s?: number | null;
}

export interface GutenbergResult {
  id: string;
  title: string;
  author: string;
  format: string;
  coverUrl: string;
  pageUrl: string;
}

export interface QiaomuEbookCandidate {
  id: string;
  title: string;
  author?: string;
  format: string;
  size?: string;
  bytes?: number;
  language?: string;
  year?: string | number;
  coverUrl?: string;
}

export interface CalibreBookItem {
  id: number;
  title: string;
  authors: string;
  relPath: string;
  hasCover: boolean;
  formats: string[];
  preferredFormat: string;
  sizes: Record<string, number>;
  stems: Record<string, string>;
}

export interface KindleConfig {
  mode: "koreader" | "native";
  host: string;
  port: number;
  user: string;
  paired: boolean;
  remoteDir: string;
}

export interface MacOsVoiceItem {
  id: string;
  name: string;
  lang: string;
  quality: "premium" | "enhanced" | "standard";
  sample: string;
}

export interface RecommendedItem {
  id: string;
  kind: "article" | "media" | "book";
  sourceId: string;
  sourceName: string;
  title: string;
  titleZh?: string | null;
  summary: string;
  cover?: string | null;
  publishedTs: number;
  durationSec?: number | null;
  progress: number;
  hasRewrite: boolean;
  hasTranslation: boolean;
  isBookmarked: boolean;
  score: number;
  reasonTag: string;
  reasonDetail: string;
  serendipity: boolean;
  isExternal?: boolean;
  actionKind?: "preview_rss" | "preview_media" | "discover_book" | null;
  actionUrl?: string | null;
}

export interface RecommendFeedPayload {
  items: RecommendedItem[];
  coldStart: boolean;
  signalCount: number;
  topTopics: string[];
  computedMs: number;
  poolSize?: number;
  cycled?: boolean;
}

export interface XSyncAccount {
  accountHandle: string;
  displayName: string;
  lastSyncedAt: number;
  lastSource: string;
  totalSynced: number;
  lastError?: string | null;
}

export interface XTombstone {
  tweetId: string;
  accountHandle: string;
  authorHandle: string;
  titlePreview: string;
  url: string;
  deletedAt: number;
}

export interface XPendingUnbookmark {
  tweetId: string;
  accountHandle: string;
  authorHandle: string;
  titlePreview: string;
  queuedAt: number;
  attempts: number;
  lastError?: string | null;
}

export interface XSyncSettings {
  autoArchiveLinks: boolean;
  allowRemoteUnbookmark: boolean;
  apiAutoSync: boolean;
  apiSyncIntervalMin: number;
  apiClientId: string;
  apiUserId: string;
  apiUsername: string;
  timelinePreferOfficialApi?: boolean;
}

export interface XBookmarksStatus {
  ok: boolean;
  total: number;
  unread: number;
  tombstoneCount: number;
  accounts: XSyncAccount[];
  folders: { name: string; count: number }[];
  pendingUnbookmarks: XPendingUnbookmark[];
  settings: XSyncSettings;
  nativeXConnected?: boolean;
  nativeXMask?: string;
  nativeXCircuitOpen?: boolean;
  nativeXCircuitRemainingSecs?: number;
  nativeXCircuitReason?: string;
  apiConnected: boolean;
  oauthRedirectUri: string;
  localBridge: {
    url: string;
    port: number;
    token: string;
    ingestUrl: string;
  };
}

export type StatsRange = "week" | "month" | "year" | "all";

export interface StatsHeatmapDay {
  day: string;
  future: boolean;
  totalSec: number;
  mediaSec: number;
  bookSec: number;
  articleSec: number;
  socialSec: number;
  vocabReviews: number;
  vocabAdded: number;
  vocabWords: string[];
  highlights: number;
  articlesRead: number;
  socialRead: number;
  score: number;
  items: { kind: string; title: string }[];
}

export interface StatsTopSource {
  id: string;
  itemId?: string | null;
  kind: "media" | "book" | "article" | "social" | "vocab" | string;
  title: string;
  subtitle: string;
  cover?: string | null;
  seconds: number;
  count: number;
  done: number;
  badge: string;
}

export interface StatsOverviewPayload {
  range: StatsRange;
  hasAnyData: boolean;
  totals: {
    totalSeconds: number;
    mediaSeconds: number;
    bookSeconds: number;
    articleSeconds: number;
    socialSeconds: number;
    vocabSeconds: number;
    foreignSeconds: number;
    translatedSeconds: number;
    episodesHeard: number;
    episodesFinished: number;
    booksActive: number;
    booksFinished: number;
    wereadBooks: number;
    articlesRead: number;
    socialRead: number;
    bookmarks: number;
    highlights: number;
    estimatedForeignWords: number;
    outputPerHour: number;
  };
  streak: {
    current: number;
    best: number;
    vocab: number;
    activeDays: number;
  };
  modalities: { id: string; label: string; seconds: number; count: number; pct: number }[];
  topSources: StatsTopSource[];
  clock: {
    hours: number[];
    mediaHours: number[];
    readHours: number[];
    peakHour: number;
    weekdayAvg: number;
    weekendAvg: number;
  };
  facts: { big: string; tag: string; line: string }[];
  topics: { name: string; seconds: number; pct: number }[];
  earsWeeks: { label: string; total: number; plain: number }[];
  vocab: {
    total: number;
    mastered: number;
    due: number;
    streak: number;
    weekReviews: number;
    retention: number | null;
  };
  heatmap: StatsHeatmapDay[];
  portrait?: string | null;
}

export type StreamModality = "all" | "article" | "social" | "media";

export type ChannelSelection =
  | { mode: "all"; label: string }
  | { mode: "discover"; tab?: string; label: string }
  | { mode: "walk"; label: string }
  | { mode: "recommend"; label: string }
  | { mode: "stats"; label: string }
  | { mode: "qiaomu"; fromWalk?: boolean; divider?: string; sourceId?: string; label: string }
  | { mode: "personal"; groupName?: string; feedId?: string; label: string }
  | { mode: "social"; feedId?: string; platform?: string; label: string }
  | { mode: "obsidian"; sourceId?: string; label: string }
  | { mode: "x_bookmarks"; folder?: string; label: string }
  | { mode: "bookmarks"; label: string }
  | { mode: "books"; filter?: "all" | "reading" | "unread" | "finished" | "highlighted"; label: string }
  | { mode: "book-reader"; bookId: string; targetCfi?: string; targetPage?: number; label: string }
  | { mode: "media"; fromWalk?: boolean; showId?: string; label: string }
  | { mode: "highlights"; label: string }
  | { mode: "vocab"; label: string }
  | { mode: "settings"; section?: SettingsSectionId; subTab?: string; label: string };
