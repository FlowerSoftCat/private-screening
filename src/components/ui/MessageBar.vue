<script setup lang="ts">
import { message } from "../../lib/store";
</script>
<template>
  <Teleport to="body">
    <Transition name="msg">
      <div v-if="message" class="msg" :class="'is-' + message.kind">{{ message.text }}</div>
    </Transition>
  </Teleport>
</template>
<style scoped>
.msg { position: fixed; z-index: 330; top: 18px; left: 50%; transform: translateX(-50%); padding: 9px 16px; border-radius: 9px; background: #26211b; color: #f7f1e6; font-size: 11px; box-shadow: var(--shadow-lg); }
.msg.is-error { background: #7d2f21; }
.msg.is-ok { background: #2f5d3a; }
.msg-enter-active, .msg-leave-active { transition: opacity 0.2s, transform 0.2s var(--ease); }
.msg-enter-from, .msg-leave-to { opacity: 0; transform: translate(-50%, -6px); }
</style>