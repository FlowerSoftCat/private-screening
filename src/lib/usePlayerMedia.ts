import { computed, nextTick, ref, watch } from "vue";
import { mediaUrl, player, playerFile, playerWork, toast, ui } from "./store";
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
  // 用户主动拖到/快进到最后时，不要像自然播完一样直接切下一个作品。
  let userSoughtToEnd = false;
  let lastEndHintAt = 0;

  function noteSeekPosition(target: number, max: number) {
    if (!Number.isFinite(max) || max <= 0) return;
    const isLastFile = player.fileIndex >= Math.max(1, files.value.length) - 1;
    if (target >= max - 0.3) {
      // 只有当前作品最后一个文件拖到末尾才算“到作品末尾”。
      // 前面还有文件时不能暂停，onEnded 会继续推进到下一个文件。
      userSoughtToEnd = isLastFile;
      if (isLastFile && Date.now() - lastEndHintAt > 1500) {
        lastEndHintAt = Date.now();
        toast("当前作品的最后一个媒体已到末尾；再快进会暂停", "info");
      }
    } else if (target < max - 0.6) {
      userSoughtToEnd = false;
    }
  }

  const work = computed(() => playerWork.value);
  const files = computed(() => work.value?.files ?? []);
  const activeFile = computed(() => files.value[player.fileIndex] ?? files.value[0]);
  const kind = computed(() => (work.value ? kindMeta(work.value.kind) : null));

  const stageUrl = computed(() => {
    const w = work.value;
    if (!w) return "";
    const f = activeFile.value;
    let raw = "";
    if (!w.files.length || !f) raw = mediaUrl(w.rel);
    else if (w.rel && w.rel.endsWith(f.name)) raw = mediaUrl(w.rel);
    else {
      const dir = w.rel.includes("/") ? w.rel.slice(0, w.rel.lastIndexOf("/") + 1) : "";
      raw = mediaUrl(dir + f.name);
    }
    if (!raw) return "";
    // 去掉音轨后文件内容变了，用 reloadKey 让浏览器重新请求，避免拿到缓存/失败响应。
    return raw + (raw.includes("?") ? "&" : "?") + "v=" + reloadKey.value;
  });
  const ambientUrl = computed(() => (work.value ? coverUrl(work.value) : stageUrl.value));
  const activeIsVideoFile = computed(() => /\.(mp4|mov|m4v|webm|mkv|avi|flv|wmv|ts|3gp)$/i.test(activeFile.value?.name || ""));
  const activeIsImageFile = computed(() => /\.(jpe?g|png|webp|gif|avif|bmp|heic|heif)$/i.test(activeFile.value?.name || ""));
  // 实况常由「视频 + 封面图」组成；切到封面图时必须用 img 渲染，
  // 否则 <video> 会把 JPEG 当视频解码并报“无法解码”。
  const isVideo = computed(() =>
    activeIsVideoFile.value ||
    (!!work.value && (work.value.kind === "video" || work.value.kind === "live") && !activeIsImageFile.value)
  );
  const isAudio = computed(() => work.value?.kind === "audio" && !activeIsImageFile.value);
  const hasTimeline = computed(() => isVideo.value || isAudio.value);
  // 只有图文类作品有「背景音」；视频/实况走自身音轨或「去背景音」，两条路线互不混用。
  const bgmTracks = computed(() => {
    const w = work.value;
    if (!w || (w.kind !== "gallery" && w.kind !== "image")) return [];
    const dir = w.rel.includes("/") ? w.rel.slice(0, w.rel.lastIndexOf("/") + 1) : "";
    return (w.audio || []).filter((a) => !!a?.file).map((a) => mediaUrl(dir + a.file));
  });
  const bgmUrl = computed(() => bgmTracks.value[0] || "");
  const bgmEl = ref<HTMLAudioElement | null>(null);
  function syncBgm() {
    const el = bgmEl.value;
    if (!el) return;
    el.volume = volume.value;
    el.muted = muted.value;
    // 图文里的视频文件有自己的声音时，先让背景音让位；切回图片继续。
    if (player.open && playing.value && bgmUrl.value && !isVideo.value) el.play().catch(() => {});
    else el.pause();
  }
  watch([bgmUrl, playing, () => player.open, isVideo], () => { void nextTick(syncBgm); }, { flush: "post", immediate: true });
  watch([volume, muted], () => {
    if (bgmEl.value) { bgmEl.value.volume = volume.value; bgmEl.value.muted = muted.value; }
  });
  const progress = computed(() => (duration.value > 0 ? Math.min(100, (current.value / duration.value) * 100) : 0));
  const imageProgress = ref(100);

  function clearLoadTimer() {
    if (loadTimer) { window.clearTimeout(loadTimer); loadTimer = 0; }
    if (showLoadTimer) { window.clearTimeout(showLoadTimer); showLoadTimer = 0; }
  }
  function beginLoad() {
    userSoughtToEnd = false;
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
    const el = media.value;
    const max = el && Number.isFinite(el.duration) ? el.duration : duration.value;
    noteSeekPosition(v, max);
    current.value = v;
    if (el) el.currentTime = v;
  }
  function seekBy(delta: number) {
    const el = media.value;
    if (!el) return;
    const max = Number.isFinite(el.duration) ? el.duration : 0;
    const v = Math.max(0, Math.min(max || el.currentTime + delta, el.currentTime + delta));
    noteSeekPosition(v, max);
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
    const total = Math.max(1, files.value.length);
    // 作品有多个媒体时，当前文件结束先推进到下一个文件；
    // 只有真正的最后一个文件才可能暂停/跨作品。
    if (player.fileIndex < total - 1) {
      autoAdvanceFile();
      return;
    }
    if (userSoughtToEnd) {
      playing.value = false;
      return;
    }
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
    work, files, activeFile, kind, stageUrl, ambientUrl, isVideo, isAudio, hasTimeline, progress, bgmUrl, bgmEl,
    beginLoad, markReady, markError, retry, togglePlay, onLoaded, onImageLoad, onTime, onSeek, seekBy,
    onVolume, toggleMute, onEnded, clearLoadTimer, stopAlbumTimer, showStageLoading
  };
}
