<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  ArrowLeft, Check, ChevronLeft, ChevronRight, Eye, EyeOff, FolderOpen, Heart, Layers, Maximize2, Minimize2,
  Music2, PanelRightOpen, Play, RotateCw, TriangleAlert, Volume2, VolumeX, X
} from "lucide-vue-next";
import { isWindowMaximized, removeWorkAudio, toggleClientMaximize } from "../lib/api";
import {
  actionKeyLabel, closePlayer, coverUrl, keyCaptureActive, matchesKey, mediaUrl, openShortcuts,
  openAuthor as openAuthorPage, play, player, playerFile, playerNext, playerWork, refreshLibrary, revealPath, shortcutsOpen,
  shelfMap, shelves, setPlayerAuthorCols, toast, ui, works
} from "../lib/store";
import { addFavorite, ensureFavoriteShelf, favoriteShelf, isFavorite, removeFavorite } from "../lib/favorites";
import { askConfirm } from "../lib/confirm";
import { manage } from "../lib/manage";
import { formatDate, kindMeta } from "../lib/format";
import type { Work } from "../lib/types";

import PlayerAuthorRail from "./PlayerAuthorRail.vue";
import PlayerDock from "./PlayerDock.vue";
import WorkBgmDialog from "./WorkBgmDialog.vue";
import { usePlayerMedia } from "../lib/usePlayerMedia";

const {
  media, playing, current, duration, volume, muted, portrait, stageLoading, showStageLoading, stageError, reloadKey,
  stageUrl, ambientUrl, isVideo, isAudio, hasTimeline, progress, fileProgress, bgmUrl, bgmEl,
  beginLoad, markReady, markError, retry, togglePlay, onLoaded, onImageLoad, onTime, onSeek, seekBy,
  onVolume, toggleMute, onEnded, clearLoadTimer, stopAlbumTimer
} = usePlayerMedia({ onEndedNext: () => next(1) });

const authorOpen = ref(false);
const maximized = ref(false);
/** 沉浸模式：隐藏顶栏与底部控制，只留进度条；信息仍可通过关闭沉浸恢复。 */
const immersive = ref(false);


/* 抖音式纵向拖拽切作品：跟手位移 → 松手回弹或切换（切换用淡入淡出）。 */
const dragY = ref(0);
const dragging = ref(false);
let dragStart = 0;
let dragActive = false;
const stageStyle = computed(() => ({
  transform: dragging.value ? "translateY(" + dragY.value * 0.55 + "px)" : "translateY(0)",
  transition: dragging.value ? "none" : "transform 0.42s cubic-bezier(0.16, 1, 0.3, 1)"
}));
function onStageDown(e: PointerEvent) {
  lastPointer = { x: e.clientX, y: e.clientY };
  if (e.button !== 0) return;
  clearStageClickTimer();
  const target = e.target as HTMLElement | null;
  if (target?.closest(".stage-nav, .player-top, .player-dock, .player-author, .play-info")) return;
  const el = e.currentTarget as HTMLElement | null;
  try { el?.setPointerCapture?.(e.pointerId); } catch { /* 合成事件没有活动指针 */ }
  dragging.value = true;
  dragActive = false;
  dragStart = e.clientY;
  dragY.value = 0;
}
function onStageMove(e: PointerEvent) {
  lastPointer = { x: e.clientX, y: e.clientY };
  if (!dragging.value) return;
  if (e.cancelable) e.preventDefault();
  dragY.value = e.clientY - dragStart;
  if (Math.abs(dragY.value) > 6) dragActive = true;
}
function onStageUp() {
  if (!dragging.value) return;
  const dy = dragY.value;
  dragging.value = false;
  dragY.value = 0;
  if (dy < -120) next(1);
  else if (dy > 120) next(-1);
  window.setTimeout(() => { dragActive = false; }, 60);
}
let stageClickTimer = 0;
let spaceClickTimer = 0;
let lastPointer = { x: window.innerWidth / 2, y: window.innerHeight / 2 };
function clearStageClickTimer() {
  if (stageClickTimer) {
    window.clearTimeout(stageClickTimer);
    stageClickTimer = 0;
  }
}
function clearSpaceClickTimer() {
  if (spaceClickTimer) {
    window.clearTimeout(spaceClickTimer);
    spaceClickTimer = 0;
  }
}
let lastStageClickAt = 0;
function onStageClick(e: MouseEvent) {
  if (dragActive) return;
  if ((e.target as HTMLElement | null)?.closest(".stage-nav, .stage-error-actions")) return;
  const now = Date.now();
  // 用 click 时间判定双击，避免某些视频元素吞掉 dblclick。
  if (now - lastStageClickAt < 300) {
    lastStageClickAt = 0;
    clearStageClickTimer();
    void addFavoriteWork({ x: e.clientX, y: e.clientY });
    return;
  }
  lastStageClickAt = now;
  clearStageClickTimer();
  stageClickTimer = window.setTimeout(() => {
    stageClickTimer = 0;
    if (!dragActive) togglePlay();
  }, 300);
}
function onStageDoubleClick(e: MouseEvent) {
  // 收藏已由 onStageClick 的 300ms 时间窗处理；这里只阻止默认选中/拖拽。
  e.preventDefault();
  clearStageClickTimer();
}
let moduleContextIds: string[] | null = null;

