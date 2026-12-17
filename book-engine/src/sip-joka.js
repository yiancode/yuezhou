/**
 * [INPUT]: Joka 的原版 Canvas 渲染器、主题目录、灵感画廊、组合生成器及 Sip 本机字体。
 * [OUTPUT]: 生成原尺寸 PNG；可选字体离线或拉取失败时自动清理失败缓存并回退内嵌霞鹜文楷出图。构建脚本复用同一入口生成模板缩略图。
 * [POS]: 只接收宿主发来的金句与署名（payload.brandName，由宿主按品牌传入）。无网络字体，不向页面插入用户文本。注意：本仓库的 ext/sip-native/assets/sip-joka.js.gz 在无法重建时对同一行做了等价修补，下次用 build-joka.mjs 重建即与源码一致。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { renderPosterCanvas } from "../../../joka-mobile/src/core/renderer";
import { POSTER_THEMES, POSTER_RATIOS, DEFAULT_AUTHOR, DEFAULT_TYPOGRAPHY, DEFAULT_QR_CODE } from "../../../joka-mobile/src/core/themes";

import { CURATED_LOOKBOOK_SHOWCASE, generateLookbookBatch } from "../../../joka-mobile/src/core/lookbookGenerator";

const recipes = new Map();
const featured = {
  "magazine-editorial":"窗畔柔光", "keynote-spotlight":"星际地平", "silk-gallery":"丝绸流体",
  "bauhaus-cobalt":"建筑蓝图", "acid-neon-zine":"孔版双色", "receipt-memo":"深夜小票",
  "calendar-prism":"水磨石历", "dappled-washi":"远山墨韵", "placard-ribbon":"等高地形",
  "chat-grid":"玻璃折光", "sunset-silk":"焦糖余晖",
};
// 让图案铺满画面，避免原卡片遮住光影。
const fullPage = {
  "magazine-editorial":"broadsheet", "keynote-spotlight":"cinema",
  "silk-gallery":"letterpress", "bauhaus-cobalt":"swiss",
  "placard-ribbon":"bookpage", "chat-grid":"swiss",
};
for (const [id,name] of Object.entries(featured)) {
  const preset=CURATED_LOOKBOOK_SHOWCASE.find(r=>r.id==="curated-"+id);
  if(!preset) throw new Error("未找到 Joka 画廊方案 "+id);
  const key = id==="receipt-memo" ? "midnight-slip" : id==="sunset-silk" ? "caramel" : id;
  recipes.set(key,{...preset,name,themeId:fullPage[id] ?? preset.themeId});
}
// 固定组合，保证缩略图、预览和导出使用同一配方。
for(const [seed,theme,background,id,name] of [
  [3,"tategaki","ink-mountain","verse","山水竖笺"],
  [5,"obsidian","sun-halo","halo","日蚀光环"],
  [6,"swiss","risograph-duo","duo","双色印刷"],
  [8,"ticket","peach-aura","stub","桃色票根"],
  [15,"polaroid","lavender-fog","instant","树影相纸"],
]){
  const preset=generateLookbookBatch({filter:"all",seed,batchSize:32})
    .find(r=>r.themeId===theme && r.background.presetId===background);
  if(!preset) throw new Error("未找到 Joka 组合 "+id);
  recipes.set(id,{...preset,name});
}
const fontMap={"lxgw-wenkai":"wenkai","zhuque-fangsong":"zhuque","noto-sans-sc":"sans","noto-serif-sc":"serif","smiley-sans":"smiley"};
const files = {zhuque:"zhuque.woff2",wenkai:"wenkai.ttf",serif:"notoserif.otf",sans:"notosans.otf",smiley:"smiley.ttf"};
const loads = new Map();
function loadFont(id) {
  if (!loads.has(id)) {
    const job = (async () => {
      const face = await new FontFace("Sip" + id, `url("/fonts/${files[id]}")`).load();
      document.fonts.add(face);
    })().catch((err) => {
      if (loads.get(id) === job) loads.delete(id);
      throw err;
    });
    loads.set(id, job);
  }
  return loads.get(id);
}
function loadFontWithTimeout(id, ms) {
  let timer;
  const job = loadFont(id);
  return Promise.race([
    job,
    new Promise((_, reject) => {
      timer = setTimeout(() => {
        if (loads.get(id) === job) loads.delete(id);
        reject(new Error("字体下载超时"));
      }, ms);
    }),
  ]).finally(() => clearTimeout(timer));
}
const logo = new Image();
logo.src="/joka/logo.png";
const graphic = new Set(["swiss-poster","acid-zine","swiss","klein","spotlight-card","terminal","receipt-memo","apple-note","chat","vinyl","magazine-cover"]);
const brush = new Set(["washi","letterpress","notebook","calendar","tategaki"]);
const send = payload => window.nsh?.postMessage(JSON.stringify(payload));

async function render(p) {
  const recipe=recipes.get(p.theme);
  const theme=POSTER_THEMES.find(t=>t.id===(recipe?.themeId ?? p.theme));
  const ratio=POSTER_RATIOS.find(r=>r.id===p.ratio);
  let font=files[p.fontId]?p.fontId:(fontMap[recipe?.fontId] ?? (brush.has(theme.id)?"wenkai":graphic.has(theme.id)?"sans":"serif"));
  let fallbackFont=false;
  try {
    await (font==="wenkai"?loadFont(font):loadFontWithTimeout(font,8500));
  } catch (err) {
    if(font==="wenkai") throw err;
    font="wenkai";
    fallbackFont=true;
    await loadFont("wenkai");
  }
  if(p.showLogo) await logo.decode();
  const orig=p.quoteOrig.trim(), zh=p.quoteZh.trim();
  const text=[orig,zh!==orig?zh:""].filter(Boolean).join("\n\n");
  const n=Array.from(text).length;
  const short=n<=24;
  const latin=short && /^[\x20-\x7e\s]+$/.test(text);
  const typography={...DEFAULT_TYPOGRAPHY,exportScale:1,
    showAttribution:true,showKicker:!!p.showTitle,
    fontScale:latin?2.32:short?1.8:n<65?1.43:1.2,
    lineHeight:short?1.32:1.68,
    letterSpacing:latin?-1:0.5,
    decorMarkStyle:graphic.has(theme.id)?"none":"theme",
    ...(recipe && {
      background:recipe.background,lightOverlay:recipe.lightOverlay,
      highlightStyle:recipe.highlightStyle,dropCap:!!recipe.dropCap && !short,
      paperStack:!!recipe.paperStack,paperTexture:recipe.paperTexture ?? "auto",
      cardSurface:recipe.cardSurface ?? "theme",cardRadius:recipe.cardRadius ?? "theme",
      framePresentation:recipe.framePresentation ?? "flat",
    }),
    bookmarkRibbon:false,panguSpacing:false,
  };
  const author={...DEFAULT_AUTHOR,enabled:p.showLogo,name:String(p.brandName||""),showDate:false};
  const url=/^https?:\/\//.test(p.shareUrl)?p.shareUrl:"";
  const res=renderPosterCanvas({
    text, attribution:[p.episodeTitle,p.timeLabel].filter(Boolean).join("   ·   "), kicker:p.showTitle,
  }, theme, {family:"Sip"+font,weight:graphic.has(theme.id)?700:400,sans:font==="sans"||font==="smiley"}, ratio, typography,
    {author,avatarImage:p.showLogo?logo:null,qrCode:{...DEFAULT_QR_CODE,enabled:!!url,content:url}});
  if(res.truncated) throw new Error("文字太长，请缩短选段或调整比例");
  res.canvas.dataset.fallbackFont=fallbackFont?"1":"";
  return res.canvas;
}
window.sipJoka = {render,themes:POSTER_THEMES.map(({id,name})=>({id,name})).concat(Array.from(recipes,([id,r])=>({id,name:r.name})))};
window.addEventListener("message", async e=>{
  if(e.source && e.source!==window)return;
  const job=typeof e.data==="string"?JSON.parse(e.data):e.data;
  if(!job || job.type!=="render")return;
  try {
    const canvas=await render(job.payload);
    send({type:"png",ticket:job.ticket,width:canvas.width,height:canvas.height,dataUri:canvas.toDataURL("image/png"),fallbackFont:canvas.dataset.fallbackFont==="1"});
  } catch(err) {send({type:"failed",ticket:job.ticket,message:String(err.message||err)});}
});
send({type:"ready"});
