<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { ArrowLeft, ChevronRight, File, Folder, HardDrive, Home, Loader2, X } from "lucide-vue-next";
import { listDirectory, thumbFile, type DirListing } from "../lib/api";
import { finishFolderPicker, folderPicker } from "../lib/folderPicker";

const loading = ref(false);
const error = ref("");
const listing = ref<DirListing | null>(null);
const crumbs = ref<{ name: string; path: string }[]>([]);
const manuallyOpened = ref(false);
const pathInput = ref("");
const pathInputEl = ref<HTMLInputElement | null>(null);
const thumbs = ref<Record<string, string | null>>({});
const thumbsLoading = ref(false);
let thumbToken = 0;
let thumbsPromise: Promise<void> = Promise.resolve();

const MEDIA_RE = /\.(jpe?g|png|webp|gif|avif|bmp|heic|heif|mp4|mov|m4v|webm|mkv|avi|flv|wmv|mpeg|mpg|ts|3gp|mp3|wav|flac|m4a|aac|ogg|opus|wma)$/i;

function joinPath(dir: string, name: string) {
  if (!dir) return name;
  const sep = dir.includes("\\") || /^[a-zA-Z]:$/.test(dir) ? "\\" : "/";
  return dir.replace(/[\\/]+$/, "") + sep + name;
}
function mediaKind(name: string) {
  if (/\.(jpe?g|png|webp|gif|avif|bmp|heic|heif)$/i.test(name)) return "图片";
  if (/\.(mp3|wav|flac|m4a|aac|ogg|opus|wma)$/i.test(name)) return "音频";
  return "视频";
}
const mediaFiles = computed(() => {
  const l = listing.value;
  if (!l) return [];
  return l.files.filter((name) => MEDIA_RE.test(name)).map((name) => ({
    name,
    path: joinPath(l.path, name)
  }));
});
const previewFiles = computed(() => mediaFiles.value.slice(0, 48));
const otherFiles = computed(() => (listing.value?.files || []).filter((name) => !MEDIA_RE.test(name)));

async function loadThumbs(files: Array<{ name: string; path: string }>) {
  const token = ++thumbToken;
  thumbs.value = {};
  thumbsLoading.value = true;
  const queue = [...files];
  let cursor = 0;
  async function worker() {
    while (cursor < queue.length && token === thumbToken) {
      const file = queue[cursor++];
      const url = await thumbFile(file.path);
      if (token !== thumbToken) return;
      if (url) thumbs.value = { ...thumbs.value, [file.path]: url };
    }
  }
  await Promise.all(Array.from({ length: 3 }, worker));
  if (token === thumbToken) thumbsLoading.value = false;
}

function splitCrumbs(path: string) {
  const parts = path.replace(/\\/g, "/").split("/").filter(Boolean);
  const out: { name: string; path: string }[] = [];
  let acc = "";
  for (const part of parts) {
    acc += (acc ? "/" : "") + part;
    out.push({ name: part, path: acc });
  }
  return out;
}

async function load(path: string) {
  thumbToken++;
  thumbs.value = {};
  thumbsLoading.value = false;
  loading.value = true;
  error.value = "";
  pathInput.value = path;
  try {
    listing.value = await listDirectory(path || undefined);
    pathInput.value = listing.value.path;
    crumbs.value = splitCrumbs(listing.value.path);
    thumbsPromise = loadThumbs(previewFiles.value);
    void thumbsPromise;
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    loading.value = false;
  }
}

