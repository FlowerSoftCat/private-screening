<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { ArrowLeft, ArrowUpDown, CalendarDays, Check, Columns3, Copy, ExternalLink, SearchX, Settings, Star, UserPen } from "lucide-vue-next";
import { manage } from "../lib/manage";
import VirtualWorkGrid from "../components/VirtualWorkGrid.vue";
import EmptyState from "../components/EmptyState.vue";
import AuthorProfileModal from "../components/AuthorProfileModal.vue";
import Dropdown from "../components/Dropdown.vue";
import InlineSearch from "../components/InlineSearch.vue";
import { SORTS } from "../lib/format";
import { go, libraryRevision, openManage, openSettings, setColumns, setDefaultSort, toast } from "../lib/store";
import {
  authorDateMonth, authorDateYear, authorName, authorOf, authors, boardId, boardTitle, coverUrl, gridColumns, openExternal, play, query, searching, selectWork, selectedId,
  shelves, singleWorks, toggleAuthorPin, ui, view, visibleWorks, works
} from "../lib/store";
import { KIND_FILTERS } from "../lib/format";

const shelf = computed(() => shelves.value.find((s) => s.id === boardId.value));
const profileOpen = ref(false);
const COLUMN_ITEMS = computed(() => {
  const items = [{ label: "自动列数", value: "0" }];
  for (const n of ui.colPresets) items.push({ label: n + " 列", value: String(n) });
  return items;
});
const dupCount = ref(0);
const dupScanBusy = ref(false);
async function checkDuplicates() {
  if (dupScanBusy.value) return;
  dupScanBusy.value = true;
  try {
    const r = await manage.dupList();
    if (r && (r as any).ok !== false) dupCount.value = (r.groups || []).length;
  } catch { /* 不打断浏览 */ }
  finally { dupScanBusy.value = false; }
}
onMounted(() => { window.setTimeout(() => void checkDuplicates(), 900); });
watch(libraryRevision, () => { void checkDuplicates(); });
const sortLabel = computed(() => SORTS.find((s) => s.id === ui.sort)?.label ?? "排序");
const sortMenuItems = SORTS.map((s) => ({ label: s.label, value: s.id }));
const columnLabel = computed(() => (ui.columns ? ui.columns + " 列" : "自动"));
const authorMeta = computed(() => (view.value === "author" ? authorOf(authorName.value) : undefined));
const currentAuthor = computed(() => authors.value.find((a) => a.name === authorName.value) || null);
const authorWorks = computed(() => works.value.filter((w) => w.authorName === authorName.value));
/** 作者主页可选年份：来自该演员作品日期（从新到旧）。 */
const authorYearOptions = computed(() => {
  const set = new Set<string>();
  for (const w of authorWorks.value) {
    const y = (w.date || "").slice(0, 4);
    if (/^\d{4}$/.test(y)) set.add(y);
  }
  return [...set].sort((a, b) => b.localeCompare(a));
});
/** 月份候选项：只列当前选中年份下确实有作品的月份，避免选到空月份。 */
const authorMonthOptions = computed(() => {
  const y = authorDateYear.value;
  if (!y) return [] as number[];
  const set = new Set<number>();
  for (const w of authorWorks.value) {
    if ((w.date || "").slice(0, 4) !== String(y)) continue;
    const m = Number((w.date || "").slice(5, 7));
    if (m >= 1 && m <= 12) set.add(m);
  }
  return [...set].sort((a, b) => a - b);
});
function clearAuthorDateFilter() { authorDateYear.value = 0; authorDateMonth.value = 0; }
const copiedDouyin = ref(false);
let copiedDouyinTimer = 0;
async function copyDouyin() {
  const id = authorMeta.value?.douyinId;
  if (!id) return;
  try {
    await navigator.clipboard.writeText(id);
    copiedDouyin.value = true;
    toast("已复制抖音号：" + id, "ok");
    if (copiedDouyinTimer) window.clearTimeout(copiedDouyinTimer);
    copiedDouyinTimer = window.setTimeout(() => { copiedDouyin.value = false; }, 1400);
  } catch {
    toast("复制失败", "error");
  }
}
/** 作者作品日期跨度：用于标题下方的小标签，按最早～最新拍摄月份显示。 */
const authorDateRange = computed(() => {
  const dates = authorWorks.value.map((w) => w.date).filter(Boolean).sort();
  if (!dates.length) return "";
  const fmt = (s: string) => s.slice(0, 7).replace("-", ".");
  return fmt(dates[0]) + " – " + fmt(dates[dates.length - 1]);
});
// 换年份后，原来选中的月份若在该年没有作品，就回到「全年」。
watch(authorMonthOptions, (months) => {
  if (authorDateMonth.value && !months.includes(authorDateMonth.value)) authorDateMonth.value = 0;
});
const header = computed(() => {
  // 搜索不改变左上角模块标题；结果数量在页面底部居中的状态条里提示。
  if (view.value === "singles") return { kicker: "ONE-OFFS", title: "单片作者", sub: singleWorks.value.length + " 位作者 · 每人 1 件作品，点封面直接播放" };
  if (view.value === "author") {
    const total = authorWorks.value.length;
    const shown = visibleWorks.value.length;
    const filters: string[] = [];
    if (ui.kind !== "all") filters.push(KIND_FILTERS.find((f) => f.id === ui.kind)?.label ?? ui.kind);
    const y = authorDateYear.value;
    const m = authorDateMonth.value;
    if (y) filters.push(y + " 年" + (m ? " " + m + " 月" : ""));
    return {
      kicker: "CREATOR",
      title: authorName.value,
      // 筛选生效时把“命中 / 全部”都写出来，避免标题写 16 件、网格只画 1 件。
      sub: filters.length
        ? "显示 " + shown + " / " + total + " 件 · " + filters.join(" · ")
        : "按作品日期从新到旧"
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
        <div v-if="view === 'author'" class="ah-facts">
          <span class="ah-fact is-count" :title="'共 ' + authorWorks.length + ' 件作品'">
            <b>{{ authorWorks.length }}</b><span>件作品</span>
          </span>
          <button
            v-if="authorMeta?.douyinId"
            type="button"
            class="ah-fact is-copy"
            :title="'抖音号：' + authorMeta.douyinId + '（点击复制）'"
            @click="copyDouyin"
          >
            <span class="ah-fact-label">抖音号</span>
            <b>{{ authorMeta.douyinId }}</b>
            <Check v-if="copiedDouyin" :size="12" />
            <Copy v-else :size="12" />
          </button>
          <button v-else type="button" class="ah-fact is-empty" title="该作者还没有填写抖音号，点击补充资料" @click="profileOpen = true">
            未填抖音号 <i>去补充 →</i>
          </button>
          <span v-if="authorDateRange" class="ah-fact is-range" title="该作者作品最早的拍摄月份到最新拍摄月份">{{ authorDateRange }}</span>
        </div>
        <p v-if="view === 'author'" class="ah-sub">{{ header.sub }}</p>
        <p v-else>{{ header.sub }}</p>
        <p v-if="view === 'author' && authorMeta?.note" class="ah-bio">
          <span class="ah-note">{{ authorMeta.note }}</span>
        </p>
      </div>
      <div v-if="view === 'author'" class="ah-actions">
        <button v-if="authorMeta?.douyinUrl" class="btn btn-ghost btn-sm" @click="openExternal(authorMeta!.douyinUrl!)">
          <ExternalLink :size="13" />主页
        </button>
        <button v-if="currentAuthor" class="btn btn-ghost btn-sm" :title="currentAuthor.pinned ? '取消作者置顶' : '置顶作者（快捷键 P）'" @click="toggleAuthorPin(currentAuthor)">
          <Star :size="13" />{{ currentAuthor.pinned ? "取消置顶" : "置顶作者" }}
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
      <div v-if="view === 'author'" class="ah-date-filter" aria-label="按作品日期筛选">
        <span class="ah-date-label"><CalendarDays :size="13" />日期筛选</span>
        <select v-model.number="authorDateYear" class="settings-select" title="按年份筛选">
          <option :value="0">全部年份</option>
          <option v-for="y in authorYearOptions" :key="y" :value="Number(y)">{{ y }} 年</option>
        </select>
        <select v-model.number="authorDateMonth" class="settings-select" :disabled="!authorDateYear" title="按月份筛选">
          <option :value="0">{{ authorDateYear ? "全年" : "全部月份" }}</option>
          <option v-for="m in authorMonthOptions" :key="m" :value="m">{{ m }} 月</option>
        </select>
        <button v-if="authorDateYear || authorDateMonth" class="btn btn-ghost btn-sm" @click="clearAuthorDateFilter">清除筛选</button>
      </div>
      <div class="bh-tools">
        <InlineSearch />
        <button class="icon-btn" title="设置" @click="openSettings()"><Settings :size="15" /></button>
        <template v-if="view !== 'author'">
          <Dropdown :items="sortMenuItems" :width="180" @select="(v) => (ui.sort = v as any)">
            <template #trigger>
              <ArrowUpDown :size="14" /><span>{{ sortLabel }}</span>
            </template>
          </Dropdown>
          <button
            class="icon-btn"
            :class="{ 'is-on': ui.sort === ui.defaultSort }"
            :title="ui.sort === ui.defaultSort ? '当前就是默认排序' : '把当前排序设为默认'"
            @click="setDefaultSort(ui.sort); toast('默认排序已设为：' + sortLabel, 'ok')"
          ><Star :size="14" /></button>
        </template>
        <Dropdown :items="COLUMN_ITEMS" :width="150" @select="(v) => setColumns(Number(v))">
          <template #trigger>
            <Columns3 :size="14" /><span>{{ columnLabel }}</span>
          </template>
        </Dropdown>
      </div>
    </header>

    <div v-if="dupCount" class="dup-alert">
      <div class="dup-alert-copy">
        <Copy :size="15" />
        <div>
          <b>发现 {{ dupCount }} 组重复作品</b>
          <span>同一内容在媒体库里有多个副本，所以会显示成多张卡。</span>
        </div>
      </div>
      <button class="btn btn-ghost btn-sm" @click="openManage('dups')">查看并清理</button>
    </div>

    <div v-if="visibleWorks.length" class="browse-grid-wrap">
      <VirtualWorkGrid :items="visibleWorks" :selected-id="selectedId" :columns="gridColumns" @select="onSelect" @play="onPlay" />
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
