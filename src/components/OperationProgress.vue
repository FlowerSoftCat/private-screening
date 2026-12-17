<script setup lang="ts">
import { computed } from "vue";
import { LoaderCircle } from "lucide-vue-next";
import { operation } from "../lib/store";

const indeterminate = computed(() => !operation.progress || operation.progress <= 0);
const percent = computed(() => Math.max(0, Math.min(99, Math.round(operation.progress * 100))));
</script>

<template>
  <Teleport to="body">
    <Transition name="op-fade">
      <div v-if="operation.active" class="op-modal-scrim" role="status" aria-live="polite">
        <div class="op-modal-card">
          <div class="op-modal-icon"><LoaderCircle :size="22" class="op-modal-spin" /></div>
          <div class="op-modal-kicker">WORKING</div>
          <h3>{{ operation.title }}</h3>
          <p>{{ operation.detail }}</p>
          <div class="op-modal-track" :class="{ 'is-indeterminate': indeterminate }">
            <i :style="indeterminate ? undefined : { width: percent + '%' }"></i>
          </div>
          <div class="op-modal-foot">
            <span>请保持窗口开启</span>
            <span v-if="!indeterminate">{{ percent }}%</span>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>