const work = computed(() => playerWork.value);
const favoriteBusy = ref(false);
const favoriteOverride = ref<boolean | null>(null);
const liked = computed(() => favoriteOverride.value ?? isFavorite(work.value));
const bgmDialogOpen = ref(false);
const bgmCount = computed(() => (work.value?.audio || []).filter((a) => !!a?.file).length);
/** 跟着当前正在看的文件走：当前是视频/实况画面才给「去背景音」，图片画面只给「添加背景音」。 */
const canStripAudio = computed(() => isVideo.value);
const canAddBgm = computed(() => !isVideo.value && (work.value?.kind === "gallery" || work.value?.kind === "image"));
watch(() => work.value?.id, () => { bgmDialogOpen.value = false; });

let burstId = 0;
let burstTimer = 0;
const burstOrigin = ref({ x: window.innerWidth / 2, y: window.innerHeight / 2 });
const burstParticles = ref<Array<{ id: number; char: string; style: Record<string, string> }>>([]);
function playFavoriteBurst(x = lastPointer.x, y = lastPointer.y) {
  burstOrigin.value = { x, y };
  const chars = ["❤", "♥", "✦", "❤", "✧", "♥", "★"];
  const colors = ["#ff5d7a", "#ff8fa3", "#ffd166", "#ff6b9a"];
  burstParticles.value = Array.from({ length: 22 }, (_, i) => {
    const angle = Math.random() * Math.PI * 2;
    const dist = 50 + Math.random() * 230;
    const x = Math.cos(angle) * dist;
    const y = Math.sin(angle) * dist - 70;
    const style: Record<string, string> = {
      "--x": `${x.toFixed(0)}px`,
      "--y": `${y.toFixed(0)}px`,
      "--s": (0.55 + Math.random() * 1.25).toFixed(2),
      "--r": `${(Math.random() * 160 - 80).toFixed(0)}deg`,
      "--delay": `${Math.floor(Math.random() * 180)}ms`,
      "--dur": `${Math.floor(700 + Math.random() * 500)}ms`,
      "--c": colors[i % colors.length]
    };
    return { id: ++burstId, char: chars[i % chars.length], style };
  });
  window.clearTimeout(burstTimer);
  burstTimer = window.setTimeout(() => (burstParticles.value = []), 1800);
}

// 换作品时清掉上一件的乐观状态，避免红心串到下一件。
watch(work, () => {
  favoriteOverride.value = null;
});

async function addFavoriteWork(origin?: { x: number; y: number }) {
  const w = work.value;
  if (!w || favoriteBusy.value) return;
  if (!favoriteShelf.value) {
    favoriteBusy.value = true;
    const created = await ensureFavoriteShelf();
    favoriteBusy.value = false;
    if (!created) {
      toast("创建「我的喜欢」板块失败", "error");
      return;
    }
  }
  if (liked.value) {
    toast("已经在我的喜欢里", "info");
    return;
  }
  // 先立刻变红/弹提示/炸爱心，再后台写盘；不要等刷新完成才有反馈。
  favoriteOverride.value = true;
  toast("已添加到我的喜欢", "ok");
  playFavoriteBurst(origin?.x, origin?.y);
  favoriteBusy.value = true;
  try {
    await addFavorite(w, false);
    favoriteOverride.value = null;
  } catch (e) {
    favoriteOverride.value = false;
    toast(e instanceof Error ? e.message : String(e), "error");
  } finally {
    favoriteBusy.value = false;
  }
}

async function removeFavoriteWork() {
  const w = work.value;
  if (!w || favoriteBusy.value || !liked.value) return;
  // 取消时不要炸爱心。
  favoriteOverride.value = false;
  toast("已从我的喜欢移除", "info");
  favoriteBusy.value = true;
  try {
    await removeFavorite(w, false);
    favoriteOverride.value = null;
  } catch (e) {
    favoriteOverride.value = true;
    toast(e instanceof Error ? e.message : String(e), "error");
  } finally {
    favoriteBusy.value = false;
  }
}

// 红心按钮与 Z 键：未收藏则添加，已收藏则取消。
async function toggleFavoriteWork() {
  if (favoriteBusy.value) return;
  if (liked.value) await removeFavoriteWork();
  else await addFavoriteWork({ x: lastPointer.x, y: lastPointer.y });
}

