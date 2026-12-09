<script setup lang="ts">
import { X } from "lucide-vue-next";
const props = withDefaults(defineProps<{ open: boolean; title?: string; width?: number }>(), { title: "", width: 520 });
const emit = defineEmits<{ close: [] }>();
</script>
<template>
  <Teleport to="body">
    <Transition name="fade">
      <div v-if="open" class="am-scrim" @pointerdown.self="emit('close')"></div>
    </Transition>
    <Transition name="am">
      <section v-if="open" class="am" :style="{ width: props.width + 'px' }" role="dialog" :aria-label="title || '对话框'">
        <header class="am-head">
          <h3>{{ title }}</h3>
          <button class="icon-btn" title="关闭 (Esc)" @click="emit('close')"><X :size="16" /></button>
        </header>
        <div class="am-body"><slot /></div>
        <footer v-if="$slots.footer" class="am-foot"><slot name="footer" /></footer>
      </section>
    </Transition>
  </Teleport>
</template>
<style scoped>
.am-scrim { position: fixed; inset: 0; z-index: 320; background: rgba(24, 19, 13, 0.4); backdrop-filter: blur(3px); }
.am { position: fixed; z-index: 321; left: 50%; top: 50%; transform: translate(-50%, -50%); max-height: 88vh; display: flex; flex-direction: column; background: var(--surface); border: 1px solid var(--line); border-radius: 14px; box-shadow: 0 40px 120px rgba(36, 27, 17, 0.35); overflow: hidden; }
.am-head { flex-shrink: 0; display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 18px 20px 12px; border-bottom: 1px solid var(--line-soft); }
.am-head h3 { font-family: var(--serif); font-size: 20px; font-weight: 600; }
.am-body { padding: 16px 20px; overflow: auto; }
.am-foot { flex-shrink: 0; display: flex; justify-content: flex-end; gap: 8px; padding: 12px 20px 16px; border-top: 1px solid var(--line-soft); }
.am-enter-active { transition: opacity 0.2s, transform 0.24s var(--ease); }
.am-leave-active { transition: opacity 0.15s, transform 0.18s; }
.am-enter-from, .am-leave-to { opacity: 0; transform: translate(-50%, -47%) scale(0.98); }
</style>