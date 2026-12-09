import { computed, reactive, ref, shallowRef } from "vue";
import type { Author, HistoryEntry, Library, SortKey, ViewId, Work } from "./types";
import { apiBase, getSettings, loadLibrary, mediaUrl, openUrl, pickDirectory, reloadLibrary, thumbUrl } from "./api";
import { manage } from "./manage";
import { authorInitial, sortWorks } from "./format";
import { HISTORY_LIMIT, history, recordHistory } from "./history";
import { ui } from "./preferences";
import { view, boardId, authorName, query, selectedId, detailOpen, detailList, go, back, canBack, openBoard, openAuthor, closeDetail } from "./navigation";
export * from "./navigation";
import { message, flashMessage, toasts, toast } from "./feedback";
export * from "./feedback";
import { DEFAULT_KEYMAP, KEY_ACTIONS, keyFromEvent, keyLabel, normalizeKeymap, normalizeKeyToken } from "./keymap";
import type { KeyAction, KeyMap } from "./keymap";


try {
  localStorage.removeItem("lumen.queue.v1");
} catch {
  /* 旧版待看数据清理失败时不影响启动 */
}

export const library = shallowRef<Library | null>(null);
export const loading = ref(true);
export const fatalError = ref("");
export const bootMs = ref(0);

/** 本地设置（settings.json）。libraryRoot 为 null 表示未在应用内设置。 */
export const settingsInfo = ref<{ version: number; libraryRoot: string | null }>({
  version: 1,
  libraryRoot: null
});

export async function loadSettingsInfo() {
  try {
    settingsInfo.value = await getSettings();
  } catch {
    /* 浏览器预览或读取失败时保持默认值，不影响浏览 */
  }
}

export * from "./accents";

export * from "./keymap";

export function actionKeyLabel(action: KeyAction): string {
  const keys = ui.keymap[action] || [];
  return keys.length ? keys.map(keyLabel).join(" / ") : "未绑定";
}

export const keyCaptureActive = ref(false);
export const keyCapture = reactive<{ action: KeyAction | null; slot: number }>({ action: null, slot: 0 });

export function startKeyCapture(action: KeyAction, slot: number) {
  keyCapture.action = action;
  keyCapture.slot = slot;
  keyCaptureActive.value = true;
}

export function cancelKeyCapture() {
  keyCapture.action = null;
  keyCaptureActive.value = false;
}

export function assignKey(action: KeyAction, slot: number, rawKey: string) {
  const key = normalizeKeyToken(rawKey);
  if (!key) return;
  const scope = KEY_ACTIONS.find((a) => a.id === action)?.scope ?? "player";
  for (const def of KEY_ACTIONS) {
    if (def.id === action || def.scope !== scope) continue;
    ui.keymap[def.id] = (ui.keymap[def.id] || []).filter((k) => k !== key);
  }
  const list = (ui.keymap[action] || []).slice();
  const existing = list.indexOf(key);
  if (existing >= 0 && existing !== slot) list.splice(existing, 1);
  list[slot] = key;
  ui.keymap[action] = [...new Set(list.filter(Boolean))];
  cancelKeyCapture();
}

export function addKey(action: KeyAction) {
  const list = ui.keymap[action] || [];
  startKeyCapture(action, list.length);
}

export function removeKey(action: KeyAction, slot: number) {
  const def = KEY_ACTIONS.find((a) => a.id === action);
  const list = (ui.keymap[action] || []).slice();
  if (def?.required && list.length <= 1) {
    toast("“" + (def?.label || "该操作") + "”至少保留一个按键", "error");
    return;
  }
  list.splice(slot, 1);
  ui.keymap[action] = list;
}

export function resetKeymap() {
  ui.keymap = normalizeKeymap(DEFAULT_KEYMAP);
  cancelKeyCapture();
}

export function matchesKey(e: KeyboardEvent, action: KeyAction): boolean {
  const pressed = keyFromEvent(e);
  if (!pressed) return false;
  return (ui.keymap[action] || []).some((k) => k === pressed);
}

export * from "./preferences";

