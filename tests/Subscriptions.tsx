/**
 * [INPUT]: 真实启动数据、探索发现与设置接口，合成的 RSS 订阅和节目。
 * [OUTPUT]: 在内存中提供已订阅列表和可精读的单集。
 * [POS]: App.test.tsx 访问真实界面，无需预先订阅或保存播放记录。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { sipApi } from "../src/api/client";
import { SipShell } from "../src/components/SipShell";

const feed = { id: "weekly", title: "潮流周刊", url: "https://weekly.tw93.fun/rss.xml",
  groupName: "", updatedAt: 1, unreadCount: 0 };
const show = { id: "demo", title: "自然笔记", kind: "podcast", feedUrl: "https://example.org/feed",
  updatedAt: 1, unplayed: 1, newCount: 1 };
const episode = { id: "demo-1", showId: show.id, guid: "demo-1", title: "山间的清晨",
  showTitle: show.title, duration: 60, progress: 0, hasTranscript: true, deep: true };
const bootstrap = sipApi.bootstrap;
sipApi.bootstrap = async () => ({ ...await bootstrap(), personalFeeds: [feed], shows: [show] });
// 后台自动刷新会用原生返回的 personalFeeds 覆盖列表；夹具需返回自己的合成订阅，避免被隔离数据目录里的空列表替换。
sipApi.refreshPersonal = async () => ({ count: 0, added: 0, personalFeeds: [feed] });
sipApi.refreshSocial = async () => ({ count: 0, added: 0, personalFeeds: [feed] });
sipApi.listShows = async () => ({ shows: [show] });
sipApi.listEpisodes = async () => ({ episodes: [episode], hasMore: false });
sipApi.getEpisodeDetail = async () => ({
  episode, show, chat: [], isFavorite: false, deepArticle: "天亮了，树梢传来第一声鸟鸣。",
  transcript: { episodeId: episode.id, source: "native", language: "zh",
    segments: [{ start: 0, end: 5, text: "天亮了。" }] },
});
sipApi.setEpisodeProgress = async () => ({ ok: true });

mount(() => (
  <Window id="main" title="Sip" defaultSize={{ width: 1380, height: 860 }} titleBar={{ style: "hidden", height: 36 }}>
    <SipShell />
  </Window>
));
