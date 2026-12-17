<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { Music2, Trash2, X } from "lucide-vue-next";
import { manage } from "../lib/manage";
import { refreshAfterWrite, toast } from "../lib/store";
import type { Work } from "../lib/types";

const props = defineProps<{ open: boolean; work: Work | null }>();
const emit = defineEmits<{ close: [] }>();
const path = ref("");
const input = ref<HTMLInputElement | null>(null);
const busy = ref("");
const existing = computed(() => (props.work?.audio || []).filter((a) => !!a?.file));

watch(() => props.open, async (open) => {
  if (!open) return;
  path.value = "";
  await nextTick();
  input.value?.focus();
});

async function addBgm() {
  const w = props.work;
  const src = path.value.trim();
  if (!w || !src || busy.value) return;
  busy.value = "add";
  try {
    const r = await manage.addWorkBgm(w.rel, [src], "copy");
    if (r && r.ok === false) throw new Error(r.reason || "添加背景音失败");
    path.value = "";
    await refreshAfterWrite(true);
    toast("背景音已添加，播放时生效", "ok");
  } catch (e) {
    toast(e instanceof Error ? e.message : String(e), "error");
  } finally {
    busy.value = "";
  }
}

async function removeBgm(file: string) {
  const w = props.work;
  if (!w || busy.value) return;
  busy.value = file;
  try {
    const r = await manage.removeWorkBgm(w.rel, file);
    if (r && r.ok === false) throw new Error(r.reason || "移除背景音失败");
    await refreshAfterWrite(true);
    toast("背景音已移除", "ok");
  } catch (e) {
    toast(e instanceof Error ? e.message : String(e), "error");
  } finally {
    busy.value = "";
  }
}
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="bgm-scrim" @pointerdown.self="emit('close')"></div>
    <section v-if="open" class="bgm-modal" role="dialog" aria-modal="true" aria-label="添加背景音">
      <header class="bgm-head">
        <div>
          <div class="bgm-kicker"><Music2 :size="14" />背景音</div>
          <h3>为图文作品添加背景音</h3>
        </div>
        <button type="button" class="icon-btn" title="关闭 (Esc)" @click="emit('close')"><X :size="16" /></button>
      </header>
      <p class="bgm-hint">给这件图文作品配一段背景音乐。音频会复制到作品目录，不改动图片与视频文件；视频 / 实况请使用「去背景音」，这里不提供添加。</p>
      <label class="bgm-field">
        <span>音频文件绝对路径</span>
        <input ref="input" v-model="path" class="bgm-input" type="text" spellcheck="false" placeholder="例如 D:\Music\曲目.mp3" @keydown.enter.prevent="addBgm" @keydown.esc.stop="emit('close')" />
      </label>
      <div class="bgm-actions">
        <button type="button" class="btn btn-primary btn-sm" :disabled="!path.trim() || !!busy" @click="addBgm">{{ busy === "add" ? "添加中…" : "添加背景音" }}</button>
        <span>支持 mp3 / wav / m4a / flac / ogg</span>
      </div>
      <div v-if="existing.length" class="bgm-existing">
        <div class="bgm-existing-title">当前背景音</div>
        <div v-for="a in existing" :key="a.file" class="bgm-track">
          <Music2 :size="13" />
          <span class="bgm-track-name">{{ a.file }}</span>
          <button type="button" class="btn btn-ghost btn-sm" :disabled="!!busy" @click="removeBgm(a.file!)"><Trash2 :size="12" />{{ busy === a.file ? "移除中…" : "移除" }}</button>
        </div>
      </div>
    </section>
  </Teleport>
</template>