/** 管理面板（板块/作者/整理/导入/重复）与单作品管理弹窗。 */
export type ManageTab = "shelves" | "authors" | "organize" | "import" | "dups";
export const manageOpen = ref(false);
export const manageTab = ref<ManageTab>("shelves");
export const workManage = ref<Work | null>(null);
export function openManage(tab: ManageTab = "import") {
  manageTab.value = tab;
  manageOpen.value = true;
  closeContext();
}
export function closeManage() {
  manageOpen.value = false;
}
export function openWorkManage(w: Work) {
  workManage.value = w;
  closeContext();
}
export function closeWorkManage() {
  workManage.value = null;
}

/** 顶部居中的 Message 条（与右下 Toast 分工：重要结果用 Message，轻提示用 Toast）。 */
export const shortcutsOpen = ref(false);
export function openShortcuts() { shortcutsOpen.value = true; closeContext(); }
export function closeShortcuts() { shortcutsOpen.value = false; }



/**
 * 写操作完成后刷新：data.json 类改动 reload 即可；动过磁盘文件（改名/删除/导入/归档）
 * 需要先让 Rust 重扫媒体目录（清空扫描缓存），再 reload。
 */
export async function refreshAfterWrite(rescan = false) {
  try {
    if (rescan) {
      const r = await manage.rescan();
      if (r && r.ok === false) throw new Error(r.reason || "重扫媒体库失败");
    }
    await reloadLibrary();
    const lib = await loadLibrary();
    library.value = lib;
    settingsInfo.value = { ...settingsInfo.value, libraryRoot: lib.root };
  } catch (e) {
    toast(errorText(e), "error");
  }
}

/**
 * 作品网格列数统一作用于所有作品列表：总览、作品库（全部作品/板块）、
 * 作者主页、单片作者和搜索结果。作者列表本身使用作者卡片网格，不套用这个值。
 */
/** 只有真正的二级页面（作者主页、具体板块）才显示返回；顶层模块不显示。 */
export const showBack = computed(() =>
  view.value === "author" || (view.value === "board" && boardId.value !== "all")
);

export const gridColumns = computed(() =>
  view.value === "overview" || view.value === "board" || view.value === "author" || view.value === "singles" || query.value.trim()
    ? ui.columns
    : 0
);

export const settingsOpen = ref(false);
export const contextWork = ref<Work | null>(null);
export const contextPos = reactive({ x: 0, y: 0 });

export function openSettings() {
  settingsOpen.value = true;
  closeContext();
}
export function closeSettings() {
  settingsOpen.value = false;
}
export function openContext(work: Work, event: MouseEvent) {
  contextWork.value = work;
  contextPos.x = Math.min(event.clientX, window.innerWidth - 272);
  contextPos.y = Math.min(event.clientY, window.innerHeight - 352);
}
export function closeContext() {
  contextWork.value = null;
}
export const nowTick = ref(Date.now());

let bootAt = performance.now();

export const works = computed<Work[]>(() => library.value?.works ?? []);
export const authors = computed<Author[]>(() => library.value?.authors ?? []);
export const shelves = computed(() => library.value?.shelves ?? []);
export const stats = computed(() => library.value?.stats ?? null);
export const libraryGeneratedAt = computed(() => library.value?.generatedAt ?? null);

export const authorCounts = computed(() => {
  const map = new Map<string, number>();
  for (const a of authors.value) map.set(a.name, a.count);
  return map;
});

export const multiAuthors = computed(() => authors.value.filter((a) => a.count > 1));
export const singleWorks = computed(() => works.value.filter((w) => (authorCounts.value.get(w.authorName) ?? 0) === 1));

export const shelfMap = computed(() => {
  const map = new Map<string, string>();
  for (const s of shelves.value) map.set(s.id, s.name);
  return map;
});

export const normalizedIndex = computed(() => {
  const list = works.value;
  const out = new Array<{ w: Work; text: string; title: string; author: string }>(list.length);
  for (let i = 0; i < list.length; i++) {
    const w = list[i];
    const title = w.title.toLowerCase();
    const author = w.authorName.toLowerCase();
    // 网页版会把文件名/相对路径也纳入匹配（很多作品标题是数字 id，只有路径带可读作者/标题）。
    const pathText = (w.rel + " " + (w.files || []).map((f) => f.name).join(" ")).toLowerCase();
    out[i] = { w, title, author, text: title + " " + author + " " + (w.caption || "").toLowerCase() + " " + w.date + " " + pathText };
  }
  return out;
});

