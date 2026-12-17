/**
 * [INPUT]: List 回收字幕行。study 共享查找、校准、跟读与循环。restoreTranscript 交换两版字幕。TranscriptionControls 提供换引擎重转和任务操作。recognition 读取模型、语言和可用引擎。SelectionBar 显示整句与选段工具。WordCard 保存字幕原句、译文和起止时间。SIP_ACCENT 提供品牌橙。使用 Overlay、signal、Text、View, appStore, types, utils/format, Icons, SipPixelFriend
 * [OUTPUT]: exports MediaTranscriptBody reusable synced bilingual transcript view with progressive-disclosure transcription & quote actions
 * [POS]: Shared transcript view mounted inside MediaCompanionPanel (side mode) or directly below player (below mode)
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { EngineDialog, TranscriptionCraftStage, TranscriptionProgress } from "./TranscriptionControls";
import { recognition } from "../store/transcription";
import { SelectionBar } from "./SelectionTools";
import { mediaPassage,translateTool } from "../store/selection";
import { parseHighlightColor } from "../utils/textHighlights";
import { createProgrammaticScrollGuard, isVerticalWheelIntent } from "../utils/scrollFollowIntent";
import { isUpcomingOrLiveError } from "../utils/subtitlePieces";
import { ShadowingBar } from "./ShadowingBar";
import { LookupSentence, wordCardsEnabled } from "./WordCard";
import { SIP_ACCENT } from "../utils/tokens";
import { Clipboard, Overlay,type Bounds, computed, List, signal, Text, View,effect,untracked,type ListRef } from "nsh";
import {Input} from "nsh/base";
import {finding,findTick,playbackTime,loopLine,shadowMode,matches,pane,editLine,missing} from "../store/study";
import {Search,ChevronUp,ChevronDown,X} from "./Icons";
import {
  activeTasks,
  cancelTranslateEpisode,
  fetchOfficialTranscript,
  getMediaAiJob,
  restoreTranscript,
  companionPrefs,
  notify,
  openSettingsPage,
  highlights,
  retranslateEpisodeLine,
  sipSettings,
  startEpisodeTranscribe,
  transcriptFetchErrors,
  translateActiveEpisode,
  unifiedSettings,
} from "../store/appStore";
import type { EpisodeDetail } from "../types";
import { isNonChineseText } from "../utils/bilingual";
import {
  resolveEnglishFontFamily,
  resolveEnglishFontSize,
  resolveFontFamily,
} from "../utils/fonts";
import { formatClock } from "../utils/format";
import {
  Copy,
  Cpu,
  Feather,
  Highlighter,
  Ico,
  ImageIcon,
  Languages,
  RefreshCw,
} from "./Icons";
import { SipPixelFriend } from "./SipPixelFriend";
import { SipButton } from "./SipButton";

export interface MediaTranscriptBodyProps {
  detail: () => EpisodeDetail;
  activeSegmentIndex: () => number;
  autoFetchingSub: () => boolean;
  enginePickerOpen: () => boolean;
  setEnginePickerOpen: (v: boolean) => void;
  onSeek: (sec: number) => void;
  embedded?: boolean;
}

export function MediaTranscriptBody(props: MediaTranscriptBodyProps) {
  // 点操作按钮会先清空系统选区。保留明确可见的选段，直到用户切换或改用整句。
  const excerpt = signal<{episode:string;index:number;text:string}|null>(null);
  const anchor=signal<Bounds|null>(null);
  const savedColors=computed(()=>{
    const id=props.detail().episode.id;
    const result=new Map<number,string>();
    for(const h of highlights()){
      if(h.sourceKind==="media"&&h.sourceId===id&&h.timestampSec!=null){
        const start=h.anchorJson?.includes('"start"')?h.positionOrder:h.timestampSec;
        if(start!=null&&!result.has(start))result.set(start,parseHighlightColor(h.color,h.note).dot);
      }
    }
    return result;
  });
  const selectedLineIdx = signal<number | null>(null);
  const current = computed(() => recognition(unifiedSettings()));
  const retranslatingIdx = signal<number | null>(null);
  const startingTranscribe = signal(false);
  const restoring = signal(false);
  const changing = () => {
    const epId = props.detail().episode.id;
    return Boolean(
      translateTask() ||
      retranslatingIdx() !== null ||
      getMediaAiJob("deep", epId) ||
      getMediaAiJob("guide", epId) ||
      startingTranscribe() ||
      restoring()
    );
  };

  async function restore() {
    const {episode, previousTranscript} = props.detail();
    if (!previousTranscript || changing() || transcribeTask()) return;
    restoring.set(true);
    try {
      if (await restoreTranscript(episode.id, previousTranscript)) {
        selectedLineIdx.set(null);
        excerpt.set(null);
      }
    } finally { restoring.set(false); }
  }

  const activeFontFamily = computed(() => resolveFontFamily(companionPrefs().subtitleFont));
  const activeEnglishFontFamily = computed(() =>
    resolveEnglishFontFamily(sipSettings().englishFontFamily, companionPrefs().subtitleFont)
  );
  const subMode = computed(() => sipSettings().subtitleMode || "bilingual");
  const zhFirst = computed(() => (sipSettings().subtitleOrder || "zh-first") === "zh-first");
  const subFontSize = computed(() => sipSettings().subtitleFontSize || 15);
  const origFontForLine = (txt: string) =>
    isNonChineseText(txt) ? activeEnglishFontFamily() : activeFontFamily();
  const origSizeForLine = (txt: string, hasZh: boolean) => {
    const base = hasZh ? Math.max(12, subFontSize() - 2) : subFontSize();
    return isNonChineseText(txt)
      ? resolveEnglishFontSize(base, sipSettings().englishFontSizeOffset, 11, 28)
      : base;
  };

  const translateTask = computed(() => {
    const id = props.detail().episode.id;
    return activeTasks().find((t) => t.id === `translate:${id}` && !t.done) ?? null;
  });

  const transcribeTask = computed(() => {
    const id = props.detail().episode.id;
    return activeTasks().find((t) => t.id === `transcribe:${id}` && !t.done) ?? null;
  });

  const upcomingLiveMsg = computed(() => {
    const id = props.detail().episode.id;
    const failedTaskErr = activeTasks().find((t) => t.id === `transcribe:${id}` && t.done && t.error)?.error;
    const fetchErr = transcriptFetchErrors()[id];
    const msg = failedTaskErr || fetchErr || "";
    return isUpcomingOrLiveError(msg) ? msg : null;
  });
  const recheckingUpcoming = signal(false);
  const copiedAll = signal(false);

  const hasZhTranslation = computed(() => {
    const zh = props.detail().zh;
    return Boolean(zh && zh.some((line) => Boolean(line && line.trim())));
  });

  const zhEngineLabel = computed(() => {
    const eng = props.detail().zhEngine;
    if (eng === "shared") return "社区共享双语";
    if (eng === "llm") return "AI 语境精翻";
    if (eng === "google") return "机器翻译（旧版）";
    if (eng === "youtube") return "YouTube 官方中字";
    if (hasZhTranslation()) return "中英双语字幕";
    return "暂无中文对照";
  });

  async function start(skipShared:boolean,choice?:string,languageOverride?:string) {
    if(startingTranscribe()||transcribeTask())return;
    const selected=recognition(unifiedSettings(),choice);
    const {engine,model}=selected;
    const language=languageOverride||selected.language;
    if(choice && selected.unavailable){openSettingsPage("asr");return;}
    if(engine==="local" && !selected.installed){ openSettingsPage("asr"); return; }
    startingTranscribe.set(true);
    try {
      await startEpisodeTranscribe(props.detail().episode.id,{engine,model,language},skipShared);
    } finally {startingTranscribe.set(false);}
  }

  let list:ListRef|undefined;
  let lastFollowedKey = "";
  const scrollGuard = createProgrammaticScrollGuard();
  const query=signal(""),hit=signal(0),follow=signal(true);
  const results=computed(()=>matches(props.detail().transcript?.segments??[],props.detail().zh,query()));
  const lacks=computed(()=>
    translateTask() || transcribeTask() || !hasZhTranslation()
      ? 0
      : missing(props.detail()).length
  );
  const timeAt=(v:number)=>playbackTime(v,props.detail().study);
  const target=()=>finding()&&query().trim()?results()[hit()]:-1;
  function focusLine(i:number, animated = false){
    if(i>=0 && i<(props.detail().transcript?.segments.length??0)){
      scrollGuard.markProgrammatic();
      list?.scrollToIndex({index:i,animated,viewPosition:0.38});
    }
  }
  function step(dir:number){
    const count=results().length;
    if(count){hit.set((hit()+dir+count)%count);focusLine(results()[hit()]);}
  }
  effect(()=>{
    const tick=findTick();
    if(tick && finding())untracked(()=>{query.set("");hit.set(0);});
    if(finding()){lastFollowedKey="";}
    if(!finding()){query.set("");hit.set(0);}
  });
  effect(()=>{
    const j=target();
    if(j!==undefined&&j>=0){lastFollowedKey="";untracked(()=>focusLine(j, false));}
  });
  effect(()=>{
    if(finding() || !follow()) return;
    const i=props.activeSegmentIndex();
    if(i>=0)untracked(()=>{
      const epId = props.detail().episode.id;
      const fk = epId + ":" + i;
      if (fk !== lastFollowedKey) {
        const smooth = lastFollowedKey.startsWith(epId + ":");
        lastFollowedKey = fk;
        focusLine(i, smooth);
      }
    });
  });
  let key="";
  effect(()=>{
    const d=props.detail(),next=d.episode.id+":"+d.study?.revision;
    if(next===key)return;
    key=next;lastFollowedKey="";anchor.set(null);query.set("");hit.set(0);selectedLineIdx.set(null);excerpt.set(null);loopLine.set(null);follow.set(true);
  });
  function renderSegments() {
    const det = props.detail;
    return (
      <List class="flex-1" testID="subtitle-list" contentClass="px-2 py-2 gap-1" ref={r=>{list=r;}}
        each={det().transcript?.segments??[]} estimatedItemSize={86} keyExtractor={(_,i)=>String(i)}
        onScrollDragStart={()=>{scrollGuard.clear();follow.set(false);lastFollowedKey="";anchor.set(null);}}
        onWheel={(e: any)=>{
          if(scrollGuard.isProgrammatic())return;
          const dx = typeof e?.deltaX === "number" ? e.deltaX : 0;
          const dy = typeof e?.deltaY === "number" ? e.deltaY : 1;
          if(!isVerticalWheelIntent({deltaX: dx, deltaY: dy}))return;
          follow.set(false);lastFollowedKey="";anchor.set(null);
        }}>
          {(seg, idx) => {
            const zhLine = () => det().zh?.[idx()] ?? null;
            const isPlayingLine = () => props.activeSegmentIndex() === idx();
            const isFocused = () => selectedLineIdx() === idx();
            const term = () => {
              const saved = excerpt();
              return saved?.episode===det().episode.id && saved.index===idx() && (seg().text.includes(saved.text)||zhLine()?.includes(saved.text))
                ? saved.text : "";
            };
            const quote = () => term() || seg().text;
            const select=(text:string,b?:Bounds|null)=>{
              follow.set(false);
              excerpt.set({episode:det().episode.id,index:idx(),text});
              selectedLineIdx.set(idx());anchor.set(b??null);
            };
            const close=()=>anchor.set(null);
            const passage=()=>mediaPassage(det(),idx(),quote());
            const controls=(inline:boolean)=><SelectionBar inline={inline} prefix={"subtitle-"+idx()} passage={passage}
              close={close} canLookup={/[a-zA-Z]/.test(quote())}/>;
            const source = () => ({
              sentence:seg().text, sentenceZh:zhLine()||undefined,
              episodeId:det().episode.id,episodeTitle:det().episode.title,
              showTitle:det().show?.title||det().episode.showTitle||"",
              start:seg().start,end:seg().end,
            });
            const timeStr = () => formatClock(timeAt(seg().start));
            return (
              <View
                class={
                  target()===idx()
                    ? "rounded-xl border border-amber-300/60 dark:border-amber-700/60 bg-[#FFF1C7] dark:bg-[#494029] px-3 py-2.5 gap-2"
                    : isPlayingLine()
                      ? "rounded-xl border border-sip-dot/30 bg-sip-dot/10 px-3 py-2.5 gap-2"
                      : isFocused()
                        ? "rounded-xl border border-border bg-card px-3 py-2.5 gap-2"
                        : "rounded-xl border border-transparent px-3 py-2.5 hover:bg-accent gap-2"
                }
              >
                <View class="flex-row gap-2.5 items-start">
                  <View role="button" testID={`subtitle-line-${idx()}`} accessibilityLabel={"从 "+timeStr()+" 播放"}
                    class="py-1 hover:bg-black/[0.04] rounded" onPress={()=>{
                      anchor.set(null);excerpt.set(null);selectedLineIdx.set(idx());props.onSeek(timeAt(seg().start));
                    }}>
                  <Text
                    class="text-[11px] font-mono text-sip-accent pt-1"
                    style={{ width: seg().start>=3600?56:40 }}
                  >
                    {timeStr()}
                  </Text>
                  <If when={savedColors().get(seg().start)}>{color=>
                    <View class="h-0.5 rounded-full mt-0.5" style={{width:26,backgroundColor:color()}}/>}
                  </If>
                  </View>
                  <View class="flex-1 gap-1">
                    <If when={Boolean(seg().speaker)}>
                      <Text class="text-[11px] font-semibold text-muted-foreground">
                        {seg().speaker}
                      </Text>
                    </If>

                    <If when={zhFirst() && subMode() !== "en" && Boolean(zhLine())}><View selectable onSelectionChange={e=>{if(e.dragging)follow.set(false);else if(e.text.trim())select(e.text.trim(),e.pageBounds);}}>
                      <Text
                        class="text-foreground"
                        style={{
                          fontSize: subFontSize(),
                          lineHeight: Math.round(
                            subFontSize() * companionPrefs().subtitleLineHeight
                          ),
                          fontFamily: activeFontFamily(),
                        }}
                      >
                        {zhLine()}
                      </Text>
                    </View></If>

                    <If when={subMode() !== "zh" || !zhLine()}>
                      <If when={wordCardsEnabled() && /[A-Za-z]/.test(seg().text)}
                        else={<View selectable onPress={()=>{follow.set(false);selectedLineIdx.set(idx());}} onSelectionChange={e=>{
                        if(e.dragging){follow.set(false);return;}
                        const text=e.text.trim();
                        if(text)select(text,e.pageBounds);
                      }}>
                      <Text
                        class={
                          zhFirst() && Boolean(zhLine())
                            ? "text-muted-foreground"
                            : "text-foreground"
                        }
                        style={{
                          fontFamily: origFontForLine(seg().text),
                          fontSize: origSizeForLine(seg().text, zhFirst() && Boolean(zhLine())),
                          lineHeight: Math.round(
                            origSizeForLine(seg().text, zhFirst() && Boolean(zhLine())) * 1.55
                          ),
                        }}
                      >
                        {seg().text}
                      </Text>
                      </View>}>
                        <LookupSentence testID={"subtitle-words-"+idx()} text={seg().text} source={source()}
                          family={origFontForLine(seg().text)} fontSize={origSizeForLine(seg().text, zhFirst() && Boolean(zhLine()))}
                          onSelecting={()=>follow.set(false)} onSelected={select}/>
                      </If>
                    </If>

                    <If when={!zhFirst() && subMode() !== "en" && Boolean(zhLine())}><View selectable onSelectionChange={e=>{if(e.dragging)follow.set(false);else if(e.text.trim())select(e.text.trim(),e.pageBounds);}}>
                      <Text
                        class="text-muted-foreground"
                        style={{
                          fontSize: subFontSize(),
                          lineHeight: Math.round(
                            subFontSize() * companionPrefs().subtitleLineHeight
                          ),
                          fontFamily: activeFontFamily(),
                        }}
                      >
                        {zhLine()}
                      </Text>
                    </View></If>
                  </View>
                </View>

                <If when={isFocused() && !!term() && term()!==seg().text}>
                  <View class="flex-row items-center gap-2">
                    <Text class="flex-1 min-w-0 text-[11px] line-clamp-1 text-[#706B65] dark:text-[#BEB8AF]">选中「{term()}」</Text>
                    <View role="button" testID={`subtitle-whole-${idx()}`} style={{cursor:"pointer"}}
                      class="px-2 py-1 rounded-md hover:bg-black/[0.04]" onPress={()=>excerpt.set(null)}>
                      <Text class="text-[11px] text-sip-accent">改用整句</Text>
                    </View>
                  </View>
                </If>
                <If when={isFocused()}>
                  <View class="flex-row flex-wrap items-center gap-1.5 pt-0.5">
                    <SipButton size="xs" testID={"loop-"+idx()} label={()=>loopLine()===idx()?"取消循环":"单句循环"}
                      onPress={()=>{if(loopLine()===idx()){loopLine.set(null);return;}shadowMode.set(false);loopLine.set(idx());props.onSeek(timeAt(seg().start));}}/>
                    <SipButton size="xs" label="校订" testID={"edit-"+idx()} onPress={()=>{editLine.set(idx());pane.set("校订");}}/>
                    <SipButton size="xs" label="校准" onPress={()=>{editLine.set(idx());pane.set("校准");}}/>
                    <If when={translateTool.enabled() && !term() && !translateTask() && !transcribeTask()}>
                    <View
                      onPress={async () => {
                        if (retranslatingIdx() !== null) return;
                        retranslatingIdx.set(idx());
                        try {
                          await retranslateEpisodeLine(det().episode.id, idx());
                        } finally {
                          retranslatingIdx.set(null);
                        }
                      }}
                      role="button"
                      class="flex-row items-center gap-1 rounded-md bg-background border border-border px-2 py-0.5 hover:bg-accent active:opacity-75"
                    >
                      <Ico icon={RefreshCw} size={11} class={SIP_ACCENT.icon} />
                      <Text class="text-[11px] text-[#4B4843] dark:text-[#C5C2BC]">
                        {retranslatingIdx() === idx() ? "翻译中…" : zhLine()?"重译":"补译"}
                      </Text>
                    </View>
                    </If>
                  </View>
                  <If when={anchor()} else={controls(true)}>
                    <Overlay anchor={anchor()} placement="top" margin={12} offset={8} onPressOutside={close} onCancel={close}>
                      {controls(false)}
                    </Overlay>
                  </If>
                </If>
              </View>
            );
          }}
      </List>
    );
  }

  return (
    <View class={"flex-1 flex-col overflow-hidden"}>
      <If when={props.enginePickerOpen() && !transcribeTask()}>
        <EngineDialog existing={!!props.detail().transcript} close={()=>props.setEnginePickerOpen(false)}
          start={(engine,language)=>void start(true,engine,language)}/>
      </If>
      <If
        when={props.detail().transcript && props.detail().transcript!.segments.length > 0}
        else={
          <View class={props.embedded ? "items-center justify-center py-10 px-6 gap-3.5" : "flex-1 items-center justify-center px-6 gap-4"}>
            <If when={!transcribeTask()}>
              <If
                when={upcomingLiveMsg()}
                else={
                  <>
                    <SipPixelFriend kind="transcript" compact />
                    <Text class="text-[14px] font-medium text-[#1F1B17] dark:text-[#F5F2EB]">
                      {props.autoFetchingSub() ? "正在自动查找官方与共享字幕…" : "这期节目还没有字幕"}
                    </Text>
                    <Text class="text-[12px] text-muted-foreground text-center max-w-[300px]">
                      {current().engine==="local"&&!current().installed?"下载本机模型，或配置云端识别服务":current().unavailable?"云端未配置，使用"+current().label:"优先使用共享字幕，找不到时使用"+current().label}
                    </Text>
                    <SipButton
                      testID="start-transcription"
                      label={current().engine==="local"&&!current().installed?"选择识别模型":"开始识别字幕"}
                      loadingLabel="正在识别字幕…"
                      icon={Cpu}
                      size="md"
                      variant="primary"
                      loading={() => startingTranscribe() || Boolean(transcribeTask())}
                      onPress={()=>start(false)}
                    />
                    <View
                      onPress={() => props.setEnginePickerOpen(!props.enginePickerOpen())}
                      role="button"
                      class="px-2 py-1"
                    >
                      <Text class="text-[12px] text-sip-accent">
                        切换识别引擎
                      </Text>
                    </View>
                  </>
                }
              >
                {(msg) => {
                  const notStarted = msg().includes("尚未开始") || /live event will begin|premieres in/i.test(msg());
                  return (
                    <View testID="upcoming-live-card" class="items-center gap-3 max-w-[340px]">
                      <SipPixelFriend kind="transcript" compact />
                      <Text class="text-[14px] font-semibold text-[#1F1B17] dark:text-[#F5F2EB]">
                        {notStarted ? "直播或首映尚未开始" : "直播或首映尚未结束"}
                      </Text>
                      <Text class="text-[12px] text-muted-foreground text-center leading-relaxed">
                        目前还没有可转写的音视频内容，等播完后再点「重新检查」即可获取字幕或生成转写。
                      </Text>
                      <View class="rounded-lg border border-border bg-muted/60 px-3 py-1.5">
                        <Text class="text-[11px] text-muted-foreground text-center">{msg()}</Text>
                      </View>
                      <SipButton
                        testID="upcoming-recheck-btn"
                        size="md"
                        variant="primary"
                        icon={RefreshCw}
                        label="重新检查"
                        loading={() => recheckingUpcoming()}
                        loadingLabel="检查中…"
                        onPress={async () => {
                          recheckingUpcoming.set(true);
                          try {
                            await fetchOfficialTranscript(props.detail().episode.id);
                          } finally {
                            recheckingUpcoming.set(false);
                          }
                        }}
                      />
                    </View>
                  );
                }}
              </If>
            </If>
            <If when={transcribeTask()}>
              {(task) => (
                <TranscriptionCraftStage
                  task={task}
                  engineLabel={current().label}
                  durationLabel={
                    props.detail().episode.duration
                      ? formatClock(props.detail().episode.duration!)
                      : undefined
                  }
                  compact={props.embedded}
                />
              )}
            </If>
          </View>
        }
      >
        <View class={"flex-1 flex-col overflow-hidden"}>
          <If when={transcribeTask()}>{task=><TranscriptionProgress task={task}/>}</If>
          <If when={!transcribeTask()}>
            <View class="flex-row flex-wrap items-center justify-between px-2 py-1">
              <Text class="text-[11.5px] text-[#77716B] dark:text-[#ABA69F]">字幕 · {props.detail().transcript?.segments.length} 句</Text>
              <View class="flex-row items-center gap-1">
                <SipButton
                  testID="sub-copy-all"
                  size="xs"
                  icon={Copy}
                  variant="ghost"
                  label="复制"
                  done={() => copiedAll()}
                  doneLabel="已复制"
                  onPress={async () => {
                    const segs = props.detail().transcript?.segments ?? [];
                    const zh = props.detail().zh;
                    const text = segs
                      .map((s, i) => {
                        const tStr = formatClock(timeAt(s.start));
                        const lineZh = zh?.[i]?.trim();
                        return lineZh ? `[${tStr}] ${s.text}\n${lineZh}` : `[${tStr}] ${s.text}`;
                      })
                      .join("\n\n");
                    if (!text) return;
                    await Clipboard.write({ text });
                    copiedAll.set(true);
                    notify("已复制全部字幕");
                    setTimeout(() => copiedAll.set(false), 1800);
                  }}
                />
                <If when={props.detail().previousTranscript}>
                  <SipButton testID="asr-restore" size="xs" variant="ghost" label="恢复上一版"
                    disabled={changing} loading={restoring} onPress={restore}/>
                </If>
                <SipButton testID="asr-redo" size="xs" icon={RefreshCw} label="重新识别" loading={startingTranscribe}
                  disabled={changing} onPress={()=>props.setEnginePickerOpen(true)}/>
              </View>
            </View>
          </If>
          {/* SubCast Streaming Translation Progress Bar + Engine Upgrade Bar */}
          <If when={translateTask()}>
            {(task) => (
              <View class="px-4 py-2 border-b border-border bg-[#FFF3E6]/70 dark:bg-[#241614] gap-1.5">
                <View class="flex-row items-center justify-between gap-2">
                  <Text class="flex-1 min-w-0 line-clamp-1 text-[11.5px] font-medium text-sip-accent">
                    {task().stage === "queued"
                      ? task().message
                      : `正在流式翻译：${task().message}`}
                  </Text>
                  <View class="flex-row items-center gap-2" style={{ flexShrink: 0 }}>
                    <Text class="text-[11px] font-mono text-sip-accent">
                      {`${Math.round(task().progress * 100)}%`}
                    </Text>
                    <View
                      onPress={() => void cancelTranslateEpisode(props.detail().episode.id)}
                      role="button"
                      style={{ cursor: "pointer" }}
                      class="rounded border border-[#E96F1A]/35 bg-white/80 dark:bg-[#2D251E] hover:bg-white px-1.5 py-0.5 active:opacity-75"
                    >
                      <Text class="text-[10.5px] font-medium text-sip-accent">
                        取消
                      </Text>
                    </View>
                  </View>
                </View>
                <View class="h-1 rounded-full bg-[#F7D5AF] dark:bg-[#593417] overflow-hidden">
                  <View
                    class="h-full rounded-full bg-sip-dot"
                    style={{ width: `${Math.max(6, Math.round(task().progress * 100))}%` }}
                  />
                </View>
              </View>
            )}
          </If>

          <If when={!translateTask() && !transcribeTask()}>
            <View class="flex-row flex-wrap items-center justify-between px-2 py-1 border-b border-border bg-sidebar gap-2">
              <Text class="text-[11.5px] font-medium text-muted-foreground line-clamp-1">
                {zhEngineLabel()}
              </Text>
              <View class="flex-row items-center gap-1.5">
                <If
                  when={hasZhTranslation()}
                  else={
                    <>
                      <View
                        onPress={() =>
                          void translateActiveEpisode(
                            props.detail().episode.id,
                            "llm",
                            false,
                            "fast"
                          )
                        }
                        role="button"
                        class="flex-row items-center gap-1 rounded-md bg-primary hover:opacity-90 px-2.5 py-1 active:opacity-80"
                      >
                        <Ico icon={Feather} size={11} class="text-primary-foreground" />
                        <Text class="text-[11px] font-medium text-primary-foreground">
                          AI 语境精翻
                        </Text>
                      </View>
                    </>
                  }
                >
                  <If when={props.detail().zhEngine !== "llm"}>
                    <View
                      onPress={() =>
                        void translateActiveEpisode(
                          props.detail().episode.id,
                          "llm",
                          true,
                          "best"
                        )
                      }
                      role="button"
                      class="flex-row items-center gap-1 rounded-md bg-primary hover:opacity-90 px-2.5 py-1 active:opacity-80"
                    >
                      <Ico icon={Feather} size={11} class="text-primary-foreground" />
                      <Text class="text-[11px] font-medium text-primary-foreground">
                        升级 AI 精翻润色
                      </Text>
                    </View>
                  </If>
                  <View
                    onPress={() =>
                      void translateActiveEpisode(props.detail().episode.id, "auto", true, "best")
                    }
                    role="button"
                    class="flex-row items-center gap-1 rounded-md border border-border bg-card hover:bg-accent px-2 py-1 active:opacity-75"
                  >
                    <Ico icon={RefreshCw} size={10} class="text-muted-foreground" />
                    <Text class="text-[11px] text-muted-foreground">重译</Text>
                  </View>
                </If>
              </View>
            </View>
          </If>

          <If when={finding()} else={
            <View class="flex-row items-center flex-wrap px-2 py-1">
              <SipButton size="xs" label="查找" icon={Search} variant="ghost" testID="sub-find" onPress={()=>finding.set(true)}/>
              <SipButton size="xs" label="章节" variant="ghost" testID="sub-chapters" onPress={()=>{editLine.set(null);pane.set("章节");}}/>
              <SipButton size="xs" label={()=>shadowMode()?"结束跟读":"跟读"} variant={()=>shadowMode()?"accent":"ghost"} testID="sub-shadow" onPress={()=>{
                loopLine.set(null);shadowMode.set(!shadowMode());if(shadowMode())notify("每句结束后暂停，按空格继续");
              }}/>
              <SipButton size="xs" label="导出" variant="ghost" testID="sub-export" onPress={()=>{editLine.set(null);pane.set("导出");}}/>
              <SipButton size="xs" label={()=>lacks()?"补译 "+lacks():"更多"} variant="ghost" testID="sub-more" onPress={()=>{editLine.set(null);pane.set("字幕");}}/>
            </View>}>
            <View class="flex-row items-center px-2 py-1 gap-1">
              <Input autoFocus testID="sub-query" value={query()} placeholder="搜索原文和译文" onChange={e=>{hit.set(0);query.set(e.value);}}
                onSubmit={()=>step(1)} class="flex-1 rounded-md px-2 py-1 text-[12px] bg-[#F5F3EF] dark:bg-[#343231] dark:text-white"/>
              <Text class="text-[11px] text-[#80796E]">{results().length?hit()+1:0}/{results().length}</Text>
              <SipButton size="xs" label="" icon={ChevronUp} variant="ghost" onPress={()=>step(-1)}/>
              <SipButton size="xs" label="" icon={ChevronDown} testID="sub-next" variant="ghost" onPress={()=>step(1)}/>
              <SipButton size="xs" label="" icon={X} testID="sub-close" variant="ghost" onPress={()=>finding.set(false)}/>
            </View>
          </If>
          <If when={!follow()&&!finding() || loopLine()!==null}>
            <View class="flex-row justify-center gap-2">
              <If when={!follow()&&!finding()}><SipButton size="xs" label="回到当前句" testID="sub-follow" onPress={()=>{follow.set(true);focusLine(props.activeSegmentIndex());}}/></If>
              <If when={loopLine()!==null}><SipButton size="xs" label="结束循环" onPress={()=>loopLine.set(null)}/></If>
            </View>
          </If>
          <ShadowingBar
            activeIndex={() => Math.max(0, props.activeSegmentIndex())}
            activeText={() => {
              const i = Math.max(0, props.activeSegmentIndex());
              return props.detail().transcript?.segments[i]?.text ?? "";
            }}
            activeDuration={() => {
              const i = Math.max(0, props.activeSegmentIndex());
              const s = props.detail().transcript?.segments[i];
              return s ? Math.max(1, s.end - s.start) : 3;
            }}
            onReplaySentence={() => {
              const i = Math.max(0, props.activeSegmentIndex());
              const s = props.detail().transcript?.segments[i];
              if (s) props.onSeek(timeAt(s.start));
            }}
            onNextSentence={() => {
              const segs = props.detail().transcript?.segments ?? [];
              const next = Math.min(segs.length - 1, Math.max(0, props.activeSegmentIndex()) + 1);
              const s = segs[next];
              if (s) props.onSeek(timeAt(s.start));
            }}
          />
          {renderSegments()}
        </View>
      </If>
    </View>
  );
}
