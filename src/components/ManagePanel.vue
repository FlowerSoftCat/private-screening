<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { X, Plus, Trash2, Save, RefreshCw, GripVertical, Pin, ChevronUp, ChevronDown, Link2, Unlink, Users, FolderInput, Layers, Upload, Copy, CheckCircle2, TriangleAlert } from "lucide-vue-next";
import { manage } from "../lib/manage";
import { buildIdentityArchive, thumbUrl as apiThumbUrl, thumbFile } from "../lib/api";
import { pickFolder } from "../lib/folderPicker";
import {
  authors, beginOperation, closeManage, endOperation, library, manageOpen, manageTab, refreshAfterWrite, rememberImportPath, revealPath, shelves, toast, ui, works
} from "../lib/store";

const busy = ref("");
const busyOperationDetail = ref("");
watch(busy, (value) => {
  if (value) beginOperation(value, busyOperationDetail.value || "正在处理，请稍候…");
  else {
    endOperation();
    busyOperationDetail.value = "";
  }
});
const tab = computed({
  get: () => manageTab.value,
  set: (v) => (manageTab.value = v)
});
const mode = computed<"authors" | "shelves" | "manage">(() =>
  tab.value === "authors" ? "authors" : tab.value === "shelves" ? "shelves" : "manage"
);
const railKicker = computed(() => mode.value === "authors" ? "AUTHOR" : mode.value === "shelves" ? "MODULES" : "MANAGE");
const railTitle = computed(() => mode.value === "authors" ? "作者管理" : mode.value === "shelves" ? "模块管理" : "管理");
const railHint = computed(() => mode.value === "authors"
  ? "作者置顶、分类、改名与小号关联都在这里，直接落盘到作者身份牌。"
  : mode.value === "shelves"
    ? "新建、改名、排序和删除板块，操作即时落盘。"
    : "整理归档、导入作品和重复清理；写操作直接落盘到作品库。");
const pageTitle = computed(() => ({ authors: "作者管理", shelves: "模块管理", organize: "整理与归档", import: "导入作品", dups: "重复件清理" }[tab.value]));
const manageTabDefs = [
  { id: "organize", label: "整理 / 归档", icon: FolderInput },
  { id: "import", label: "导入", icon: Upload },
  { id: "dups", label: "重复清理", icon: Copy }
];
const manageTabs = computed(() => {
  const order = ui.manageTabOrder;
  return order.map((id) => manageTabDefs.find((t) => t.id === id)).filter(Boolean) as typeof manageTabDefs;
});
const draggingTab = ref("");
const overTab = ref("");
const tabDragY = ref(0);
const tabDragging = ref(false);
const tabDropAfter = ref(false);
let tabStartY = 0;
let suppressTabClick = false;

function onTabPointerDown(e: MouseEvent, id: string) {
  if (e.button !== 0 || tabDragging.value) return;
  draggingTab.value = id;
  tabStartY = e.clientY;
  tabDragY.value = 0;
  overTab.value = id;
  window.addEventListener("mousemove", onTabPointerMove);
  window.addEventListener("mouseup", onTabPointerUp, { once: true });
}
function onTabPointerMove(e: MouseEvent) {
  if (!draggingTab.value) return;
  const dy = e.clientY - tabStartY;
  if (!tabDragging.value && Math.abs(dy) < 4) return;
  if (!tabDragging.value) {
    tabDragging.value = true;
    document.body.style.cursor = "grabbing";
  }
  tabDragY.value = dy;
  // 不要用 elementFromPoint：浮动中的按钮会跟着鼠标并盖住目标。
  // 直接按其他标签的矩形位置计算落点。
  const others = [...document.querySelectorAll<HTMLElement>("[data-manage-tab]")]
    .filter((el) => el.dataset.manageTab && el.dataset.manageTab !== draggingTab.value);
  let target: HTMLElement | null = null;
  let bestDist = Number.POSITIVE_INFINITY;
  for (const el of others) {
    const r = el.getBoundingClientRect();
    const inside = e.clientY >= r.top && e.clientY <= r.bottom;
    const dist = inside ? 0 : Math.min(Math.abs(e.clientY - r.top), Math.abs(e.clientY - r.bottom));
    if (dist < bestDist) {
      bestDist = dist;
      target = el;
    }
  }
  if (target) {
    overTab.value = target.dataset.manageTab || "";
    const rect = target.getBoundingClientRect();
    tabDropAfter.value = e.clientY > rect.top + rect.height / 2;
  }
}
function onTabPointerUp() {
  window.removeEventListener("mousemove", onTabPointerMove);
  document.body.style.cursor = "";
  const from = draggingTab.value;
  const to = overTab.value;
  if (tabDragging.value && from && to && from !== to) {
    const order = ui.manageTabOrder.filter((x) => x !== from);
    let at = order.indexOf(to);
    if (at >= 0) {
      if (tabDropAfter.value) at += 1;
      order.splice(at, 0, from);
      ui.manageTabOrder = order;
    }
    suppressTabClick = true;
    window.setTimeout(() => { suppressTabClick = false; }, 0);
  }
  draggingTab.value = "";
  overTab.value = "";
  tabDragY.value = 0;
  tabDragging.value = false;
  tabDropAfter.value = false;
}
function selectManageTab(id: string) {
  if (suppressTabClick) { suppressTabClick = false; return; }
  setManageTab(id);
}
function setManageTab(id: string) {
  manageTab.value = id as typeof manageTab.value;
}
function endTabDrag() {
  draggingTab.value = "";
  overTab.value = "";
}
const confirmText = ref("");
let confirmRun: (() => Promise<void>) | null = null;

function ask(text: string, run: () => Promise<void>) {
  confirmText.value = text;
  confirmRun = run;
}
async function doConfirm() {
  const run = confirmRun;
  confirmText.value = "";
  confirmRun = null;
  if (run) await run();
}
function fail(e: unknown) {
  toast(typeof e === "string" ? e : e instanceof Error ? e.message : String(e), "error");
}
async function run<T>(label: string, fn: () => Promise<T>, rescan = false): Promise<T | null> {
  if (busy.value) return null;
  busy.value = label;
  try {
    const r = await fn();
    const anyR = r as any;
    if (anyR && anyR.ok === false) throw new Error(anyR.reason || label + "失败");
    await refreshAfterWrite(rescan);
    return r;
  } catch (e) {
    fail(e);
    return null;
  } finally {
    busy.value = "";
  }
}

