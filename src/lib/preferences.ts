/** UI 偏好状态、归一化与持久化；与业务 store 解耦。 */
import { computed, reactive, watch } from "vue";
import type { InjectionKey } from "vue";
import type { SortKey } from "./types";
import { ACCENTS } from "./accents";
import type { AccentId } from "./accents";
import { DEFAULT_KEYMAP, normalizeKeymap } from "./keymap";
import type { KeyMap } from "./keymap";
import { UI_KEY, readJson, writeJson } from "./storage";

/** 作者页可选的排序方式。 */
export type AuthorSortKey = "name" | "count" | "recent" | "earliest";

/** 作品列表可选的排序键；与 types.ts 的 SortKey 保持同口径。 */
const SORT_KEYS: SortKey[] = ["date_desc", "date_asc", "title", "author", "size", "added", "files", "kind"];
const AUTHOR_SORT_KEYS: AuthorSortKey[] = ["name", "count", "recent", "earliest"];

/** 网格列数：0 = 自动；其余必须在 2–16（网页版同口径）。 */
export const COL_MIN = 2;
export const COL_MAX = 16;
/** 播放页作者栏网格：2–6 列、1–6 行。 */
export const PA_COL_MIN = 2;
export const PA_COL_MAX = 6;

export const ui = reactive({
  sidebarCollapsed: false,
  /** 侧边栏宽度（可拖拽调整，持久化到 localStorage） */
  sidebarWidth: 232,
  columns: 0,
  colPresets: [4, 5, 6] as number[],
  // 播放页作者作品栏：列可调（2–6 列），卡片按 3:4 自适应。
  playerAuthorCols: 4,
  /** 本次运行内的排序（页面内容区临时切换，不跨启动保留） */
  sort: "date_desc" as SortKey,
  /** 跨启动保留的默认排序：每次启动时写回 ui.sort */
  defaultSort: "date_desc" as SortKey,
  kind: "all" as string,
  authorSort: "name" as AuthorSortKey,
  hoverInfo: true,
  motion: "full" as "full" | "reduced",
  autoplayNext: true,
  /** 外链浏览器：system = 系统默认；custom = 指定 ui.browserPath */
  browserMode: "system" as "system" | "custom",
  browserPath: "",
  accent: "clay" as AccentId,
  statusStrip: true,
  /** 每次启动后最大化窗口，保留底部任务栏（不是 F11 客户端全屏）。 */
  maximizeOnStart: false,
  seekStep: 5,
  /** 总览页随机批次自动轮换间隔（秒）；0 = 不自动切换。 */
  overviewRotateSec: 45,
  /** 总览页顶部横幅：是否显示 */
  heroEnabled: true,
  /** 总览页顶部标题；空 = 使用默认标题 */
  heroTitle: "",
  /** 总览页顶部说明；空 = 使用默认统计文案 */
  heroIntro: "",
  // 播放器偏好（设置 → 播放与沉浸）
  startMuted: false,
  defaultVolume: 0.9,
  rememberImmersive: false,
  albumInterval: 4,
  showCaption: true,
  keymap: { ...DEFAULT_KEYMAP } as KeyMap,
  /** 管理面板三项标签的顺序（可拖拽调整） */
  manageTabOrder: ["organize", "import", "dups"] as string[],
  /** 导入作品时文件夹浏览器的默认起点；空字符串表示系统下载目录 */
  importDefaultPath: "",
  /** 最近使用过的导入路径，最新的在前；最多保留 8 条。 */
  importRecentPaths: [] as string[],
  ...readJson(UI_KEY, {})
});

/** 设置面板里的草稿对象；所有控件先改草稿，点“应用/完成”后才写回 ui。 */
export const SETTINGS_DRAFT_KEY: InjectionKey<typeof ui> = Symbol("settings-draft");

