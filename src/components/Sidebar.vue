<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import {
  ChevronLeft, ChevronRight, FolderPlus, Images, Info, LayoutGrid, Library,
  LibraryBig, RefreshCw, Settings, Shuffle, UserRound, Users
} from "lucide-vue-next";
import {
  authors, boardId, go, library, openBoard, openManage, openSettings, play, refreshingLibrary, shelves, singleWorks, ui, view, works
} from "../lib/store";
import { manage } from "../lib/manage";
import { refreshAfterWrite, toast } from "../lib/store";

type NavTarget = "overview" | "board" | "authors" | "singles";
const collapsed = computed(() => ui.sidebarCollapsed);
function playRandom() {
  const list = works.value;
  if (list.length) play(list[Math.floor(Math.random() * list.length)], list);
}
const navRef = ref<HTMLElement | null>(null);
const indicator = reactive({ y: 0, h: 0, visible: false });

function isActive(target: NavTarget) {
  if (target === "board") return view.value === "board" && boardId.value === "all";
  return view.value === target;
}
function navigate(target: NavTarget) {
  if (target === "board") openBoard("all");
  else go(target);
}
function onNav(target: NavTarget) {
  navigate(target);
}
function onShelf(id: string) {
  openBoard(id);
}
function updateIndicator() {
  nextTick(() => {
    const el = navRef.value?.querySelector<HTMLElement>(".side-item.is-active");
    if (!el || collapsed.value) { indicator.visible = false; return; }
    indicator.y = el.offsetTop;
    indicator.h = el.offsetHeight;
    indicator.visible = true;
  });
}
watch([view, boardId, collapsed, () => shelves.value.length], updateIndicator, { immediate: true });
onMounted(updateIndicator);

/* 宽度拖拽 */
let resizing = false;
function startResize(e: PointerEvent) {
  resizing = true;
  try { (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId); } catch { /* 合成事件没有活动指针 */ }
  document.body.style.cursor = "col-resize";
  e.preventDefault();
}
function onResizeMove(e: PointerEvent) {
  if (!resizing) return;
  ui.sidebarWidth = Math.min(360, Math.max(180, e.clientX));
}
function endResize() {
  if (!resizing) return;
  resizing = false;
  document.body.style.cursor = "";
}

/* 侧边栏内板块拖拽排序（与管理弹窗共用 /api/shelves/order） */
const dragShelf = ref("");
const overShelf = ref("");
const dropAfter = ref(false);
let pointerFrom = "";
let pointerStartY = 0;
let pointerActive = false;
let suppressClick = false;
const dragDy = ref(0);
const dragMoved = ref(false);
async function applyBoardOrder(from: string, targetId: string, after: boolean) {
  dragShelf.value = "";
  overShelf.value = "";
  if (!from || from === targetId) return;
  const current = [...shelves.value];
  const ids = current.map((s) => s.id).filter((id) => id !== from);
  let at = ids.indexOf(targetId);
  if (at < 0) at = ids.length;
  else if (after) at += 1;
  ids.splice(at, 0, from);
  // 先乐观更新，松手立即看到新顺序；接口成功后再以服务端数据校准。
  if (library.value) {
    const byId = new Map(current.map((s) => [s.id, s]));
    library.value = { ...library.value, shelves: ids.map((id) => byId.get(id)).filter(Boolean) as typeof current };
  }
  try {
    const r = await manage.reorderShelves(ids);
    if (r && r.ok === false) throw new Error(r.reason || "排序失败");
    await refreshAfterWrite(false);
    toast("板块顺序已保存", "ok");
  } catch (e) {
    await refreshAfterWrite(false).catch(() => {});
    toast(e instanceof Error ? e.message : String(e), "error");
  }
}
function onBoardDown(e: PointerEvent, id: string) {
  pointerFrom = id;
  pointerStartY = e.clientY;
  pointerActive = false;
  dragDy.value = 0;
  dragMoved.value = false;
  dragShelf.value = id;
  window.addEventListener("pointermove", onBoardMove);
  window.addEventListener("pointerup", onBoardUp, { once: true });
}
function onBoardMove(e: PointerEvent) {
  if (!dragShelf.value) return;
  if (!pointerActive && Math.abs(e.clientY - pointerStartY) < 6) return;
  pointerActive = true;
  suppressClick = true;
  dragMoved.value = true;
  dragDy.value = e.clientY - pointerStartY;
  // 拖拽中的条目已跟随指针并 pointer-events:none，按几何位置找落点，避免 elementFromPoint 命中自己。
  const boards = [...document.querySelectorAll<HTMLElement>(".side-board")].filter((b) => b.dataset.shelfId !== dragShelf.value);
  let target = "";
  let after = false;
  let best = Number.POSITIVE_INFINITY;
  for (const b of boards) {
    const r = b.getBoundingClientRect();
    const id = b.dataset.shelfId || "";
    if (!id) continue;
    if (e.clientY >= r.top - 4 && e.clientY <= r.bottom + 4) { target = id; after = e.clientY > r.top + r.height / 2; best = 0; break; }
    const d = Math.abs(e.clientY - (r.top + r.height / 2));
    if (d < best) { best = d; target = id; after = e.clientY > r.top + r.height / 2; }
  }
  overShelf.value = best < 40 ? target : "";
  dropAfter.value = after;
}
function onBoardUp() {
  window.removeEventListener("pointermove", onBoardMove);
  const from = dragShelf.value;
  const target = overShelf.value;
  const after = dropAfter.value;
  const moved = pointerActive;
  pointerFrom = "";
  pointerActive = false;
  dragShelf.value = "";
  overShelf.value = "";
  dragDy.value = 0;
  dragMoved.value = false;
  dropAfter.value = false;
  window.setTimeout(() => (suppressClick = false), 80);
  if (moved && target) applyBoardOrder(from, target, after);
}
function onBoardClick(id: string) {
  if (suppressClick) return;
  onShelf(id);
}
</script>