/* ---------- 板块 ---------- */
const newShelf = ref("");
const shelfName = ref<Record<string, string>>({});
const dragId = ref("");
async function createShelf() {
  const name = newShelf.value.trim();
  if (!name) return;
  if (await run("新建板块", () => manage.createShelf(name))) {
    newShelf.value = "";
    toast("板块已创建", "ok");
  }
}
async function renameShelf(id: string) {
  const name = (shelfName.value[id] || "").trim();
  if (!name) return;
  if (await run("重命名板块", () => manage.updateShelf(id, { name }))) toast("板块已重命名", "ok");
}
function dropShelf(targetId: string) {
  if (!dragId.value || dragId.value === targetId) return;
  const ids = shelves.value.map((s) => s.id).filter((id) => id !== dragId.value);
  const at = ids.indexOf(targetId);
  ids.splice(at < 0 ? ids.length : at, 0, dragId.value);
  dragId.value = "";
  void run("保存板块顺序", () => manage.reorderShelves(ids)).then((r) => {
    if (r !== null) toast("板块顺序已保存", "ok");
  });
}
function moveShelf(id: string, delta: number) {
  const ids = shelves.value.map((s) => s.id);
  const i = ids.indexOf(id);
  const j = i + delta;
  if (i < 0 || j < 0 || j >= ids.length) return;
  [ids[i], ids[j]] = [ids[j], ids[i]];
  void run("保存板块顺序", () => manage.reorderShelves(ids)).then((r) => {
    if (r !== null) toast("板块顺序已保存", "ok");
  });
}

/* ---------- 作者 ---------- */
const authorQuery = ref("");
const authorLimit = ref(80);
const authorList = computed(() => {
  const q = authorQuery.value.trim().toLowerCase();
  const list = q ? authors.value.filter((a) => a.name.toLowerCase().includes(q)) : authors.value.slice();
  return list.slice(0, authorLimit.value);
});
const editAuthorId = ref("");
const editAuthorName = ref("");
const mergeMain = ref("");
const mergeAlt = ref("");
const aliasMain = ref("");
const aliasAlt = ref("");
const groupName = ref("");
const groupAuthor = ref("");
const groupId = ref("");
const registry = ref<any>(null);
const aliases = computed<any[]>(() => registry.value?.aliases || []);
const groups = computed<any[]>(() => registry.value?.authorGroups || []);
const groupOf = computed<Record<string, string>>(() => registry.value?.authorGroupOf || {});

async function loadRegistry() {
  try {
    const r = await manage.registry();
    if (r && r.ok) registry.value = r.registry;
  } catch (e) { fail(e); }
}
function beginRename(a: any) {
  editAuthorId.value = a.id;
  editAuthorName.value = a.name;
}
async function saveAuthorName() {
  const from = authors.value.find((a) => a.id === editAuthorId.value);
  const to = editAuthorName.value.trim();
  if (!from || !to || to === from.name) return;
  if (await run("重命名作者", () => manage.renameAuthor(from.name, to), true)) {
    editAuthorId.value = "";
    await loadRegistry();
    toast("作者已改名（文件与身份牌同步）", "ok");
  }
}
async function toggleAuthorPin(a: any) {
  if ((await run("作者置顶", () => manage.setAuthorPin(a.id, !a.pinned))) !== null) {
    toast(a.pinned ? "已取消置顶" : "已置顶", "ok");
  }
}
async function mergeAuthors() {
  if (!mergeMain.value || !mergeAlt.value || mergeMain.value === mergeAlt.value) return;
  if ((await run("合并作者", () => manage.mergeAuthors(mergeMain.value, [mergeAlt.value]), true)) !== null) {
    toast("作者已合并", "ok");
  }
  await loadRegistry();
}
async function linkAlias() {
  if (!aliasMain.value || !aliasAlt.value || aliasMain.value === aliasAlt.value) return;
  if ((await run("关联小号", () => manage.linkAlias(aliasMain.value, aliasAlt.value))) !== null) {
    toast("小号已关联", "ok");
  }
  await loadRegistry();
}
async function unlinkAlias(id: string) {
  if ((await run("解除关联", () => manage.unlinkAlias(id))) !== null) {
    toast("已解除关联", "ok");
  }
  await loadRegistry();
}
async function createGroup() {
  const name = groupName.value.trim();
  if (!name) return;
  if ((await run("新建作者分类", () => manage.authorGroups({ action: "create", name }))) !== null) {
    toast("作者分类已创建", "ok");
  }
  groupName.value = "";
  await loadRegistry();
}
async function assignGroup() {
  if (!groupAuthor.value) return;
  if ((await run("归类作者", () => manage.authorGroups({ action: "assign", authors: [groupAuthor.value], groupId: groupId.value }))) !== null) {
    toast("作者已归类", "ok");
  }
  await loadRegistry();
}

/* ---------- 整理 ---------- */
const archive = ref<any>(null);
const classify = ref<any>(null);
const identity = ref<any>(null);
async function buildIdentities() {
  identity.value = await run("生成身份档案", () => buildIdentityArchive());
  if (identity.value) toast("身份档案已生成", "ok");
}
async function scanArchive() {
  archive.value = await run("扫描归档", () => manage.scanArchive(true));
}
async function applyArchive() {
  if ((await run("按作者归档", () => manage.applyArchive(), true)) !== null) {
    toast("归档完成", "ok");
  }
  archive.value = null;
}
async function cleanOrphans() {
  if ((await run("清理空壳", () => manage.cleanOrphans(), true)) !== null) {
    toast("空壳已清理", "ok");
  }
}
async function scanClassify() {
  classify.value = await run("扫描归类", () => manage.classifyScan());
}
async function applyClassify() {
  if ((await run("执行归类", () => manage.classifyApply(), true)) !== null) {
    toast("归类完成", "ok");
  }
  classify.value = null;
}

/* ---------- 导入 ---------- */
const importSrc = ref(ui.importRecentPaths?.[0] || ui.importDefaultPath || "");
const importMode = ref<"copy" | "move">("move");
const importSkipDuplicates = ref(true);
const importPreview = ref<any>(null);
const importResult = ref<any>(null);
const importPreviewLoading = ref(false);
const importPreviewError = ref("");
const importThumbs = ref<Record<string, string | null>>({});
let importThumbToken = 0;
let importThumbsPromise: Promise<void> = Promise.resolve();
function importThumbUrl(rel: string) { return apiThumbUrl(rel); }
function thumbUrl(rel: string) { return apiThumbUrl(rel); }

