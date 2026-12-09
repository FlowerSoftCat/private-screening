import { computed, ref, watch } from "vue";
import { mediaUrl, player, playerFile, playerWork, ui } from "./store";
import { coverUrl } from "./store";
import { kindMeta } from "./format";

/** 媒体加载、播放状态、图集轮播与文件切换。窗口/拖拽/作者栏留在播放器组件。 */
export function usePlayerMedia(options: { onEndedNext: () => void }) {
  const media = ref<HTMLMediaElement | null>(null);
  const playing = ref(true);
  const current = ref(0);
  const duration = ref(0);
  const volume = ref(ui.defaultVolume);
  const muted = ref(ui.startMuted);
  const portrait = ref(false);
  const stageLoading = ref(true);
  const showStageLoading = ref(false);
  const stageError = ref("");
  const reloadKey = ref(0);
  let loadTimer = 0;
  let showLoadTimer = 0;
  let albumTimer = 0;

  const work = computed(() => playerWork.value);
  const files = computed(() => work.value?.files ?? []);
  const activeFile = computed(() => files.value[player.fileIndex] ?? files.value[0]);
  const kind = computed(() => (work.value ? kindMeta(work.value.kind) : null));

  const stageUrl = computed(() => {
    const w = work.value;
    if (!w) return "";
    const f = activeFile.value;
    if (!w.files.length || !f) return mediaUrl(w.rel);
    if (w.rel && w.rel.endsWith(f.name)) return mediaUrl(w.rel);
    const dir = w.rel.includes("/") ? w.rel.slice(0, w.rel.lastIndexOf("/") + 1) : "";
    return mediaUrl(dir + f.name);
  });
  const ambientUrl = computed(() => (work.value ? coverUrl(work.value) : stageUrl.value));
  const isVideo = computed(() => work.value?.kind === "video" || work.value?.kind === "live");
  const isAudio = computed(() => work.value?.kind === "audio");
  const hasTimeline = computed(() => isVideo.value || isAudio.value);
  const progress = computed(() => (duration.value > 0 ? Math.min(100, (current.value / duration.value) * 100) : 0));
  const imageProgress = ref(100);

  function clearLoadTimer() {
    if (loadTimer) { window.clearTimeout(loadTimer); loadTimer = 0; }
    if (showLoadTimer) { window.clearTimeout(showLoadTimer); showLoadTimer = 0; }
  }
  function beginLoad() {
    clearLoadTimer();
    stageLoading.value = true;
    showStageLoading.value = false;
    stageError.value = "";
    // 缓存命中/本地秒开时不要闪一下遮罩；只有确实等了 180ms 才显示。
    showLoadTimer = window.setTimeout(() => {
      if (stageLoading.value) showStageLoading.value = true;
    }, 180);
    loadTimer = window.setTimeout(() => {
      if (!stageLoading.value) return;
      stageLoading.value = false;
      showStageLoading.value = false;
      stageError.value = "读取时间过长：磁盘可能正忙，或文件仍在加载。可以重试，或先定位文件确认位置。";
    }, 12000);
  }
  function markReady() {
    clearLoadTimer();
    stageLoading.value = false;
    showStageLoading.value = false;
    stageError.value = "";
  }
  function markError(e?: Event) {
    // 切换文件时旧 video/img 的 error 事件可能晚到；已经卸载或不是当前 URL 的事件不能污染新文件。
    const target = e?.target as (HTMLElement & { error?: MediaError | null }) | null;
    if (target && !target.isConnected) return;
    if (target && target.getAttribute("src") && target.getAttribute("src") !== stageUrl.value) return;
    clearLoadTimer();
    stageLoading.value = false;
    showStageLoading.value = false;
    const code = target && "error" in target ? target.error?.code : undefined;
    if (code === 4) stageError.value = "这个文件无法解码，可能是不支持的格式或编码。可以重新加载，或在文件夹中确认文件。";
    else if (code === 3) stageError.value = "文件解码失败，文件可能不完整或已损坏。可以重试，或定位文件检查。";
    else if (code === 2) stageError.value = "读取本地文件失败，可能是磁盘暂时不可用。请重试，或定位文件确认。";
    else stageError.value = "这个文件暂时无法显示，可能是格式不支持或文件不完整。可以重试，或定位文件确认。";
  }
  function retry() { reloadKey.value += 1; }

  function togglePlay() {
    if (stageError.value) return;
    const el = media.value;
    if (!el) {
      // 图片没有 media 元素，也必须能暂停/恢复轮播。
      playing.value = !playing.value;
      return;
    }
    if (el.paused) el.play().catch(() => (playing.value = false));
    else el.pause();
  }
  function detectPortrait(width: number, height: number) {
    if (width > 0 && height > 0) portrait.value = height > width;
  }
  function onLoaded() {
    const el = media.value;
    if (!el) return;
    el.volume = volume.value;
    el.muted = muted.value;
    duration.value = Number.isFinite(el.duration) ? el.duration : 0;
    current.value = el.currentTime || 0;
    const video = el as HTMLVideoElement;
    detectPortrait(video.videoWidth || 0, video.videoHeight || 0);
    if (playing.value) el.play().catch(() => (playing.value = false));
  }
  function onImageLoad(e: Event) {
    const img = e.target as HTMLImageElement;
    detectPortrait(img.naturalWidth || 0, img.naturalHeight || 0);
    markReady();
  }
  function onTime() {
    const el = media.value;
    if (!el) return;
    current.value = el.currentTime;
    if (Number.isFinite(el.duration)) duration.value = el.duration;
  }
  function onSeek(e: Event) {
    const v = Number((e.target as HTMLInputElement).value);
    current.value = v;
    if (media.value) media.value.currentTime = v;
  }
  function seekBy(delta: number) {
    const el = media.value;
    if (!el) return;
    const max = Number.isFinite(el.duration) ? el.duration : 0;
    const v = Math.max(0, Math.min(max || el.currentTime + delta, el.currentTime + delta));
    el.currentTime = v;
    current.value = v;
  }
  function setVolume(v: number) {
    volume.value = Math.max(0, Math.min(1, v));
    muted.value = volume.value === 0;
    if (media.value) { media.value.volume = volume.value; media.value.muted = muted.value; }
  }
  function onVolume(e: Event) { setVolume(Number((e.target as HTMLInputElement).value)); }
  function toggleMute() {
    muted.value = !muted.value;
    if (media.value) media.value.muted = muted.value;
  }
  /** 自动推进：优先复用播放器的手动文件切换；最后一个文件才进入原跨作品逻辑。 */
  function autoAdvanceFile() {
    const total = Math.max(1, files.value.length);
    if (player.fileIndex < total - 1) { playerFile(1); return; }
    options.onEndedNext();
  }
  function onEnded() {
    if (ui.autoplayNext) { autoAdvanceFile(); return; }
    const el = media.value;
    if (!el) { playing.value = false; return; }
    try {
      el.currentTime = 0;
      el.play().catch(() => (playing.value = false));
    } catch { playing.value = false; }
  }

  function isImageName(name?: string) {
    return !!name && /\.(jpe?g|png|webp|gif|avif|bmp|heic)$/i.test(name);
  }
  // 图集或实况里的图片文件都要按相册间隔推进；视频文件由 onEnded 推进。
  const isAlbum = computed(() => !!work.value && files.value.length > 1 && isImageName(activeFile.value?.name));
  let progressTimer = 0;
  function stopProgressTimer() {
    if (progressTimer) { window.clearInterval(progressTimer); progressTimer = 0; }
  }
  function stopAlbumTimer() {
    if (albumTimer) { window.clearInterval(albumTimer); albumTimer = 0; }
    stopProgressTimer();
  }
  function startAlbumTimer() {
    stopAlbumTimer();
    if (!player.open || !isAlbum.value || !playing.value) return;
    const interval = Math.max(2, ui.albumInterval || 4) * 1000;
    const startedAt = Date.now();
    imageProgress.value = 0;
    albumTimer = window.setInterval(() => {
      if (!player.open || document.hidden) return;
      if (ui.autoplayNext) autoAdvanceFile();
      else playerFile(1);
    }, interval);
    progressTimer = window.setInterval(() => {
      if (!playing.value || !isAlbum.value) return;
      imageProgress.value = Math.min(100, ((Date.now() - startedAt) / interval) * 100);
    }, 100);
  }
  watch(
    () => [player.open, player.index, player.fileIndex, isAlbum.value, playing.value, ui.albumInterval],
    () => startAlbumTimer(),
    { immediate: true }
  );

  const fileProgress = computed(() => (isAlbum.value ? imageProgress.value : progress.value));
  return {
    media, playing, current, duration, volume, muted, portrait, stageLoading, stageError, reloadKey, imageProgress, fileProgress,
    work, files, activeFile, kind, stageUrl, ambientUrl, isVideo, isAudio, hasTimeline, progress,
    beginLoad, markReady, markError, retry, togglePlay, onLoaded, onImageLoad, onTime, onSeek, seekBy,
    onVolume, toggleMute, onEnded, clearLoadTimer, stopAlbumTimer, showStageLoading
  };
}
