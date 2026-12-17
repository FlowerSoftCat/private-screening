<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  ArrowUpRight, CalendarDays, ChevronRight, HardDrive, Images, Layers, Play, RefreshCw, Shuffle, Sparkles, Users
} from "lucide-vue-next";
import {
  bumpOverview, coverUrl, libraryGeneratedAt, multiAuthors, openBoard, openAuthor, pickOverview,
  play, refreshLibrary, shelves, stats, todayExplainer, todayLabel, todayWorks, ui, works
} from "../lib/store";
import { formatBytes, formatDate, kindMeta, relativeDate } from "../lib/format";

const activeShelf = ref("all");
const activeShelfName = computed(() =>
  activeShelf.value === "all" ? "" : (shelves.value.find((s) => s.id === activeShelf.value)?.name ?? "")
);
const boardWorks = computed(() =>
  activeShelf.value === "all" ? works.value : works.value.filter((w) => w.shelves.includes(activeShelf.value))
);
const featured = computed(() => pickOverview(boardWorks.value, 1)[0]);
/** 首屏「最近」：一件主推 + 6 条列表；用完整元信息替代一排同尺寸方块。 */
const recent = computed(() =>
  boardWorks.value
    .slice()
    .sort((a, b) => (b.date || "").localeCompare(a.date || "") || (b.time || "").localeCompare(a.time || ""))
    .slice(0, 7)
);
const today = computed(() => pickOverview(todayWorks.value, 5));
// 「换一批」按钮手动推进总览批次，与时间轮换互不干扰。
function shuffleOverview() { bumpOverview(); }
const todayYears = computed(() => {
  const map = new Map<string, number>();
  for (const w of todayWorks.value) {
    const y = (w.date || "").slice(0, 4);
    if (y) map.set(y, (map.get(y) || 0) + 1);
  }
  return [...map.entries()].sort((a, b) => b[0].localeCompare(a[0])).slice(0, 6).map(([year, count]) => ({ year, count }));
});
const topAuthors = computed(() => multiAuthors.value.slice().sort((a, b) => b.count - a.count).slice(0, 6));
/** 首页顶部文案可自定义；留空时使用中性的默认标题/说明，不再用固定文案。 */
const heroTitle = computed(() => ui.heroTitle.trim() || "本地作品库");
const heroIntro = computed(() => ui.heroIntro.trim() || `${stats.value?.works ?? 0} 件作品按日期排列；本地目录直读，不上传。`);

const rotateSeed = ref(Date.now() >>> 0);
const rotateList = computed(() => {
  const seed = rotateSeed.value;
  const hash = (id: string) => {
    let h = (2166136261 ^ seed) >>> 0;
    for (let i = 0; i < id.length; i++) { h ^= id.charCodeAt(i); h = Math.imul(h, 16777619) >>> 0; }
    return h >>> 0;
  };
  return boardWorks.value.slice().sort((a, b) => hash(a.id) - hash(b.id)).slice(0, 8);
});
function playRandom() {
  const list = works.value;
  if (list.length) play(list[Math.floor(Math.random() * list.length)], list);
}
function playFrom(w: any, list: any[]) {
  play(w, list);
}
function kindLabel(w: any) {
  return kindMeta(w.kind).label;
}

/* 随机批次按「设定间隔」轮换：进入总览不再重抽，播放返回也保持原状态。
 * 计时器只负责到点换一批，组件卸载（切去别的模块）不影响已有批次。 */
let rotateTimer: number | undefined;
function applyRotation() {
  if (rotateTimer) window.clearInterval(rotateTimer);
  rotateTimer = undefined;
  const sec = Number(ui.overviewRotateSec) || 0;
  if (sec <= 0) return;
  rotateTimer = window.setInterval(() => bumpOverview(), sec * 1000);
}
onMounted(applyRotation);
watch(() => ui.overviewRotateSec, applyRotation);
onBeforeUnmount(() => {
  if (rotateTimer) window.clearInterval(rotateTimer);
});
</script>

