/**
 * [INPUT]: SipShell、sipApi 与合成的知识星球 / WordPress 返回数据（不发起任何网络请求，不使用真实账号或凭证）。
 * [OUTPUT]: 为 NewPlatforms.test.tsx 提供离线隔离窗口：内存中的社交配置、WordPress 应用密码登录与站点列表、知识星球星球列表与订阅。
 * [POS]: 本分支新增平台（知识星球、WordPress）的回归测试宿主入口，不读写用户本机订阅与钥匙串。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { sipApi } from "../src/api/client";
import { SipShell } from "../src/components/SipShell";
import type { PersonalFeed, SocialConfigStatus, WordPressSite } from "../src/types";

let zsxqConnected = false;
let wpSites: WordPressSite[] = [];
let feeds: PersonalFeed[] = [];

function config(): SocialConfigStatus {
  return {
    showSocial: true,
    rsshubBaseUrl: "https://rsshub.app",
    weiboCookieConfigured: false,
    weiboCookieMask: "",
    twitterApiConfigured: false,
    twitterApiMask: "",
    xCookieConfigured: false,
    xCookieMask: "",
    jikeCookieConfigured: false,
    jikeCookieMask: "",
    zhihuCookieConfigured: false,
    zhihuCookieMask: "",
    rsshubKeyConfigured: false,
    rsshubKeyMask: "",
    zsxqTokenConfigured: zsxqConnected,
    zsxqTokenMask: zsxqConnected ? "FAKE••••TEST" : "",
    wordpressSites: wpSites,
  } as SocialConfigStatus;
}

function feed(id: string, title: string, url: string, platform: string): PersonalFeed {
  const now = Date.now();
  return {
    id,
    title,
    url,
    groupName: "",
    siteUrl: url,
    updatedAt: now,
    lastError: null,
    unreadCount: 1,
    feedKind: "social",
    platform,
    handle: title,
    avatarUrl: null,
    createdAt: now,
    articleCount: 1,
    latestPublishedTs: now,
  } as PersonalFeed;
}

sipApi.getSocialConfig = async () => config();
sipApi.saveSocialConfig = async (patch) => {
  if (typeof patch.zsxqToken === "string") zsxqConnected = patch.zsxqToken.trim().length > 0;
  return config();
};
sipApi.captureSocialCookie = async () => ({ captured: false, config: config() });
sipApi.clearSocialWebview = async () => ({ ok: true, clearedCookies: 0 });
sipApi.logoutSocialCookie = async (platform) => {
  if (platform === "zsxq") zsxqConnected = false;
  return { ok: true, clearedCookies: 0, config: config() };
};
sipApi.testSocialConnection = async () => ({ ok: true, ms: 12, message: "知识星球登录有效（测试用户），已加入 2 个星球" });
sipApi.zsxqGroups = async () => ({
  groups: [
    { groupId: "111111111", name: "合成星球甲", owner: "星主甲", kind: "pay", url: "https://wx.zsxq.com/group/111111111", subscribeInput: "https://wx.zsxq.com/group/111111111" },
    { groupId: "222222222", name: "合成星球乙", owner: "", kind: "free", url: "https://wx.zsxq.com/group/222222222", subscribeInput: "https://wx.zsxq.com/group/222222222" },
  ],
});
sipApi.wordpressConnect = async (site, username, appPassword) => {
  if (appPassword !== "abcd efgh ijkl mnop qrst uvwx") {
    throw new Error("WordPress 拒绝了用户名或应用密码（Application Password）");
  }
  const clean = site.replace(/\/+$/, "");
  wpSites = [{ site: clean, username }];
  return { site: clean, siteName: "合成博客", subscribeInput: `wordpress:${clean}`, user: { name: "编辑", username, roles: ["editor"] }, sites: wpSites };
};
sipApi.wordpressDisconnect = async (site) => {
  wpSites = wpSites.filter((s) => s.site !== site);
  return { ok: true, sites: wpSites };
};
sipApi.subscribeSocial = async (input) => {
  const isWp = input.startsWith("wordpress:");
  const url = input;
  const f = isWp
    ? feed(`social:wp:${feeds.length}`, "合成博客", url, "wordpress")
    : feed(`social:zsxq:${feeds.length}`, input.endsWith("111111111") ? "合成星球甲" : "合成星球乙", url, "zsxq");
  feeds = [...feeds.filter((x) => x.url !== url), f];
  return { feed: f, count: 1, personalFeeds: feeds };
};

mount(() => (
  <Window id="main" title="ReaderNext" defaultSize={{ width: 1380, height: 860 }} titleBar={{ style: "hidden", height: 36 }}>
    <SipShell />
  </Window>
));