function scoreHit(item: { title: string; author: string; text: string }, tokens: string[]): number {
  let score = 0;
  for (const t of tokens) {
    if (!item.text.includes(t)) return -1;
    if (item.title.startsWith(t)) score += 100;
    else if (item.title.includes(t)) score += 55;
    else if (item.author.startsWith(t)) score += 80;
    else if (item.author.includes(t)) score += 35;
    else score += 12;
  }
  return score;
}

export const searchResults = computed<Work[]>(() => {
  const q = query.value.trim().toLowerCase();
  if (!q) return [];
  const tokens = q.split(/\s+/).filter(Boolean);
  const hits: Array<{ w: Work; s: number }> = [];
  for (const item of normalizedIndex.value) {
    const s = scoreHit(item, tokens);
    if (s >= 0) hits.push({ w: item.w, s });
  }
  hits.sort((a, b) => b.s - a.s || (b.w.date || "").localeCompare(a.w.date || ""));
  // 不再截断到 600：列表本身是虚拟滚动，完整结果才能和“全库 4922 件”口径一致。
  return hits.map((h) => h.w);
});

export const searching = computed(() => query.value.trim().length > 0);
/** 搜索框展开状态：跨页面/搜索清空后保持，不因 BrowseView 重新挂载而折叠。 */
export const searchOpen = ref(false);

export const boardTitle = computed(() => {
  if (boardId.value === "all") return "全部作品";
  return shelfMap.value.get(boardId.value) || "板块";
});

export const browseWorks = computed<Work[]>(() => {
  let list: Work[];
  if (view.value === "singles") {
    list = singleWorks.value;
  } else if (view.value === "author") {
    list = works.value.filter((w) => w.authorName === authorName.value);
  } else if (view.value === "board" && boardId.value !== "all") {
    list = works.value.filter((w) => w.shelves.includes(boardId.value));
  } else {
    list = works.value;
  }
  if (ui.kind !== "all") list = list.filter((w) => w.kind === ui.kind);
  const sorted = sortWorks(list, ui.sort);
  // 作者主页：置顶作品始终排在最前，其余保持当前排序。
  if (view.value === "author") {
    sorted.sort((a, b) => (Number(b.pinnedAt) || 0) - (Number(a.pinnedAt) || 0));
  }
  return sorted;
});

export const searchSorted = computed(() => {
  let list = searchResults.value;
  if (ui.kind !== "all") list = list.filter((w) => w.kind === ui.kind);
  return list;
});

export const visibleWorks = computed<Work[]>(() => {
  if (searching.value) return searchSorted.value;
  if (view.value === "overview" || view.value === "authors") return [];
  return browseWorks.value;
});

export const selectedWork = computed<Work | null>(() => {
  if (!selectedId.value) return null;
  return works.value.find((w) => w.id === selectedId.value) || null;
});

export const filteredAuthors = computed<Author[]>(() => {
  const q = query.value.trim().toLowerCase();
  let list = multiAuthors.value;
  if (q) list = list.filter((a) => a.name.toLowerCase().includes(q));
  const coll = new Intl.Collator("zh-Hans-CN", { sensitivity: "base", numeric: true });
  const byName = (a: Author, b: Author) => coll.compare(a.name, b.name);
  // 置顶作者始终优先；其余按所选维度排序。
  const pinnedFirst = (a: Author, b: Author) => Number(b.pinned) - Number(a.pinned);
  const latest = (a: Author) => a.latestDate || "";
  switch (ui.authorSort) {
    case "count":
      return list.slice().sort((a, b) => pinnedFirst(a, b) || b.count - a.count || byName(a, b));
    case "recent":
      return list.slice().sort((a, b) => pinnedFirst(a, b) || latest(b).localeCompare(latest(a)) || byName(a, b));
    case "earliest":
      return list.slice().sort((a, b) => pinnedFirst(a, b) || (latest(a) || "9999").localeCompare(latest(b) || "9999") || byName(a, b));
    default:
      return list.slice().sort((a, b) => pinnedFirst(a, b) || byName(a, b));
  }
});

