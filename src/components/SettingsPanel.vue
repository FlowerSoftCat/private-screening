<script setup lang="ts">
import { computed, ref } from "vue";
import { X, RotateCcw, HardDrive, Palette, PlayCircle, Keyboard } from "lucide-vue-next";
import { cancelKeyCapture, closeSettings, resetKeymap, settingsOpen, toast, ui } from "../lib/store";
import SettingsKeysTab from "./SettingsKeysTab.vue";
import SettingsLibraryTab from "./SettingsLibraryTab.vue";
import SettingsLookTab from "./SettingsLookTab.vue";
import SettingsPlayTab from "./SettingsPlayTab.vue";

type SettingsTab = "library" | "look" | "keys" | "play";
const tab = ref<SettingsTab>("look");

const TAB_META: Record<SettingsTab, { kicker: string; title: string; hint: string }> = {
  library: { kicker: "LIBRARY", title: "作品库", hint: "选择本地作品库目录，保存后立即重新载入。" },
  look: { kicker: "APPEARANCE", title: "外观", hint: "强调色、浏览器、动效与作品库网格密度。" },
  play: { kicker: "PLAYBACK", title: "播放与沉浸", hint: "进度步长、自动连播、播放页作者栏列数。" },
  keys: { kicker: "KEYS", title: "快捷键", hint: "每个播放器动作都可以改绑，Esc 取消录制。" }
};
const tabMeta = computed(() => TAB_META[tab.value]);

function reset() {
  ui.sidebarCollapsed = false;
  ui.columns = 0;
  ui.colPresets = [4, 5, 6];
  ui.playerAuthorCols = 4;
  ui.sort = "date_desc";
  ui.defaultSort = "date_desc";
  ui.kind = "all";
  ui.authorSort = "name";
  ui.hoverInfo = true;
  ui.motion = "full";
  ui.autoplayNext = true;
  ui.accent = "clay";
  ui.statusStrip = true;
  ui.seekStep = 5;
  ui.overviewRotateSec = 45;
  resetKeymap();
  toast("已恢复默认偏好与按键", "ok");
}
function close() {
  cancelKeyCapture();
  closeSettings();
}
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div v-if="settingsOpen" class="settings-scrim" @pointerdown.self="close"></div>
    </Transition>
    <Transition name="settings">
      <section v-if="settingsOpen" class="settings" role="dialog" aria-label="设置">
        <aside class="settings-rail">
          <div class="settings-kicker">PREFERENCES</div>
          <h2>设置</h2>
          <p class="settings-rail-hint">分类设置，改完即时生效。</p>
          <nav class="settings-tabs">
            <button :class="{ 'is-on': tab === 'library' }" @click="tab = 'library'"><HardDrive :size="15" />作品库</button>
            <button :class="{ 'is-on': tab === 'look' }" @click="tab = 'look'"><Palette :size="15" />外观</button>
            <button :class="{ 'is-on': tab === 'play' }" @click="tab = 'play'"><PlayCircle :size="15" />播放与沉浸</button>
            <button :class="{ 'is-on': tab === 'keys' }" @click="tab = 'keys'"><Keyboard :size="15" />快捷键</button>
          </nav>

        </aside>

        <div class="settings-main">
          <header class="settings-head">
            <div>
              <div class="settings-kicker">{{ tabMeta.kicker }}</div>
              <h2>{{ tabMeta.title }}</h2>
              <p>{{ tabMeta.hint }}</p>
            </div>
            <button class="icon-btn" title="关闭 (Esc)" @click="close"><X :size="17" /></button>
          </header>

          <div class="settings-scroll" data-scroll-root>
          <SettingsLibraryTab v-if="tab === 'library'" />

          <SettingsLookTab v-else-if="tab === 'look'" />

          <template v-else-if="tab === 'keys'"><SettingsKeysTab /></template>

          <SettingsPlayTab v-else-if="tab === 'play'" />
          </div>

          <footer class="settings-foot">
            <span>偏好保存在本机，不写入媒体目录。</span>
            <div class="settings-foot-actions">
              <button class="btn btn-ghost btn-sm" @click="reset"><RotateCcw :size="13" />恢复默认</button>
              <button class="btn btn-primary btn-sm" @click="close">完成</button>
            </div>
          </footer>
        </div>
      </section>
    </Transition>
  </Teleport>
</template>
