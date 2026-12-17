<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { Work } from "../lib/types";
import WorkCard from "./WorkCard.vue";


const props = defineProps<{ items: Work[]; selectedId: string; columns?: number }>();
const emit = defineEmits<{ select: [work: Work]; play: [work: Work] }>();

const root = ref<HTMLElement | null>(null);
const scrollTop = ref(0);
const width = ref(1100);
const height = ref(700);
let ro: ResizeObserver | null = null;
let raf = 0;

const PAD = 32;
const GAP = 18;
const FOOT = 0;

const cols = computed(() => {
  // 列数由调用方按“页面作用域”传入（0 = 自动）；组件不再直接读全局 ui.columns。
  if (props.columns && props.columns >= 2) return Math.min(16, props.columns);
  const inner = Math.max(200, width.value - PAD * 2);
  return Math.max(2, Math.min(8, Math.floor((inner + GAP) / (208 + GAP))));
});
const cardW = computed(() => (width.value - PAD * 2 - GAP * (cols.value - 1)) / cols.value);
const coverH = computed(() => Math.round(cardW.value * 1.33));
const cardH = computed(() => coverH.value + FOOT);
const stride = computed(() => cardH.value + GAP);
const rows = computed(() => Math.ceil(props.items.length / cols.value));
const totalH = computed(() => PAD * 2 + rows.value * stride.value - GAP);
const startRow = computed(() => Math.max(0, Math.floor((scrollTop.value - PAD) / stride.value) - 2));
const endRow = computed(() => Math.min(rows.value - 1, Math.ceil((scrollTop.value + height.value) / stride.value) + 2));

const cells = computed(() => {
  const out: Array<{ work: Work; x: number; y: number; i: number }> = [];
  if (!props.items.length) return out;
  const first = startRow.value * cols.value;
  const last = Math.min(props.items.length, (endRow.value + 1) * cols.value);
  for (let i = first; i < last; i++) {
    const r = Math.floor(i / cols.value);
    const c = i % cols.value;
    out.push({ work: props.items[i], i, x: PAD + c * (cardW.value + GAP), y: PAD + r * stride.value });
  }
  return out;
});

function onScroll() {
  if (raf) return;
  raf = requestAnimationFrame(() => {
    scrollTop.value = root.value?.scrollTop ?? 0;
    raf = 0;
  });
}

function reset() {
  if (root.value) root.value.scrollTop = 0;
  scrollTop.value = 0;
}

watch(() => [props.items.length, props.items[0]?.id, cols.value], reset);

/** 搜索候选定位：选中的作品如果不在视口里，就滚动到它所在行并保持高亮。 */
function scrollToSelected() {
  if (!props.selectedId || !root.value) return;
  const idx = props.items.findIndex((w) => w.id === props.selectedId);
  if (idx < 0) return;
  const r = Math.floor(idx / cols.value);
  const top = PAD + r * stride.value;
  const viewTop = root.value.scrollTop;
  const bottom = top + cardH.value;
  if (top < viewTop + 8 || bottom > viewTop + root.value.clientHeight - 8) {
    root.value.scrollTop = Math.max(0, top - 40);
    scrollTop.value = root.value.scrollTop;
  }
}
watch([() => props.selectedId, () => props.items], () => nextTick(scrollToSelected));

onMounted(() => {
  if (!root.value) return;
  width.value = root.value.clientWidth;
  height.value = root.value.clientHeight;
  ro = new ResizeObserver((entries) => {
    const box = entries[0]?.contentRect;
    if (!box) return;
    width.value = box.width;
    height.value = box.height;
    scrollTop.value = root.value?.scrollTop ?? 0;
  });
  ro.observe(root.value);
});
onBeforeUnmount(() => {
  ro?.disconnect();
  if (raf) cancelAnimationFrame(raf);
});
</script>

<template>
  <div ref="root" class="vg" data-scroll-root @scroll.passive="onScroll">
    <div class="vg-canvas" :style="{ height: totalH + 'px' }">
      <div
        v-for="cell in cells"
        :key="cell.work.id"
        class="vg-cell"
        :style="{ width: cardW + 'px', height: cardH + 'px', transform: 'translate3d(' + cell.x + 'px,' + cell.y + 'px,0)' }"
      >
        <WorkCard
          :work="cell.work"
          :selected="cell.work.id === selectedId"
          @select="(w) => emit('select', w)"
          @play="(w) => emit('play', w)"
        />
      </div>
    </div>
  </div>
</template>
