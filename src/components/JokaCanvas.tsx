/**
 * [INPUT]: 本机书籍服务提供 Joka 页面。WKWebView 的消息桥传递金句和 PNG。
 * [OUTPUT]: createJokaCanvas 为单个海报工作台提供 Host 和 render（透传离线字体自动回退霞鹜文楷的 `fallbackFont` 标记）。海报署名由 payload.brandName（品牌英文名）提供。
 * [POS]: 仅在第一次请求时加载。新的参数取代旧任务，过期结果不能覆盖预览。超时可重试，禁止换模板。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { cleanup, signal, WebView, type WebViewRef } from "nsh";
import { sipApi } from "../api/client";
import { bookServer } from "../store/bookStore";
import { BRAND } from "../brand";
import type { PosterResult } from "../types";

type Input = Parameters<typeof sipApi.renderPoster>[0];
export function createJokaCanvas() {
  const url=signal("");
  let view:WebViewRef|null=null;
  let ready=false;
  let next=0;
  let job:{ticket:number;payload:Input;resolve:(r:PosterResult)=>void;reject:(e:Error)=>void}|undefined;
  let timer:ReturnType<typeof setTimeout>|undefined;
  cleanup(()=>{
    if(timer)clearTimeout(timer);
    job=undefined;
    view=null;
  });
  function dispatch() {
    if(view && ready && job) view.postMessage(JSON.stringify({type:"render",ticket:job.ticket,payload:{...job.payload,brandName:BRAND.name}}));
  }
  function receive(e:{data:string}){
    let msg:Record<string,any>;
    try {
      msg=JSON.parse(e.data);
    } catch {
      return;
    }
    if(msg.type==="ready"){ready=true;dispatch();return;}
    if(!job || msg.ticket!==job.ticket)return;
    if(timer)clearTimeout(timer);
    const current=job;
    job=undefined;
    if(msg.type==="png" && msg.dataUri?.startsWith("data:image/png;base64,")){
      current.resolve({width:msg.width,height:msg.height,dataUri:msg.dataUri,bytes:Math.floor((msg.dataUri.length-22)*0.75),fallbackFont:Boolean(msg.fallbackFont)});
    }else current.reject(new Error(msg.message||"海报排版失败"));
  }
  async function render(payload:Input):Promise<PosterResult>{
    const ticket=++next;
    const server=bookServer() || (await sipApi.listBooks()).bookServer;
    if(ticket!==next)throw new Error("已切换样式");
    if(!server?.baseUrl)throw new Error("无法加载本地海报模板");
    if(!url())url.set(server.baseUrl+"/joka/index.html");
    return new Promise((resolve,reject)=>{
      if(timer)clearTimeout(timer);
      job?.reject(new Error("已切换样式"));
      job={ticket,payload,resolve,reject};
      timer=setTimeout(()=>{
        if(job?.ticket!==ticket)return;
        job=undefined;
        ready=false;
        view=null;
        url.set("");
        reject(new Error("加载超时，请重试"));
      },12000);
      dispatch();
    });
  }
  function Host(){
    return <If when={url()}>
      <WebView testID="joka-canvas" ref={r=>{view=r;}} src={url()} onMessage={receive}
        style={{position:"absolute",width:1,height:1,left:0,top:0,opacity:0}}/>
    </If>;
  }
  return {Host,render};
}
