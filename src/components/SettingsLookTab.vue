<script setup lang="ts">
import { inject, ref } from "vue";
import { ArrowUpDown, Columns3, Eye, Globe2, Monitor, Palette, Shuffle, Sparkles, Type } from "lucide-vue-next";
import { ACCENTS, COL_MAX, COL_MIN, setColPreset, setColumns, setDefaultSort, toast } from "../lib/store";
import { SETTINGS_DRAFT_KEY } from "../lib/preferences";
import { SORTS } from "../lib/format";

const ui = inject(SETTINGS_DRAFT_KEY)!;
const customColumns = ref("");

function applyCustomColumns(e?: Event) {
  const target = e?.target as HTMLInputElement | undefined;
  const raw = target?.value ?? customColumns.value;
  const n = parseInt(raw, 10);
  if (Number.isFinite(n) && n >= COL_MIN && n <= COL_MAX) setColumns(n, ui);
  customColumns.value = "";
}
function editPreset(index: number, e: Event) {
  setColPreset(index, Number((e.target as HTMLInputElement).value), ui);
}
</script>

<template>
  <section class="settings-block hero-copy-block">
    <div class="hero-copy-head">
      <div>
        <div class="settings-label"><Type :size="14" />总览页顶部文案</div>
        <p class="settings-hint">留空即使用默认值。点底部「应用」可即时预览，点「保存」才会持久生效。</p>
      </div>
      <button class="btn btn-ghost btn-sm hero-copy-reset" @click="ui.heroTitle = ''; ui.heroIntro = ''">恢复默认</button>
    </div>
    <div class="hero-copy-grid">
      <label class="hero-field">
        <span class="hero-field-label">标题 <i>{{ ui.heroTitle.length }}/40</i></span>
        <input v-model="ui.heroTitle" class="hero-input" maxlength="40" placeholder="默认：本地作品库" />
      </label>
      <label class="hero-field">
        <span class="hero-field-label">说明文字 <i>{{ ui.heroIntro.length }}/160</i></span>
        <textarea v-model="ui.heroIntro" class="hero-input hero-textarea" rows="2" maxlength="160" placeholder="留空：按作品数量自动生成"></textarea>
      </label>
    </div>
  </section>

  <section class="settings-block is-toggle">
    <div>
      <div class="settings-label"><Eye :size="14" />显示总览顶部横幅</div>
      <p class="settings-hint">关闭后总览页从数据统计与作品列表开始，不显示大标题横幅；下方其它区域不受影响。</p>
    </div>
    <button class="switch" :class="{ 'is-on': ui.heroEnabled !== false }" :aria-pressed="ui.heroEnabled !== false" @click="ui.heroEnabled = ui.heroEnabled === false"><span></span></button>
  </section>

  <section class="settings-block">
    <div class="settings-label"><Palette :size="14" />强调色</div>
    <div class="accent-row">
      <button v-for="a in ACCENTS" :key="a.id" class="accent-chip" :class="{ 'is-on': ui.accent === a.id }" :style="{ '--swatch': a.color }" @click="ui.accent = a.id">
        <i></i><span>{{ a.label }}</span>
      </button>
    </div>
  </section>

  <section class="settings-block is-toggle">
    <div>
      <div class="settings-label"><Monitor :size="14" />启动时最大化</div>
      <p class="settings-hint">每次启动 Private Screening 后自动把窗口铺满桌面，保留底部任务栏；不是隐藏任务栏的 F11 全屏。只影响下次启动。</p>
    </div>
    <button
      class="switch"
      :class="{ 'is-on': ui.maximizeOnStart }"
      :aria-pressed="ui.maximizeOnStart"
      :title="ui.maximizeOnStart ? '已开启：下次启动自动最大化（保留任务栏）' : '已关闭：下次启动保持普通窗口'"
      @click="ui.maximizeOnStart = !ui.maximizeOnStart"
    ><span></span></button>
  </section>

  <section class="settings-block">
    <div class="settings-label"><Globe2 :size="14" />外部链接</div>
    <p class="settings-hint">作者主页等外链现在直接在 Private Screening 的内置浏览器窗口中打开，不再调用系统浏览器。关闭该窗口即可回到作品库。</p>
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
      <button :class="{ 'is-on': ui.columns === 0 }" @click="setColumns(0, ui)">自动</button>
      <button v-for="(c, i) in ui.colPresets" :key="i" :class="{ 'is-on': ui.columns === c }" @click="setColumns(c, ui)">{{ c }} 列</button>
    </div>
    <div class="cols-custom">
      <input v-model="customColumns" type="number" :min="COL_MIN" :max="COL_MAX" placeholder="自定义 2–16" title="自定义列数，回车或失焦生效" @keyup.enter="applyCustomColumns($event)" @change="applyCustomColumns($event)" />
      <span class="settings-hint">三组预设：</span>
      <input v-for="(c, i) in ui.colPresets" :key="'preset-' + i" :value="c" type="number" :min="COL_MIN" :max="COL_MAX" :title="'预设 ' + (i + 1) + '（2–16）'" @change="editPreset(i, $event)" />
    </div>
  </section>

  <section class="settings-block is-split">
    <div>
      <div class="settings-label"><ArrowUpDown :size="14" />主界面 / 全部作品默认排序</div>
      <p class="settings-hint">每次启动时，总览和全部作品使用的排序。页面内切换只对本次运行生效；也可以点全部作品右上角的星标，把当前排序直接设为默认。</p>
    </div>
    <select :value="ui.defaultSort" class="settings-select" @change="setDefaultSort(($event.target as HTMLSelectElement).value as any, ui)">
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