async function loadImportThumbs(files: any[]) {
  const token = ++importThumbToken;
  importThumbs.value = {};
  const take = files.slice(0, 60);
  for (const f of take) {
    if (token !== importThumbToken) return;
    if (!f.abs) continue;
    const url = await thumbFile(f.abs);
    if (token !== importThumbToken) return;
    if (url) importThumbs.value = { ...importThumbs.value, [f.rel]: url };
  }
}
let importPreviewTimer = 0;
function importPathName(path: string) {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts.slice(-2).join(" / ") || path;
}
function useImportPath(path: string) {
  importSrc.value = path;
  importPreview.value = null;
  importResult.value = null;
  void previewImport();
}
async function chooseImportDir() {
  const start = importSrc.value.trim() || ui.importRecentPaths?.[0] || ui.importDefaultPath || "";
  const dir = await pickFolder("选择要导入的素材文件夹", start);
  if (dir) {
    importSrc.value = dir;
    rememberImportPath(dir);
  }
}
function fmtBytes(n: number) {
  if (!n) return "0 B";
  if (n < 1024) return n + " B";
  if (n < 1048576) return (n / 1024).toFixed(1) + " KB";
  return (n / 1048576).toFixed(1) + " MB";
}
const importAuthors = computed<any[]>(() => {
  const list = importPreview.value?.authors || [];
  return [...list].sort((a, b) => Number(b.count) - Number(a.count));
});
const importCount = computed(() => Number(importPreview.value?.count || 0));
/** 预览网格只渲染前 36 个，避免 500 张图同时发请求。 */
const importFiles = computed(() => (importPreview.value?.files || []).slice(0, 24));
const importGridMore = computed(() => Math.max(0, importCount.value - importFiles.value.length));
const importSuccessCount = computed(() => Number(importResult.value?.copied || 0) + Number(importResult.value?.moved || 0));
const importHasIssues = computed(() => {
  const r = importResult.value;
  if (!r) return false;
  return !!(r.failed || r.stuckCount || r.skippedDuplicates || r.unplaced?.length || (r.mode === "move" && (r.remainingSources || r.leftoverCount)));
});
const importModeText = computed(() => importResult.value?.mode === "move" ? "移动模式" : "复制模式");
const importRemainingExtra = computed(() =>
  Math.max(0, Number(importResult.value?.remainingSources || 0) - Number(importResult.value?.stuckCount || 0))
);
const isVideoName = (name: string) => /\.(mp4|mov|m4v|webm|mkv|avi|flv|wmv|ts|3gp)$/i.test(name || "");
const importSize = computed(() => Number(importPreview.value?.totalBytes || 0));
async function previewImport(silent = false) {
  const src = importSrc.value.trim();
  if (!src || busy.value) return;
  importPreviewLoading.value = true;
  importPreviewError.value = "";
  try {
    const r = await manage.importPreview(src);
    if (r && (r as any).ok === false) throw new Error((r as any).reason || "预览失败");
    importPreview.value = r;
    rememberImportPath(src);
    importThumbsPromise = loadImportThumbs(r?.files || []);
    void importThumbsPromise;
    if (!silent) toast("预览完成，请确认后导入", "info");
  } catch (e) {
    importPreview.value = null;
    importPreviewError.value = e instanceof Error ? e.message : String(e);
    if (!silent) fail(e);
  } finally {
    importPreviewLoading.value = false;
  }
}

async function requestImport() {
  if (!importSrc.value.trim() || busy.value) return;
  if (!importPreview.value) {
    await previewImport(true);
  }
  if (!importPreview.value) return;
  if (!importCount.value) {
    toast("当前文件夹没有可导入的媒体文件", "error");
    return;
  }
  const dup = Number(importPreview.value?.dupHint || 0);
  const dupText = dup > 0
    ? `\n\n检测到 ${dup} 个文件在媒体库中已有同名同大小内容；${importSkipDuplicates.value ? "当前设置会跳过这些重复文件。" : "继续导入会保留两份并自动改名。"}可在「重复清理」里处理旧副本。`
    : "";
  ask(`确认导入 ${importCount.value} 个文件（${importMode.value === "move" ? "移动" : "复制"}）？${dupText}`, applyImport);
}

watch(importSrc, (value) => {
  window.clearTimeout(importPreviewTimer);
  importPreview.value = null;
  importPreviewError.value = "";
  importResult.value = null;
  if (!value.trim()) return;
  importPreviewTimer = window.setTimeout(() => { if (!busy.value) void previewImport(true); }, 550);
});

async function revealSourceFolder() {
  const path = importSrc.value.trim();
  if (!path) return;
  try { await revealPath(path); }
  catch (e) { toast(e instanceof Error ? e.message : String(e), "error"); }
}

async function applyImport() {
  if (!importSrc.value.trim() || !importPreview.value || busy.value) return;
  busyOperationDetail.value = "正在整理导入信息并释放预览缩略图…";
  busy.value = "准备导入";
  // 预览缩略图会用 ffmpeg 打开源文件；如果此时直接移动，源文件会被占用。
  importThumbToken++;
  try { await importThumbsPromise; } catch { /* ignore */ }
  busyOperationDetail.value = "正在复制 / 移动文件，请稍候…";
  busy.value = "执行导入";
  try {
    const dupHint = Number(importPreview.value?.dupHint || 0);
    const result = await manage.importApply(importSrc.value.trim(), importMode.value, undefined, importSkipDuplicates.value);
    if (result && (result as any).ok === false) throw new Error((result as any).reason || "导入失败");
    importResult.value = result;
    importPreview.value = null;
    toast(`导入完成：${result.copied ?? 0} 个复制，${result.moved ?? 0} 个移动，失败 ${result.failed ?? 0} 个`, result.failed ? "info" : "ok");
    if (dupHint > 0 || result.skippedDuplicates) void scanDupsInBackground();
    // 先展示结果，再刷新列表；刷新失败不影响已经展示的导入计数。
    try { await refreshAfterWrite(true); } catch { /* 结果已保留 */ }
  } catch (e) {
    fail(e);
  } finally {
    busy.value = "";
  }
}

