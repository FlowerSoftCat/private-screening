<script setup lang="ts">
import { inject } from "vue";
import { Columns3, Eye, Gauge, Monitor, PlayCircle, Repeat, Volume2 } from "lucide-vue-next";
import NumberStepper from "./NumberStepper.vue";
import { PA_COL_MAX, PA_COL_MIN, actionKeyLabel, setPlayerAuthorCols } from "../lib/store";
import { SETTINGS_DRAFT_KEY } from "../lib/preferences";

const ui = inject(SETTINGS_DRAFT_KEY)!;

</script>

<template>
  <section class="settings-block is-split">
    <div><div class="settings-label"><Gauge :size="14" />进度步长</div><p class="settings-hint">A / D 或 ← / → 每次前进、后退的秒数；Shift + 方向键按 5 倍步长快进/快退。播放器进度条本身可拖动。</p></div>
    <NumberStepper v-model="ui.seekStep" :min="2" :max="30" suffix="秒" title="进度步长" />
  </section>

  <section class="settings-block is-toggle">
    <div><div class="settings-label"><Monitor :size="14" />悬停信息卡</div><p class="settings-hint">悬停作品时展开作者、日期、文件数与快捷操作；关闭后仍可右键打开菜单。单击始终直接播放。</p></div>
    <button class="switch" :class="{ 'is-on': ui.hoverInfo }" :aria-pressed="ui.hoverInfo" title="悬停信息卡开关" @click="ui.hoverInfo = !ui.hoverInfo"><span></span></button>
  </section>

  <section class="settings-block">
    <div class="settings-label"><PlayCircle :size="14" />播放结束行为</div>
    <div class="settings-hint">自动连播：播完进入列表下一件；关闭自动连播：当前作品循环播放，不会跳走。</div>
    <div class="seg is-wide">
      <button :class="{ 'is-on': ui.autoplayNext }" @click="ui.autoplayNext = true">自动连播下一件</button>
      <button :class="{ 'is-on': !ui.autoplayNext }" @click="ui.autoplayNext = false">循环当前作品</button>
    </div>
  </section>

  <section class="settings-block is-toggle">
    <div><div class="settings-label"><Monitor :size="14" />底部状态条</div><p class="settings-hint">右下角显示启动耗时、作品数与本地服务状态。</p></div>
    <button class="switch" :class="{ 'is-on': ui.statusStrip }" :aria-pressed="ui.statusStrip" title="底部状态条开关" @click="ui.statusStrip = !ui.statusStrip"><span></span></button>
  </section>

  <section class="settings-block is-toggle">
    <div><div class="settings-label"><Volume2 :size="14" />静音启动</div><p class="settings-hint">打开播放器时默认静音；播放器内仍可随时取消静音（快捷键 {{ actionKeyLabel('toggleMute') }}）。</p></div>
    <button class="switch" :class="{ 'is-on': ui.startMuted }" :aria-pressed="ui.startMuted" title="静音启动开关" @click="ui.startMuted = !ui.startMuted"><span></span></button>
  </section>

  <section class="settings-block is-split">
    <div><div class="settings-label"><Volume2 :size="14" />默认音量</div><p class="settings-hint">播放器打开时的初始音量。</p></div>
    <input class="settings-range" type="range" min="0" max="1" step="0.05" :value="ui.defaultVolume" @input="ui.defaultVolume = Number(($event.target as HTMLInputElement).value)" />
  </section>

  <section class="settings-block is-toggle">
    <div><div class="settings-label"><Eye :size="14" />记住沉浸模式</div><p class="settings-hint">开启后关闭播放器再打开仍保持；关闭时只在关闭播放器后重置，播放中切换作品不会退出沉浸。</p></div>
    <button class="switch" :class="{ 'is-on': ui.rememberImmersive }" :aria-pressed="ui.rememberImmersive" title="记住沉浸模式开关" @click="ui.rememberImmersive = !ui.rememberImmersive"><span></span></button>
  </section>

  <section class="settings-block is-toggle">
    <div><div class="settings-label"><Eye :size="14" />显示文案信息</div><p class="settings-hint">播放器左下角显示作者、日期与文案；关闭后仅保留画面与进度条。</p></div>
    <button class="switch" :class="{ 'is-on': ui.showCaption }" :aria-pressed="ui.showCaption" title="播放器文案显示开关" @click="ui.showCaption = !ui.showCaption"><span></span></button>
  </section>

  <section class="settings-block is-split">
    <div><div class="settings-label"><Repeat :size="14" />图集轮播间隔</div><p class="settings-hint">图集 / 多文件作品自动切换下一张的秒数（2–10 秒）。</p></div>
    <NumberStepper v-model="ui.albumInterval" :min="2" :max="10" suffix="秒" title="图集轮播间隔" />
  </section>

  <section class="settings-block">
    <div class="settings-label"><Columns3 :size="14" />播放页作者栏</div>
    <div class="settings-hint">按 F 展开的是整条右侧栏，外框固定；列数只改变栏内卡片尺寸，卡片保持 3:4。当前 {{ ui.playerAuthorCols }} 列。</div>
    <div class="author-grid-fields">
      <NumberStepper v-model="ui.playerAuthorCols" :min="PA_COL_MIN" :max="PA_COL_MAX" suffix="列" title="播放页作者栏列数" />
    </div>
    <div class="seg is-wide">
      <button v-for="n in [3, 4, 5]" :key="n" :class="{ 'is-on': ui.playerAuthorCols === n }" @click="setPlayerAuthorCols(n, ui)">{{ n }} 列</button>
    </div>
  </section>
  <section class="settings-block is-split">
    <div><div class="settings-label"><Gauge :size="14" />总览随机轮换</div><p class="settings-hint">总览页随机作品每隔多少秒自动换一批；设为 0 则只在手动「换一批」时切换。播放返回不会重新刷新。</p></div>
    <NumberStepper v-model="ui.overviewRotateSec" :min="0" :max="600" :step="5" suffix="秒" title="总览随机轮换间隔" />
  </section>
</template>
