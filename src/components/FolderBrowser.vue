<script setup lang="ts">
import { nextTick, ref, watch } from "vue";
import { ArrowLeft, ChevronRight, File, Folder, HardDrive, Home, Loader2, X } from "lucide-vue-next";
import { listDirectory, type DirListing } from "../lib/api";
import { finishFolderPicker, folderPicker } from "../lib/folderPicker";

const loading = ref(false);
const error = ref("");
const listing = ref<DirListing | null>(null);
const crumbs = ref<{ name: string; path: string }[]>([]);
const manuallyOpened = ref(false);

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
  loading.value = true;
  error.value = "";
  try {
    listing.value = await listDirectory(path || undefined);
    crumbs.value = splitCrumbs(listing.value.path);
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    loading.value = false;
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
function choose() { if (listing.value?.path) finishFolderPicker(listing.value.path); }
function cancel() { finishFolderPicker(null); }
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
          <div class="fp-body">
            <aside class="fp-roots">
              <button v-for="r in listing?.roots || []" :key="r" class="fp-root" @click="enter(r)"><HardDrive :size="14" />{{ r }}</button>
            </aside>
            <div class="fp-list" data-scroll-root>
              <div v-if="loading" class="fp-empty"><Loader2 :size="18" class="fp-spin" />正在读取目录…</div>
              <div v-else-if="error" class="fp-empty is-error">{{ error }}</div>
              <template v-else>
                <button v-for="d in listing?.dirs || []" :key="d.path" class="fp-row is-dir" @dblclick="enter(d.path)" @click="manuallyOpened = true; enter(d.path)">
                  <Folder :size="16" /><span>{{ d.name }}</span><ChevronRight :size="13" class="fp-row-go" />
                </button>
                <div v-for="f in listing?.files || []" :key="f" class="fp-row is-file"><File :size="14" /><span>{{ f }}</span></div>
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
