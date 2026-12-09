<script setup lang="ts">
import AppModal from "./ui/AppModal.vue";
import { KEY_ACTIONS, actionKeyLabel, closeShortcuts, shortcutsOpen } from "../lib/store";
</script>

<template>
  <AppModal :open="shortcutsOpen" title="快捷键" :width="560" @close="closeShortcuts">
    <p class="ss-note">在「设置 → 快捷键」里可逐项改键。以下为当前生效绑定。</p>
    <div class="ss-list">
      <div v-for="a in KEY_ACTIONS" :key="a.id" class="ss-row">
        <div class="ss-copy"><b>{{ a.label }}</b><small>{{ a.hint }}</small></div>
        <kbd>{{ actionKeyLabel(a.id) }}</kbd>
      </div>
    </div>
    <template #footer><button class="btn btn-primary btn-sm" @click="closeShortcuts">知道了</button></template>
  </AppModal>
</template>

<style scoped>
.ss-note { font-size: 10px; color: var(--muted); margin-bottom: 10px; }
.ss-list { display: flex; flex-direction: column; gap: 2px; }
.ss-row { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 7px 4px; border-bottom: 1px solid var(--line-soft); }
.ss-copy { display: flex; flex-direction: column; min-width: 0; }
.ss-copy b { font-size: 11px; font-weight: 600; }
.ss-copy small { font-size: 9px; color: var(--muted); }
.ss-row kbd { flex-shrink: 0; padding: 3px 8px; border: 1px solid var(--line); border-radius: 6px; background: var(--surface-2); font-family: var(--mono); font-size: 10px; }
</style>