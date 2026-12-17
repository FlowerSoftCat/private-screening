<script setup lang="ts">
import { computed, ref } from "vue";
import {
  FileImage, Images, Info, MoreHorizontal, Music, Pin, Play, Radio, UserRound, Video
} from "lucide-vue-next";
import type { Work } from "../lib/types";
import { coverUrl, openAuthor, openContext, shelfMap, toggleWorkPin, ui } from "../lib/store";
import { formatBytes, formatDate, kindMeta } from "../lib/format";

const props = defineProps<{ work: Work; selected?: boolean; playable?: boolean }>();
const emit = defineEmits<{ select: [work: Work]; play: [work: Work] }>();
const failed = ref(false);
const pinBusy = ref(false);
async function togglePin() {
  if (pinBusy.value) return;
  pinBusy.value = true;
  try { await toggleWorkPin(props.work); }
  finally { pinBusy.value = false; }
}

const cover = computed(() => coverUrl(props.work));
const meta = computed(() => kindMeta(props.work.kind));
const boards = computed(() => props.work.shelves.map((id) => shelfMap.value.get(id) || id).slice(0, 2));

const kindIcon = computed(() => {
  switch (props.work.kind) {
    case "video": return Video;
    case "live": return Radio;
    case "audio": return Music;
    case "gallery": return Images;
    case "image": return FileImage;
    default: return Images;
  }
});

function play() {
  emit("play", props.work);
}
function showDetail() {
  emit("select", props.work);
}
function openMenu(e: MouseEvent) {
  openContext(props.work, e);
}
</script>

<template>
  <article
    class="work-card"
    :class="{ 'is-selected': selected }"
    tabindex="0"
    @click="play"
    @keydown.enter.prevent="play"
    @keydown.space.prevent="play"
    @contextmenu.prevent="openMenu"
  >
    <div class="wc-cover">
      <img
        v-if="!failed && cover"
        :src="cover"
        :alt="work.title"
        loading="lazy"
        decoding="async"
        @error="failed = true"
      />
      <div v-else class="wc-fallback"><span>{{ work.authorName.slice(0, 2) || "影像" }}</span></div>
      <div class="wc-shade"></div>
      <div class="wc-top">
        <span class="wc-kind"><component :is="kindIcon" :size="11" />{{ meta.label }}</span>
        <span v-if="work.pinnedAt" class="wc-pin" title="作品已置顶"><Pin :size="11" /></span>
      </div>

      <div v-if="ui.hoverInfo" class="wc-hover">
        <div class="wc-hover-eyebrow">
          <span>{{ meta.label }}</span>
          <span>{{ formatDate(work.date) }}</span>
        </div>
        <h3 class="wc-hover-title">{{ work.title || "未命名作品" }}</h3>
        <div class="wc-hover-facts">
          <span>{{ work.authorName }}</span>
          <span>{{ work.fileCount }} 个文件</span>
          <span>{{ formatBytes(work.size) }}</span>
        </div>
        <div v-if="boards.length" class="wc-hover-boards">
          <span v-for="b in boards" :key="b">{{ b }}</span>
        </div>
        <div class="wc-hover-actions">
          <button class="wc-act is-primary" title="播放" aria-label="播放" @click.stop="play"><Play :size="13" /><span>播放</span></button>
          <button class="wc-act" title="查看档案" aria-label="查看档案" @click.stop="showDetail"><Info :size="13" /><span>档案</span></button>
          <button class="wc-act" title="查看作者" aria-label="查看作者" @click.stop="openAuthor(work.authorName)"><UserRound :size="13" /><span>作者</span></button>
          <button
            class="wc-act is-icon"
            :class="{ 'is-on': Number(work.pinnedAt) > 0 }"
            :title="Number(work.pinnedAt) > 0 ? '取消作品置顶' : '置顶这件作品'"
            :aria-label="Number(work.pinnedAt) > 0 ? '取消作品置顶' : '置顶这件作品'"
            :disabled="pinBusy"
            @click.stop="togglePin"
          ><Pin :size="14" /></button>
          <button class="wc-act is-icon" title="更多操作" aria-label="更多操作" @click.stop="openMenu"><MoreHorizontal :size="15" /></button>
        </div>
      </div>

      <div class="wc-bottom">
        <span v-if="work.fileCount > 1" class="wc-files">{{ work.fileCount }} 个文件</span>
        <span class="wc-date">{{ formatDate(work.date) }}</span>
      </div>
    </div>
    <div class="wc-body">
      <h3 class="wc-title">{{ work.title || "未命名作品" }}</h3>
      <div class="wc-meta">
        <span class="wc-author">{{ work.authorName }}</span>
        <span class="wc-dot"></span>
        <span>{{ work.date ? work.date.slice(0, 4) : "年份未知" }}</span>
      </div>
    </div>
  </article>
</template>
