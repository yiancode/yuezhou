/**
 * [INPUT]: sipApi 的本地 MCP 状态与测试接口，NSH 语言和剪贴板。
 * [OUTPUT]: SettingsBrainMcpSection 提供安装指引和五种工具的提问示例。
 * [POS]: 按工具 ID 匹配界面文案。服务端仍使用原始英文说明。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { Clipboard, locale, signal, Text, View } from "nsh";
import { availableLocales } from "nsh/i18n";
import { sipApi } from "../api/client";
import { notify } from "../store/appStore";
import type { McpStatusPayload } from "../types";
import { Copy } from "./Icons";
import { SipButton } from "./SipButton";
import { BRAND, BRAND_NAME, BRAND_NAME_EN } from "../brand";

const examples:Record<string,Record<string,[string,string]>>={
  zh:{
    sip_search_knowledge:["搜索阅读记录","帮我找出文章、书摘和播客里关于习惯养成的内容。"],
    sip_list_highlights:["整理划线","列出我最近的 10 条划线，按主题归类。"],
    sip_get_document:["读一篇文章","打开刚才找到的第一篇文章，结合我的批注总结重点。"],
    sip_get_ambient_connections:["找相关笔记","我在写一篇关于专注力的文章，哪些旧笔记值得参考？"],
    sip_add_highlight:["保存金句",`把「每天留十分钟，回顾今天读过的内容」存到 ${BRAND_NAME}。`],
  },
  en:{
    sip_search_knowledge:["Search your library","Find articles, quotes and podcast notes on building habits."],
    sip_list_highlights:["Organize highlights","Group my 10 most recent highlights by topic."],
    sip_get_document:["Read an article","Summarize the first article you found, including my notes."],
    sip_get_ambient_connections:["Connect notes","Which of my old notes could help me write about focus?"],
    sip_add_highlight:["Save a quote",`Save ‘Spend ten minutes reviewing what you read today’ to ${BRAND_NAME_EN}.`],
  },
};
function copyFor(name:string){
  const lang=locale().split(/[-_]/)[0];
  const supported=availableLocales().some(l=>l.split(/[-_]/)[0]===lang);
  return (supported&&examples[lang]?.[name])||examples.zh[name];
}
const card="rounded-2xl border border-border bg-card p-5 gap-3";
const heading="text-[15px] font-semibold text-foreground";
const hint="text-[12px] leading-[19px] text-[#716C65] dark:text-[#BFB9B0]";
export function SettingsBrainMcpSection(){
  const info=signal<McpStatusPayload|null>(null);
  const advanced=signal(false), testing=signal(false), status=signal("");
  void sipApi.getMcpStatus().then(res=>info.set(res)).catch(()=>status.set(`未能读取连接信息，请重新打开 ${BRAND_NAME}。`));
  async function copy(value:string){
    try {
      if(await Clipboard.write({text:value})==="failed")throw new Error();
      notify("已复制");
    }catch{notify("复制失败，请重试","error");}
  }
  function instructions(){
    const path=info()?.configFile;
    if(!path)return;
    return copy(`请帮我在这台电脑上把 ${BRAND_NAME} 接入当前 Agent。先检查当前客户端是否支持连接本机的 Streamable HTTP MCP 和自定义 Authorization 请求头。不支持就说明原因，不要对外开放服务。读取本机配置文件「${path}」中的 url 和 authorization，确认地址只指向本机。按当前客户端的配置格式添加或更新名为 ${BRAND.slug} 的 MCP，Authorization 使用文件中的完整值。保留其他配置，不要在聊天或日志中展示密钥，不要提交到项目。完成后只列出工具名验证连接，不读取我的笔记。如需手动授权或重启，请告诉我。`);
  }
  async function test(){
    testing.set(true);
    try {
      const res=await sipApi.selfTestMcp();
      info.set(res.status);
      status.set(res.ok?"连接正常，可使用 "+res.toolsCount+" 个工具。":`连接失败，请重新打开 ${BRAND_NAME}。`);
    }catch{status.set(`暂时无法连接，请重新打开 ${BRAND_NAME} 后再试。`);}
    finally{testing.set(false);}
  }
  return <View class="gap-4">
    <View class={card}>
      <View class="flex-row items-center justify-between gap-3">
        <Text class={heading}>将 {BRAND_NAME} 连接到 AI 助手</Text>
        <SipButton testID="mcp-instructions" label="复制给 Agent 安装" icon={Copy} variant="primary" onPress={instructions}
          disabled={()=>!info()?.running||!info()?.configFile}/>
      </View>
      <Text class={hint}>复制安装说明，粘贴到这台电脑上的 AI 助手，按提示完成连接。使用时请保持 {BRAND_NAME} 打开。</Text>
      <Text class={hint}>适用于支持本机 MCP 的客户端，如 Claude Code、Codex 和 Antigravity。WorkBuddy、豆包工作请先确认当前版本支持本机连接。</Text>
      <Text class={hint}>连接后，助手可以读取文章和笔记，也可以新增金句。请只连接你信任的助手。</Text>
      <View class="flex-row items-center gap-2">
        <SipButton testID="mcp-more" size="xs" variant="ghost" label={()=>advanced()?"收起高级设置":"高级设置"} onPress={()=>advanced.update(v=>!v)}/>
        <If when={advanced()}><SipButton label="测试 MCP" loading={testing} size="xs" onPress={test}/></If>
        <If when={!!status()}><Text class={hint}>{status()}</Text></If>
      </View>
      <If when={advanced()&&!!info()?.running}>
        <Text class={hint}>服务地址　{info()?.endpointUrl}</Text>
        <Text class={hint}>配置文件　{info()?.configFile}</Text>
        <Text class={hint}>手动配置含访问密钥。仅粘贴到本机设置，请勿发到聊天或分享。</Text>
        <View class="flex-row items-center gap-2">
          <SipButton size="xs" label="复制 Claude Code 命令" onPress={()=>{
            const s=info()!;
            void copy(`claude mcp add --transport http ${BRAND.slug} "${s.endpointUrl}" --header "Authorization: Bearer ${s.token}"`);
          }}/>
          <SipButton size="xs" label="复制 JSON 配置" onPress={()=>{
            const s=info()!;
            void copy(JSON.stringify({mcpServers:{[BRAND.slug]:{url:s.endpointUrl,headers:{Authorization:"Bearer "+s.token}}}},null,2));
          }}/>
        </View>
      </If>
    </View>
    <View class={card}>
      <Text class={heading}>试试这样问</Text>
      <Each of={(info()?.tools||[]).filter(t=>!!copyFor(t.name))}>{tool=>
        <View class="flex-row items-center gap-3 border-t border-border pt-3">
          <View class="flex-1 gap-1">
            <Text class="text-[13px] font-medium text-[#33302B] dark:text-[#F0EDE7]">{copyFor(tool().name)[0]}</Text>
            <Text class={hint}>{copyFor(tool().name)[1]}</Text>
          </View>
          <SipButton size="xs" variant="ghost" label="复制" icon={Copy} onPress={()=>copy(copyFor(tool().name)[1])}/>
        </View>
      }</Each>
    </View>
  </View>;
}
