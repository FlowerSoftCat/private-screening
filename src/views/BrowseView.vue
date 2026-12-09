<script setup lang="ts">
import { computed, ref } from "vue";
import { ArrowLeft, ArrowUpDown, Columns3, ExternalLink, SearchX, Settings, UserPen } from "lucide-vue-next";
import VirtualWorkGrid from "../components/VirtualWorkGrid.vue";
import EmptyState from "../components/EmptyState.vue";
import AuthorProfileModal from "../components/AuthorProfileModal.vue";
import Dropdown from "../components/Dropdown.vue";
import InlineSearch from "../components/InlineSearch.vue";
import { SORTS } from "../lib/format";
import { go, openSettings, setColumns } from "../lib/store";
import {
  authorName, authorOf, boardId, boardTitle, coverUrl, gridColumns, openExternal, play, query, searching, selectWork,
  shelves, singleWorks, ui, view, visibleWorks, works
} from "../lib/store";
import { KIND_FILTERS } from "../lib/format";

const shelf = computed(() => shelves.value.find((s) => s.id === boardId.value));
const profileOpen = ref(false);
const COLUMN_ITEMS = computed(() => {
  const items = [{ label: "自动列数", value: "0" }];
  for (const n of ui.colPresets) items.push({ label: n + " 列", value: String(n) });
  return items;
});
const sortLabel = computed(() => SORTS.find((s) => s.id === ui.sort)?.label ?? "排序");
const sortMenuItems = SORTS.map((s) => ({ label: s.label, value: s.id }));
const columnLabel = computed(() => (ui.columns ? ui.columns + " 列" : "自动"));
const authorMeta = computed(() => (view.value === "author" ? authorOf(authorName.value) : undefined));
const authorWorks = computed(() => works.value.filter((w) => w.authorName === authorName.value));
const header = computed(() => {
  // 搜索不改变左上角模块标题；结果数量在页面底部居中的状态条里提示。
  if (view.value === "singles") return { kicker: "ONE-OFFS", title: "单片作者", sub: singleWorks.value.length + " 位作者 · 每人 1 件作品，点封面直接播放" };
  if (view.value === "author") {
    const total = authorWorks.value.length;
    const shown = visibleWorks.value.length;
    return {
      kicker: "CREATOR",
      title: authorName.value,
      // 筛选生效时把“命中 / 全部”都写出来，避免标题写 16 件、网格只画 1 件。
      sub: ui.kind === "all" ? total + " 件作品 · 按拍摄时间编排" : shown + " / " + total + " 件 · 已按“" + (KIND_FILTERS.find((f) => f.id === ui.kind)?.label ?? ui.kind) + "”筛选"
    };
  }
  if (view.value === "board" && boardId.value !== "all") return { kicker: "SHELF", title: boardTitle.value, sub: (visibleWorks.value.length) + " 件作品 · 板块自动归档" };
  return { kicker: "COLLECTION", title: "全部作品", sub: (visibleWorks.value.length) + " 件 · 本地索引" };
});

function onSelect(w: any) {
  selectWork(w, visibleWorks.value);
}
function onAuthorRenamed(name: string) {
  profileOpen.value = false;
  // 当前页就是作者页：直接替换名字，避免返回栈里留下已不存在的旧作者。
  authorName.value = name;
}
function onPlay(w: any) {
  play(w, visibleWorks.value);
}
</script>

<template>
  <div class="browse">
    <header class="browse-head" :class="{ 'is-author': view === 'author' }">
      <button v-if="view === 'author'" class="icon-btn bh-back" title="返回作者列表" @click="go('authors')"><ArrowLeft :size="17" /></button>
      <div v-if="view === 'author'" class="ah-avatar">
        <img v-if="authorWorks[0]" :src="coverUrl(authorWorks[0])" :alt="authorName" />
        <span v-else>{{ authorName.slice(0, 1) }}</span>
      </div>
      <div class="bh-main">
        <div class="bh-kicker" :style="shelf ? { color: shelf.color } : {}">{{ header.kicker }}</div>
        <h1>{{ header.title }}</h1>
        <p>{{ header.sub }}</p>
        <p v-if="view === 'author' && (authorMeta?.douyinId || authorMeta?.note)" class="ah-bio">
          <span v-if="authorMeta?.douyinId">抖音号 {{ authorMeta.douyinId }}</span>
          <span v-if="authorMeta?.note" class="ah-note">{{ authorMeta.note }}</span>
        </p>
      </div>
      <div v-if="view === 'author'" class="ah-actions">
        <button v-if="authorMeta?.douyinUrl" class="btn btn-ghost btn-sm" @click="openExternal(authorMeta!.douyinUrl!)">
          <ExternalLink :size="13" />主页
        </button>
        <button class="btn btn-ghost btn-sm" @click="profileOpen = true"><UserPen :size="13" />编辑资料</button>
      </div>
      <div class="bh-filters">
        <button
          v-for="f in KIND_FILTERS"
          :key="f.id"
          class="filter-chip"
          :class="{ 'is-on': ui.kind === f.id }"
          @click="ui.kind = f.id"
        >{{ f.label }}</button>
      </div>
      <div class="bh-tools">
        <InlineSearch />
        <button class="icon-btn" title="设置" @click="openSettings()"><Settings :size="15" /></button>
        <Dropdown :items="sortMenuItems" :width="180" @select="(v) => (ui.sort = v as any)">
          <template #trigger>
            <ArrowUpDown :size="14" /><span>{{ sortLabel }}</span>
          </template>
        </Dropdown>
        <Dropdown :items="COLUMN_ITEMS" :width="150" @select="(v) => setColumns(Number(v))">
          <template #trigger>
            <Columns3 :size="14" /><span>{{ columnLabel }}</span>
          </template>
        </Dropdown>
      </div>
    </header>

    <div v-if="visibleWorks.length" class="browse-grid-wrap">
      <VirtualWorkGrid :items="visibleWorks" :selected-id="''" :columns="gridColumns" @select="onSelect" @play="onPlay" />
    </div>
    <div v-if="searching && visibleWorks.length" class="search-status" role="status">
      找到 {{ visibleWorks.length }} 个相关作品
    </div>
    <EmptyState
      v-if="!visibleWorks.length"
      :title="searching ? '没有找到相关作品' : '这里还没有作品'"
      :hint="searching ? '试试作者名、更短的关键词，或清除筛选。' : '换个板块，或导入新的作品文件夹。'"
    >
      <button v-if="searching" class="btn btn-soft" @click="query = ''"><SearchX :size="15" />清除搜索</button>
    </EmptyState>

    <AuthorProfileModal :open="profileOpen" :name="authorName" @close="profileOpen = false" @renamed="onAuthorRenamed" />
  </div>
</template>