<template>
  <div class="home" data-scroll-root>
    <!-- 紧凑首屏：文案 + 今日一帧，高度固定但不再占满一屏 -->
    <section v-if="ui.heroEnabled !== false" class="home-hero">
      <div class="hh-copy">
        <div class="hh-eyebrow">LOCAL LIBRARY · {{ libraryGeneratedAt ? "已索引" : "就绪" }}</div>
        <h1>{{ heroTitle }}</h1>
        <p>{{ heroIntro }}</p>
        <div class="hh-actions">
          <button class="btn btn-primary" @click="openBoard('all')"><Images :size="15" />浏览全部作品</button>
          <button class="btn btn-soft" @click="playRandom"><Shuffle :size="15" />随机播放</button>
        </div>
      </div>
      <button v-if="featured" class="hh-feature" @click="play(featured, boardWorks)">
        <img :src="coverUrl(featured)" :alt="featured.title" />
        <span class="hhf-shade"></span>
        <span class="hhf-badge">{{ kindLabel(featured) }}</span>
        <span class="hhf-meta"><b>{{ featured.title }}</b><small>{{ featured.authorName }} · {{ formatDate(featured.date) }}</small></span>
        <span class="hhf-play"><Play :size="15" fill="currentColor" /></span>
      </button>
    </section>

    <section class="home-stats">
      <span><Images :size="14" /><b>{{ stats?.works ?? 0 }}</b> 件作品</span>
      <span><Users :size="14" /><b>{{ stats?.authors ?? 0 }}</b> 位作者</span>
      <span><Layers :size="14" /><b>{{ stats?.shelves ?? 0 }}</b> 个板块</span>
      <span><HardDrive :size="14" /><b>{{ formatBytes(stats?.totalBytes ?? 0) }}</b> 媒体占用</span>
    </section>

    <section class="board-strip" aria-label="板块切换">
      <button class="board-chip" :class="{ 'is-on': activeShelf === 'all' }" @click="activeShelf = 'all'">
        全部<span>{{ stats?.works ?? 0 }}</span>
      </button>
      <button
        v-for="s in shelves"
        :key="s.id"
        class="board-chip"
        :class="{ 'is-on': activeShelf === s.id }"
        @click="activeShelf = s.id"
      >
        <i class="board-dot" :style="{ background: s.color || 'var(--accent)' }"></i>{{ s.name }}<span>{{ s.count }}</span>
      </button>
    </section>

    <div class="home-grid">
      <section class="home-main">
        <!-- 最近作品：一件主推 + 信息完整的紧凑列表 -->
        <div class="home-sec-head">
          <div><span class="sec-kicker">{{ activeShelf === "all" ? "RECENT" : "SHELF" }}</span><h2>{{ activeShelf === "all" ? "最近作品" : activeShelfName }}</h2></div>
          <div class="home-head-tools">
            <button class="link-btn" title="重新载入作品库" @click="refreshLibrary()"><RefreshCw :size="13" />刷新</button>
            <button class="link-btn" @click="openBoard(activeShelf)">查看全部<ChevronRight :size="14" /></button>
          </div>
        </div>

        <div v-if="recent.length" class="recent-panel">
          <button class="recent-lead" @click="playFrom(recent[0], recent)">
            <img :src="coverUrl(recent[0])" :alt="recent[0].title" loading="lazy" />
            <span class="rl-shade"></span>
            <span class="rl-badge">{{ kindLabel(recent[0]) }}</span>
            <span class="rl-body">
              <b>{{ recent[0].title }}</b>
              <small>{{ recent[0].authorName }} · {{ formatDate(recent[0].date) }}</small>
            </span>
            <span class="rl-play"><Play :size="15" fill="currentColor" /></span>
          </button>

          <div class="recent-list">
            <button v-for="w in recent.slice(1)" :key="w.id" class="rl-item" @click="playFrom(w, recent)">
              <span class="rl-thumb">
                <img :src="coverUrl(w)" :alt="w.title" loading="lazy" />
                <span class="rl-hover"><Play :size="12" fill="currentColor" /></span>
              </span>
              <span class="rl-meta">
                <b>{{ w.title }}</b>
                <small>{{ w.authorName }} · {{ formatDate(w.date) }}</small>
                <small class="rl-sub">{{ w.fileCount }} 个文件 · {{ formatBytes(w.size) }}</small>
              </span>
              <span class="rl-kind">{{ kindLabel(w) }}</span>
            </button>
          </div>
        </div>

        <!-- 今日放映：一张主舞台 + 年份索引 + 侧列，替代四宫格 -->
        <section class="home-today">
          <div class="today-head">
            <div class="today-date">
              <span>ON THIS DAY</span>
              <b>{{ todayLabel }}</b>
            </div>
            <div class="today-copy">
              <h3>今日放映</h3>
              <p>{{ todayExplainer }}</p>
            </div>
            <div class="today-actions">
              <button class="today-ghost" title="换一批" @click="shuffleOverview()"><Shuffle :size="13" />换一批</button>
              <button class="today-ghost" @click="openBoard('all')">全部作品<ChevronRight :size="13" /></button>
            </div>
          </div>

          <div v-if="today.length" class="today-stage">
            <button class="ts-main" @click="playFrom(today[0], today)">
              <img :src="coverUrl(today[0])" :alt="today[0].title" loading="lazy" />
              <span class="ts-shade"></span>
              <span class="ts-year">{{ (today[0].date || "").slice(0, 4) || "—" }}</span>
              <span class="ts-meta">
                <b>{{ today[0].title }}</b>
                <small>{{ today[0].authorName }} · {{ formatDate(today[0].date) }} · {{ kindLabel(today[0]) }}</small>
              </span>
              <span class="ts-play"><Play :size="17" fill="currentColor" /></span>
            </button>

            <div class="ts-side">
              <button v-for="w in today.slice(1)" :key="w.id" class="ts-item" @click="playFrom(w, today)">
                <span class="tsi-year">{{ (w.date || "").slice(0, 4) }}</span>
                <img :src="coverUrl(w)" :alt="w.title" loading="lazy" />
                <span class="tsi-meta">
                  <b>{{ w.title }}</b>
                  <small>{{ w.authorName }} · {{ formatDate(w.date).slice(5) }}</small>
                </span>
                <Play :size="12" class="tsi-play" />
              </button>
            </div>
          </div>

          <div v-if="todayYears.length" class="today-years">
            <span class="ty-label"><CalendarDays :size="12" />往年同日</span>
            <button v-for="y in todayYears" :key="y.year" class="ty-chip" @click="openBoard('all')">
              {{ y.year }}<i>{{ y.count }}</i>
            </button>
            <span class="ty-note"><Sparkles :size="12" />每年这一天拍下的作品会出现在这里</span>
          </div>
        </section>
      </section>

      <aside class="home-side">
        <section class="side-card">
          <div class="sc-head"><span><Users :size="14" />高产作者</span><button class="link-btn is-sm" @click="openAuthor(topAuthors[0]?.name)">全部</button></div>
          <div class="author-mini">
            <button v-for="a in topAuthors" :key="a.id" class="am-item" @click="openAuthor(a.name)">
              <span class="am-avatar">{{ a.name.slice(0, 1) }}</span>
              <span class="am-meta"><b>{{ a.name }}</b><small>{{ a.count }} 件 · 最近 {{ relativeDate(a.latestDate) }}</small></span>
              <ChevronRight :size="13" />
            </button>
          </div>
        </section>
        <section class="side-card mini-shelves">
          <div class="sc-head"><span><Layers :size="14" />板块</span><span class="sc-count">{{ shelves.length }}</span></div>
          <button v-for="s in shelves" :key="s.id" class="mini-shelf" @click="activeShelf = s.id">
            <i :style="{ background: s.color || 'var(--accent)' }"></i><span>{{ s.name }}</span><b>{{ s.count }}</b>
            <ArrowUpRight :size="12" />
          </button>
        </section>
      </aside>
    </div>
  </div>