normalizeColumns();
normalizeColPresets();
normalizeAuthorGrid();
normalizePlayerPrefs();
if (!ACCENTS.some((a) => a.id === ui.accent)) ui.accent = "clay";
if (!SORT_KEYS.includes(ui.defaultSort)) ui.defaultSort = "date_desc";
// 排序只在本次运行内临时生效：启动时一律回到用户设定的默认排序，避免上次随手切换被当成默认。
ui.sort = ui.defaultSort;
if (!AUTHOR_SORT_KEYS.includes(ui.authorSort)) ui.authorSort = "name";
if (ui.motion !== "reduced") ui.motion = "full";
if (ui.browserMode !== "custom") ui.browserMode = "system";
if (typeof ui.browserPath !== "string") ui.browserPath = "";
ui.seekStep = Math.min(30, Math.max(2, Number(ui.seekStep) || 5));
{
  const sec = Number(ui.overviewRotateSec);
  ui.overviewRotateSec = Number.isFinite(sec) && sec >= 0 && sec <= 600 ? Math.round(sec) : 45;
}
ui.keymap = normalizeKeymap(ui.keymap);
ui.heroEnabled = ui.heroEnabled !== false;
if (typeof ui.heroTitle !== "string") ui.heroTitle = "";
if (typeof ui.heroIntro !== "string") ui.heroIntro = "";
if (typeof ui.importDefaultPath !== "string") ui.importDefaultPath = "";
{
  const n = Number(ui.overviewRotateSec);
  ui.overviewRotateSec = Number.isFinite(n) && n >= 0 && n <= 600 ? Math.round(n) : 45;
}
{
  const valid = ["organize", "import", "dups"];
  const order = Array.isArray(ui.manageTabOrder) ? ui.manageTabOrder.filter((x) => valid.includes(x)) : [];
  for (const id of valid) if (!order.includes(id)) order.push(id);
  ui.manageTabOrder = order;
}

/** 网格列数：0 = 自动；其余必须在 2–16（网页版同口径）。 */
function normalizeColumns() {
  const n = Number(ui.columns);
  ui.columns = Number.isInteger(n) && n >= COL_MIN && n <= COL_MAX ? n : 0;
}

function normalizeColPresets() {
  const raw = Array.isArray(ui.colPresets) ? ui.colPresets : [];
  const out: number[] = [];
  for (let i = 0; i < 3; i++) {
    const n = Number(raw[i]);
    out.push(Number.isInteger(n) && n >= COL_MIN && n <= COL_MAX ? n : [4, 5, 6][i]);
  }
  ui.colPresets = out;
}

export function setColumns(n: number, target: typeof ui = ui) {
  target.columns = Number.isInteger(n) && n >= COL_MIN && n <= COL_MAX ? n : 0;
}

export function setDefaultSort(key: SortKey, target: typeof ui = ui) {
  if (!SORT_KEYS.includes(key)) return;
  target.defaultSort = key;
  target.sort = key;
}

export function setAuthorSort(key: AuthorSortKey, target: typeof ui = ui) {
  if (!AUTHOR_SORT_KEYS.includes(key)) return;
  target.authorSort = key;
}

function normalizeAuthorGrid() {  const c = Number(ui.playerAuthorCols);
  ui.playerAuthorCols = Number.isInteger(c) && c >= PA_COL_MIN && c <= PA_COL_MAX ? c : 4;
}

function normalizePlayerPrefs() {
  const legacyStartFullscreen = (ui as typeof ui & { fullscreenOnStart?: boolean }).fullscreenOnStart === true;
  ui.maximizeOnStart = ui.maximizeOnStart === true || legacyStartFullscreen;
  const recent = Array.isArray(ui.importRecentPaths) ? ui.importRecentPaths : [];
  ui.importRecentPaths = [...new Set(
    recent
      .map((p) => (typeof p === "string" ? p.trim() : ""))
      .filter(Boolean)
  )].slice(0, 8);
  ui.startMuted = ui.startMuted === true;
  ui.rememberImmersive = ui.rememberImmersive === true;
  ui.showCaption = ui.showCaption !== false;
  ui.defaultVolume = Math.min(1, Math.max(0, Number(ui.defaultVolume) || 0.9));
  const a = Number(ui.albumInterval);
  ui.albumInterval = Number.isInteger(a) && a >= 2 && a <= 10 ? a : 4;
}

export function setPlayerAuthorCols(n: number, target: typeof ui = ui) {
  const v = Number(n);
  if (!Number.isInteger(v) || v < PA_COL_MIN || v > PA_COL_MAX) return;
  target.playerAuthorCols = v;
}

export function setColPreset(index: number, n: number, target: typeof ui = ui) {
  if (index < 0 || index > 2) return;
  const value = Number(n);
  if (!Number.isInteger(value) || value < COL_MIN || value > COL_MAX) return;
  const next = target.colPresets.slice();
  next[index] = value;
  target.colPresets = next;
}

export const accentTheme = computed(() => ACCENTS.find((a) => a.id === ui.accent) || ACCENTS[0]);

/** 记录一次导入源目录，供文件夹选择器和“最近路径”使用。 */
export function rememberImportPath(path: string) {
  const p = path.trim();
  if (!p) return;
  ui.importRecentPaths = [p, ...ui.importRecentPaths.filter((x) => x !== p)].slice(0, 8);
}


export function persistUi() {
  writeJson(UI_KEY, ui);
}
watch(ui, persistUi, { deep: true });
window.addEventListener("beforeunload", persistUi);
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "hidden") persistUi();
});
