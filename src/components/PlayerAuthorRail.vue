<script setup lang="ts">
import { nextTick, ref, watch } from "vue";
import { Play, X } from "lucide-vue-next";
import type { Work } from "../lib/types";
import { actionKeyLabel, coverUrl, setPlayerAuthorCols, ui } from "../lib/store";
import { authorInitial, monthDay } from "../lib/format";

const props = defineProps<{ work: Work; items: Work[] }>();
const emit = defineEmits<{ close: []; jump: [Work]; gotoAuthor: [] }>();

const list = ref<HTMLElement | null>(null);

async function scrollToCurrent() {
  await nextTick();
  const box = list.value;
  const el = box?.querySelector<HTMLElement>(".pa-card.is-current");
  if (!box || !el) return;
  const boxRect = box.getBoundingClientRect();
  const elRect = el.getBoundingClientRect();
  box.scrollTop += elRect.top - boxRect.top - (boxRect.height - elRect.height) / 2;
}

watch(() => [props.work.id, props.items.length], scrollToCurrent, { immediate: true });

function jump(item: Work) { emit("jump", item); }
</script>

<template>
  <aside class="player-author" :style="{ '--pa-cols': String(ui.playerAuthorCols) }" aria-label="作者作品栏">
    <header class="pa-head">
      <button type="button" class="pa-home" title="进入作者主页" @click="emit('gotoAuthor')">
        <div class="pa-avatar">{{ authorInitial(work.authorName) }}</div>
        <div class="pa-title">
          <h3>{{ work.authorName }}</h3>
          <p>{{ items.length }} 件作品 · 点击进入主页</p>
        </div>
      </button>
      <div class="pa-cols" role="group" aria-label="作者栏列数">
        <button
          v-for="n in [3, 4, 5]"
          :key="n"
          :class="{ 'is-on': ui.playerAuthorCols === n }"
          :title="n + ' 列'"
          @click="setPlayerAuthorCols(n)"
        >{{ n }}</button>
      </div>
      <button class="icon-btn pa-close" :title="'收起作者栏 · ' + actionKeyLabel('authorDrawer')" @click="emit('close')"><X :size="16" /></button>
    </header>
    <div ref="list" class="pa-scroll" data-scroll-root>
      <button
        v-for="(item, i) in items"
        :key="item.id"
        class="pa-card"
        :class="{ 'is-current': item.id === work.id }"
        :title="(item.title || '未命名作品') + ' · 点击切换'"
        @click="jump(item)"
      >
        <img :src="coverUrl(item)" :alt="item.title" loading="lazy" />
        <span class="pa-index">{{ String(i + 1).padStart(2, "0") }}</span>
        <span class="pa-date">{{ monthDay(item.date) }}</span>
        <span v-if="item.id === work.id" class="pa-now"><Play :size="8" fill="currentColor" />播放中</span>
      </button>
    </div>
  </aside>
</template>