/* ---------- 重复 ---------- */
const dups = ref<any>(null);
const selectedDupGroups = ref<Set<number>>(new Set());
const dupGroups = computed(() => (dups.value?.groups || []).slice(0, 60));
watch(dups, (value) => {
  selectedDupGroups.value = new Set((value?.groups || []).map((_: any, i: number) => i));
});
function dupRel(f: any) { return typeof f === "string" ? f : f?.rel || ""; }
function dupKeepIndex(g: any) {
  const files = g?.files || [];
  const keep = g?.keep || "";
  const idx = files.findIndex((f: any) => dupRel(f) === keep);
  return idx >= 0 ? idx : 0;
}
function dupName(rel: string) { return rel.split("/").pop() || rel; }
function dupSelected(i: number | string) { return selectedDupGroups.value.has(Number(i)); }
function toggleDupGroup(i: number | string) {
  const idx = Number(i);
  const next = new Set(selectedDupGroups.value);
  if (next.has(idx)) next.delete(idx); else next.add(idx);
  selectedDupGroups.value = next;
}
function selectAllDups(on: boolean) {
  selectedDupGroups.value = on
    ? new Set((dups.value?.groups || []).map((_: any, i: number) => i))
    : new Set();
}
async function scanDups() {
  busyOperationDetail.value = "正在计算文件指纹并生成缩略图…";
  dups.value = await run("扫描重复件", () => manage.dupList());
}
async function scanDupsInBackground() {
  try {
    const r = await manage.dupList();
    if (r && (r as any).ok !== false) {
      dups.value = r;
      const count = (r.groups || []).length;
      if (count > 0) toast("发现 " + count + " 组重复文件，可在重复清理里预览", "info");
    }
  } catch { /* 后台扫描失败不打断浏览 */ }
}
async function cleanDups() {
  const groups: any[] = (dups.value?.groups || []).filter((_: any, i: number) => selectedDupGroups.value.has(i));
  const rels: string[] = [];
  for (const g of groups) {
    const files = g.files || g.dups || [];
    const keep = dupRel(files[dupKeepIndex(g)]);
    files.forEach((f: any) => {
      const rel = dupRel(f);
      if (rel && rel !== keep) rels.push(rel);
    });
  }
  if (!rels.length) {
    toast("没有勾选要清理的重复组", "info");
    return;
  }
  const preview = groups.slice(0, 5).map((g) => {
    const files = g.files || [];
    return "· " + dupName(dupRel(files[dupKeepIndex(g)]));
  }).join("\n");
  ask(
    "将从 " + groups.length + " 组中删除 " + rels.length + " 个重复副本，每组保留 1 个原件；删除不可恢复。\n\n" + preview + (groups.length > 5 ? "\n…还有 " + (groups.length - 5) + " 组" : ""),
    async () => {
      busyOperationDetail.value = "正在删除选中的重复副本，请稍候…";
      await run("清理重复件", () => manage.cleanDups(rels), true);
      dups.value = null;
    }
  );
}

