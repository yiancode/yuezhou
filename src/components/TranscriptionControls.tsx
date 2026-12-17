/**
 * [INPUT]: 识别设置、任务列表、单集 ID、activity store、SipPixelFriend 像素书友与 sipApi 转写命令。
 * [OUTPUT]: EngineDialog 选择本次引擎和语言；TranscriptionProgress 显示紧凑顶栏进度；TranscriptionCraftStage 使用像素小动物（金刚鹦鹉）搭配 4 步流水线、计时/进度与可点击轮换陪伴金句。
 * [POS]: 字幕侧栏与播放器下方共用。选择引擎不修改全局偏好。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { cleanup, computed, Scroll, signal, Text, View } from "nsh";
import { sipApi } from "../api/client";
import { openActivityCenter } from "../store/activity";
import { activeTasks, notify, openSettingsPage, unifiedSettings } from "../store/appStore";
import { recognition } from "../store/transcription";
import type { TaskStatus } from "../types";
import { SIP_ACCENT } from "../utils/tokens";
import { Check, Ico, RefreshCw } from "./Icons";
import { SipButton } from "./SipButton";
import { SipDialog } from "./SipDialog";
import { SipPixelFriend } from "./SipPixelFriend";
import { BRAND_NAME } from "../brand";

const label="text-[13px] font-semibold text-foreground";
const hint="text-[12px] text-muted-foreground";
const languages=[["auto","自动"],["zh","中文"],["en","英语"],["ja","日语"],["ko","韩语"]];

export function EngineDialog(p:{existing:boolean;close:()=>void;start:(choice:string,language:string)=>void}){
  const cfg = () => unifiedSettings();
  const initialCurrent = recognition(cfg());
  const cloud = signal(initialCurrent.engine !== "local");
  const model = signal(initialCurrent.model);
  const services = () => cfg()?.asrPresets ?? [];
  const ready = (id:string) => services().some(s=>s.id===id&&(!s.needsKey||s.hasKey));
  const service = signal(cloud()?initialCurrent.engine:(services().find(s=>ready(s.id))??services()[0])?.id??"");
  const lang = signal(initialCurrent.language);
  const available = () => cloud()?ready(service()):!!cfg()?.localModels?.some(m=>m.id===model()&&m.installed);
  const options = computed(()=>cloud()
    ?services().map(s=>({id:s.id,name:s.name,note:ready(s.id)?"":"未配置"}))
    :(cfg()?.localModels??[]).map(m=>({id:m.id,name:m.name.replace(/（(中文)?推荐）/,""),note:!m.installed?"需下载 "+m.sizeMb+" MB":m.id==="qwen3-asr"?"中文推荐":""})));
  const selected = ()=>cloud()?service():model();
  const langChoices = computed(() => {
    const curLang = recognition(cfg()).language;
    return languages.some(([id])=>id===curLang)?languages:[...languages,[curLang,curLang]];
  });
  function settings(){p.close();openSettingsPage("asr");}
  return <SipDialog
    testID="engine-dialog"
    title={p.existing?"重新识别字幕":"选择识别引擎"}
    subtitle={p.existing?"识别期间可继续阅读。新版需重新翻译和精读。每期只保留上一版，可随时切回。":undefined}
    width={456}
    height={470}
    onClose={p.close}
    footerLeft={<SipButton variant="ghost" label="识别设置" onPress={settings}/>}
    footerRight={<>
      <SipButton variant="secondary" label="取消" onPress={p.close}/>
      <SipButton variant="primary" testID="engine-submit"
        label={()=>available()?(p.existing?"重新识别":"开始识别"):cloud()?"配置服务":"下载模型"}
        onPress={()=>{
          if(!available())return settings();
          const choice=cloud()?service():"local:"+model();
          p.start(choice,lang());p.close();
        }}/>
    </>}
  >
    <View class="flex-row items-center gap-2">
      <SipButton testID="engine-local" label="本机" variant={()=>cloud()?"secondary":"primary"} onPress={()=>cloud.set(false)}/>
      <SipButton testID="engine-cloud" label="云端" variant={()=>cloud()?"primary":"secondary"} onPress={()=>cloud.set(true)}/>
      <Text class={hint}>{cloud()?"音频将发送给所选服务":"在这台 Mac 上识别"}</Text>
    </View>
    <Scroll class="flex-1 min-h-0" contentClass="gap-1">
      <Each of={options()}>{o=><View testID={"engine-"+o().id} role="button" style={{ cursor: "pointer" }} onPress={()=> (cloud()?service:model).set(o().id)}
        class={"flex-row px-3 py-2 items-center rounded-lg gap-2 "+(selected()===o().id?"bg-sip-dot/12":"hover:bg-accent active:opacity-75")}>
        <Text class={"flex-1 "+label}>{o().name}</Text>
        <Text class={hint}>{o().note}</Text>
        <Text class={`text-[13px] font-semibold ${SIP_ACCENT.text}`}>{selected()===o().id?"✓":" "}</Text>
      </View>}</Each>
      <If when={!options().length}><Text class={hint}>请先在识别设置中添加服务。</Text></If>
    </Scroll>
    <View class="flex-row items-center gap-1 flex-wrap">
      <Text class={hint}>音频语言　</Text>
      <Each of={langChoices()}>{l=>
        <SipButton size="xs" testID={"asr-lang-"+l()[0]} label={l()[1]} variant={()=>lang()===l()[0]?"primary":"ghost"} onPress={()=>lang.set(l()[0])}/>
      }</Each>
    </View>
  </SipDialog>;
}

export function TranscriptionProgress(p:{task:()=>TaskStatus}){
  const pending=signal(false);
  const stage=()=>p.task().stage;
  const pct=()=>Math.round(p.task().progress*100);
  async function send(action:"pause"|"resume"|"stop"){
    if(pending())return;
    pending.set(true);
    const key=p.task().id;
    try{
      const {tasks}=await sipApi.controlTranscription(key.slice("transcribe:".length),action);
      const match=tasks.find(t=>t.id===key&&!t.done);
      if(match)activeTasks.update(list=>list.map(t=>t.id===key&&!t.done?match:t));
    }catch(e){notify(String(e),"error");}
    finally{pending.set(false);}
  }
  return <View class="px-3 py-2 gap-2 rounded-lg bg-secondary border border-border/60">
    <View class="flex-row items-center gap-1.5">
      <Text class={"flex-1 min-w-0 line-clamp-1 "+hint}>{p.task().message}</Text>
      <Text class={hint} style={{ fontVariant: ["tabular-nums"] }}>{pct()+"%"}</Text>
      <If when={stage()==="paused"||stage()==="cohere"}>
        <SipButton size="xs" testID="asr-pause" disabled={pending} label={()=>stage()==="paused"?"继续":"暂停"}
          onPress={()=>send(stage()==="paused"?"resume":"pause")}/>
      </If>
      <If when={stage()!=="stopping"&&stage()!=="saving"}>
        <SipButton size="xs" testID="asr-stop" disabled={pending} label="停止" onPress={()=>send("stop")}/>
      </If>
    </View>
    <View class="h-1 rounded-full bg-black/[0.07] dark:bg-white/[0.1] overflow-hidden">
      <View class="h-full rounded-full bg-sip-dot" style={{width:`${pct()}%`}}/>
    </View>
  </View>;
}

const TRANSCRIBE_TIPS: readonly { text: string; by: string }[] = [
  { text: "等待时可直接点左侧播放按钮先听起来，转写会在后台安静完成。", by: "边听边等" },
  { text: "可以随时切去逛「随机漫步」或读其他文章，转写不会中断。", by: "后台运行" },
  { text: "听一档好播客，像在深夜和智者并肩散步。", by: BRAND_NAME },
  { text: "转写完成后自动写入本机缓存，下次打开即刻秒看。", by: "本地缓存" },
  { text: "把百本好书读透，胜过草草翻千本。", by: "纳瓦尔" },
  { text: "信息越便宜，判断越稀缺。", by: "查理·芒格" },
  { text: "转写好后可一键开启双语对照、AI 导读、图文卡片与跟读练习。", by: "下一步" },
];

const TRANSCRIBE_STEPS = [
  { label: "提取音频" },
  { label: "语音识别" },
  { label: "断句校对" },
  { label: "写入字幕" },
] as const;

export function resolveTranscribeStepIndex(stage: string, progress: number): number {
  const s = (stage || "").toLowerCase();
  if (s === "saving" || progress >= 0.95) return 3;
  if (s === "aligning" || s === "postprocess" || progress >= 0.86) return 2;
  if (s === "download" || s === "preparing" || s === "extract" || progress < 0.06) return 0;
  return 1;
}

function formatElapsedClock(sec: number): string {
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

/**
 * Serene pixel-friend transcription stage shown when an episode has no transcript yet.
 * Replaces empty white space with the transcript pixel friend, 4-step pipeline, elapsed timer, pause/stop controls, and rotating companion tips.
 */