</template>

<style scoped>
.home { height: 100%; overflow: auto; padding: 20px 32px 40px; }
.home-hero { display: grid; grid-template-columns: minmax(0, 1fr) 340px; gap: 26px; align-items: stretch; height: 240px; }
.hh-copy { display: flex; flex-direction: column; justify-content: center; min-width: 0; }
.hh-eyebrow { font-family: var(--mono); font-size: 8.5px; letter-spacing: 0.2em; color: var(--accent); }
.hh-copy h1 { margin-top: 8px; font-family: var(--serif); font-size: clamp(28px, 3.2vw, 44px); line-height: 1.12; font-weight: 600; }
.hh-copy h1 em { font-style: normal; color: var(--accent); }
.hh-copy p { margin-top: 10px; max-width: 46ch; font-size: 11px; line-height: 1.8; color: var(--muted); }
.hh-actions { display: flex; gap: 8px; margin-top: 16px; }
.hh-feature { position: relative; border-radius: 12px; overflow: hidden; background: #1b1612; text-align: left; }
.hh-feature img { width: 100%; height: 100%; object-fit: cover; transition: transform 0.5s var(--ease); }
.hh-feature:hover img { transform: scale(1.03); }
.hhf-shade { position: absolute; inset: 0; background: linear-gradient(0deg, rgba(12, 9, 6, 0.85), transparent 62%); }
.hhf-badge { position: absolute; top: 12px; left: 12px; padding: 3px 7px; border-radius: 99px; background: rgba(18, 14, 10, 0.55); color: #f5efe4; font-size: 8.5px; letter-spacing: 0.08em; }
.hhf-meta { position: absolute; left: 14px; right: 14px; bottom: 12px; display: flex; flex-direction: column; color: #fff; }
.hhf-meta b { font-size: 12px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.hhf-meta small { font-size: 9px; opacity: 0.7; }
.hhf-play { position: absolute; top: 12px; right: 12px; width: 34px; height: 34px; display: grid; place-items: center; border-radius: 50%; background: rgba(255, 255, 255, 0.9); color: #17130f; }
.home-stats { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 16px; }
.home-stats span { display: inline-flex; align-items: center; gap: 6px; height: 30px; padding: 0 12px; border: 1px solid var(--line-soft); border-radius: 99px; background: var(--surface); font-size: 10px; color: var(--muted); }
.home-stats b { font-family: var(--mono); font-size: 11px; color: var(--ink); }
.home-stats svg { color: var(--accent); }
.home-grid { display: grid; grid-template-columns: minmax(0, 1fr) 300px; gap: 26px; margin-top: 18px; align-items: start; }
.home-sec-head { display: flex; align-items: flex-end; justify-content: space-between; gap: 12px; margin-bottom: 12px; }
.home-sec-head h2 { margin-top: 2px; font-family: var(--serif); font-size: 28px; font-weight: 600; }
.home-head-tools { display: flex; align-items: center; gap: 10px; }

/* 最近作品：主推 + 列表 */
.recent-panel { display: grid; grid-template-columns: 300px minmax(0, 1fr); gap: 14px; align-items: stretch; }
.recent-lead { position: relative; border-radius: 13px; overflow: hidden; background: #1b1612; text-align: left; min-height: 296px; }
.recent-lead img { width: 100%; height: 100%; object-fit: cover; transition: transform 0.5s var(--ease); }
.recent-lead:hover img { transform: scale(1.03); }
.rl-shade { position: absolute; inset: 0; background: linear-gradient(0deg, rgba(12, 9, 6, 0.88), rgba(12, 9, 6, 0) 62%); }
.rl-badge { position: absolute; top: 12px; left: 12px; padding: 3px 7px; border-radius: 99px; background: rgba(18, 14, 10, 0.5); color: #f5efe4; font-size: 8.5px; }
.rl-body { position: absolute; left: 14px; right: 14px; bottom: 14px; display: flex; flex-direction: column; color: #fff; }
.rl-body b { font-family: var(--serif); font-size: 17px; font-weight: 600; line-height: 1.32; max-height: 2.6em; overflow: hidden; }
.rl-body small { margin-top: 3px; font-size: 9.5px; opacity: 0.7; }
.rl-play { position: absolute; top: 12px; right: 12px; width: 32px; height: 32px; display: grid; place-items: center; border-radius: 50%; background: rgba(255, 255, 255, 0.9); color: #17130f; }
.recent-list { display: flex; flex-direction: column; gap: 6px; }
.rl-item { display: flex; align-items: center; gap: 11px; padding: 7px 9px; border: 1px solid transparent; border-radius: 10px; text-align: left; transition: background 0.18s, border-color 0.18s; }
.rl-item:hover { background: var(--surface); border-color: var(--line-soft); }
.rl-thumb { position: relative; width: 62px; height: 78px; flex-shrink: 0; border-radius: 7px; overflow: hidden; background: var(--surface-3); }
.rl-thumb img { width: 100%; height: 100%; object-fit: cover; }
.rl-hover { position: absolute; inset: 0; display: grid; place-items: center; color: #fff; background: rgba(18, 14, 10, 0.4); opacity: 0; transition: opacity 0.18s; }
.rl-thumb:hover .rl-hover { opacity: 1; }
.rl-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
.rl-meta b { font-size: 11.5px; font-weight: 600; line-height: 1.35; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.rl-meta small { font-size: 9.5px; color: var(--muted); }
.rl-meta .rl-sub { font-family: var(--mono); font-size: 8.5px; color: rgba(120, 110, 100, 0.75); }
.rl-kind { flex-shrink: 0; padding: 2px 6px; border-radius: 5px; background: var(--surface-2); font-size: 8.5px; color: var(--ink-3); }

/* 今日放映 */
.home-today { margin-top: 24px; padding: 18px 20px 16px; border-radius: 14px; background: #17130f; color: #f5efe4; }
.today-head { display: flex; align-items: center; gap: 18px; }
.today-date { display: flex; flex-direction: column; }
.today-date span { font-family: var(--mono); font-size: 8px; letter-spacing: 0.18em; color: rgba(245, 239, 228, 0.45); }
.today-date b { font-family: var(--serif); font-size: 22px; }
.today-copy h3 { font-family: var(--serif); font-size: 17px; font-weight: 600; }
.today-copy p { margin-top: 2px; font-size: 10px; color: rgba(245, 239, 228, 0.55); }
.today-actions { margin-left: auto; display: flex; gap: 6px; }
.today-ghost { display: inline-flex; align-items: center; gap: 5px; height: 27px; padding: 0 10px; border: 1px solid rgba(245, 239, 228, 0.16); border-radius: 99px; font-size: 10px; color: rgba(245, 239, 228, 0.72); }
.today-ghost:hover { border-color: rgba(245, 239, 228, 0.4); color: #fff; }
.today-stage { display: grid; grid-template-columns: minmax(0, 1.35fr) minmax(0, 1fr); gap: 12px; margin-top: 14px; }
.ts-main { position: relative; border-radius: 11px; overflow: hidden; aspect-ratio: 16 / 9; background: #0f0c09; text-align: left; }
.ts-main img { width: 100%; height: 100%; object-fit: cover; opacity: 0.92; transition: transform 0.5s var(--ease); }
.ts-main:hover img { transform: scale(1.03); }
.ts-shade { position: absolute; inset: 0; background: linear-gradient(0deg, rgba(8, 6, 4, 0.9), rgba(8, 6, 4, 0) 66%); }
.ts-year { position: absolute; top: 10px; left: 12px; font-family: var(--serif); font-size: 20px; color: rgba(245, 239, 228, 0.9); }
.ts-meta { position: absolute; left: 14px; right: 60px; bottom: 12px; display: flex; flex-direction: column; }
.ts-meta b { font-size: 13px; font-weight: 600; line-height: 1.35; max-height: 2.7em; overflow: hidden; }
.ts-meta small { margin-top: 3px; font-size: 9.5px; color: rgba(245, 239, 228, 0.62); }
.ts-play { position: absolute; right: 12px; bottom: 12px; width: 36px; height: 36px; display: grid; place-items: center; border-radius: 50%; background: #f5efe4; color: #17130f; }
.ts-side { display: flex; flex-direction: column; gap: 6px; }
.ts-item { display: flex; align-items: center; gap: 9px; padding: 6px; border-radius: 9px; text-align: left; transition: background 0.18s; }
.ts-item:hover { background: rgba(245, 239, 228, 0.07); }
.tsi-year { width: 30px; flex-shrink: 0; font-family: var(--mono); font-size: 9px; color: rgba(245, 239, 228, 0.45); }
.ts-item img { width: 46px; height: 58px; border-radius: 6px; object-fit: cover; flex-shrink: 0; background: #241d17; }
.tsi-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
.tsi-meta b { font-size: 10.5px; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.tsi-meta small { font-size: 8.5px; color: rgba(245, 239, 228, 0.5); }
.tsi-play { color: rgba(245, 239, 228, 0.35); flex-shrink: 0; }
.today-years { display: flex; align-items: center; flex-wrap: wrap; gap: 7px; margin-top: 12px; padding-top: 11px; border-top: 1px solid rgba(245, 239, 228, 0.1); }
.ty-label { display: inline-flex; align-items: center; gap: 5px; font-family: var(--mono); font-size: 8px; letter-spacing: 0.16em; color: rgba(245, 239, 228, 0.45); }
.ty-chip { display: inline-flex; align-items: center; gap: 5px; height: 23px; padding: 0 9px; border: 1px solid rgba(245, 239, 228, 0.14); border-radius: 99px; font-size: 9.5px; color: rgba(245, 239, 228, 0.7); }
.ty-chip i { font-family: var(--mono); font-style: normal; font-size: 8px; color: rgba(245, 239, 228, 0.4); }
.ty-chip:hover { border-color: rgba(245, 239, 228, 0.4); color: #fff; }
.ty-note { margin-left: auto; display: inline-flex; align-items: center; gap: 5px; font-size: 8.5px; color: rgba(245, 239, 228, 0.35); }
.home-side { display: flex; flex-direction: column; gap: 12px; }
.sc-count { font-family: var(--mono); font-size: 9px; color: var(--muted); }
.mini-shelf { width: 100%; display: flex; align-items: center; gap: 8px; height: 30px; font-size: 10px; color: var(--ink-2); }
.mini-shelf i { width: 6px; height: 6px; border-radius: 50%; flex-shrink: 0; }
.mini-shelf span { min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.mini-shelf b { margin-left: auto; font-family: var(--mono); font-size: 9px; color: var(--muted); }
.mini-shelf svg { color: var(--muted); opacity: 0.5; }
.mini-shelf:hover span { color: var(--accent); }
@media (max-width: 1180px) {
  .home-hero { grid-template-columns: 1fr; height: auto; }
  .hh-feature { display: none; }
  .home-grid { grid-template-columns: 1fr; }
  .home-side { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .recent-panel { grid-template-columns: 1fr; }
  .recent-lead { min-height: 220px; }
  .today-stage { grid-template-columns: 1fr; }
}
@media (max-width: 820px) {
  .home { padding: 16px 18px 32px; }
  .ty-note { display: none; }
}
</style>
