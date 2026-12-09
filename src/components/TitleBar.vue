<script setup lang="ts">
import { Minus, Square, X } from "lucide-vue-next";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { toggleClientMaximize } from "../lib/api";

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
    </div>
    <div class="tb-spacer" data-tauri-drag-region></div>
    <div class="tb-controls">
      <button class="tb-btn" title="最小化" @click="minimize"><Minus :size="14" /></button>
      <button class="tb-btn" title="最大化 / 还原" @click="maximize"><Square :size="11" /></button>
      <button class="tb-btn tb-close" title="关闭" @click="close"><X :size="15" /></button>
    </div>
  </header>
</template>
