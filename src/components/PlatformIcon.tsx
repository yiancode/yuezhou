/**
 * [INPUT]: depends on Image/View from "nsh", and bundled official website favicons under ../../assets/platforms/*.png (zsxq/wordpress are neutral placeholder glyphs)
 * [OUTPUT]: exports PLATFORM_ICON_ASSETS and PlatformIcon rendering authentic offline official platform favicons across rounded badges and inline chips
 * [POS]: Shared social platform iconography component used across StreamList, SocialAvatar, SocialStreamView, Sidebar, SettingsSocialPanel, and ArticleReader
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { Image, View, type ImageAsset } from "nsh";
import bilibiliIcon from "../../assets/platforms/bilibili.png";
import blueskyIcon from "../../assets/platforms/bluesky.png";
import githubIcon from "../../assets/platforms/github.png";
import hnIcon from "../../assets/platforms/hn.png";
import jikeIcon from "../../assets/platforms/jike.png";
import mastodonIcon from "../../assets/platforms/mastodon.png";
import redditIcon from "../../assets/platforms/reddit.png";
import rsshubIcon from "../../assets/platforms/rsshub.png";
import substackIcon from "../../assets/platforms/substack.png";
import threadsIcon from "../../assets/platforms/threads.png";
import v2exIcon from "../../assets/platforms/v2ex.png";
import wordpressIcon from "../../assets/platforms/wordpress.png";
import zsxqIcon from "../../assets/platforms/zsxq.png";
import weiboIcon from "../../assets/platforms/weibo.png";
import xIcon from "../../assets/platforms/x.png";
import xiaohongshuIcon from "../../assets/platforms/xiaohongshu.png";
import zhihuIcon from "../../assets/platforms/zhihu.png";

export const PLATFORM_ICON_ASSETS: Record<string, ImageAsset> = {
  x: xIcon,
  weibo: weiboIcon,
  bluesky: blueskyIcon,
  jike: jikeIcon,
  threads: threadsIcon,
  mastodon: mastodonIcon,
  xiaohongshu: xiaohongshuIcon,
  zhihu: zhihuIcon,
  reddit: redditIcon,
  github: githubIcon,
  hn: hnIcon,
  substack: substackIcon,
  v2ex: v2exIcon,
  bilibili: bilibiliIcon,
  rsshub: rsshubIcon,
  zsxq: zsxqIcon,
  wordpress: wordpressIcon,
};

const LIGHT_BACKED_PLATFORMS = new Set(["weibo", "bilibili", "bluesky", "reddit"]);

function platformKey(platform?: string | null): string {
  const key = (platform ?? "").trim().toLowerCase();
  return key in PLATFORM_ICON_ASSETS ? key : "rsshub";
}

export function PlatformIcon(props: {
  platform?: string | null;
  size?: number;
  variant?: "badge" | "glyph";
  class?: string;
  bordered?: boolean;
  ringBgClass?: string;
}) {
  const sz = () => props.size ?? 14;
  const key = () => platformKey(props.platform);
  const src = () => PLATFORM_ICON_ASSETS[key()];
  const needsLightBacking = () => LIGHT_BACKED_PLATFORMS.has(key());
  const radius = () => (props.bordered ? Math.ceil(sz() / 2) : Math.max(3, Math.round(sz() * 0.24)));

  if (props.variant === "glyph") {
    return (
      <View
        class={`overflow-hidden items-center justify-center ${needsLightBacking() ? "bg-white" : ""} ${props.class ?? ""}`}
        style={{
          width: sz(),
          height: sz(),
          borderRadius: Math.max(3, Math.round(sz() * 0.22)),
          flexShrink: 0,
        }}
      >
        <Image
          src={src()}
          fadeDuration={0}
          class="object-cover"
          style={{ width: sz(), height: sz() }}
        />
      </View>
    );
  }

  const pad = () => (needsLightBacking() && !props.bordered ? Math.max(1, Math.round(sz() * 0.08)) : 0);
  const imgSz = () => Math.max(8, sz() - pad() * 2);

  return (
    <View
      class={`overflow-hidden items-center justify-center ${
        needsLightBacking() ? "bg-white" : "bg-transparent"
      } ${
        props.bordered ? `border ${props.ringBgClass ?? "border-white dark:border-[#181715]"}` : ""
      }`}
      style={{
        width: sz(),
        height: sz(),
        borderRadius: radius(),
        borderWidth: props.bordered ? 1.5 : 0,
        padding: pad(),
        flexShrink: 0,
      }}
    >
      <Image
        src={src()}
        fadeDuration={0}
        class="object-cover"
        style={{
          width: imgSz(),
          height: imgSz(),
          borderRadius: props.bordered ? Math.ceil(imgSz() / 2) : Math.max(2, radius() - 1),
        }}
      />
    </View>
  );
}
