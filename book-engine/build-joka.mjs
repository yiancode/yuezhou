/**
 * [INPUT]: Joka 公开源码、esbuild 与Playwright，本机 Chrome。
 * [OUTPUT]: 内嵌离线脚本和 48 款真实缩略图。更新 Joka 后运行 node book-engine/build-joka.mjs。
 * [POS]: 仅开发时读取相邻目录。运行时不依赖外部项目。缩略图的标志与署名取自 brand/brand.json（logo、name），与应用内海报一致。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import {build} from "../../qiaomu-reader/node_modules/esbuild/lib/main.js";
import {chromium} from "playwright";
import {readFile,writeFile} from "node:fs/promises";
import {gzipSync} from "node:zlib";
import {fileURLToPath} from "node:url";
process.chdir(fileURLToPath(new URL("..",import.meta.url)));
const brand=JSON.parse(await readFile("brand/brand.json","utf8"));
const license=await readFile("../joka-mobile/LICENSE","utf8");
const bundle=await build({entryPoints:["book-engine/src/sip-joka.js"],bundle:true,minify:true,write:false,
  target:"safari16",banner:{js:`/*! Joka\n${license} */`}});
const js=bundle.outputFiles[0].text.replaceAll("JOKA JOURNAL","THE JOURNAL").replaceAll("JOKA // RECEIPT NOTE","READING // RECEIPT NOTE");
await writeFile("ext/sip-native/assets/sip-joka.js.gz",gzipSync(Buffer.from(js,"utf8"),{level:9}));
const browser=await chromium.launch({channel:"chrome",headless:true});
try{
  const page=await browser.newPage();
  await page.route("**/*",async route=>{
    const path=new URL(route.request().url()).pathname;
    if(path==="/")return route.fulfill({contentType:"text/html",body:'<!doctype html><meta charset="utf-8"><script src="/joka.js"></script>'});
    if(path==="/joka.js")return route.fulfill({contentType:"application/javascript",body:js});
    if(path==="/joka/logo.png")return route.fulfill({path:brand.logo});
    if(/^\/fonts\/\w+\.(ttf|otf|woff2)$/.test(path))return route.fulfill({path:"ext/sip-native/assets"+path});
    return route.abort();
  });
  page.on("pageerror",e=>console.error(e.message));
  await page.goto("http://localhost/");
  const themes=await page.evaluate(async(brandName)=>{
    const result=[];
    for(const t of window.sipJoka.themes){
      const art=await window.sipJoka.render({theme:t.id,quoteOrig:"风吹过树梢，\n光落在书页上。",quoteZh:"",episodeTitle:"林间笔记",showTitle:"Reading Notes",ratio:"3:4",fontId:"auto",showLogo:true,brandName});
      const small=document.createElement("canvas");
      small.width=162;small.height=216;
      const ctx=small.getContext("2d");
      ctx.imageSmoothingQuality="high";
      ctx.drawImage(art,0,0,162,216);
      result.push({...t,image:small.toDataURL("image/jpeg",0.83)});
      art.width=0;
    }
    return result;
  },brand.nameZh || brand.name);
  if (new Set(themes.map(t=>t.id)).size !== themes.length) throw new Error("模板编号重复");
  const header=`/**
 * [INPUT]: book-engine/build-joka.mjs 读取 Joka 目录并渲染示例。
 * [OUTPUT]: 海报模板名、ID 和预览图。
 * [POS]: 构建生成，供 PosterModal 离线显示。请修改生成器。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */`;
  await writeFile("src/components/JokaThemes.ts",header+"\nexport const jokaThemes = [\n"+themes.map(t=>JSON.stringify(t)).join(",\n")+"\n];\n");
  console.log(themes.length,"themes");
}finally{await browser.close();}
