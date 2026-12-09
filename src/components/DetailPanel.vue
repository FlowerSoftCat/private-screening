<script setup lang="ts">
import { computed } from "vue";
import {
  CalendarClock, CalendarDays, ChevronRight, Copy, FolderOpen, HardDrive, Layers,
  Play, Sparkles, UserRound, X
} from "lucide-vue-next";
import {
  closeDetail, coverUrl, detailList, detailOpen, historyEntries, openAuthor, openWorkManage, play,
  revealPath, selectedWork, shelfMap, toast, visibleWorks, works
} from "../lib/store";
import { clockTime, formatBytes, formatDate, kindMeta, relativeDate } from "../lib/format";

const work = computed(() => selectedWork.value);
const historyEntry = computed(() => (work.value ? historyEntries.value.find((h) => h.workId === work.value!.id) : undefined));
const meta = computed(() => (work.value ? kindMeta(work.value.kind) : null));
const shelfNames = computed(() => (work.value ? work.value.shelves.map((id) => shelfMap.value.get(id) || id) : []));
const folderPath = computed(() => {
  const rel = work.value?.rel || "";
  const parts = rel.split(/[\\/]/).filter(Boolean);
  parts.pop();
  return parts.join(" / ") || "作品库根目录";
});

function playNow() {
  if (!work.value) return;
  const list = detailList.value.length ? detailList.value : visibleWorks.value.length ? visibleWorks.value : works.value;
  play(work.value, list);
}
async function copyPath() {
  if (!work.value) return;
  try {
    await navigator.clipboard.writeText(work.value.rel);
    toast("路径已复制", "ok");
  } catch {
    toast("复制失败", "error");
  }
}
async function reveal() {
  if (!work.value) return;
  try {
    await revealPath(work.value.rel);
  } catch (e) {
    toast(e instanceof Error ? e.message : String(e), "error");
  }
}
</script>

<template>
  <Transition name="fade">
    <div v-if="detailOpen && work" class="detail-scrim" @click="closeDetail"></div>
  </Transition>
  <Transition name="slide">
    <aside v-if="detailOpen && work" class="detail" @click.stop>
      <header class="detail-head">
        <div class="detail-eyebrow"><Sparkles :size="12" />WORK DETAIL</div>
        <button class="icon-btn" title="关闭 (Esc)" @click="closeDetail"><X :size="16" /></button>
      </header>
      <div class="detail-scroll" data-scroll-root>
        <div class="detail-cover" @click="playNow">
          <img :src="coverUrl(work)" :alt="work.title" />
          <div class="detail-cover-shade"></div>
          <button class="detail-play"><Play :size="20" fill="currentColor" />播放</button>
          <span class="detail-kind">{{ meta?.label }}</span>
        </div>
        <h2 class="detail-title">{{ work.title || "未命名作品" }}</h2>
        <button class="detail-author" @click="openAuthor(work.authorName)">
          <span class="detail-avatar">{{ work.authorName.slice(0, 1) }}</span>
          <span>{{ work.authorName }}</span>
          <ChevronRight :size="14" />
        </button>

        <div class="detail-facts">
          <div class="fact"><CalendarDays :size="14" /><span>拍摄日期</span><b>{{ formatDate(work.date) }}</b></div>
          <div class="fact"><HardDrive :size="14" /><span>占用空间</span><b>{{ formatBytes(work.size) }}</b></div>
          <div class="fact"><Layers :size="14" /><span>文件数量</span><b>{{ work.fileCount }}</b></div>
          <div class="fact"><CalendarClock :size="14" /><span>入库时间</span><b>{{ work.added ? relativeDate(new Date(work.added).toISOString().slice(0, 10)) : "未记录" }}</b></div>
        </div>

        <div class="detail-block">
          <div class="detail-label">所在目录</div>
          <button class="detail-path" :title="'在资源管理器中打开：' + (work.rel || '')" @click="reveal">
            <FolderOpen :size="13" />
            <span>{{ folderPath }}</span>
          </button>
        </div>

        <div v-if="shelfNames.length" class="detail-block">
          <div class="detail-label">所属板块</div>
          <div class="detail-chips">
            <span v-for="name in shelfNames" :key="name" class="chip">{{ name }}</span>
          </div>
        </div>

        <div v-if="work.caption" class="detail-block">
          <div class="detail-label">文案</div>
          <p class="detail-caption">{{ work.caption }}</p>
        </div>

        <div class="detail-block">
          <div class="detail-label">文件</div>
          <div class="detail-files">
            <div v-for="(f, i) in work.files.slice(0, 7)" :key="i" class="detail-file">
              <span class="file-idx">{{ String(i + 1).padStart(2, "0") }}</span>
              <span class="file-name">{{ f.name }}</span>
              <span class="file-size">{{ formatBytes(f.size) }}</span>
            </div>
            <div v-if="work.files.length > 7" class="detail-more">还有 {{ work.files.length - 7 }} 个文件</div>
          </div>
        </div>

        <div v-if="historyEntry" class="detail-history">
          <div class="dq-top">
            <CalendarClock :size="15" />
            <b>上次播放</b>
            <span>{{ clockTime(historyEntry.at) }}</span>
          </div>
        </div>
      </div>

      <footer class="detail-foot">
        <button class="btn btn-primary" @click="playNow"><Play :size="15" fill="currentColor" />立即播放</button>
        <button class="btn btn-ghost" @click="openAuthor(work.authorName)"><UserRound :size="15" />作者</button>
        <button class="btn btn-ghost" @click="openWorkManage(work)"><Layers :size="15" />管理</button>
        <button class="btn btn-ghost btn-sq" title="在文件夹中显示" @click="reveal"><FolderOpen :size="16" /></button>
        <button class="btn btn-ghost btn-sq" title="复制相对路径" @click="copyPath"><Copy :size="15" /></button>
      </footer>
    </aside>
  </Transition>
</template>
