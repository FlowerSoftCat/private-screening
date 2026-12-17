<script setup lang="ts">
import { onMounted, ref } from "vue";
import { Minus, ShieldAlert, ShieldCheck, Square, X } from "lucide-vue-next";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isElevated, toggleClientMaximize } from "../lib/api";
import { toast } from "../lib/store";

const elevated = ref<boolean | null>(null);
onMounted(async () => {
  try {
    elevated.value = await isElevated();
    if (elevated.value === false) {
      toast("当前以普通权限运行：受保护媒体的移动/删除可能被系统拒绝，需要时请以管理员身份启动", "info");
    }
  } catch { elevated.value = null; }
});


function win() {
  return getCurrentWindow();
}
function minimize() {
  if ("__TAURI_INTERNALS__" in window) win().minimize();
}
function maximize() {
  void toggleClientMaximize().catch(() => {});
}
function close() {
  if ("__TAURI_INTERNALS__" in window) win().close();
}
</script>

<template>
  <header class="titlebar" data-tauri-drag-region>
    <div class="tb-brand" data-tauri-drag-region>
      <span class="tb-mark"><span></span></span>
      <span class="tb-name">Private Screening</span>
      <span class="tb-beta">LOCAL</span>
      <span
        v-if="elevated !== null"
        class="tb-priv"
        :class="{ 'is-admin': elevated }"
        :aria-label="elevated ? '当前以管理员权限运行' : '当前以普通权限运行，部分文件操作可能受限'"
        :title="elevated ? '当前以 Windows 管理员权限运行；移动/删除受保护媒体可正常工作' : '当前以普通用户权限运行；遇到受保护文件会提示权限不足，需要时请以管理员身份启动'"
      >
        <ShieldCheck v-if="elevated" :size="14" />
        <ShieldAlert v-else :size="14" />
        <span>{{ elevated ? "管理员权限" : "普通权限" }}</span>
      </span>
    </div>
    <div class="tb-spacer" data-tauri-drag-region></div>
    <div class="tb-controls">
      <button class="tb-btn" title="最小化" @click="minimize"><Minus :size="14" /></button>
      <button class="tb-btn" title="最大化 / 还原" @click="maximize"><Square :size="11" /></button>
      <button class="tb-btn tb-close" title="关闭" @click="close"><X :size="15" /></button>
    </div>
  </header>
</template>