export interface AuthorSection {
  key: string;
  label: string;
  authors: Author[];
}

export const authorSections = computed<AuthorSection[]>(() => {
  if (ui.authorSort !== "name") return [];
  const pinned = filteredAuthors.value.filter((a) => a.pinned);
  const rest = filteredAuthors.value.filter((a) => !a.pinned);
  const groups = new Map<string, Author[]>();
  for (const a of rest) {
    const key = authorInitial(a.name);
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key)!.push(a);
  }
  const order = "ABCDEFGHIJKLMNOPQRSTUVWXYZ".split("");
  const sections: AuthorSection[] = [];
  if (pinned.length) sections.push({ key: "★", label: "置顶作者", authors: pinned });
  for (const letter of order) {
    const list = groups.get(letter);
    if (list?.length) sections.push({ key: letter, label: letter, authors: list });
  }
  const restKeys = [...groups.keys()].filter((k) => !order.includes(k)).sort();
  for (const k of restKeys) sections.push({ key: k, label: k === "#" ? "#" : k, authors: groups.get(k)! });
  return sections;
});

export function selectWork(w: Work, list?: Work[]) {
  selectedId.value = w.id;
  const source = list?.length ? list : visibleWorks.value.length ? visibleWorks.value : works.value;
  detailList.value = source.slice();
  detailOpen.value = true;
}

export function toggleDetail() {
  if (detailOpen.value) {
    closeDetail();
    return;
  }
  const work = selectedWork.value || visibleWorks.value[0] || works.value[0];
  if (!work) return;
  selectedId.value = work.id;
  detailList.value = (visibleWorks.value.length ? visibleWorks.value : works.value).slice();
  detailOpen.value = true;
}

export const historyEntries = computed(() =>
  history.value
    .filter((h) => works.value.some((w) => w.id === h.workId))
    .slice(0, HISTORY_LIMIT)
);

const pad2 = (n: number) => String(n).padStart(2, "0");

export const todayKey = computed(() => {
  const d = new Date(nowTick.value);
  return pad2(d.getMonth() + 1) + "-" + pad2(d.getDate());
});

export const todayLabel = computed(() => {
  const d = new Date(nowTick.value);
  return d.getMonth() + 1 + " 月 " + d.getDate() + " 日";
});

export const todayExplainer = computed(() => {
  const exact = works.value.filter((w) => (w.date || "").slice(5) === todayKey.value);
  if (exact.length) return "往年这一天留下的 " + exact.length + " 件影像";
  const month = todayKey.value.slice(0, 2);
  const sameMonth = works.value.filter((w) => (w.date || "").slice(5, 7) === month);
  return "这一天还没有档案，先从 " + (sameMonth.length ? "本月" : "全部") + "影像里挑几件";
});

export const todayWorks = computed<Work[]>(() => {
  const exact = works.value.filter((w) => (w.date || "").slice(5) === todayKey.value);
  if (exact.length) return exact.slice(0, 7);
  const month = todayKey.value.slice(0, 2);
  const sameMonth = works.value.filter((w) => (w.date || "").slice(5, 7) === month);
  return (sameMonth.length ? sameMonth : works.value).slice(0, 7);
});

export * from "./overview";

export const player = reactive({
  open: false,
  ids: [] as string[],
  index: 0,
  fileIndex: 0
});

export const playerWork = computed<Work | null>(() => {
  if (!player.open) return null;
  const id = player.ids[player.index];
  return works.value.find((w) => w.id === id) || null;
});

export function play(workOrId: Work | string, list?: Work[]) {
  const id = typeof workOrId === "string" ? workOrId : workOrId.id;
  const ids = list?.length ? list.map((w) => w.id) : (visibleWorks.value.length ? visibleWorks.value.map((w) => w.id) : [id]);
  const index = Math.max(0, ids.indexOf(id));
  player.ids = ids;
  player.index = index;
  player.fileIndex = 0;
  player.open = true;
  recordHistory(id);
  closeDetail();
}

