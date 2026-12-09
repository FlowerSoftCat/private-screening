<script setup lang="ts">
import { ref, watch } from "vue";
import AppModal from "./ui/AppModal.vue";
import { manage } from "../lib/manage";
import { authorOf, flashMessage, refreshAfterWrite } from "../lib/store";

const props = defineProps<{ open: boolean; name: string }>();
const emit = defineEmits<{ close: []; renamed: [string] }>();
const nextName = ref("");
const douyinId = ref("");
const douyinUrl = ref("");
const note = ref("");
const busy = ref(false);
const nameError = ref("");

watch(
  () => [props.open, props.name],
  () => {
    if (!props.open) return;
    const a = authorOf(props.name);
    nextName.value = props.name;
    nameError.value = "";
    douyinId.value = a?.douyinId || "";
    douyinUrl.value = a?.douyinUrl || "";
    note.value = a?.note || "";
  },
  { immediate: true }
);

async function save() {
  if (busy.value) return;
  const target = nextName.value.trim();
  if (!target) { nameError.value = "作者名称不能为空"; return; }
  if (target.length > 80) { nameError.value = "作者名称不能超过 80 字"; return; }
  nameError.value = "";
  busy.value = true;
  try {
    if (target !== props.name) {
      const r = await manage.renameAuthor(props.name, target);
      if (r && r.ok === false) throw new Error(r.reason || "改名失败");
    }
    const r = await manage.setProfile("name:" + target, {
      douyinId: douyinId.value.trim(),
      douyinUrl: douyinUrl.value.trim(),
      note: note.value.trim()
    });
    if (r && r.ok === false) throw new Error(r.reason || "保存失败");
    // 改名动了磁盘目录/文件名：需要重扫生成新的库快照，再刷新前端缓存。
    await refreshAfterWrite(target !== props.name);
    flashMessage(target !== props.name ? "作者已改名，作品与资料已同步" : "作者资料已保存", "ok");
    if (target !== props.name) emit("renamed", target);
    emit("close");
  } catch (e) {
    flashMessage(e instanceof Error ? e.message : String(e), "error");
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <AppModal :open="open" :title="'编辑作者资料'" :width="560" @close="emit('close')">
    <div class="ap-section">
      <div class="ap-section-head">
        <span class="ap-kicker">IDENTITY</span>
        <h3>作者身份</h3>
        <p>改名会同步作品文件夹、作品卡片、作者列表与播放页作者栏。</p>
      </div>
      <label class="ap-field">
        <span class="ap-label">作者名称 <em>必填 · 最长 80 字</em></span>
        <input v-model="nextName" class="ap-input is-name" :class="{ 'is-invalid': nameError }" maxlength="80" placeholder="输入新的作者名称" @input="nameError = ''" />
        <span v-if="nameError" class="ap-error">{{ nameError }}</span>
      </label>
      <div class="ap-grid">
        <label class="ap-field">
          <span class="ap-label">抖音号 / ID</span>
          <input v-model="douyinId" class="ap-input" placeholder="例如 74282200819" />
        </label>
        <label class="ap-field">
          <span class="ap-label">主页链接</span>
          <input v-model="douyinUrl" class="ap-input" placeholder="https://www.douyin.com/user/..." />
        </label>
      </div>
    </div>

    <div class="ap-section is-separated">
      <div class="ap-section-head">
        <span class="ap-kicker">PROFILE</span>
        <h3>补充资料</h3>
      </div>
      <label class="ap-field">
        <span class="ap-label">简介</span>
        <textarea v-model="note" class="ap-input ap-textarea" rows="4" placeholder="一句话介绍这位作者…"></textarea>
      </label>
    </div>

    <template #footer>
      <button class="btn btn-ghost btn-sm" @click="emit('close')">取消</button>
      <button class="btn btn-primary btn-sm" :disabled="busy" @click="save">{{ busy ? "保存中…" : "保存资料" }}</button>
    </template>
  </AppModal>
</template>

<style scoped>
.ap-section { display: flex; flex-direction: column; gap: 12px; }
.ap-section.is-separated { margin-top: 6px; padding-top: 18px; border-top: 1px solid var(--line-soft); }
.ap-section-head { display: flex; flex-direction: column; gap: 3px; margin-bottom: 2px; }
.ap-kicker { font-family: var(--mono); font-size: 9px; letter-spacing: 0.14em; color: var(--accent); }
.ap-section-head h3 { font-family: var(--serif); font-size: 20px; font-weight: 600; color: var(--ink); }
.ap-section-head p { font-size: 10px; line-height: 1.65; color: var(--muted); }
.ap-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
.ap-field { display: flex; flex-direction: column; gap: 6px; }
.ap-label { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; font-size: 10.5px; font-weight: 600; color: var(--ink-2); letter-spacing: 0.02em; }
.ap-label em { font-style: normal; font-weight: 400; font-size: 9px; color: var(--muted); }
.ap-input { width: 100%; height: 38px; padding: 0 11px; border: 1px solid var(--line); border-radius: 8px; background: var(--surface-2); font-size: 11px; color: var(--ink); transition: border-color 0.16s, box-shadow 0.16s, background 0.16s; }
.ap-input:hover { border-color: color-mix(in srgb, var(--line) 60%, var(--ink) 12%); }
.ap-input:focus { outline: none; border-color: var(--accent); background: var(--surface); box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 14%, transparent); }
.ap-input.is-name { font-family: var(--serif); font-size: 15px; }
.ap-input.is-invalid { border-color: #c25b4a; }
.ap-error { font-size: 9.5px; color: #c25b4a; }
.ap-textarea { height: auto; min-height: 96px; padding: 10px 11px; line-height: 1.65; resize: vertical; font-family: inherit; }
</style>