// 添加到指定模块：悬停展开，选中后确认；只添加不移动。
const audioBusy = ref(false);
let mediaErrorSuppressedUntil = 0;
const moduleMenuOpen = ref(false);
const moduleBusy = ref(false);
const selectedShelfId = ref("");
let moduleHoverTimer = 0;
const shelfNames = computed(() => (work.value ? work.value.shelves.map((id) => shelfMap.value.get(id) || id) : []));
const moduleHint = computed(() => {
  const names = shelfNames.value;
  if (!names.length) return "未分类";
  const shown = names.slice(0, 2).join(" · ");
  return names.length > 2 ? shown + " +" + (names.length - 2) : shown;
});
const selectedShelf = computed(() => shelves.value.find((s) => s.id === selectedShelfId.value) || null);

function clearModuleHoverTimer() {
  if (moduleHoverTimer) {
    window.clearTimeout(moduleHoverTimer);
    moduleHoverTimer = 0;
  }
}
function openModuleMenu(delay = 90) {
  clearModuleHoverTimer();
  moduleHoverTimer = window.setTimeout(() => {
    moduleHoverTimer = 0;
    moduleMenuOpen.value = true;
    if (!selectedShelfId.value) selectedShelfId.value = work.value?.shelves[0] || "";
  }, delay);
}
function closeModuleMenu(delay = 200) {
  clearModuleHoverTimer();
  moduleHoverTimer = window.setTimeout(() => {
    moduleHoverTimer = 0;
    moduleMenuOpen.value = false;
  }, delay);
}
function toggleModuleMenu() {
  clearModuleHoverTimer();
  moduleMenuOpen.value = !moduleMenuOpen.value;
  if (moduleMenuOpen.value && !selectedShelfId.value) selectedShelfId.value = work.value?.shelves[0] || "";
}
function isMemberOf(shelfId: string) {
  return !!work.value?.shelves.includes(shelfId);
}
async function stripAudioFromPlayer() {
  const w = work.value;
  if (!w || audioBusy.value || w.audioRemoved) return;
  if (w.kind !== "video" && w.kind !== "live") return;
  const ok = await askConfirm({
    title: "去除背景音",
    message: "将永久移除这个视频/实况文件中的音轨。\n\n· 视频画面不重新编码，画质无损；\n· 文件体积会减少（少掉音频轨）；\n· 操作不可逆，不能恢复原音频。",
    confirmText: "永久去除",
    cancelText: "取消",
    danger: true
  });
  if (!ok) return;

  audioBusy.value = true;
  mediaErrorSuppressedUntil = Date.now() + 2500;
  const el = media.value;
  try {
    // 先释放正在播放的文件句柄，否则 Windows 上替换原文件会失败。
    if (el) {
      el.pause();
      el.removeAttribute("src");
      el.load();
    }
    await nextTick();
    await removeWorkAudio(w.rel, w.files.map((f) => f.name));
    toast("背景音已永久去除，正在重新载入画面", "ok");
    // 先让当前媒体重新挂载并恢复播放，再后台刷新索引；
    // 不要等完整 rescan 才把画面换回来，否则会长时间空屏。
    reloadKey.value++;
    await nextTick();
    await prepareStage();
    void refreshLibrary(true);
  } catch (e) {
    toast(e instanceof Error ? e.message : String(e), "error");
    reloadKey.value++;
    await nextTick();
    await prepareStage();
  } finally {
    audioBusy.value = false;
  }
}

async function addToSelectedShelf() {
  const w = work.value;
  const shelf = selectedShelf.value;
  if (!w || !shelf || moduleBusy.value) return;
  if (w.shelves.includes(shelf.id)) {
    toast("已经在「" + shelf.name + "」里", "info");
    return;
  }
  moduleBusy.value = true;
  const next = [...w.shelves, shelf.id];
  try {
    const res = await manage.setShelfBinding(w.rel, next);
    if (res && res.ok === false) throw new Error(res.reason || "添加到模块失败");
    w.shelves = next;
    toast("已添加到「" + shelf.name + "」", "ok");
    moduleMenuOpen.value = false;
    void refreshLibrary(true);
  } catch (e) {
    toast(e instanceof Error ? e.message : String(e), "error");
  } finally {
    moduleBusy.value = false;
  }
}

const files = computed(() => work.value?.files ?? []);
const activeFile = computed(() => files.value[player.fileIndex] ?? files.value[0]);
const kind = computed(() => (work.value ? kindMeta(work.value.kind) : null));

const caption = computed(() => work.value?.caption?.trim() || "这件作品没有额外文案。");

/**
 * 文案高亮：网页版 formatDesc 只把 #话题 标成橙色；这里同时覆盖 #话题 与 @提到，
 * 用分段渲染（不拼 innerHTML），字体颜色/字重只在 .is-tag 上生效。
 */
