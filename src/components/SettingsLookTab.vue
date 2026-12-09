<script setup lang="ts">
import { ref } from "vue";
import { ArrowUpDown, Columns3, Globe2, Palette, Shuffle, Sparkles } from "lucide-vue-next";
import { ACCENTS, COL_MAX, COL_MIN, setColPreset, setColumns, setDefaultSort, toast, ui } from "../lib/store";
import { SORTS } from "../lib/format";
import { pickBrowser } from "../lib/api";

const customColumns = ref("");

function applyCustomColumns(e?: Event) {
  const target = e?.target as HTMLInputElement | undefined;
  const raw = target?.value ?? customColumns.value;
  const n = parseInt(raw, 10);
  if (Number.isFinite(n) && n >= COL_MIN && n <= COL_MAX) setColumns(n);
  customColumns.value = "";
}
function editPreset(index: number, e: Event) {
  setColPreset(index, Number((e.target as HTMLInputElement).value));
}
async function chooseBrowser() {
  try {
    const p = await pickBrowser();
    if (p) { ui.browserPath = p; ui.browserMode = "custom"; }
  } catch (e) {
    toast(e instanceof Error ? e.message : String(e), "error");
  }
}
</script>

<template>
  <section class="settings-block">
    <div class="settings-label"><Palette :size="14" />强调色</div>
    <div class="accent-row">
      <button v-for="a in ACCENTS" :key="a.id" class="accent-chip" :class="{ 'is-on': ui.accent === a.id }" :style="{ '--swatch': a.color }" @click="ui.accent = a.id">
        <i></i><span>{{ a.label }}</span>
      </button>
    </div>
  </section>

  <section class="settings-block">
    <div class="settings-label"><Globe2 :size="14" />默认打开浏览器</div>
    <p class="settings-hint">外链交给系统资源管理器以普通权限转交浏览器，避免提升权限的客户端拉起高权限 Edge 与现有实例冲突。</p>
    <div class="settings-browser">
      <select v-model="ui.browserMode" class="settings-select">
        <option value="system">系统默认浏览器</option>
        <option value="custom">指定浏览器</option>
      </select>
      <template v-if="ui.browserMode === 'custom'">
        <input v-model="ui.browserPath" class="settings-input" placeholder="C:\Program Files\...\chrome.exe" />
        <button class="btn btn-ghost btn-sm" @click="chooseBrowser">选择…</button>
      </template>
    </div>
  </section>

  <section class="settings-block is-split">
    <div>
      <div class="settings-label"><Sparkles :size="14" />动效</div>
      <p class="settings-hint">完整动效保留过渡与悬停反馈；精简动效只保留必要的状态变化。</p>
    </div>
    <div class="seg">
      <button :class="{ 'is-on': ui.motion === 'full' }" @click="ui.motion = 'full'">完整</button>
      <button :class="{ 'is-on': ui.motion === 'reduced' }" @click="ui.motion = 'reduced'">精简</button>
    </div>
  </section>

  <section class="settings-block">
    <div class="settings-label"><Columns3 :size="14" />网格列数</div>
    <div class="settings-hint">自动按窗口宽度决定；固定列数取 2–16。<b>作用于总览、作品库（全部作品 / 板块）、作者主页、单片作者和搜索结果</b>，当前：{{ ui.columns ? ui.columns + ' 列' : '自动' }}。</div>
    <div class="seg is-wide">
      <button :class="{ 'is-on': ui.columns === 0 }" @click="setColumns(0)">自动</button>
      <button v-for="(c, i) in ui.colPresets" :key="i" :class="{ 'is-on': ui.columns === c }" @click="setColumns(c)">{{ c }} 列</button>
    </div>
    <div class="cols-custom">
      <input v-model="customColumns" type="number" :min="COL_MIN" :max="COL_MAX" placeholder="自定义 2–16" title="自定义列数，回车或失焦生效" @keyup.enter="applyCustomColumns($event)" @change="applyCustomColumns($event)" />
      <span class="settings-hint">三组预设：</span>
      <input v-for="(c, i) in ui.colPresets" :key="'preset-' + i" :value="c" type="number" :min="COL_MIN" :max="COL_MAX" :title="'预设 ' + (i + 1) + '（2–16）'" @change="editPreset(i, $event)" />
    </div>
  </section>

  <section class="settings-block is-split">
    <div>
      <div class="settings-label"><ArrowUpDown :size="14" />默认排序</div>
      <p class="settings-hint">每次启动作品列表时使用的排序；页面内切换只对本次运行生效。</p>
    </div>
    <select :value="ui.defaultSort" class="settings-select" @change="setDefaultSort(($event.target as HTMLSelectElement).value as any)">
      <option v-for="s in SORTS" :key="s.id" :value="s.id">{{ s.label }}</option>
    </select>
  </section>

  <section class="settings-block is-split">
    <div>
      <div class="settings-label"><Shuffle :size="14" />总览随机轮换</div>
      <p class="settings-hint">总览页的推荐/今日放映按此间隔换一批；播放返回或切换页面都不会立刻重抽。</p>
    </div>
    <select v-model.number="ui.overviewRotateSec" class="settings-select">
      <option :value="0">不自动切换</option>
      <option :value="30">30 秒</option>
      <option :value="45">45 秒</option>
      <option :value="60">1 分钟</option>
      <option :value="120">2 分钟</option>
      <option :value="300">5 分钟</option>
    </select>
  </section>
</template>
