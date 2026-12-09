<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";

const props = withDefaults(defineProps<{
  items: Array<{ label: string; value: string; hint?: string; danger?: boolean }>;
  align?: "left" | "right";
  width?: number;
}>(), { align: "right", width: 196 });

const emit = defineEmits<{ select: [value: string] }>();
const open = ref(false);
const up = ref(false);
const root = ref<HTMLElement | null>(null);

function toggle() {
  if (!open.value) {
    const r = root.value?.getBoundingClientRect();
    const need = props.items.length * 32 + 24;
    up.value = !!r && window.innerHeight - r.bottom < need;
  }
  open.value = !open.value;
}
function choose(v: string) {
  emit("select", v);
  open.value = false;
}
function onDoc(e: PointerEvent) {
  if (!open.value) return;
  if (root.value && !root.value.contains(e.target as Node)) open.value = false;
}
function onKey(e: KeyboardEvent) {
  if (e.key !== "Escape" || !open.value) return;
  e.preventDefault();
  open.value = false;
}
onMounted(() => {
  document.addEventListener("pointerdown", onDoc, true);
  window.addEventListener("keydown", onKey);
});
onBeforeUnmount(() => {
  document.removeEventListener("pointerdown", onDoc, true);
  window.removeEventListener("keydown", onKey);
});
</script>

<template>
  <div ref="root" class="dd">
    <button type="button" class="dd-trigger" :aria-expanded="open" @click="toggle">
      <slot name="trigger" />
    </button>
    <Transition name="pop">
      <div v-if="open" class="dd-menu" :class="['is-' + props.align, { 'is-up': up }]" :style="{ width: props.width + 'px' }">
        <button
          v-for="item in props.items"
          :key="item.value"
          type="button"
          class="dd-item"
          :class="{ 'is-danger': item.danger }"
          @click="choose(item.value)"
        >
          <span>{{ item.label }}</span>
          <span v-if="item.hint" class="dd-hint">{{ item.hint }}</span>
        </button>
      </div>
    </Transition>
  </div>
</template>
