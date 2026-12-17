<script setup lang="ts">
import { onBeforeUnmount, onMounted, watch } from "vue";
import { TriangleAlert } from "lucide-vue-next";
import { confirmState, settleConfirm } from "../lib/confirm";

function onKey(e: KeyboardEvent) {
  if (!confirmState.open) return;
  if (e.key === "Escape") {
    e.preventDefault();
    settleConfirm(false);
  } else if (e.key === "Enter") {
    e.preventDefault();
    settleConfirm(true);
  }
}
onMounted(() => window.addEventListener("keydown", onKey, true));
onBeforeUnmount(() => window.removeEventListener("keydown", onKey, true));
watch(() => confirmState.open, (open) => {
  if (open) document.body.style.overflow = "hidden";
  else document.body.style.overflow = "";
});
</script>

<template>
  <Teleport to="body">
    <Transition name="confirm">
      <div v-if="confirmState.open" class="confirm-scrim" @pointerdown.self="settleConfirm(false)">
        <section class="confirm-card" role="alertdialog" aria-modal="true" :aria-label="confirmState.title">
          <div class="confirm-icon" :class="{ 'is-danger': confirmState.danger }">
            <TriangleAlert :size="20" />
          </div>
          <div class="confirm-copy">
            <h3>{{ confirmState.title }}</h3>
            <p>{{ confirmState.message }}</p>
          </div>
          <footer class="confirm-actions">
            <button class="btn btn-ghost btn-sm" @click="settleConfirm(false)">{{ confirmState.cancelText }}</button>
            <button
              class="btn btn-sm"
              :class="confirmState.danger ? 'btn-danger' : 'btn-primary'"
              @click="settleConfirm(true)"
            >{{ confirmState.confirmText }}</button>
          </footer>
        </section>
      </div>
    </Transition>
  </Teleport>
</template>
