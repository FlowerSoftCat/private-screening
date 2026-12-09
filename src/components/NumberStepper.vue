<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { Minus, Plus } from "lucide-vue-next";

const props = withDefaults(defineProps<{
  modelValue: number;
  min: number;
  max: number;
  step?: number;
  suffix?: string;
  title?: string;
}>(), { step: 1, suffix: "", title: "调整数值" });

const emit = defineEmits<{ "update:modelValue": [number] }>();
const input = ref<HTMLInputElement | null>(null);
const draft = ref(String(props.modelValue));

const canDown = computed(() => props.modelValue > props.min);
const canUp = computed(() => props.modelValue < props.max);

watch(() => props.modelValue, (v) => {
  if (document.activeElement !== input.value) draft.value = String(v);
});

function clamp(n: number) {
  return Math.min(props.max, Math.max(props.min, Math.round(n)));
}
function commit(raw = draft.value) {
  const n = Number(raw);
  const next = Number.isFinite(n) ? clamp(n) : props.modelValue;
  draft.value = String(next);
  if (next !== props.modelValue) emit("update:modelValue", next);
}
function bump(delta: number) {
  const next = clamp(props.modelValue + delta);
  draft.value = String(next);
  if (next !== props.modelValue) emit("update:modelValue", next);
}
function onKey(e: KeyboardEvent) {
  if (e.key === "ArrowUp" || e.key === "ArrowRight") {
    e.preventDefault();
    bump(props.step * (e.shiftKey ? 5 : 1));
  } else if (e.key === "ArrowDown" || e.key === "ArrowLeft") {
    e.preventDefault();
    bump(-props.step * (e.shiftKey ? 5 : 1));
  } else if (e.key === "Enter") {
    e.preventDefault();
    commit();
    input.value?.blur();
  }
}
async function focus() {
  await nextTick();
  input.value?.select();
}
</script>

<template>
  <div class="stepper" :title="title + '；↑/↓ 调整，Shift 加速'">
    <button type="button" class="stepper-btn" :disabled="!canDown" aria-label="减小" @click="bump(-step)"><Minus :size="12" /></button>
    <input
      ref="input"
      class="stepper-input"
      type="text"
      inputmode="numeric"
      :value="draft"
      @focus="focus"
      @input="draft = ($event.target as HTMLInputElement).value"
      @blur="commit()"
      @keydown="onKey"
    />
    <button type="button" class="stepper-btn" :disabled="!canUp" aria-label="增大" @click="bump(step)"><Plus :size="12" /></button>
    <span v-if="suffix" class="stepper-suffix">{{ suffix }}</span>
  </div>
</template>