<template>
  <aside class="sidebar" :class="{ 'is-collapsed': collapsed }">
    <div class="side-top">
      <div class="side-eyebrow" aria-hidden="true"><Library :size="12" /><span v-if="!collapsed">LIBRARY</span></div>
      <button
        class="side-collapse"
        type="button"
        :title="collapsed ? '展开侧边栏' : '折叠侧边栏'"
        @click="ui.sidebarCollapsed = !ui.sidebarCollapsed"
      >
        <ChevronRight v-if="collapsed" :size="15" />
        <ChevronLeft v-else :size="15" />
      </button>

      <nav ref="navRef" class="side-nav">
        <span
          class="side-indicator"
          :class="{ 'is-visible': indicator.visible }"
          :style="{ transform: 'translateY(' + indicator.y + 'px)', height: indicator.h + 'px' }"
        ></span>
        <button type="button" class="side-item" :class="{ 'is-active': isActive('overview') }" title="总览" @click="onNav('overview')">
          <LayoutGrid :size="18" /><span class="side-label">总览</span>
        </button>
        <button type="button" class="side-item" :class="{ 'is-active': isActive('board') }" title="全部作品" @click="onNav('board')">
          <Images :size="18" /><span class="side-label">全部作品</span>
        </button>
        <button type="button" class="side-item" :class="{ 'is-active': isActive('authors') }" title="作者" @click="onNav('authors')">
          <Users :size="18" /><span class="side-label">作者</span><span class="side-count">{{ authors.length }}</span>
        </button>
        <button type="button" class="side-item" :class="{ 'is-active': isActive('singles') }" title="单片" @click="onNav('singles')">
          <UserRound :size="18" /><span class="side-label">单片</span><span class="side-count">{{ singleWorks.length }}</span>
        </button>
        <button type="button" class="side-item" title="管理作品库" @click="openManage('import')">
          <LibraryBig :size="18" /><span class="side-label">管理</span>
        </button>
      </nav>
    </div>

    <div class="side-scroll">
      <div class="side-boards" data-scroll-root>
      <div class="side-section">
        <button type="button" class="side-sec-head is-action" v-if="!collapsed" title="管理板块" @click="openManage('shelves')">
          <span class="side-sec-title"><LayoutGrid :size="12" />板块</span><span class="side-sec-hint">{{ shelves.length }} · 管理</span>
        </button>
        <div v-else class="side-sec-line"></div>
        <button
          v-for="s in shelves"
          :key="s.id"
          type="button"
          class="side-board"
          :class="{ 'is-active': view === 'board' && boardId === s.id, 'is-drop': overShelf === s.id && !dropAfter, 'is-drop-after': overShelf === s.id && dropAfter, 'is-dragging': dragShelf === s.id && dragMoved }"
          :style="dragMoved && dragShelf === s.id && dragDy ? { transform: 'translateY(' + dragDy + 'px) scale(1.02)' } : {}"
          :title="s.name + ' · 按住在侧边栏内上下拖动排序'"
          :data-shelf-id="s.id"
          @click="onBoardClick(s.id)"
          @pointerdown="onBoardDown($event, s.id)"
        >
          <span class="side-dot" :style="{ background: s.color || 'var(--accent)' }"></span>
          <span class="side-label">{{ s.name }}</span>
          <span class="side-count">{{ s.count }}</span>
        </button>
      </div>
      </div>

      <div class="side-section side-common">
        <div class="side-sec-head" v-if="!collapsed" aria-hidden="true">
          <span>常用</span><span class="side-sec-hint">快捷键</span>
        </div>
        <div v-else class="side-sec-line"></div>
        <button type="button" class="side-quick" title="导入作品（Ctrl/⌘ I）" @click="openManage('import')">
          <FolderPlus :size="15" /><span class="side-label">导入作品</span>
        </button>
        <button type="button" class="side-quick" title="随机播放一件作品" @click="playRandom">
          <Shuffle :size="15" /><span class="side-label">随机播放</span>
        </button>
        <button type="button" class="side-quick" title="重新扫描并刷新作品库" :disabled="refreshingLibrary" @click="refreshAfterWrite(true)">
          <RefreshCw :size="15" :class="{ 'fp-spin': refreshingLibrary }" />
          <span class="side-label">{{ refreshingLibrary ? "刷新中…" : "刷新作品库" }}</span>
        </button>
        <button type="button" class="side-quick" title="打开设置" @click="openSettings()">
          <Settings :size="15" /><span class="side-label">设置</span>
        </button>
      </div>

    </div>

    <div class="side-foot">
      <button type="button" class="side-item is-utility" title="关于" @click="go('about')">
        <Info :size="17" /><span class="side-label">关于</span>
      </button>
    </div>

    <div class="side-resize" title="拖拽调整侧边栏宽度" @pointerdown="startResize" @pointermove="onResizeMove" @pointerup="endResize" @pointercancel="endResize"></div>
  </aside>
</template>