onMounted(loadRegistry);
watch(manageOpen, (v) => {
  if (!v) return;
  loadRegistry();
  if (tab.value === "dups" && !dups.value) void scanDups();
});
watch(tab, (v) => {
  if (v === "dups" && !dups.value && !busy.value) void scanDups();
});
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div v-if="manageOpen" class="settings-scrim" @pointerdown.self="closeManage"></div>
    </Transition>
    <Transition name="settings">
      <section v-if="manageOpen" class="settings" role="dialog" :aria-label="pageTitle">
        <aside class="settings-rail">
          <div class="settings-kicker">{{ railKicker }}</div>
          <h2>{{ railTitle }}</h2>
          <p class="settings-rail-hint">{{ railHint }}</p>
          <nav v-if="mode === 'manage'" class="settings-tabs">
            <button
              v-for="t in manageTabs"
              :key="t.id"
              :data-manage-tab="t.id"
              :class="{ 'is-on': tab === t.id, 'is-drag-over': overTab === t.id && draggingTab !== t.id, 'is-dragging': tabDragging && draggingTab === t.id }"
              :style="tabDragging && draggingTab === t.id ? { transform: 'translateY(' + tabDragY + 'px) scale(1.02)' } : {}"
              :title="t.label + '（按住拖动调整顺序）'"
              @click="selectManageTab(t.id)"
              @mousedown="onTabPointerDown($event, t.id)"
            >
              <component :is="t.icon" :size="14" />
              <span>{{ t.label }}</span>
              <GripVertical :size="12" class="tab-grip" />
            </button>
          </nav>
          <nav v-else-if="mode === 'shelves'" class="settings-tabs">
            <button class="is-on"><Layers :size="14" />板块管理</button>
          </nav>
          <nav v-else class="settings-tabs">
            <button class="is-on"><Users :size="14" />作者管理</button>
          </nav>
          <div class="settings-rail-foot">当前作品库：<br />{{ library?.root || "未设置" }}</div>
        </aside>

        <div class="settings-main">
          <header class="settings-head">
            <div>
              <div class="settings-kicker">{{ railKicker }}</div>
              <h2>{{ pageTitle }}</h2>
              <p>操作即时生效；改文件的操作完成后会自动重扫并刷新列表。</p>
            </div>
            <button class="icon-btn" title="关闭 (Esc)" @click="closeManage"><X :size="17" /></button>
          </header>

          <div class="settings-scroll" data-scroll-root>
            <!-- 板块 -->
            <template v-if="tab === 'shelves'">
              <section class="settings-block">
                <div class="settings-label"><Plus :size="14" />新建板块</div>
                <div class="mg-row">
                  <input v-model="newShelf" class="lib-root-input" placeholder="板块名称，例如「我的收藏」" @keyup.enter="createShelf" />
                  <button class="btn btn-primary btn-sm" :disabled="!newShelf.trim() || !!busy" @click="createShelf">创建</button>
                </div>
              </section>
              <section class="settings-block">
                <div class="settings-label"><GripVertical :size="14" />现有板块（拖拽或上下按钮排序）</div>
                <div class="mg-shelf-list">
                  <div v-for="s in shelves" :key="s.id" class="mg-shelf">
                    <GripVertical :size="14" class="mg-grip" />
                    <i class="mg-dot" :style="{ background: s.color || 'var(--accent)' }"></i>
                    <input
                      class="mg-shelf-name"
                      :value="shelfName[s.id] ?? s.name"
                      @input="shelfName[s.id] = ($event.target as HTMLInputElement).value"
                      @keyup.enter="renameShelf(s.id)"
                      @blur="renameShelf(s.id)"
                    />
                    <span class="mg-count">{{ s.count }} 件</span>
                    <button class="pc-btn" title="删除板块" @click="ask('删除板块「' + s.name + '」？作品本身不会被删除。', async () => { await run('删除板块', () => manage.deleteShelf(s.id)); })">
                      <Trash2 :size="14" />
                    </button>
                  </div>
                </div>
              </section>
            </template>

            <!-- 作者 -->
            <template v-else-if="tab === 'authors'">
              <section class="settings-block">
                <div class="settings-label"><Pin :size="14" />作者置顶 / 改名 / 合并 / 关联</div>
                <div class="mg-row">
                  <input v-model="authorQuery" class="lib-root-input" placeholder="搜索作者…" />
                  <select v-model="mergeMain" class="mg-select"><option value="">主号…</option><option v-for="a in authorList" :key="a.id" :value="a.name">{{ a.name }}</option></select>
                  <select v-model="mergeAlt" class="mg-select"><option value="">并入…</option><option v-for="a in authorList" :key="a.id" :value="a.name">{{ a.name }}</option></select>
                  <button class="btn btn-ghost btn-sm" :disabled="!mergeMain || !mergeAlt || !!busy" @click="ask('合并会把这些作者的文件真的搬进主号目录并改名，确定？', mergeAuthors)">合并（搬文件）</button>
                </div>
                <div class="mg-row">
                  <select v-model="aliasMain" class="mg-select"><option value="">主号…</option><option v-for="a in authorList" :key="a.id" :value="a.name">{{ a.name }}</option></select>
                  <select v-model="aliasAlt" class="mg-select"><option value="">小号…</option><option v-for="a in authorList" :key="a.id" :value="a.name">{{ a.name }}</option></select>
                  <button class="btn btn-ghost btn-sm" :disabled="!aliasMain || !aliasAlt || !!busy" @click="linkAlias"><Link2 :size="12" />只关联不动文件</button>
                </div>
                <div class="mg-row">
                  <input v-model="groupName" class="lib-root-input" placeholder="新建作者分类名称" />
                  <button class="btn btn-ghost btn-sm" :disabled="!groupName.trim() || !!busy" @click="createGroup">新建分类</button>
                </div>
                <div class="mg-row">
                  <select v-model="groupAuthor" class="mg-select"><option value="">作者…</option><option v-for="a in authorList" :key="a.id" :value="a.name">{{ a.name }}</option></select>
                  <select v-model="groupId" class="mg-select"><option value="">未分类</option><option v-for="g in groups" :key="g.id" :value="g.id">{{ g.name }}</option></select>
                  <button class="btn btn-ghost btn-sm" :disabled="!groupAuthor || !!busy" @click="assignGroup">归类</button>
                </div>
              </section>

              <section class="settings-block">
                <div class="mg-list">
                  <div v-for="a in authorList" :key="a.id" class="mg-author">
                    <button class="pc-btn" :class="{ 'is-on': a.pinned }" :title="a.pinned ? '取消置顶' : '置顶作者'" @click="toggleAuthorPin(a)">
                      <Pin :size="13" />
                    </button>
                    <template v-if="editAuthorId === a.id">
                      <input v-model="editAuthorName" class="mg-shelf-name" @keyup.enter="saveAuthorName" />
                      <button class="pc-btn" title="保存" @click="saveAuthorName"><Save :size="13" /></button>
                      <button class="pc-btn" title="取消" @click="editAuthorId = ''"><X :size="13" /></button>
                    </template>
                    <template v-else>
                      <b class="mg-name">{{ a.name }}</b>
                      <span class="mg-count">{{ a.count }} 件</span>
                      <span v-if="a.group" class="mg-tag">{{ a.group }}</span>
                      <button class="btn btn-ghost btn-sm" @click="beginRename(a)">改名</button>
                    </template>
                  </div>
                </div>
                <button v-if="authorList.length >= authorLimit" class="btn btn-ghost btn-sm mg-more" @click="authorLimit += 120">加载更多</button>
              </section>

              <section class="settings-block">
                <div class="settings-label"><Users :size="14" />已有小号关联</div>
                <div v-if="!aliases.length" class="settings-hint">暂无关联。</div>
                <div v-for="al in aliases" :key="al.id" class="mg-alias">
                  <span>{{ al.main }}</span><span class="mg-arrow">↔</span><span>{{ al.alt }}</span>
                  <button class="pc-btn" title="解除关联" @click="unlinkAlias(al.id)"><Unlink :size="13" /></button>
                </div>
                <div class="settings-hint" v-if="groups.length">分类：{{ groups.map((g: any) => g.name).join(" / ") }}</div>
              </section>
            </template>

            <!-- 整理 -->
            <template v-else-if="tab === 'organize'">
              <section class="settings-block">
                <div class="settings-label"><FolderInput :size="14" />按作者归档</div>
                <p class="settings-hint">扫描未整理的文件，按「作者/作品/文件」结构搬进作者目录；目标重名自动编号，不覆盖已有文件。</p>
                <div class="mg-row">
                  <button class="btn btn-ghost btn-sm" :disabled="!!busy" @click="scanArchive">扫描归档计划</button>
                  <button class="btn btn-primary btn-sm" :disabled="!!busy" @click="ask('将按作者移动磁盘上的媒体文件，确认执行？', applyArchive)">执行归档</button>
                  <button class="btn btn-ghost btn-sm" :disabled="!!busy" @click="ask('清理已归档但只剩 work.json 的空壳目录？', cleanOrphans)">清理空壳</button>
                </div>
                <div v-if="archive" class="settings-hint">
                  待归档作者：{{ (archive.authors || []).length }} 位 · 待移动文件：{{ archive.total || archive.files || 0 }}
                  <div v-for="a in (archive.authors || []).slice(0, 8)" :key="a.name || a" class="mg-line">· {{ a.name || a }}（{{ a.count || a.files?.length || 0 }}）</div>
                </div>
              </section>
              <section class="settings-block">
                <div class="settings-label"><Layers :size="14" />分类身份档案</div>
                <p class="settings-hint">按「置顶 / 作者分类 / 未分类 → 作者 → 作品」生成独立身份档案目录，不改动媒体文件与现有身份牌。</p>
                <div class="mg-row">
                  <button class="btn btn-ghost btn-sm" :disabled="!!busy" @click="buildIdentities">生成身份档案目录</button>
                </div>
                <div v-if="identity" class="settings-hint">身份档案：{{ identity.authors }} 位作者 · {{ identity.works }} 件作品 · 分类：{{ (identity.categories || []).join(" / ") }}</div>
              </section>
              <section class="settings-block">
                <div class="settings-label"><FolderInput :size="14" />同目录归类</div>
                <p class="settings-hint">把同目录下核心名相同的散文件归进同一个作品目录。</p>
                <div class="mg-row">
                  <button class="btn btn-ghost btn-sm" :disabled="!!busy" @click="scanClassify">扫描待归类</button>
                  <button class="btn btn-primary btn-sm" :disabled="!!busy" @click="ask('执行归类会移动文件，确认？', applyClassify)">执行归类</button>
                </div>
                <div v-if="classify" class="settings-hint">待归类分组：{{ (classify.groups || []).length }}</div>
              </section>
            </template>

            <!-- 导入 -->
            <template v-else-if="tab === 'import'">
              <section class="settings-block">
                <div class="settings-label"><Plus :size="14" />从文件夹导入</div>
                <div class="mg-row">
                  <input v-model="importSrc" class="lib-root-input" placeholder="素材文件夹绝对路径" />
                  <button class="btn btn-ghost btn-sm" @click="chooseImportDir">选择文件夹…</button>
                </div>
                <div v-if="ui.importRecentPaths.length" class="import-history">
                  <span class="import-history-label">最近</span>
                  <button
                    v-for="p in ui.importRecentPaths"
                    :key="p"
                    type="button"
                    class="import-history-chip"
                    :title="p"
                    @click="useImportPath(p)"
                  >{{ importPathName(p) }}</button>
                </div>
                <div class="settings-hint">文件夹导入会递归扫描其中的图片、视频和实况文件；按文件名解析作者与作品名归档。</div>
                <div v-if="importPreviewLoading" class="settings-hint import-loading"><RefreshCw :size="12" class="fp-spin" />正在读取目录并生成预览…</div>
                <div v-else-if="importPreviewError" class="settings-hint is-error-text">{{ importPreviewError }}</div>
              </section>

              <section class="settings-block">
                <div class="settings-label"><FolderInput :size="14" />导入方式</div>
                <div class="seg is-wide import-mode">
                  <button :class="{ 'is-on': importMode === 'copy' }" @click="importMode = 'copy'; importResult = null">复制进来</button>
                  <button :class="{ 'is-on': importMode === 'move' }" @click="importMode = 'move'; importResult = null">移动进来（源目录文件会移走）</button>
                </div>
                <p class="settings-hint">复制：保留源文件。移动：导入成功后尝试从源目录移除；无法删除时会保留源文件并在结果中说明，不影响作品入库。</p>
                <label class="import-skip"><input v-model="importSkipDuplicates" type="checkbox" /> 跳过媒体库已有的同名同大小文件（推荐，避免重复作品）</label>
                <div class="mg-row">
                  <button class="btn btn-ghost btn-sm" :disabled="!importSrc.trim() || !importCount || !!busy" @click="previewImport()">预览并确认</button>
                  <button class="btn btn-primary btn-sm" :disabled="!importSrc.trim() || !!busy" @click="requestImport">开始导入</button>
                </div>
              </section>

              <section v-if="importPreview" class="settings-block import-preview-card">
                <div class="settings-label"><Save :size="14" />确认导入信息</div>
                <div class="import-summary">
                  <div><span>来源</span><b>{{ importPreview.src || importSrc }}</b></div>
                  <div><span>文件</span><b>{{ importCount }} 个 · {{ fmtBytes(importSize) }}</b></div>
                  <div><span>方式</span><b>{{ importMode === 'move' ? '移动（源文件会离开原目录）' : '复制（保留源文件）' }}</b></div>
                  <div><span>落点</span><b>按作者 / 作品名归档到媒体库</b></div>
                  <div v-if="importPreview.dupHint"><span>发现重复文件</span><b class="is-warn">{{ importPreview.dupHint }} 个媒体库已有同名同大小内容；{{ importSkipDuplicates ? "当前会跳过这些重复文件。" : "当前会保留两份并自动改名。" }}导入后可在「重复清理」里处理旧副本。</b></div>
                </div>
                <div v-if="importAuthors.length" class="import-authors">
                  <div class="settings-hint">识别到 {{ importAuthors.length }} 位作者：</div>
                  <div class="import-author-list">
                    <span v-for="a in importAuthors.slice(0, 12)" :key="a.name" class="import-author-chip">{{ a.name }} · {{ a.count }}</span>
                    <span v-if="importAuthors.length > 12" class="settings-hint">等 {{ importAuthors.length }} 位</span>
                  </div>
                </div>
                <div v-if="!importCount" class="settings-hint is-error-text">没有在当前文件夹发现可导入的媒体文件。</div>
                <div v-if="importPreview.truncated" class="settings-hint">文件列表较长，预览只展示前 500 个；导入会处理全部文件。</div>
                <div v-if="importFiles.length" class="import-grid">
                  <figure v-for="f in importFiles" :key="f.rel" class="ig-item" :title="f.name">
                    <span class="ig-thumb">
                      <img v-if="importThumbs[f.rel]" :src="importThumbs[f.rel]!" :alt="f.name" loading="lazy" />
                      <span v-else class="ig-ph">{{ Math.max(1, Math.round((f.size || 0) / 1024)) }} KB</span>
                      <i v-if="isVideoName(f.name)" class="ig-kind">视频</i>
                    </span>
                    <figcaption>
                      <b>{{ f.name }}</b>
                      <small>{{ Math.max(1, Math.round((f.size || 0) / 1024)) }} KB</small>
                    </figcaption>
                  </figure>
                </div>
              </section>

              <section v-if="importResult" class="settings-block import-result-card">
                <div class="import-result-hero">
                  <div class="ir-hero-icon"><CheckCircle2 :size="22" /></div>
                  <div>
                    <div class="ir-kicker">IMPORT COMPLETE</div>
                    <h3>导入完成：{{ importSuccessCount }} 个文件已入库</h3>
                    <p>{{ importModeText }}。{{ importHasIssues ? "作品已经进来了，下面几项是源文件或作者信息需要你留意。" : "全部处理完成，没有需要你处理的事项。" }}</p>
                  </div>
                </div>

                <div class="ir-stats">
                  <div class="ir-stat"><b>{{ importSuccessCount }}</b><span>成功入库</span></div>
                  <div class="ir-stat"><b>{{ importResult.copied || 0 }}</b><span>复制</span></div>
                  <div class="ir-stat"><b>{{ importResult.moved || 0 }}</b><span>移动</span></div>
                  <div v-if="importResult.renamed" class="ir-stat"><b>{{ importResult.renamed }}</b><span>自动改名</span></div>
                  <div v-if="importResult.skippedDuplicates" class="ir-stat"><b>{{ importResult.skippedDuplicates }}</b><span>跳过重复</span></div>
                </div>

                <div v-if="importHasIssues" class="ir-notices">
                  <div v-if="importResult.skippedDuplicates" class="ir-notice is-info">
                    <TriangleAlert :size="17" />
                    <div>
                      <b>{{ importResult.skippedDuplicates }} 个文件是媒体库已有的重复内容</b>
                      <p>已按设置跳过，没有重复入库，也不会覆盖原作品。源文件保留在原文件夹，可在「重复清理」里整理旧副本。</p>
                      <button class="btn btn-ghost btn-sm" @click="tab = 'dups'">打开重复清理</button>
                    </div>
                  </div>
                  <div v-if="importResult.failed" class="ir-notice is-danger">
                    <TriangleAlert :size="17" />
                    <div>
                      <b>{{ importResult.failed }} 个文件导入失败</b>
                      <p>这些文件没有进入作品库，源文件仍在原文件夹。可以重新导入，技术原因可在下方展开查看。</p>
                    </div>
                  </div>
                  <div v-if="importResult.stuckCount" class="ir-notice is-warn">
                    <TriangleAlert :size="17" />
                    <div>
                      <b>{{ importResult.stuckCount }} 个文件没从原文件夹移走</b>
                      <p>作品已经导入成功，但原文件还在，通常是被播放器、资源管理器占用，或文件夹只读。<b>不需要重做导入</b>，确认不再使用后可手动删除。</p>
                    </div>
                  </div>
                  <div v-if="importResult.unplaced?.length" class="ir-notice is-info">
                    <TriangleAlert :size="17" />
                    <div>
                      <b>{{ importResult.unplaced.length }} 个作品暂时没识别出作者</b>
                      <p>它们已经放进作品库的 <code>_imports</code> 里，不影响播放。之后可以在作者管理或作品管理里补上作者。</p>
                    </div>
                  </div>
                  <div v-if="importResult.mode === 'move' && importRemainingExtra > 0" class="ir-notice is-warn">
                    <TriangleAlert :size="17" />
                    <div>
                      <b>源文件夹里还有 {{ importRemainingExtra }} 个媒体文件</b>
                      <p>这些文件可能只读或正被占用，系统没有删除它们。作品导入结果不受影响。</p>
                    </div>
                  </div>
                  <div v-if="importResult.mode === 'move' && importResult.leftoverCount" class="ir-notice is-info">
                    <TriangleAlert :size="17" />
                    <div>
                      <b>源文件夹还有 {{ importResult.leftoverCount }} 个非媒体文件</b>
                      <p>比如字幕、封面、说明文件。按设计不会导入，也不会删除，原样留在原文件夹。</p>
                    </div>
                  </div>
                </div>

                <div v-if="importResult.mode === 'move' && importResult.leftover?.length" class="ir-leftover">
                  <div class="ir-leftover-head">没有导入、但保留在原文件夹的文件</div>
                  <div v-for="(f, i) in importResult.leftover.slice(0, 6)" :key="'lf-' + i" class="ir-file-line">{{ f }}</div>
                  <div v-if="importResult.leftoverCount > 6" class="ir-file-line">…还有 {{ importResult.leftoverCount - 6 }} 个</div>
                  <button class="btn btn-ghost btn-sm" @click="revealSourceFolder">打开源文件夹看看</button>
                </div>

                <details v-if="importResult.details?.length" class="ir-details">
                  <summary>查看技术细节</summary>
                  <div v-for="(line, i) in importResult.details.slice(0, 12)" :key="i" class="ir-file-line">{{ line }}</div>
                </details>

                <div class="ir-actions">
                  <button class="btn btn-primary btn-sm" @click="importResult = null; importPreview = null">继续导入下一批</button>
                </div>
              </section>

            </template>

            <!-- 重复 -->
            <template v-else-if="tab === 'dups'">
              <section class="settings-block">
                <div class="settings-label"><RefreshCw :size="14" />重复文件自动扫描</div>
                <p class="settings-hint">进入此页会自动扫描整个媒体库，按文件内容指纹识别重复件。下面会显示每一份的缩略图、路径和处理方式，确认后再清理。</p>
                <div class="mg-row">
                  <button class="btn btn-ghost btn-sm" :disabled="!!busy" @click="scanDups">{{ dups ? "重新扫描" : "正在扫描…" }}</button>
                  <button class="btn btn-ghost btn-sm" :disabled="!dups" @click="selectAllDups(true)">全选</button>
                  <button class="btn btn-ghost btn-sm" :disabled="!dups" @click="selectAllDups(false)">全不选</button>
                  <button class="btn btn-primary btn-sm" :disabled="!dups || !selectedDupGroups.size || !!busy" @click="cleanDups">清理选中的 {{ selectedDupGroups.size }} 组</button>
                </div>
                <div v-if="dups" class="dup-summary">
                  <b>{{ (dups.groups || []).length }} 组重复</b>
                  <span>已选 {{ selectedDupGroups.size }} 组</span>
                  <span>可回收 {{ dups.savedBytes ? Math.round(dups.savedBytes / 1048576) + " MB" : "—" }}</span>
                </div>
                <div v-if="busy && !dups" class="settings-hint">正在计算文件指纹，文件较多时会稍慢…</div>
              </section>

              <section v-if="dups?.groups?.length" class="settings-block">
                <div class="settings-label"><Copy :size="14" />扫描结果预览（每组只保留一份原件）</div>
                <div class="dup-groups">
                  <article
                    v-for="(g, i) in dupGroups"
                    :key="'dg-' + i"
                    class="dup-group"
                    :class="{ 'is-selected': dupSelected(i) }"
                  >
                    <header class="dup-group-head">
                      <label>
                        <input type="checkbox" :checked="dupSelected(i)" @change="toggleDupGroup(i)" />
                        <b>{{ dupName(dupRel((g.files || [])[dupKeepIndex(g)])) }}</b>
                      </label>
                      <span>{{ (g.files || []).length }} 份 · {{ g.size ? fmtBytes(g.size) : "" }}</span>
                    </header>
                    <div class="dup-file-list">
                      <figure
                        v-for="(f, j) in (g.files || [])"
                        :key="'df-' + j"
                        class="dup-file"
                        :class="{ 'is-keep': j === dupKeepIndex(g), 'is-delete': j !== dupKeepIndex(g) }"
                      >
                        <img :src="thumbUrl(dupRel(f))" :alt="dupName(dupRel(f))" loading="lazy" />
                        <figcaption>
                          <span class="dup-badge">{{ j === dupKeepIndex(g) ? "保留原件" : "将删除副本" }}</span>
                          <b>{{ dupName(dupRel(f)) }}</b>
                          <small>{{ f.size ? fmtBytes(f.size) : "" }}{{ f.hasMeta ? " · 有身份牌" : " · 无身份牌" }}</small>
                          <small class="dup-rel">{{ dupRel(f) }}</small>
                        </figcaption>
                      </figure>
                    </div>
                  </article>
                </div>
                <p v-if="(dups.groups || []).length > 60" class="settings-hint">只展示前 60 组；清理时会处理所有已勾选的组。</p>
              </section>

              <section v-else-if="dups" class="settings-block">
                <div class="settings-label"><CheckCircle2 :size="14" />没有发现重复文件</div>
                <p class="settings-hint">当前媒体库没有内容指纹相同的重复件。</p>
              </section>
            </template>
          </div>

          <div v-if="busy" class="op-progress">
            <div class="op-progress-label">{{ busy }}…</div>
            <div class="op-progress-track"><i></i></div>
          </div>

          <footer class="settings-foot">
            <span v-if="confirmText" class="mg-confirm">{{ confirmText }}</span>
            <span v-else>{{ busy ? "正在执行：" + busy : "所有写操作都会落盘；危险操作会二次确认。" }}</span>
            <div class="settings-foot-actions">
              <button v-if="confirmText" class="btn btn-primary btn-sm" @click="doConfirm">确认执行</button>
              <button v-if="confirmText" class="btn btn-ghost btn-sm" @click="confirmText = ''; confirmRun = null">取消</button>
              <button class="btn btn-ghost btn-sm" @click="closeManage">完成</button>
            </div>
          </footer>
        </div>
      </section>
    </Transition>
  </Teleport>
