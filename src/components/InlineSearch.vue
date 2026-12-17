<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { Search, X } from "lucide-vue-next";
import SearchSuggestList from "./SearchSuggestList.vue";
import { useSearchSuggestions } from "../lib/searchSuggest";
import type { Author, Work } from "../lib/types";
import { openAuthor, query, searching, searchOpen, selectWork } from "../lib/store";

const open = searchOpen;
const input = ref<HTMLInputElement | null>(null);
/** 输入中的草稿；只有提交时才写入 query 触发搜索。 */
const draft = ref(query.value);
const focused = ref(false);
const suggestions = useSearchSuggestions(draft);
const showSuggest = computed(() => open.value && focused.value && draft.value.trim().length > 0 && draft.value.trim() !== query.value);
function pickWork(w: Work) {
  draft.value = w.title || "";
  query.value = w.title || "";
  focused.value = false;
  // 列表切到该作品的搜索结果，选中/高亮并滚动到它。
  selectWork(w, [w]);
}
function pickAuthor(a: Author) { query.value = ""; draft.value = ""; focused.value = false; openAuthor(a.name); }

async function toggle() {
  if (!open.value) {
    open.value = true;
    draft.value = query.value;
    await nextTick();
    input.value?.focus();
    return;
  }
  submit();
}
async function submit() {
  query.value = draft.value.trim();
  open.value = true;
  await nextTick();
  input.value?.focus();
}
async function clear() {
  draft.value = "";
  query.value = "";
  open.value = true;
  await nextTick();
  input.value?.focus();
}
function onEsc() {
  if (draft.value) { draft.value = ""; query.value = ""; return; }
  open.value = false;
}
watch(query, (v) => {
  if (!v) draft.value = "";
  else if (!open.value) draft.value = v;
});
</script>

<template>
  <div class="inline-search" :class="{ 'is-open': open || searching }" @focusin="focused = true" @focusout="focused = false">
    <button type="button" class="icon-btn inline-search-btn" :title="open || searching ? '搜索' : '搜索（点击展开）'" @click="toggle">
      <Search :size="16" />
    </button>
    <input
      v-if="open || searching"
      ref="input"
      v-model="draft"
      type="text"
      spellcheck="false"
      placeholder="搜索作品、作者与文案…"
      @keydown.enter.prevent="submit"
      @keydown.esc.stop="onEsc"
    />
    <button v-if="draft || query" type="button" class="icon-btn inline-search-clear" title="清除搜索" @click="clear"><X :size="13" /></button>
    <SearchSuggestList v-if="showSuggest" :works="suggestions.works" :authors="suggestions.authors" @pick-work="pickWork" @pick-author="pickAuthor" />
  </div>
</template>