export function playerNext(delta: number): boolean {
  if (!player.ids.length) return false;
  const target = player.index + delta;
  if (target < 0 || target >= player.ids.length) return false;
  player.index = target;
  player.fileIndex = 0;
  recordHistory(player.ids[target]);
  return true;
}

export function playerFile(delta: number) {
  const w = playerWork.value;
  if (!w) return;
  const n = Math.max(1, w.files.length);
  player.fileIndex = (player.fileIndex + delta + n) % n;
}

export function closePlayer() {
  player.open = false;
}

export async function boot() {
  bootAt = performance.now();
  loading.value = true;
  fatalError.value = "";
  void loadSettingsInfo();
  try {
    const lib = await loadLibrary();
    library.value = lib;
    if (!settingsInfo.value.libraryRoot) {
      settingsInfo.value.libraryRoot = lib.root;
    }
    if (!selectedId.value) {
      const first = lib.works[0];
      if (first) selectedId.value = first.id;
    }
  } catch (e) {
    fatalError.value = e instanceof Error ? e.message : String(e);
  } finally {
    loading.value = false;
    bootMs.value = Math.round(performance.now() - bootAt);
  }
}

/**
 * 应用新的作品库根目录：Rust 侧校验 + 载入成功后才持久化到 settings.json。
 * 失败会抛出具体原因，调用方负责展示；当前有效库与设置都不会被破坏。
 */
export async function applyLibraryRoot(root: string): Promise<boolean> {
  const normalized = root.replace(/[\\/]+$/, "");
  if (/[\\/]media$/i.test(normalized)) {
    const parent = normalized.replace(/[\\/]media$/i, "");
    const proceed = window.confirm(
      "你选择的是 media 子目录。\n\n" +
      "Private Screening 需要作品库根目录来读取 identities/ 与 server/ 中的板块、作者、归属配置。" +
      "继续会把作品库根目录自动提升为：\n\n" + parent + "\n\n" +
      "这会一并加载该目录下已有的配置。\n\n" +
      "选择“确定”使用父目录；选择“取消”重新选择作品库根目录。"
    );
    if (!proceed) return false;
  }
  await reloadLibrary(root);
  const lib = await loadLibrary();
  library.value = lib;
  fatalError.value = "";
  settingsInfo.value = { ...settingsInfo.value, libraryRoot: lib.root };
  if (!selectedId.value) {
    const first = lib.works[0];
    if (first) selectedId.value = first.id;
  }
  return true;
}

/** 打开目录选择器并应用所选作品库；用户取消或失败返回 false。 */
export async function chooseLibraryRoot(): Promise<boolean> {
  try {
    const dir = await pickDirectory();
    if (!dir) return false;
    const applied = await applyLibraryRoot(dir);
    if (!applied) return false;
    toast("作品库已切换并重新载入", "ok");
    return true;
  } catch (e) {
    toast(errorText(e), "error");
    return false;
  }
}

export async function refreshLibrary() {
  try {
    await reloadLibrary();
    const lib = await loadLibrary();
    library.value = lib;
    settingsInfo.value = { ...settingsInfo.value, libraryRoot: lib.root };
    toast("作品库已重新载入", "ok");
  } catch (e) {
    toast(errorText(e), "error");
  }
}

/** 打开外链的统一封装：错误走现有 toast，不静默失败。 */
export async function openExternal(url: string): Promise<void> {
  try {
    const browser = ui.browserMode === "custom" && ui.browserPath.trim() ? ui.browserPath.trim() : undefined;
    await openUrl(url, browser);
  } catch (e) {
    toast(errorText(e), "error");
  }
}

function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}


window.setInterval(() => (nowTick.value = Date.now()), 30000);

export function coverUrl(w: Work, fallbackOriginal = false): string {
  return thumbUrl(fallbackOriginal ? w.coverRel || w.rel : w.coverRel || w.rel);
}

export function originalUrl(w: Work): string {
  return mediaUrl(w.rel);
}

export function apiRoot(): string {
  return apiBase();
}

export function authorOf(name: string): Author | undefined {
  return authors.value.find((a) => a.name === name);
}

export {
  revealPath, copyText, mediaUrl, thumbUrl, toggleMaximize,
  pickDirectory, openUrl, getSettings, getOverrides, saveOverrides
} from "./api";
