<script setup lang="ts">
import { CheckCircle2, AlertCircle, Info } from "lucide-vue-next";
import { toasts } from "../lib/store";
</script>

<template>
  <div class="toast-host">
    <TransitionGroup name="toast">
      <div v-for="t in toasts" :key="t.id" class="toast" :class="'is-' + t.kind">
        <CheckCircle2 v-if="t.kind === 'ok'" :size="15" />
        <AlertCircle v-else-if="t.kind === 'error'" :size="15" />
        <Info v-else :size="15" />
        <span>{{ t.msg }}</span>
      </div>
    </TransitionGroup>
  </div>
</template>
