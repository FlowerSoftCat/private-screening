<script setup lang="ts">
import { Inbox } from "lucide-vue-next";
defineProps<{ title: string; hint?: string }>();
</script>

<template>
  <div class="empty">
    <div class="empty-ico"><Inbox :size="26" /></div>
    <h3>{{ title }}</h3>
    <p v-if="hint">{{ hint }}</p>
    <slot />
  </div>
</template>
