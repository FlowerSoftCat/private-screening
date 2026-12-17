<script setup lang="ts">
import { computed, ref } from "vue";
import { ArrowDownAZ, ArrowLeft, ExternalLink, Pin, SearchX, Settings, Settings2, UserPen, Users } from "lucide-vue-next";
import Dropdown from "../components/Dropdown.vue";
import InlineSearch from "../components/InlineSearch.vue";
import { setAuthorSort, openSettings } from "../lib/store";
import EmptyState from "../components/EmptyState.vue";
import AuthorProfileModal from "../components/AuthorProfileModal.vue";
import {
  authorName, authorSections as baseSections, authors, coverUrl, filteredAuthors, openAuthor, openManage, openExternal, query, toggleAuthorPin, ui
} from "../lib/store";
import type { AuthorSortKey } from "../lib/preferences";

const scroller = ref<HTMLElement | null>(null);
const letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZ".split("");
const AUTHOR_SORTS: Array<{ id: AuthorSortKey; label: string }> = [
  { id: "name", label: "字母 A–Z" },
  { id: "count", label: "作品数" },
  { id: "recent", label: "最近发布" },
  { id: "earliest", label: "最早发布" }
];
const activeGroup = ref("");
const pinBusy = ref("");
// 作者资料快速补充：在列表里直接打开同一个「编辑作者资料」弹窗。
const profileOpen = ref(false);
const profileName = ref("");
function editAuthor(a: any) { profileName.value = a.name; profileOpen.value = true; }
function jumpAuthor(a: any) { if (a.douyinUrl) openExternal(a.douyinUrl); }
const currentAuthor = computed(() => authors.value.find((a) => a.name === authorName.value) || null);
async function onPin(a: any) {
  if (pinBusy.value) return;
  pinBusy.value = a.id;
  try { await toggleAuthorPin(a); }
  finally { pinBusy.value = ""; }
}
const groupOptions = computed(() => {
  const groups = [...new Set(authors.value.map((a) => a.group).filter(Boolean) as string[])]
    .sort((a, b) => a.localeCompare(b, "zh-Hans-CN"));
  return [
    { label: "全部作者", value: "" },
    { label: "置顶作者", value: "__pinned" },
    ...groups.map((g) => ({ label: g, value: g })),
    { label: "未分类", value: "__none" }
  ];
});
const scopedAuthors = computed(() => {
  const g = activeGroup.value;
  if (!g) return filteredAuthors.value;
  if (g === "__pinned") return filteredAuthors.value.filter((a) => a.pinned);
  if (g === "__none") return filteredAuthors.value.filter((a) => !a.group);
  return filteredAuthors.value.filter((a) => a.group === g);
});
const sortLabel = computed(() => AUTHOR_SORTS.find((s) => s.id === ui.authorSort)?.label || "字母 A–Z");
const groupLabel = computed(() => groupOptions.value.find((x) => x.value === activeGroup.value)?.label || "全部作者");
const flatLabel = computed(() => (activeGroup.value ? groupLabel.value : sortLabel.value));
/** 字母分组只在「字母 A–Z」排序且未选择分类时成立；其余排序统一平铺。 */
const useSections = computed(() => ui.authorSort === "name" && !activeGroup.value);
const sections = computed<any[]>(() => {
  if (useSections.value) return baseSections.value;
  return [{ key: "flat", label: flatLabel.value, authors: scopedAuthors.value }];
});
function jump(key: string) {
  const el = document.getElementById("author-sec-" + key);
  if (!el || !scroller.value) return;
  scroller.value.scrollTo({ top: el.offsetTop - 24, behavior: "smooth" });
}
</script>