const captionParts = computed<Array<{ text: string; tag: boolean }>>(() => {
  const text = caption.value;
  const re = /([#＃][^\s#＃]+|@[^\s@]+)/g;
  const parts: Array<{ text: string; tag: boolean }> = [];
  let last = 0;
  let m: RegExpExecArray | null;
  while ((m = re.exec(text))) {
    if (m.index > last) parts.push({ text: text.slice(last, m.index), tag: false });
    parts.push({ text: m[0], tag: true });
    last = m.index + m[0].length;
  }
  if (last < text.length) parts.push({ text: text.slice(last), tag: false });
  return parts.length ? parts : [{ text, tag: false }];
});

/** 作者栏宽度跟着列数走，避免 4 列还挤在 400px 里。 */
// 固定卡片尺寸（132×176，3:4），列数只改横向排布；面板宽度=列数×卡片+间距。
// 这样任何列数下卡片比例一致，不会因为拉宽面板而压扁缩略图。
// 外框固定（CSS 决定宽度/高度）；只有列数与卡片比例参与内部布局。

const capturedAt = computed(() => {
  const w = work.value;
  if (!w) return "";
  return formatDate(w.date) + (w.time ? " " + w.time : "");
});
const authorWorks = computed(() => {
  const w = work.value;
  if (!w) return [];
  return works.value
    .filter((item) => item.authorName === w.authorName)
    .slice()
    .sort((a, b) => (b.date || "").localeCompare(a.date || "") || (b.time || "").localeCompare(a.time || ""));
});
const authorScope = computed(() => {
  if (!authorWorks.value.length) return false;
  if (authorOpen.value) return true;
  return player.ids.length === authorWorks.value.length
    && player.ids.every((id, i) => id === authorWorks.value[i].id);
});
const contextIndex = computed(() => {
  if (authorScope.value) {
    const i = authorWorks.value.findIndex((item) => item.id === work.value?.id);
    return i >= 0 ? i + 1 : 1;
  }
  return player.index + 1;
});
const contextTotal = computed(() => (authorScope.value ? authorWorks.value.length : player.ids.length));

function fmt(sec: number): string {
  if (!Number.isFinite(sec) || sec < 0) return "0:00";
  const m = Math.floor(sec / 60);
  const s = Math.floor(sec % 60);
  return m + ":" + String(s).padStart(2, "0");
}

function next(delta: number) {
  if (authorScope.value) {
    const list = authorWorks.value;
    const pos = list.findIndex((item) => item.id === work.value?.id);
    const target = pos + delta;
    if (target < 0 || target >= list.length) {
      toast(delta > 0 ? "已经是该作者的最后一作品" : "已经是该作者的第一件作品", "info");
      return;
    }
    play(list[target], list);
    return;
  }
  if (!playerNext(delta)) {
    toast(delta > 0 ? "已经是最后一作品" : "已经是第一件作品", "info");
  }
}
function file(delta: number) { playerFile(delta); }
/**
 * A/D 与左右方向键共用的作品内/作品间横向切换：
 * 当前作品还有上/下一个文件 → 切文件；已经到当前作品文件边界 → 切作品。
 * 不按作品类型分支，实况/图集/视频走同一条路径。
 */
const activeIsImage = computed(() => /\.(jpe?g|png|webp|gif|avif|bmp|heic)$/i.test(activeFile.value?.name || ""));

/** 旧 media 卸载时仍可能补发 play/pause/ended；只接受当前 URL 的当前元素事件。 */
function isCurrentMediaEvent(e: Event) {
  const target = e.target as HTMLElement | null;
  if (!target || !target.isConnected) return false;
  const src = target.getAttribute("src");
  return !src || src === stageUrl.value;
}
function onMediaPlay(e: Event) {
  if (isCurrentMediaEvent(e)) playing.value = true;
}
function onMediaPause(e: Event) {
  if (isCurrentMediaEvent(e)) playing.value = false;
}
function onMediaEnded(e: Event) {
  if (isCurrentMediaEvent(e)) onEnded();
}
function onMediaError(e: Event) {
  // 去音时会主动移除 src 释放文件句柄，这会触发一次瞬时的读取失败；
  // 它不是真的解码错误，不能在替换文件期间把播放器打成错误页。
  if (audioBusy.value || Date.now() < mediaErrorSuppressedUntil) return;
  markError(e);
}

function horizontal(delta: number) {
  const total = files.value.length;
  const target = player.fileIndex + delta;
  if (total > 1 && target >= 0 && target < total) {
    playerFile(delta);
    return;
  }
  next(delta);
}
function goFile(index: number) {
  if (index < 0 || index >= files.value.length || index === player.fileIndex) return;
  // 文件切换统一从播放状态开始；prepareStage 会重置暂停状态。
  playerFile(index - player.fileIndex);
}

async function reveal() {
  if (!work.value) return;
  try {
    await revealPath(work.value.rel);
    toast("已在资源管理器中打开", "ok");
  } catch (e) { toast(e instanceof Error ? e.message : String(e), "error"); }
}
async function syncMaximized() {
  try { maximized.value = await isWindowMaximized(); }
  catch { /* 普通浏览器预览时没有 Tauri 窗口 */ }
}
/** 与右上角最大化/还原、F10 共用同一套窗口动作。 */
async function togglePlayerFullscreen() {
  try {
    await toggleClientMaximize();
    await syncMaximized();
  } catch (e) {
    toast(e instanceof Error ? e.message : String(e), "error");
  }
}

/** 退出播放器：只还原网页全屏，不改变客户端 F11 状态。 */
async function exitPlayer() {
  // 退出播放器不再擅自改变窗口最大化/全屏状态；F10/F11 的状态由窗口动作统一维护。
  closePlayer();
}

/** 从作者栏进入作者主页（关闭播放器后跳转）。 */
function gotoAuthor() {
  const name = work.value?.authorName;
  if (!name) return;
  closePlayer();
  openAuthorPage(name);
}
function jumpTo(item: Work) {
  play(item, authorWorks.value);
}
function openAuthor() {
  if (!authorScope.value) moduleContextIds = player.ids.slice();
  authorOpen.value = true;
}
function closeAuthor() {
  if (!authorOpen.value) return;
  authorOpen.value = false;
  restoreModuleContext();
}
function toggleAuthor() {
  if (authorOpen.value) closeAuthor();
  else openAuthor();
}
function restoreModuleContext() {
  if (!moduleContextIds || !work.value) return;
  const index = moduleContextIds.indexOf(work.value.id);
  if (index < 0) return;
  player.ids = moduleContextIds;
  player.index = index;
  moduleContextIds = null;
}



function onKey(e: KeyboardEvent) {
  if (!player.open || keyCaptureActive.value) return;
  // 快捷键弹窗打开时由 App 处理 Esc/关闭，播放器不再响应其他按键。
  if (shortcutsOpen.value) return;
  const el = e.target as HTMLElement | null;
  if (el && (["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName) || el.isContentEditable)) return;

  if (matchesKey(e, "authorDrawer")) {
    e.preventDefault();
    toggleAuthor();
    return;
  }
  if (matchesKey(e, "shortcutHelp")) { e.preventDefault(); openShortcuts(); return; }
  if (matchesKey(e, "toggleMute")) { e.preventDefault(); toggleMute(); return; }
  if (matchesKey(e, "toggleAutoplay")) { e.preventDefault(); ui.autoplayNext = !ui.autoplayNext; toast(ui.autoplayNext ? "自动连播：进入下一件" : "自动连播关闭：循环当前作品", "info"); return; }
  if (matchesKey(e, "revealFolder")) { e.preventDefault(); reveal(); return; }
  if (matchesKey(e, "toggleImmersive")) { e.preventDefault(); immersive.value = !immersive.value; return; }
  if (matchesKey(e, "closePlayer")) {
    e.preventDefault();
    // 分层：先退沉浸 → 再收作者栏 → 最后退播放器。
    if (immersive.value) { immersive.value = false; return; }
    if (authorOpen.value) closeAuthor();
    else exitPlayer();
    return;
  }
  if (matchesKey(e, "removeFavorite")) {
    e.preventDefault();
    void toggleFavoriteWork();
    return;
  }
  if (matchesKey(e, "togglePlay")) {
    e.preventDefault();
    if (e.repeat) return;
    // 空格：单击播放/暂停，300ms 内再按一次视为双击收藏；Enter 仍即时暂停。
    if (e.code === "Space") {
      if (spaceClickTimer) {
        clearSpaceClickTimer();
        void addFavoriteWork({ x: lastPointer.x, y: lastPointer.y });
      } else {
        spaceClickTimer = window.setTimeout(() => {
          spaceClickTimer = 0;
          togglePlay();
        }, 300);
      }
      return;
    }
    togglePlay();
    return;
  }
  // A/D 与左右方向键共用同一入口：视频/音频按原行为快退快进；
  // 图集或实况中的图片才走文件/作品横向切换。
  if (e.key === "ArrowLeft" || e.key.toLowerCase() === "a") {
    e.preventDefault();
    if (activeIsImage.value) horizontal(-1);
    else seekBy(-ui.seekStep * (e.shiftKey ? 5 : 1));
    return;
  }
  if (e.key === "ArrowRight" || e.key.toLowerCase() === "d") {
    e.preventDefault();
    if (activeIsImage.value) horizontal(1);
    else seekBy(ui.seekStep * (e.shiftKey ? 5 : 1));
    return;
  }
  if (matchesKey(e, "filePrev")) { e.preventDefault(); file(-1); return; }
  if (matchesKey(e, "fileNext")) { e.preventDefault(); file(1); return; }
  if (matchesKey(e, "seekBack")) { e.preventDefault(); seekBy(-ui.seekStep); return; }
  if (matchesKey(e, "seekForward")) { e.preventDefault(); seekBy(ui.seekStep); return; }
  if (matchesKey(e, "prevWork")) { e.preventDefault(); next(-1); return; }
  if (matchesKey(e, "nextWork")) { e.preventDefault(); next(1); return; }
}

async function prepareStage() {
  current.value = 0;
  duration.value = 0;
  // 切文件/切作品都重新开始播放；暂停状态只属于当前文件，不跨文件沿用。
  playing.value = true;
  portrait.value = false;
  beginLoad();
  await nextTick();
  const el = media.value;
  if (el) {
    el.volume = volume.value;
    el.muted = muted.value;
    el.play().catch(() => (playing.value = false));
  }
  // 图片/视频若在 nextTick 前已完成（缓存命中），load/canplay 可能已错过，补一次就绪检查。
  window.setTimeout(() => {
    if (!stageLoading.value) return;
    const im = document.querySelector<HTMLImageElement>(".stage-media.is-image");
    const vd = document.querySelector<HTMLVideoElement>("video.stage-media");
    if ((im && im.complete && im.naturalWidth > 0) || (vd && vd.readyState >= 2)) markReady();
  }, 260);
}

watch(
  () => [player.open, player.index, player.fileIndex, reloadKey.value],
  () => {
    if (player.open) prepareStage();
  }
);
// 沉浸态在「同一播放会话内」固定：上一件/下一件不改变；只有用户退出或关闭播放器才恢复。
watch(
  () => player.open,
  async (open) => {
    if (open) {
      playing.value = true;
      syncMaximized();
      return;
    }
    if (!ui.rememberImmersive) immersive.value = false;
  }
);
watch(
  () => player.open,
  (open) => {
    if (!open) {
      authorOpen.value = false;
      moduleContextIds = null;
      clearStageClickTimer();
      clearSpaceClickTimer();
      clearModuleHoverTimer();
      moduleMenuOpen.value = false;
      window.clearTimeout(burstTimer);
      burstParticles.value = [];
      clearLoadTimer();
    }
  }
);

onMounted(() => {
  window.addEventListener("keydown", onKey);
  window.addEventListener("resize", syncMaximized);
  window.addEventListener("focus", syncMaximized);
  syncMaximized();
});
onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKey);
  window.removeEventListener("resize", syncMaximized);
  window.removeEventListener("focus", syncMaximized);
  clearStageClickTimer();
  clearSpaceClickTimer();
  clearModuleHoverTimer();
  window.clearTimeout(burstTimer);
  clearLoadTimer();
  stopAlbumTimer();
});
</script>

<template>
  <Teleport to="body">
    <Transition name="player">
      <div
        v-if="player.open && work"
        class="player"
        :class="{ 'is-portrait': portrait, 'has-author': authorOpen, 'is-immersive': immersive }"
      >
        <div class="player-glow" :style="{ backgroundImage: 'url(' + ambientUrl + ')' }"></div>
        <header class="player-top" :class="{ 'is-hidden': immersive }">
          <div class="pt-left">
            <button class="icon-btn player-back" :title="'返回（' + actionKeyLabel('closePlayer') + '）'" @click="exitPlayer"><ArrowLeft :size="18" /></button>
          </div>
          <div class="player-tools">
            <div class="pt-mode" role="group" aria-label="播放结束行为">
              <button
                type="button"
                :class="{ 'is-on': ui.autoplayNext }"
                :aria-pressed="ui.autoplayNext"
                :title="'自动连播：播完进入下一件（' + actionKeyLabel('toggleAutoplay') + '）'"
                @click="ui.autoplayNext = true"
              >自动连播</button>
              <button
                type="button"
                :class="{ 'is-on': !ui.autoplayNext }"
                :aria-pressed="!ui.autoplayNext"
                :title="'循环当前：当前作品播完后循环（' + actionKeyLabel('toggleAutoplay') + '）'"
                @click="ui.autoplayNext = false"
              >循环当前</button>
            </div>
            <button
              class="icon-btn"
              :class="{ 'is-on': authorOpen }"
              :title="'作者作品栏（' + actionKeyLabel('authorDrawer') + '）'"
              @click="toggleAuthor"
            ><PanelRightOpen :size="16" /></button>
            <button class="icon-btn" :title="'在文件夹中显示 · ' + actionKeyLabel('revealFolder')" @click="reveal"><FolderOpen :size="16" /></button>
            <button class="icon-btn" :class="{ 'is-on': immersive }" :title="(immersive ? '退出沉浸模式' : '沉浸模式（隐藏全部控件）') + ' · ' + actionKeyLabel('toggleImmersive')" @click="immersive = !immersive">
              <EyeOff v-if="immersive" :size="16" />
              <Eye v-else :size="16" />
            </button>
            <button
              class="icon-btn is-wide"
              :class="{ 'is-on': maximized }"
              :title="(maximized ? '还原窗口（保留任务栏）' : '最大化窗口（保留任务栏）') + ' · ' + actionKeyLabel('playerFullscreen')"
              @click="togglePlayerFullscreen"
            >
              <Minimize2 v-if="maximized" :size="15" />
              <Maximize2 v-else :size="15" />
              <span>{{ maximized ? "还原" : "最大化" }}</span>
            </button>
            <button class="icon-btn" :title="'退出播放（' + actionKeyLabel('closePlayer') + '）'" @click="exitPlayer"><X :size="17" /></button>
          </div>
        </header>

        <div
          class="player-stage"
          @pointerdown="onStageDown"
          @pointermove="onStageMove"
          @pointerup="onStageUp"
          @pointercancel="onStageUp"
          @click="onStageClick"
          @dblclick.prevent.stop="onStageDoubleClick"
        >
          <div
            class="stage-frame"
            :class="{ 'is-image': !hasTimeline, 'is-audio': isAudio, 'is-pending': showStageLoading || !!stageError }"
            :style="stageStyle"
          >
            <Transition name="stage-fade" mode="out-in">
              <div :key="stageUrl + '#' + reloadKey" class="stage-media-wrap">
            <video
                v-if="isVideo"
                :key="stageUrl + '#' + reloadKey"
                ref="media"
                class="stage-media"
                :src="stageUrl"
                playsinline
                preload="auto"
                @loadedmetadata="onLoaded"
                @loadeddata="markReady"
                @canplay="markReady"
                @timeupdate="onTime"
                @play="onMediaPlay"
                @pause="onMediaPause"
                @ended="onMediaEnded"
                @error="onMediaError"
            ></video>
            <div v-else-if="isAudio" class="stage-audio">
                <div class="audio-art"><span></span><span></span><span></span></div>
                <audio
                  :key="stageUrl + '#' + reloadKey"
                  ref="media"
                  :src="stageUrl"
                  preload="auto"
                  @loadedmetadata="onLoaded"
                  @loadeddata="markReady"
                  @canplay="markReady"
                  @timeupdate="onTime"
                  @play="onMediaPlay"
                  @pause="onMediaPause"
                  @ended="onMediaEnded"
                  @error="onMediaError"
                ></audio>
            </div>
            <img
                v-else
                :key="stageUrl + '#' + reloadKey"
                class="stage-media is-image"
                :src="stageUrl"
                :alt="work.title"
                draggable="false"
                @load="onImageLoad"
                @error="onMediaError"
            />

              </div>
            </Transition>

            <div v-if="!playing && !stageError" class="stage-pause" aria-label="已暂停">
              <Play :size="34" fill="currentColor" />
            </div>
            <div v-if="audioBusy" class="stage-audio-refresh">
              <span class="stage-spinner"></span>
              <p>正在重新载入画面…</p>
              <small>音轨已去除，马上恢复播放</small>
            </div>
            <div v-else-if="showStageLoading" class="stage-loading">
              <span class="stage-spinner"></span>
              <p>正在加载中…</p>
              <small>本地文件，首次打开可能需要一点时间</small>
            </div>
            <div v-else-if="stageError" class="stage-loading is-error">
              <TriangleAlert :size="30" />
              <p>{{ stageError }}</p>
              <div class="stage-error-actions">
                <button class="btn btn-soft btn-sm" title="重新加载当前文件" @click.stop="retry"><RotateCw :size="13" />重新加载</button>
                <button class="btn btn-ghost btn-sm" title="在文件夹中定位当前文件" @click.stop="reveal"><FolderOpen :size="13" />定位文件</button>
              </div>
            </div>


          </div>
            <template v-if="files.length > 1">
              <button
                class="stage-nav is-prev"
                :class="{ 'is-hidden': immersive }"
                :title="'上一个文件' + (actionKeyLabel('filePrev') && actionKeyLabel('filePrev') !== '未绑定' ? '（' + actionKeyLabel('filePrev') + '）' : '')"
                @click="file(-1)"
              >
                <ChevronLeft :size="24" />
              </button>
              <button
                class="stage-nav is-next"
                :class="{ 'is-hidden': immersive }"
                :title="'下一个文件' + (actionKeyLabel('fileNext') && actionKeyLabel('fileNext') !== '未绑定' ? '（' + actionKeyLabel('fileNext') + '）' : '')"
                @click="file(1)"
              >
                <ChevronRight :size="24" />
              </button>
            </template>
        </div>

        <div
          v-if="burstParticles.length"
          class="favorite-burst"
          :style="{ '--ox': burstOrigin.x + 'px', '--oy': burstOrigin.y + 'px' }"
          aria-hidden="true"
        >
          <span class="favorite-heart-main">♥</span>
          <span class="favorite-burst-label">已加入我的喜欢</span>
          <span
            v-for="p in burstParticles"
            :key="p.id"
            class="favorite-particle"
            :style="p.style"
          >{{ p.char }}</span>
        </div>

        <section v-if="ui.showCaption" class="play-info" aria-label="作品信息">
          <div class="pi-head">
            <h3>{{ work.authorName }}</h3>
            <span class="pi-date">{{ capturedAt }}</span>
          </div>
          <p class="pi-caption">
            <span v-for="(seg, i) in captionParts" :key="i" :class="{ 'is-tag': seg.tag }">{{ seg.text }}</span>
          </p>
        </section>


        <div v-if="!immersive" class="player-membership" :title="shelfNames.length ? shelfNames.join('、') : '未分类'">
          {{ moduleHint }}
        </div>

        <div v-if="!immersive && (canStripAudio || canAddBgm)" class="player-audio">
          <button
            v-if="canStripAudio"
            class="player-action"
            :class="{ 'is-on': !!work.audioRemoved }"
            :disabled="audioBusy || !!work.audioRemoved"
            :title="work.audioRemoved ? '已永久去除背景音' : '永久去除视频 / 实况的音轨'"
            @click.stop="stripAudioFromPlayer"
          >
            <VolumeX :size="20" />
            <span>{{ audioBusy ? "处理中" : work.audioRemoved ? "已去音" : "去背景音" }}</span>
          </button>
          <button
            v-else
            class="player-action"
            :class="{ 'is-on': bgmCount > 0 }"
            :title="bgmCount ? '管理这件图文作品的背景音' : '为这件图文作品添加背景音'"
            @click.stop="bgmDialogOpen = true"
          >
            <Music2 :size="20" />
            <span>{{ bgmCount ? "背景音" : "添加背景音" }}</span>
          </button>
        </div>

        <div
          v-if="!immersive"
          class="player-module"
          @mouseenter="openModuleMenu()"
          @mouseleave="closeModuleMenu()"
          @focusin="moduleMenuOpen = true"
          @focusout="closeModuleMenu()"
        >
          <button
            class="player-action"
            :class="{ 'is-on': moduleMenuOpen }"
            title="添加到指定模块"
            @click.stop="toggleModuleMenu"
          >
            <Layers :size="20" />
            <span>模块</span>
          </button>

          <Transition name="module-menu">
            <div v-if="moduleMenuOpen" class="module-menu" @click.stop>
              <div class="module-menu-head">
                <b>添加到模块</b>
                <small>只添加，不移动</small>
              </div>
              <div class="module-menu-list">
                <button
                  v-for="s in shelves"
                  :key="s.id"
                  class="module-item"
                  :class="{ 'is-on': selectedShelfId === s.id, 'is-member': isMemberOf(s.id) }"
                  @click.stop="selectedShelfId = s.id"
                >
                  <span class="module-dot" :style="{ background: s.color || 'var(--accent)' }"></span>
                  <span class="module-name">{{ s.name }}</span>
                  <span class="module-count">{{ s.count }}</span>
                  <Check v-if="isMemberOf(s.id)" :size="13" />
                </button>
                <p v-if="!shelves.length" class="module-empty">还没有模块，去「管理」里创建</p>
              </div>
              <div class="module-menu-foot">
                <span class="module-target">{{ selectedShelf ? "目标：" + selectedShelf.name : "选择一个模块" }}</span>
                <button
                  class="btn btn-primary btn-sm"
                  :disabled="!selectedShelf || isMemberOf(selectedShelf.id) || moduleBusy"
                  @click.stop="addToSelectedShelf"
                >{{ moduleBusy ? "添加中…" : selectedShelf && isMemberOf(selectedShelf.id) ? "已在该模块" : "确认添加" }}</button>
              </div>
            </div>
          </Transition>
        </div>

        <button
          v-if="!immersive"
          class="player-like"
          :class="{ 'is-on': liked, 'is-busy': favoriteBusy }"
          :aria-busy="favoriteBusy"
          :title="favoriteShelf ? (liked ? '单击从「我的喜欢」移除' : '单击添加到「我的喜欢」；双击画面/两次空格也可添加') : '还没有「我的喜欢」板块'"
          @click.stop="toggleFavoriteWork"
        >
          <Heart :size="22" :fill="liked ? 'currentColor' : 'none'" />
          <span>{{ liked ? "已喜欢" : "喜欢" }}</span>
        </button>

        <PlayerDock
          :has-timeline="hasTimeline"
          :playing="playing"
          :current-label="fmt(current)"
          :duration-label="fmt(duration)"
          :kind-label="kind?.label || ''"
          :muted="muted"
          :volume="volume"
          :files-count="files.length"
          :file-index="player.fileIndex"
          :active-file-name="activeFile?.name || ''"
          :current="current"
          :duration="duration"
          :progress="fileProgress"
          @toggle-play="togglePlay"
          @toggle-mute="toggleMute"
          @volume="onVolume"
          @seek="onSeek"
          @file="file"
          @file-to="goFile"
        />

        <audio v-if="bgmUrl" ref="bgmEl" class="player-bgm-audio" :src="bgmUrl" loop preload="auto"></audio>

        <WorkBgmDialog :open="bgmDialogOpen" :work="work" @close="bgmDialogOpen = false" />

        <Transition name="drawer">
          <PlayerAuthorRail
            v-if="authorOpen && work"
            :work="work"
            :items="authorWorks"
            @close="closeAuthor"
            @jump="jumpTo"
            @goto-author="gotoAuthor"
          />

        </Transition>
      </div>
    </Transition>
  </Teleport>
</template>
