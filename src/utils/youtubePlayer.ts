/**
 * [INPUT]: depends on BRAND (src/brand.ts) for the fallback embed origin; pure YouTube embed URL/HTML builders, embed preference heuristic, message parser, and native failover helpers
 * [OUTPUT]: exports YoutubeStreamMode, YOUTUBE_EMBED_FALLBACK_ORIGIN, isValidYoutubeId, toLocalhostUrl, shouldPreferEmbed, isYoutubeBotCheckError, nextNativeStreamMode, buildYoutubeEmbedUrl, buildYoutubeEmbedHtml, parseYoutubeEmbedMessage, buildYoutubeCmdScript, youtubeErrorMessage
 * [POS]: Shared YouTube playback helper for MediaWorkspace (localhost /yt-embed chrome-free shield + bidirectional YT.Player bridge + native stream cascade)
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { BRAND } from "../brand";

export type YoutubeStreamMode = "native-hls" | "proxy-hls" | "mp4";

export const YOUTUBE_EMBED_FALLBACK_ORIGIN = `https://${BRAND.bundleId}`;

export function isValidYoutubeId(id?: string | null): boolean {
  return Boolean(id && /^[A-Za-z0-9_-]{11}$/.test(id));
}

export function toLocalhostUrl(baseUrl: string): string {
  return baseUrl
    .replace(/^(https?:\/\/)127\.0\.0\.1(?=[/:]|$)/i, "$1localhost")
    .replace(/\/+$/, "");
}

export function shouldPreferEmbed(
  videoId: string | null | undefined,
  opts: {
    embedBlocked?: boolean;
    embedUnreachable?: boolean;
    customProxy?: string;
    preferNative?: boolean;
  }
): boolean {
  if (!isValidYoutubeId(videoId)) return false;
  if (opts.embedBlocked || opts.embedUnreachable || opts.preferNative) return false;
  if (opts.customProxy && opts.customProxy.trim().length > 0) return false;
  return true;
}

export function isYoutubeBotCheckError(err: unknown): boolean {
  const msg = String(err ?? "").toLowerCase();
  return (
    msg.includes("login_required") ||
    (msg.includes("confirm you") && msg.includes("bot")) ||
    msg.includes("sign in to confirm") ||
    msg.includes("验证登录") ||
    msg.includes("不是机器人")
  );
}

export function nextNativeStreamMode(
  current: YoutubeStreamMode | null
): YoutubeStreamMode | null {
  if (current === null) return "native-hls";
  if (current === "native-hls") return "proxy-hls";
  if (current === "proxy-hls") return "mp4";
  return null;
}

export function buildYoutubeEmbedUrl(
  baseUrl: string,
  videoId: string,
  startSec: number,
  autoplay: boolean,
  rate: number
): string {
  const cleanBase = toLocalhostUrl(baseUrl).replace(/\/+$/, "");
  const clampedStart = Math.max(0, Math.floor(Number.isFinite(startSec) ? startSec : 0));
  const clampedRate = Math.min(2, Math.max(0.5, Number.isFinite(rate) ? rate : 1));
  return `${cleanBase}/yt-embed?v=${encodeURIComponent(videoId)}&start=${clampedStart}&autoplay=${autoplay ? "1" : "0"}&rate=${clampedRate}`;
}

export function buildYoutubeEmbedHtml(
  videoId: string,
  startSec: number,
  autoplay = true,
  rate = 1
): string {
  const safeId = isValidYoutubeId(videoId) ? videoId : "";
  const clampedStart = Math.max(0, Math.floor(Number.isFinite(startSec) ? startSec : 0));
  const clampedRate = Math.min(2, Math.max(0.5, Number.isFinite(rate) ? rate : 1));
  const autoNum = autoplay ? 1 : 0;
  return `<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<meta name="referrer" content="strict-origin-when-cross-origin" />
<style>
  html, body { margin: 0; padding: 0; width: 100%; height: 100%; background: #090908; border: 0; overflow: hidden; }
  #yt-stage { position: absolute; left: 50%; top: 50%; width: min(100vw, 177.78vh); height: min(56.25vw, 100vh); transform: translate(-50%, -50%); overflow: hidden; background: #090908; }
  #yt-root { position: absolute; inset: 0; width: 100%; height: 100%; overflow: hidden; }
  #yt-root iframe { position: absolute; left: 0; top: -64px; width: 100%; height: calc(100% + 128px); border: 0; display: block; }
  #yt-shield { position: fixed; inset: 0; z-index: 5; cursor: pointer; background: transparent; }
</style>
</head>
<body>
<div id="yt-stage"><div id="yt-root"></div></div>
<div id="yt-shield" tabindex="0"></div>
<script>
(function() {
  var VIDEO_ID = ${JSON.stringify(safeId)};
  var START_SEC = ${clampedStart};
  var AUTOPLAY = ${autoNum};
  var RATE = ${clampedRate};
  var hosts = ["https://www.youtube.com", "https://www.youtube-nocookie.com"];
  var hostIdx = 0;
  var player = null;
  var ready = false;
  var started = false;
  var disposed = false;
  var pollTimer = null;
  var readyTimer = null;
  var autoplayTimer = null;
  var desiredRate = RATE;
  var desiredVol = 100;
  var desiredMuted = false;

  function post(payload) {
    try {
      if (window.nsh && typeof window.nsh.postMessage === "function") {
        window.nsh.postMessage(JSON.stringify(payload));
      }
    } catch (_) {}
  }

  function hideCaptions() {
    try {
      if (player && typeof player.setOption === "function") {
        player.setOption("captions", "track", {});
      }
      if (player && typeof player.unloadModule === "function") {
        player.unloadModule("captions");
        player.unloadModule("cc");
      }
    } catch (_) {}
  }

  function clearTimers() {
    if (pollTimer) { clearInterval(pollTimer); pollTimer = null; }
    if (readyTimer) { clearTimeout(readyTimer); readyTimer = null; }
    if (autoplayTimer) { clearTimeout(autoplayTimer); autoplayTimer = null; }
  }

  function applyPrefs() {
    try { if (player && typeof player.setPlaybackRate === "function") player.setPlaybackRate(desiredRate); } catch (_) {}
    try {
      if (player && typeof player.setVolume === "function") {
        player.setVolume(desiredVol);
        if (desiredMuted) player.mute(); else player.unMute();
      }
    } catch (_) {}
  }

  function mountPlayer() {
    if (disposed) return;
    clearTimers();
    ready = false;
    var root = document.getElementById("yt-root");
    if (!root || !VIDEO_ID) { post({ type: "error", code: "invalid-id" }); return; }
    try { if (player && typeof player.destroy === "function") player.destroy(); } catch (_) {}
    player = null;
    root.innerHTML = "";
    var iframe = document.createElement("iframe");
    iframe.referrerPolicy = "strict-origin-when-cross-origin";
    iframe.allow = "accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture; web-share; fullscreen";
    iframe.allowFullscreen = true;
    var origin = (location.origin && location.origin !== "null") ? location.origin : "${YOUTUBE_EMBED_FALLBACK_ORIGIN}";
    var params = new URLSearchParams({
      enablejsapi: "1",
      playsinline: "1",
      controls: "0",
      disablekb: "1",
      fs: "0",
      rel: "0",
      modestbranding: "1",
      cc_load_policy: "0",
      iv_load_policy: "3",
      autoplay: AUTOPLAY ? "1" : "0",
      start: String(Math.max(0, Math.floor(START_SEC))),
      origin: origin,
      widget_referrer: origin
    });
    iframe.src = hosts[hostIdx] + "/embed/" + VIDEO_ID + "?" + params.toString();
    root.appendChild(iframe);

    readyTimer = setTimeout(function() {
      if (!ready && !disposed) post({ type: "error", code: "timeout" });
    }, 12000);

    if (!window.YT || !window.YT.Player) {
      post({ type: "error", code: "api-load" });
      return;
    }
    player = new window.YT.Player(iframe, {
      events: {
        onReady: function() {
          if (disposed) return;
          ready = true;
          clearTimeout(readyTimer);
          readyTimer = null;
          hideCaptions();
          applyPrefs();
          var dur = 0;
          try { dur = Number(player.getDuration()) || 0; } catch (_) {}
          post({ type: "ready", duration: dur });
          if (AUTOPLAY) {
            try { player.playVideo(); } catch (_) {}
            autoplayTimer = setTimeout(function() {
              if (disposed || !player || !ready || started) return;
              try {
                var st = typeof player.getPlayerState === "function" ? player.getPlayerState() : -1;
                if (st === -1 || st === 5) player.playVideo();
              } catch (_) {}
            }, 3500);
          }
          pollTimer = setInterval(function() {
            if (disposed || !player || !ready) return;
            try {
              var ct = player.getCurrentTime();
              var d = Number(player.getDuration()) || 0;
              if (typeof ct === "number" && isFinite(ct) && (started || ct > 0)) {
                post({ type: "time", currentTime: ct, duration: d });
              }
            } catch (_) {}
          }, 250);
        },
        onStateChange: function(e) {
          if (disposed) return;
          if (e.data === 1 || e.data === 2 || e.data === 3) started = true;
          if (e.data === 1) {
            hideCaptions();
            applyPrefs();
          }
          var ct = 0, d = 0;
          try { ct = Number(player.getCurrentTime()) || 0; } catch (_) {}
          try { d = Number(player.getDuration()) || 0; } catch (_) {}
          post({ type: "state", state: e.data, currentTime: ct, duration: d });
        },
        onError: function(e) {
          if (disposed) return;
          clearTimeout(readyTimer);
          readyTimer = null;
          var code = e && e.data;
          if ((code === 152 || code === 153) && hostIdx === 0) {
            hostIdx = 1;
            post({ type: "host-switch", host: "youtube-nocookie" });
            setTimeout(mountPlayer, 0);
            return;
          }
          post({ type: "error", code: code });
        }
      }
    });
  }

  var shield = document.getElementById("yt-shield");
  if (shield) {
    var lastMoveAt = 0;
    shield.addEventListener("click", function(e) {
      e.preventDefault();
      if (e.detail === 1) post({ type: "surface-click" });
    });
    shield.addEventListener("dblclick", function(e) {
      e.preventDefault();
      post({ type: "surface-dblclick" });
    });
    shield.addEventListener("contextmenu", function(e) {
      e.preventDefault();
    });
    shield.addEventListener("mousemove", function() {
      var now = Date.now();
      if (now - lastMoveAt >= 150) {
        lastMoveAt = now;
        post({ type: "surface-move" });
      }
    });
    shield.addEventListener("keydown", function(e) {
      var k = e.key;
      if (k === " " || k === "f" || k === "F" || k === "Escape" || k === "ArrowLeft" || k === "ArrowRight" || k === "m" || k === "M" || k === "c" || k === "C") {
        e.preventDefault();
        post({ type: "key", key: k });
      }
    });
  }

  window.__sipYtCmd = function(cmd) {
    if (!cmd || !player || !ready || disposed) return;
    try {
      switch (cmd.type) {
        case "play": player.playVideo(); break;
        case "pause": player.pauseVideo(); break;
        case "seek":
          var sec = Math.max(0, Number(cmd.seconds) || 0);
          START_SEC = sec;
          player.seekTo(sec, true);
          break;
        case "setRate":
          desiredRate = Math.min(2, Math.max(0.5, Number(cmd.rate) || 1));
          player.setPlaybackRate(desiredRate);
          break;
        case "setVolume":
          desiredVol = Math.round(Math.min(1, Math.max(0, Number(cmd.volume))) * 100);
          desiredMuted = !!cmd.muted;
          player.setVolume(desiredVol);
          if (desiredMuted) player.mute(); else player.unMute();
          break;
        case "setQuality":
          if (cmd.quality && typeof player.setPlaybackQualityRange === "function") {
            if (cmd.quality === "auto") player.setPlaybackQualityRange("small", "hd2160");
            else {
              player.setPlaybackQualityRange(cmd.quality, "hd2160");
              if (typeof player.setPlaybackQuality === "function") player.setPlaybackQuality(cmd.quality);
            }
          }
          break;
      }
    } catch (_) {}
  };

  function teardown() {
    disposed = true;
    clearTimers();
    try { if (player && typeof player.destroy === "function") player.destroy(); } catch (_) {}
    player = null;
  }
  window.addEventListener("pagehide", teardown);
  window.addEventListener("beforeunload", teardown);

  window.onYouTubeIframeAPIReady = mountPlayer;
  var s = document.createElement("script");
  s.async = true;
  s.src = "https://www.youtube.com/iframe_api";
  s.onerror = function() {
    clearTimers();
    post({ type: "error", code: "api-load" });
  };
  document.head.appendChild(s);
})();
</script>
</body>
</html>`;
}

export type YoutubeEmbedEvent =
  | { type: "ready"; duration: number }
  | { type: "state"; state: number; currentTime: number; duration: number }
  | { type: "time"; currentTime: number; duration: number }
  | { type: "host-switch"; host: string }
  | { type: "surface-click" }
  | { type: "surface-dblclick" }
  | { type: "surface-move" }
  | { type: "key"; key: string }
  | { type: "error"; code: number | string };

export function parseYoutubeEmbedMessage(raw: string): YoutubeEmbedEvent | null {
  try {
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    const t = parsed?.type;
    if (t === "ready") {
      return { type: "ready", duration: Number(parsed.duration) || 0 };
    }
    if (t === "state" && typeof parsed.state === "number") {
      return {
        type: "state",
        state: parsed.state,
        currentTime: Number(parsed.currentTime) || 0,
        duration: Number(parsed.duration) || 0,
      };
    }
    if (t === "time" && typeof parsed.currentTime === "number") {
      return {
        type: "time",
        currentTime: parsed.currentTime,
        duration: Number(parsed.duration) || 0,
      };
    }
    if (t === "host-switch") {
      return { type: "host-switch", host: String(parsed.host ?? "") };
    }
    if (t === "surface-click") return { type: "surface-click" };
    if (t === "surface-dblclick") return { type: "surface-dblclick" };
    if (t === "surface-move") return { type: "surface-move" };
    if (t === "key" && typeof parsed.key === "string") {
      return { type: "key", key: parsed.key };
    }
    if (t === "error") {
      const code = parsed.code;
      return {
        type: "error",
        code: typeof code === "number" || typeof code === "string" ? code : "unknown",
      };
    }
    return null;
  } catch {
    return null;
  }
}

export type YoutubeEmbedCmd =
  | { type: "play" }
  | { type: "pause" }
  | { type: "seek"; seconds: number }
  | { type: "setRate"; rate: number }
  | { type: "setVolume"; volume: number; muted: boolean }
  | { type: "setQuality"; quality: string };

export function buildYoutubeCmdScript(cmd: YoutubeEmbedCmd): string {
  return `window.__sipYtCmd && window.__sipYtCmd(${JSON.stringify(cmd)});`;
}

export function youtubeErrorMessage(code: number | string): string {
  if (code === 100) return "视频不存在或已设为私密";
  if (code === 101 || code === 150) return "作者禁止了嵌入播放";
  if (code === 152 || code === 153) return "YouTube 播放器鉴权受限（错误 " + code + "）";
  if (code === "timeout" || code === "api-load") {
    return "无法连接 YouTube 播放器，请检查网络或代理";
  }
  return `YouTube 播放器加载失败（${String(code)}）`;
}
