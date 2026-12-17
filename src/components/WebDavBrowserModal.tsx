/**
 * [INPUT]: nsh 原语、Input、SipDialog、SipButton、SipSpinner、Icons、sipApi 与 bookStore。
 * [OUTPUT]: WebDavBrowserModal 浏览云端/本地云盘各级子文件夹，支持单本「加入并阅读」与多选批量加入书架。
 * [POS]: 挂载在 BookshelfView 中的轻量云端目录挑书弹窗，兼容坚果云 WebDAV、群晖 NAS、Alist 与 iCloud 云盘目录。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { computed, effect, List, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import { sipApi } from "../api/client";
import { notify } from "../store/appStore";
import {
  openBookReader,
  reloadBooks,
  reloadWebDavStatus,
  webDavBrowserOpen,
} from "../store/bookStore";
import type { RemoteBrowseItem } from "../types";
import { SIP_ACCENT } from "../utils/tokens";
import {
  ArrowLeft,
  BookOpen,
  Check,
  ChevronRight,
  Folder,
  Ico,
  RefreshCw,
  Search,
} from "./Icons";
import { SipSpinner } from "./SipArt";
import { SipButton } from "./SipButton";
import { SipDialog } from "./SipDialog";
import { BRAND_NAME } from "../brand";

function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return "";
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function WebDavBrowserModal() {
  const currentPath = signal("");
  const parentPath = signal<string | null>(null);
  const rootLabel = signal("云端目录");
  const items = signal<RemoteBrowseItem[]>([]);
  const loading = signal(false);
  const errorText = signal("");
  const query = signal("");
  const selectedPaths = signal<Set<string>>(new Set());
  const busyPath = signal<string | null>(null);
  const batchBusy = signal(false);

  async function loadDir(relPath: string) {
    loading.set(true);
    errorText.set("");
    selectedPaths.set(new Set());
    try {
      const res = await sipApi.browseWebDavDir(relPath);
      currentPath.set(res.path || "");
      parentPath.set(res.parentPath ?? null);
      rootLabel.set(res.rootLabel || "云端目录");
      items.set(res.items || []);
    } catch (e) {
      errorText.set(String(e));
      items.set([]);
    } finally {
      loading.set(false);
    }
  }

  effect(() => {
    if (webDavBrowserOpen()) {
      query.set("");
      void loadDir("");
    }
  });

  const filteredItems = computed(() => {
    const q = query().trim().toLowerCase();
    if (!q) return items();
    return items().filter(
      (it) =>
        it.name.toLowerCase().includes(q) ||
        it.format.toLowerCase().includes(q)
    );
  });

  const selectableBooks = computed(() =>
    filteredItems().filter((it) => !it.isDir && !it.inLibrary)
  );

  const selectedCount = computed(() => selectedPaths().size);

  const breadcrumbs = computed(() => {
    const p = currentPath();
    if (!p) return [];
    const segs = p.split("/").filter(Boolean);
    return segs.map((seg, idx) => ({
      label: seg,
      path: segs.slice(0, idx + 1).join("/"),
    }));
  });

  function toggleSelect(relPath: string) {
    selectedPaths.update((prev) => {
      const next = new Set(prev);
      if (next.has(relPath)) next.delete(relPath);
      else next.add(relPath);
      return next;
    });
  }

  function toggleSelectAll() {
    const all = selectableBooks();
    if (all.length === 0) return;
    if (selectedCount() === all.length) {
      selectedPaths.set(new Set());
    } else {
      selectedPaths.set(new Set(all.map((b) => b.relPath)));
    }
  }

  async function handleReadItem(item: RemoteBrowseItem) {
    if (busyPath() || batchBusy()) return;
    if (item.inLibrary && item.localBookId) {
      webDavBrowserOpen.set(false);
      void openBookReader(item.localBookId);
      return;
    }
    busyPath.set(item.relPath);
    try {
      const res = await sipApi.importWebDavRemoteItems(
        [{ relPath: item.relPath, name: item.name, size: item.size }],
        true
      );
      await reloadBooks();
      void reloadWebDavStatus();
      if (res.firstBook) {
        webDavBrowserOpen.set(false);
        void openBookReader(res.firstBook.id);
      }
    } catch (e) {
      notify(`打开失败：${String(e)}`, "error");
    } finally {
      busyPath.set(null);
    }
  }

  async function handleBatchAdd() {
    const sel = selectedPaths();
    if (sel.size === 0 || batchBusy() || busyPath()) return;
    const picks = items()
      .filter((it) => !it.isDir && sel.has(it.relPath))
      .map((it) => ({ relPath: it.relPath, name: it.name, size: it.size }));
    if (picks.length === 0) return;
    batchBusy.set(true);
    try {
      const res = await sipApi.importWebDavRemoteItems(picks, false);
      await reloadBooks();
      void reloadWebDavStatus();
      selectedPaths.set(new Set());
      notify(`已将 ${res.importedCount} 本书加入 ${BRAND_NAME} 书架`);
      await loadDir(currentPath());
    } catch (e) {
      notify(`加入书架失败：${String(e)}`, "error");
    } finally {
      batchBusy.set(false);
    }
  }

  return (
    <If when={webDavBrowserOpen()}>
      <SipDialog
        testID="webdav-browser-modal"
        size="xl"
        title="浏览云端目录挑书"
        bodyClass="p-0"
        subtitle={() =>
          currentPath()
            ? `${rootLabel()} / ${currentPath()}`
            : `${rootLabel()}（点文件夹可进入子目录）`
        }
        onClose={() => webDavBrowserOpen.set(false)}
        closeDisabled={() => batchBusy() || Boolean(busyPath())}
        footerLeft={
          <If when={selectableBooks().length > 0}>
            <SipButton
              testID="webdav-browser-select-all"
              label={selectedCount() === selectableBooks().length ? "取消全选" : "全选本页未导入书籍"}
              size="xs"
              variant="ghost"
              disabled={() => batchBusy() || Boolean(busyPath())}
              onPress={toggleSelectAll}
            />
          </If>
        }
        footerRight={
          <View class="flex-row items-center gap-2">
            <If when={selectedCount() > 0}>
              <SipButton
                testID="webdav-browser-batch-add"
                label={() => `加入书架（${selectedCount()} 本）`}
                loadingLabel="加入中…"
                size="sm"
                variant="primary"
                loading={batchBusy}
                disabled={() => Boolean(busyPath())}
                onPress={() => void handleBatchAdd()}
              />
            </If>
            <SipButton
              testID="webdav-browser-close"
              label="关闭"
              size="sm"
              variant="secondary"
              disabled={() => batchBusy() || Boolean(busyPath())}
              onPress={() => webDavBrowserOpen.set(false)}
            />
          </View>
        }
      >
        <View class="flex-col" style={{ height: 470 }}>
          {/* Top Breadcrumb + Search Bar */}
          <View class="flex-row items-center justify-between gap-2 px-5 py-3 border-b border-border">
            <View class="flex-1 min-w-0 flex-row items-center gap-1 flex-wrap">
              <If when={parentPath() !== null}>
                <SipButton
                  testID="webdav-browser-up"
                  icon={ArrowLeft}
                  label="上一级"
                  size="xs"
                  variant="ghost"
                  disabled={loading}
                  onPress={() => void loadDir(parentPath() ?? "")}
                />
              </If>
              <View
                role="button"
                style={{ cursor: "pointer" }}
                onPress={() => void loadDir("")}
                class="rounded px-1.5 py-0.5 hover:bg-black/[0.05] dark:hover:bg-white/[0.07]"
              >
                <Text class="text-[12px] font-medium text-muted-foreground">
                  {rootLabel()}
                </Text>
              </View>
              <Each of={breadcrumbs()}>
                {(bc) => (
                  <View class="flex-row items-center gap-0.5">
                    <Ico icon={ChevronRight} size={12} class="text-[#A09B93]" />
                    <View
                      role="button"
                      style={{ cursor: "pointer" }}
                      onPress={() => void loadDir(bc().path)}
                      class="rounded px-1.5 py-0.5 hover:bg-black/[0.05] dark:hover:bg-white/[0.07]"
                    >
                      <Text class="text-[12px] text-muted-foreground">
                        {bc().label}
                      </Text>
                    </View>
                  </View>
                )}
              </Each>
            </View>

            <View class="flex-row items-center gap-1.5">
              <View class="flex-row items-center rounded-lg border border-border bg-sidebar px-2 h-7" style={{ width: 170 }}>
                <Ico icon={Search} size={12} class="text-muted-foreground" />
                <View class="flex-1 ml-1">
                  <Input
                    value={query()}
                    onChange={(e) => query.set(e.value)}
                    placeholder="筛选本页…"
                    class="h-6 bg-transparent text-[12px] text-foreground"
                  />
                </View>
              </View>
              <SipButton
                testID="webdav-browser-refresh"
                icon={RefreshCw}
                label="刷新"
                size="xs"
                variant="ghost"
                loading={loading}
                onPress={() => void loadDir(currentPath())}
              />
            </View>
          </View>

          {/* Body: Loading / Error / Empty / Virtual List */}
          <View class="flex-1 min-h-0">
            <If when={loading()}>
              <View class="flex-1 items-center justify-center gap-2.5">
                <SipSpinner size={18} color="#E96F1A" />
                <Text class="text-[12.5px] text-[#756F69] dark:text-[#A9A39A]">
                  正在读取云端目录…
                </Text>
              </View>
            </If>
            <If when={!loading() && Boolean(errorText())}>
              <View class="flex-1 items-center justify-center px-8 gap-3">
                <Text class="text-[13px] text-[#C44234] dark:text-[#F08074] text-center">
                  读取失败：{errorText()}
                </Text>
                <SipButton
                  label="重试"
                  size="sm"
                  variant="secondary"
                  onPress={() => void loadDir(currentPath())}
                />
              </View>
            </If>
            <If when={!loading() && !errorText() && filteredItems().length === 0}>
              <View class="flex-1 items-center justify-center px-8 gap-1.5">
                <Text class="text-[13.5px] font-medium text-muted-foreground">
                  {query().trim() ? "没有匹配的文件或文件夹" : "这个文件夹里还没有电子书"}
                </Text>
                <Text class="text-[12px] text-muted-foreground">
                  支持 EPUB、PDF、MOBI、AZW3、FB2、CBZ、MD、TXT、HTML
                </Text>
              </View>
            </If>
            <If when={!loading() && !errorText() && filteredItems().length > 0}>
              <List
                testID="webdav-browser-list"
                class="flex-1"
                each={filteredItems()}
                keyExtractor={(it) => it.relPath}
                estimatedItemSize={52}
                contentStyle={{ paddingHorizontal: 16, paddingVertical: 6 }}
              >
                {(item) => {
                  const isSelected = () => selectedPaths().has(item().relPath);
                  const isBusy = () => busyPath() === item().relPath;
                  return (
                    <View
                      testID={`webdav-browse-item-${item().name}`}
                      class="flex-row items-center gap-2.5 px-2.5 rounded-xl border-b border-border hover:bg-black/[0.025] dark:hover:bg-white/[0.04]"
                      style={{ height: 52 }}
                    >
                      <If
                        when={item().isDir}
                        else={
                          <View
                            role="button"
                            style={{ cursor: item().inLibrary ? "default" : "pointer" }}
                            onPress={() => {
                              if (!item().inLibrary) toggleSelect(item().relPath);
                            }}
                            class="w-5 h-5 items-center justify-center"
                          >
                            <If
                              when={item().inLibrary}
                              else={
                                <View
                                  class={
                                    isSelected()
                                      ? "w-4 h-4 rounded bg-sip-dot items-center justify-center"
                                      : "w-4 h-4 rounded border border-[#C6C1B8] dark:border-[#494640]"
                                  }
                                >
                                  <If when={isSelected()}>
                                    <Ico icon={Check} size={10} class="text-white" />
                                  </If>
                                </View>
                              }
                            >
                              <Ico icon={Check} size={13} class="text-[#2F7D4E] dark:text-[#6BCB8B]" />
                            </If>
                          </View>
                        }
                      >
                        <View class="w-5 h-5 items-center justify-center">
                          <Ico icon={Folder} size={15} class={SIP_ACCENT.icon} />
                        </View>
                      </If>

                      <View
                        role="button"
                        style={{ cursor: "pointer" }}
                        onPress={() => {
                          if (item().isDir) {
                            void loadDir(item().relPath);
                          } else if (!item().inLibrary) {
                            toggleSelect(item().relPath);
                          } else {
                            void handleReadItem(item());
                          }
                        }}
                        class="flex-1 min-w-0 gap-0.5"
                      >
                        <Text class="line-clamp-1 text-[13px] font-medium text-[#1F1D1A] dark:text-[#F4F2EE]">
                          {item().name}
                        </Text>
                        <If when={!item().isDir}>
                          <Text class="text-[11px] text-[#858078] dark:text-muted-foreground">
                            {item().format.toUpperCase()}
                            {item().size > 0 ? ` · ${formatBytes(item().size)}` : ""}
                            {item().inLibrary ? " · 已在书架" : ""}
                          </Text>
                        </If>
                      </View>

                      <If
                        when={item().isDir}
                        else={
                          <SipButton
                            testID={`webdav-browse-open-${item().name}`}
                            label={item().inLibrary ? "打开阅读" : "加入并阅读"}
                            loadingLabel="下载中…"
                            icon={BookOpen}
                            size="xs"
                            variant={item().inLibrary ? "ghost" : "secondary"}
                            loading={isBusy}
                            disabled={() => batchBusy() || (Boolean(busyPath()) && !isBusy())}
                            onPress={() => void handleReadItem(item())}
                          />
                        }
                      >
                        <View
                          role="button"
                          style={{ cursor: "pointer" }}
                          onPress={() => void loadDir(item().relPath)}
                          class="flex-row items-center gap-0.5 px-2 py-1 rounded-md hover:bg-black/[0.04] dark:hover:bg-white/[0.06]"
                        >
                          <Text class="text-[11.5px] text-[#756F69] dark:text-[#A9A39A]">进入</Text>
                          <Ico icon={ChevronRight} size={12} class="text-muted-foreground" />
                        </View>
                      </If>
                    </View>
                  );
                }}
              </List>
            </If>
          </View>
        </View>
      </SipDialog>
    </If>
  );
}