export function TranscriptionCraftStage(p: {
  task: () => TaskStatus;
  engineLabel?: string;
  durationLabel?: string;
  compact?: boolean;
}) {
  const pending = signal(false);
  const elapsedSec = signal(0);
  const tipIdx = signal(0);

  const startedAt = Date.now();
  const clockTimer = setInterval(() => {
    if (p.task().stage !== "paused") {
      elapsedSec.set(Math.max(0, Math.floor((Date.now() - startedAt) / 1000)));
    }
  }, 1000);
  const tipTimer = setInterval(() => {
    tipIdx.set((tipIdx() + 1) % TRANSCRIBE_TIPS.length);
  }, 8500);
  cleanup(() => {
    clearInterval(clockTimer);
    clearInterval(tipTimer);
  });

  const stage = () => p.task().stage;
  const paused = () => stage() === "paused";
  const pct = () => Math.max(0, Math.min(100, Math.round(p.task().progress * 100)));
  const activeStep = () => resolveTranscribeStepIndex(stage(), p.task().progress);
  const currentTip = () => TRANSCRIBE_TIPS[tipIdx() % TRANSCRIBE_TIPS.length];

  async function send(action: "pause" | "resume" | "stop") {
    if (pending()) return;
    pending.set(true);
    const key = p.task().id;
    try {
      const { tasks } = await sipApi.controlTranscription(key.slice("transcribe:".length), action);
      const match = tasks.find((t) => t.id === key && !t.done);
      if (match) activeTasks.update((list) => list.map((t) => (t.id === key && !t.done ? match : t)));
    } catch (e) {
      notify(String(e), "error");
    } finally {
      pending.set(false);
    }
  }

  return (
    <View
      testID="transcription-craft-stage"
      class={
        p.compact
          ? "w-full items-center justify-center py-6 px-5 gap-4"
          : "w-full items-center justify-center py-10 px-6 gap-5"
      }
      style={{ maxWidth: 420 }}
    >
      <SipPixelFriend kind="transcript" compact={p.compact} />

      <View class="items-center gap-1.5 w-full">
        <Text class="text-[14.5px] font-semibold text-foreground text-center">
          {paused() ? "已暂停转写" : p.task().message || "正在聆听并转写音频…"}
        </Text>
        <Text
          class="text-[11.5px] text-muted-foreground text-center"
          style={{ fontVariant: ["tabular-nums"] }}
        >
          {() => {
            const parts = [
              `${pct()}%`,
              `已用 ${formatElapsedClock(elapsedSec())}`,
              p.engineLabel || "",
              p.durationLabel ? `总长 ${p.durationLabel}` : "",
            ].filter(Boolean);
            return parts.join(" · ");
          }}
        </Text>
      </View>

      {/* Progress Track */}
      <View class="w-full gap-2">
        <View class="h-1.5 rounded-full bg-black/[0.06] dark:bg-white/[0.1] overflow-hidden">
          <View
            class={paused() ? "h-full rounded-full bg-muted-foreground/50" : "h-full rounded-full bg-sip-dot"}
            style={{ width: `${Math.max(4, pct())}%` }}
          />
        </View>

        {/* 4-Step Pipeline */}
        <View class="flex-row items-center justify-between pt-1">
          {TRANSCRIBE_STEPS.map((st, idx) => {
            const done = () => idx < activeStep();
            const active = () => idx === activeStep();
            return (
              <View class="flex-row items-center gap-1">
                <If
                  when={done()}
                  else={
                    <View
                      class={`w-1.5 h-1.5 rounded-full ${
                        active()
                          ? paused()
                            ? "bg-muted-foreground"
                            : "bg-sip-dot"
                          : "bg-border"
                      }`}
                    />
                  }
                >
                  <Ico icon={Check} size={11} class="text-emerald-600 dark:text-emerald-400" />
                </If>
                <Text
                  class={`text-[11px] ${
                    active()
                      ? "font-medium text-foreground"
                      : done()
                        ? "text-muted-foreground"
                        : "text-muted-foreground/60"
                  }`}
                >
                  {st.label}
                </Text>
              </View>
            );
          })}
        </View>
      </View>

      {/* Controls */}
      <View class="flex-row items-center justify-center gap-2">
        <If when={stage() === "paused" || stage() === "cohere"}>
          <SipButton
            size="sm"
            testID="asr-pause"
            variant="secondary"
            disabled={pending}
            label={() => (stage() === "paused" ? "继续转写" : "暂停")}
            onPress={() => send(stage() === "paused" ? "resume" : "pause")}
          />
        </If>
        <SipButton
          size="sm"
          variant="ghost"
          label="后台任务"
          onPress={() => openActivityCenter()}
        />
        <If when={stage() !== "stopping" && stage() !== "saving"}>
          <SipButton
            size="sm"
            testID="asr-stop"
            variant="ghost"
            disabled={pending}
            label="停止"
            onPress={() => send("stop")}
          />
        </If>
      </View>

      {/* Clickable Rotating Companion Card (No Left Vertical Bar) */}
      <View
        role="button"
        onPress={() => tipIdx.set((tipIdx() + 1) % TRANSCRIBE_TIPS.length)}
        style={{ cursor: "pointer" }}
        class="w-full rounded-xl border border-border bg-muted/50 hover:bg-muted/80 active:opacity-80 px-3.5 py-3 gap-1.5"
      >
        <Text class="text-[12px] leading-[19px] text-foreground/90">
          {currentTip().text}
        </Text>
        <View class="flex-row items-center justify-between">
          <Text class="text-[11px] text-muted-foreground">—— {currentTip().by}</Text>
          <View class="flex-row items-center gap-1">
            <Ico icon={RefreshCw} size={10} class="text-muted-foreground" />
            <Text class="text-[10.5px] text-muted-foreground">点击换一条</Text>
          </View>
        </View>
      </View>
    </View>
  );
}