</template>

<style scoped>
.mg-row { display: flex; align-items: center; gap: 8px; margin-top: 10px; flex-wrap: wrap; }
.mg-select { height: 30px; border: 1px solid var(--line); border-radius: 7px; background: var(--surface); color: var(--ink); font-size: 10.5px; padding: 0 6px; }
.mg-list { display: flex; flex-direction: column; gap: 4px; max-height: 380px; overflow: auto; }
.mg-author { display: flex; align-items: center; gap: 8px; min-height: 34px; padding: 3px 4px; border-radius: 7px; }
.mg-author:hover { background: var(--surface-2); }
.mg-name { min-width: 0; font-size: 11.5px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.mg-count { font-family: var(--mono); font-size: 9px; color: var(--muted); }
.mg-tag { font-size: 9px; padding: 1px 6px; border-radius: 99px; background: var(--accent-soft); color: var(--accent); }
.mg-shelf { display: flex; align-items: center; gap: 8px; padding: 5px 6px; border-radius: 7px; border: 1px solid transparent; }
.mg-shelf:hover { background: var(--surface-2); border-color: var(--line-soft); }
.mg-grip { color: var(--muted); cursor: grab; }
.mg-dot { width: 8px; height: 8px; border-radius: 50%; flex-shrink: 0; }
.mg-shelf-name { flex: 1; min-width: 0; height: 28px; border: 1px solid transparent; border-radius: 6px; background: transparent; font-size: 11.5px; color: var(--ink); padding: 0 6px; }
.mg-shelf-name:hover, .mg-shelf-name:focus { border-color: var(--line); background: var(--surface); outline: none; }
.mg-alias { display: flex; align-items: center; gap: 8px; font-size: 10.5px; padding: 3px 0; }
.mg-arrow { color: var(--muted); }
.mg-line { font-size: 9.5px; color: var(--muted); margin-top: 4px; word-break: break-all; }
.mg-more { margin-top: 8px; }
.mg-confirm { font-size: 9.5px; color: #b8442a; }
.import-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(96px, 1fr)); gap: 10px; margin-top: 12px; }
.ig-item { margin: 0; min-width: 0; }
.ig-thumb { position: relative; display: block; aspect-ratio: 3 / 4; border-radius: 8px; overflow: hidden; background: var(--surface-3); }
.ig-thumb img { width: 100%; height: 100%; object-fit: cover; display: block; }
.ig-kind { position: absolute; left: 5px; bottom: 5px; padding: 1px 5px; border-radius: 4px; background: rgba(18, 14, 10, 0.62); color: #fff; font-size: 8px; font-style: normal; }
.ig-item figcaption b { display: block; margin-top: 5px; font-size: 9.5px; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.ig-item figcaption small { font-family: var(--mono); font-size: 8px; color: var(--muted); }
.ig-more { grid-column: 1 / -1; margin: 2px 0 0; font-size: 9.5px; color: var(--muted); }
.dup-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(160px, 1fr)); gap: 10px; margin-top: 10px; }
.dup-card { display: flex; gap: 9px; padding: 8px; border: 1px solid var(--line-soft); border-radius: 9px; background: var(--surface); }
.dup-stack { display: flex; gap: 3px; flex-shrink: 0; }
.dup-stack img { width: 44px; height: 58px; object-fit: cover; border-radius: 5px; background: var(--surface-3); }
.dup-stack img.is-keep { outline: 1.5px solid var(--accent); outline-offset: -1.5px; }
.dup-meta { min-width: 0; display: flex; flex-direction: column; gap: 2px; justify-content: center; }
.dup-meta b { font-size: 10px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.dup-meta small { font-size: 8.5px; line-height: 1.5; color: var(--muted); }
</style>
