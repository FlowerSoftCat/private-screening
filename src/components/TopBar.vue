<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { Search, Settings, X } from "lucide-vue-next";
import SearchSuggestList from "./SearchSuggestList.vue";
import { useSearchSuggestions } from "../lib/searchSuggest";
import type { Author, Work } from "../lib/types";
import {
  authorName, boardTitle, filteredAuthors, openAuthor, openSettings, query, searching, selectWork, view, visibleWorks
} from "../lib/store";

const searchEl = ref<HTMLInputElement | null>(null);
const searchOpen = ref(false);
const draft = ref(query.value);
const searchFocused = ref(false);
const suggestions = useSearchSuggestions(draft);
const showSuggest = computed(() => searchFocused.value && draft.value.trim().length > 0 && draft.value.trim() !== query.value);
function pickWork(w: Work) {
  draft.value = w.title || "";
  query.value = w.title || "";
  searchFocused.value = false;
  selectWork(w, [w]);
}
function pickAuthor(a: Author) { query.value = ""; draft.value = ""; searchFocused.value = false; openAuthor(a.name); }
const searchExpanded = computed(() => view.value === "overview" || searching.value || searchOpen.value);

const title = computed(() => {
  switch (view.value) {
    case "overview": return "总览";
    case "board": return boardTitle.value;
    case "authors": return "作者";
    case "singles": return "单片作者";
    case "author": return authorName.value;
    default: return "作品库";
  }
});
const kicker = computed(() => {
  switch (view.value) {
    case "overview": return "DASHBOARD";
    case "board": return "COLLECTION";
    case "authors": return "PEOPLE";
    case "singles": return "ONE-OFFS";
    case "author": return "CREATOR";
    default: return "LIBRARY";
  }
});
const subtitle = computed(() => {
  if (view.value === "authors") return (query.value ? filteredAuthors.value.length + " 位匹配" : filteredAuthors.value.length + " 位作者");
  if (view.value === "overview") return "本地影像资料库";
  return visibleWorks.value.length + " 件作品";
});

async function openSearch() {
  searchOpen.value = true;
  draft.value = query.value;
  await nextTick();
  searchEl.value?.focus();
}
async function submitSearch() {
  query.value = draft.value.trim();
  searchOpen.value = true;
  await nextTick();
  searchEl.value?.focus();
}
function clearQuery() {
  draft.value = "";
  query.value = "";
  searchEl.value?.focus();
}
watch(query, (v) => {
  if (!v) draft.value = "";
  else if (!searchOpen.value) draft.value = v;
});
function onKey(e: KeyboardEvent) {
  if (e.key !== "Escape") return;
  if (searching.value) { e.preventDefault(); query.value = ""; return; }
  if (view.value !== "overview") searchOpen.value = false;
}
watch(view, () => { searchOpen.value = false; });
onMounted(() => window.addEventListener("keydown", onKey));
onBeforeUnmount(() => window.removeEventListener("keydown", onKey));
</script>

<template>
  <div class="topbar" :class="{ 'is-author': view === 'author', 'is-content': view !== 'overview' }">
    <div class="top-title">
      <div class="top-kicker">{{ kicker }}</div>
      <div class="top-heading">
        <h2>{{ title }}</h2>
        <span class="top-count">{{ subtitle }}</span>
      </div>
    </div>

    <Transition name="search" mode="out-in">
      <div v-if="searchExpanded" key="expanded" class="top-search" :class="{ 'is-active': searching }" @focusin="searchFocused = true" @focusout="searchFocused = false">
        <button type="button" class="top-search-submit" title="搜索" @click="submitSearch"><Search :size="15" class="top-search-ico" /></button>
        <input ref="searchEl" v-model="draft" type="text" spellcheck="false" placeholder="输入后按回车搜索…" @keydown.enter.prevent="submitSearch" />
        <button v-if="draft || query" class="top-search-clear" title="清除" @click="clearQuery"><X :size="13" /></button>
        <SearchSuggestList v-if="showSuggest" :works="suggestions.works" :authors="suggestions.authors" @pick-work="pickWork" @pick-author="pickAuthor" />
      </div>
      <button v-else key="collapsed" class="icon-btn top-search-toggle" title="搜索（点击展开）" @click="openSearch">
        <Search :size="16" />
      </button>
    </Transition>
    <button class="icon-btn top-settings" title="设置" @click="openSettings()"><Settings :size="16" /></button>
  </div>
</template>
