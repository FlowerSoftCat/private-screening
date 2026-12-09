<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  ArrowLeft, ChevronLeft, ChevronRight, Eye, EyeOff, FolderOpen, Maximize2, Minimize2,
  PanelRightOpen, Play, RotateCw, TriangleAlert, Volume2, VolumeX, X
} from "lucide-vue-next";
import { isWindowMaximized, toggleClientMaximize } from "../lib/api";
import {
  actionKeyLabel, closePlayer, coverUrl, keyCaptureActive, matchesKey, mediaUrl, openShortcuts,
  openAuthor as openAuthorPage, play, player, playerFile, playerNext, playerWork, revealPath, shortcutsOpen,
  setPlayerAuthorCols, toast, ui, works
} from "../lib/store";
import { formatDate, kindMeta } from "../lib/format";
import type { Work } from "../lib/types";

import PlayerAuthorRail from "./PlayerAuthorRail.vue";
import PlayerDock from "./PlayerDock.vue";
import { usePlayerMedia } from "../lib/usePlayerMedia";

const {
  media, playing, current, duration, volume, muted, portrait, stageLoading, showStageLoading, stageError, reloadKey,
  stageUrl, ambientUrl, isVideo, isAudio, hasTimeline, progress, fileProgress,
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
  if (e.button !== 0) return;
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
function onStageClick(e: MouseEvent) {
  if (dragActive) return;
  if ((e.target as HTMLElement | null)?.closest(".stage-nav, .stage-error-actions")) return;
  // 视频、实况和图集都支持点画面暂停/恢复；图集暂停时会同时停掉轮播计时。
  togglePlay();
}
let moduleContextIds: string[] | null = null;

const work = computed(() => playerWork.value);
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
  try { await revealPath(work.value.rel); }
  catch (e) { toast(e instanceof Error ? e.message : String(e), "error"); }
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
  if (matchesKey(e, "togglePlay")) { e.preventDefault(); togglePlay(); return; }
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
                @error="markError"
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
                  @error="markError"
                ></audio>
            </div>
            <img
                v-else
                :key="stageUrl + '#' + reloadKey"
                class="stage-media is-image"
                :src="stageUrl"
                :alt="work.title"
                @load="onImageLoad"
                @error="markError"
            />

              </div>
            </Transition>

            <div v-if="!playing && !stageError" class="stage-pause" aria-label="已暂停">
              <Play :size="34" fill="currentColor" />
            </div>
            <div v-if="showStageLoading" class="stage-loading">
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

        <section v-if="ui.showCaption" class="play-info" aria-label="作品信息">
          <div class="pi-head">
            <h3>{{ work.authorName }}</h3>
            <span class="pi-date">{{ capturedAt }}</span>
          </div>
          <p class="pi-caption">
            <span v-for="(seg, i) in captionParts" :key="i" :class="{ 'is-tag': seg.tag }">{{ seg.text }}</span>
          </p>
        </section>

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