async function goPath() {
  const trimmed = pathInput.value.trim().replace(/^["']|["']$/g, "");
  let raw = trimmed.replace(/[\\/]+$/, "");
  if (/^[a-zA-Z]:$/.test(raw)) raw += "\\";
  if (!raw) return;
  await load(raw);
}
async function pastePath() {
  try {
    const text = await navigator.clipboard.readText();
    if (!text.trim()) { pathInputEl.value?.focus(); return; }
    pathInput.value = text.trim();
    await goPath();
  } catch {
    pathInputEl.value?.focus();
  }
}

watch(
  () => folderPicker.open,
  async (open) => {
    if (!open) return;
    manuallyOpened.value = false;
    await nextTick();
    await load(folderPicker.startPath);
  },
  { immediate: true }
);

function enter(path: string) { void load(path); }
function up() { if (listing.value?.parent) void load(listing.value.parent); }
async function choose() {
  if (!listing.value?.path) return;
  // 关闭选择器前先等当前缩略图任务结束，避免 ffmpeg 继续占用源文件。
  thumbToken++;
  try { await thumbsPromise; } catch { /* ignore */ }
  finishFolderPicker(listing.value.path);
}
function cancel() {
  thumbToken++;
  finishFolderPicker(null);
}
function key(e: KeyboardEvent) {
  if (!folderPicker.open) return;
  if (e.key === "Escape") { e.preventDefault(); cancel(); }
}
window.addEventListener("keydown", key);
</script>

<template>
  <Teleport to="body">
    <Transition name="settings">
      <div v-if="folderPicker.open" class="folder-picker-scrim" @pointerdown.self="cancel">
        <section class="folder-picker" role="dialog" aria-modal="true" :aria-label="folderPicker.title">
          <header class="fp-head">
            <div><div class="settings-kicker">BROWSE</div><h2>{{ folderPicker.title }}</h2></div>
            <button class="icon-btn" title="关闭" @click="cancel"><X :size="17" /></button>
          </header>
          <div class="fp-toolbar">
            <button class="icon-btn" title="上一级" :disabled="!listing?.parent" @click="up"><ArrowLeft :size="16" /></button>
            <button class="icon-btn" title="用户主目录" @click="enter('')"><Home :size="15" /></button>
            <div class="fp-crumbs">
              <template v-for="(c, i) in crumbs" :key="c.path">
                <ChevronRight v-if="i" :size="12" class="fp-sep" />
                <button class="fp-crumb" @click="enter(c.path)">{{ c.name }}</button>
              </template>
            </div>
          </div>
          <div class="fp-address">
            <input
              ref="pathInputEl"
              v-model="pathInput"
              class="fp-address-input"
              type="text"
              spellcheck="false"
              placeholder="粘贴或输入文件夹路径，回车前往"
              @keydown.enter.prevent="goPath"
            />
            <button class="btn btn-ghost btn-sm" @click="pastePath">粘贴</button>
            <button class="btn btn-ghost btn-sm" @click="goPath">前往</button>
          </div>
          <div class="fp-body">
            <aside class="fp-roots">
              <button v-for="r in listing?.roots || []" :key="r" class="fp-root" @click="enter(r)"><HardDrive :size="14" />{{ r }}</button>
            </aside>
            <div class="fp-list" data-scroll-root>
              <div v-if="loading" class="fp-empty"><Loader2 :size="18" class="fp-spin" />正在读取目录…</div>
              <div v-else-if="error" class="fp-empty is-error">{{ error }}</div>
              <template v-else>
                <div v-if="listing?.dirs.length" class="fp-dir-section">
                  <button v-for="d in listing?.dirs || []" :key="d.path" class="fp-row is-dir" @dblclick="enter(d.path)" @click="manuallyOpened = true; enter(d.path)">
                    <Folder :size="16" /><span>{{ d.name }}</span><ChevronRight :size="13" class="fp-row-go" />
                  </button>
                </div>

                <div v-if="mediaFiles.length" class="fp-media-block">
                  <div class="fp-media-head">
                    <b>媒体预览</b>
                    <span>{{ mediaFiles.length }} 个媒体文件<template v-if="thumbsLoading"> · 缩略图生成中…</template></span>
                  </div>
                  <div class="fp-media-grid">
                    <article v-for="f in previewFiles" :key="f.path" class="fp-media-card" :title="f.path">
                      <img v-if="thumbs[f.path]" :src="thumbs[f.path]!" :alt="f.name" loading="lazy" />
                      <div v-else class="fp-media-placeholder"><File :size="19" /><span>{{ mediaKind(f.name) }}</span></div>
                      <div class="fp-media-name">{{ f.name }}</div>
                    </article>
                  </div>
                  <div v-if="mediaFiles.length > previewFiles.length" class="fp-media-more">
                    还有 {{ mediaFiles.length - previewFiles.length }} 个媒体文件，进入子文件夹或选择当前文件夹后导入全部。
                  </div>
                </div>

                <div v-if="otherFiles.length" class="fp-other-files">
                  <div class="fp-other-title">其他文件</div>
                  <div v-for="f in otherFiles" :key="f" class="fp-row is-file"><File :size="14" /><span>{{ f }}</span></div>
                </div>

                <div v-if="!listing?.dirs.length && !listing?.files.length" class="fp-empty">这个文件夹是空的</div>
              </template>
            </div>
          </div>
          <footer class="fp-foot">
            <div class="fp-current"><span>当前文件夹</span><b>{{ listing?.path || "—" }}</b></div>
            <div class="fp-actions">
              <button class="btn btn-ghost btn-sm" @click="cancel">取消</button>
              <button class="btn btn-primary btn-sm" :disabled="!listing || loading" @click="choose">选择此文件夹</button>
            </div>
          </footer>
        </section>
      </div>
    </Transition>
  </Teleport>
</template>
