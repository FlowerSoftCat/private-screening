/** 顶部 Message 与右下 Toast：纯 UI 反馈状态。 */
import { ref } from "vue";

export const message = ref<{ text: string; kind: "ok" | "error" | "info" } | null>(null);
let messageTimer = 0;
export function flashMessage(text: string, kind: "ok" | "error" | "info" = "ok") {
  window.clearTimeout(messageTimer);
  message.value = { text, kind };
  messageTimer = window.setTimeout(() => (message.value = null), 3200);
}

export const toasts = ref<Array<{ id: number; msg: string; kind: "info" | "error" | "ok" }>>([]);
let toastId = 0;

export function toast(msg: string, kind: "info" | "error" | "ok" = "info") {
  const id = ++toastId;
  toasts.value.push({ id, msg, kind });
  window.setTimeout(() => {
    toasts.value = toasts.value.filter((t) => t.id !== id);
  }, kind === "error" ? 4200 : 2600);
}