<template>
  <div class="authors">
    <header class="authors-head">
      <div>
        <div class="bh-kicker">PEOPLE</div>
        <h1>作者</h1>
        <p>{{ scopedAuthors.length }} 位作者 · {{ activeGroup ? groupLabel : "全部作者（含单片）" }} · 单片作品仍可在左侧「单片」查看</p>
      </div>
      <div class="authors-tools">
        <button v-if="activeGroup" class="icon-btn author-back" title="返回全部分类" @click="activeGroup = ''"><ArrowLeft :size="16" /></button>
        <InlineSearch />
        <Dropdown :items="groupOptions" :width="180" @select="(v) => (activeGroup = String(v))">
          <template #trigger><Users :size="14" /><span>{{ groupLabel }}</span></template>
        </Dropdown>
        <button class="author-manage" title="管理作者分类与资料" @click="openManage('authors')"><Settings2 :size="14" />管理作者</button>
        <button class="icon-btn" title="设置" @click="openSettings()"><Settings :size="15" /></button>
        <Dropdown
          :items="AUTHOR_SORTS.map((s) => ({ label: s.label, value: s.id }))"
          :width="160"
          @select="(v) => setAuthorSort(v as AuthorSortKey)"
        >
          <template #trigger><ArrowUpDown :size="14" /><span>{{ sortLabel }}</span></template>
        </Dropdown>
      </div>
    </header>

    <div ref="scroller" class="authors-scroll" data-scroll-root>
      <div v-if="scopedAuthors.length" class="authors-body">
        <section v-for="sec in sections" :id="'author-sec-' + sec.key" :key="sec.key" class="author-sec">
          <div class="author-sec-head">
            <span class="author-letter">{{ sec.label }}</span>
            <span class="author-sec-line"></span>
            <span class="author-sec-count">{{ sec.authors.length }} 位</span>
          </div>
          <div class="author-grid">
            <div
              v-for="a in sec.authors"
              :key="a.id"
              class="author-card"
              role="button"
              tabindex="0"
              @click="openAuthor(a.name)"
              @keydown.enter.prevent="openAuthor(a.name)"
              @keydown.space.prevent="openAuthor(a.name)"
            >
              <div class="ac-cover">
                <img :src="coverUrl({ coverRel: a.coverRel, rel: a.coverRel } as any)" :alt="a.name" loading="lazy" />
                <div class="ac-shade"></div>
                <span v-if="a.pinned" class="ac-pin" title="作者已置顶"><Pin :size="11" /></span>
                <button
                  type="button"
                  class="ac-quick-pin"
                  :class="{ 'is-on': a.pinned }"
                  :title="a.pinned ? '取消作者置顶' : '置顶作者'"
                  :aria-label="a.pinned ? '取消作者置顶' : '置顶作者'"
                  @click.stop="onPin(a)"
                  @keydown.stop
                ><Pin :size="12" /></button>
                <span class="ac-count">{{ a.count }} 件</span>
              </div>
              <div class="ac-body">
                <span class="ac-avatar">{{ a.name.slice(0, 1) }}</span>
                <div><b>{{ a.name }}</b><small>最近 {{ a.latestDate ? a.latestDate.slice(5).replace("-", "/") : "—" }}</small></div>
              </div>
              <!-- 资料提示放在封面下方，不盖住封面图 -->
              <div class="ac-info" @click.stop @keydown.stop>
                <button v-if="a.douyinUrl" type="button" class="ac-pill is-link" :title="'打开作者主页：' + a.douyinUrl" @click.stop="jumpAuthor(a)">
                  <ExternalLink :size="10" />主页直达
                </button>
                <span v-if="a.douyinId" class="ac-pill is-ok ac-id" :title="'抖音号：' + a.douyinId">抖音号 {{ a.douyinId }}</span>
                <button v-if="!a.douyinUrl || !a.douyinId" type="button" class="ac-pill is-missing" :title="!a.douyinUrl && !a.douyinId ? '还没有主页链接和抖音号，点此补充' : '还有资料没填，点此补充'" @click.stop="editAuthor(a)">
                  <UserPen :size="10" />{{ (!a.douyinUrl && !a.douyinId) ? '资料待补充' : '补充资料' }}
                </button>
              </div>
            </div>
          </div>
        </section>
      </div>
      <EmptyState
        v-else
        :title="query ? '没有匹配的作者' : '还没有作者'"
        :hint="query ? '清除搜索，或改用更短的关键词。' : '导入作品后，作者会自动出现在这里。'"
      >
        <button v-if="query" class="btn btn-soft" @click="query = ''"><SearchX :size="15" />清除搜索</button>
      </EmptyState>
    </div>

    <AuthorProfileModal :open="profileOpen" :name="profileName" @close="profileOpen = false" @renamed="(n: string) => profileName = n" />

    <nav v-if="useSections && scopedAuthors.length" class="author-rail">
      <button title="置顶作者" @click="jump('★')">★</button>
      <button v-for="l in letters" :key="l" @click="jump(l)">{{ l }}</button>
      <button title="其他" @click="jump('#')">#</button>
    </nav>
  </div>
</template>
