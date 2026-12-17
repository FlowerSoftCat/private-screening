<script setup lang="ts">
import { computed, provide, reactive, ref, toRaw, watch } from "vue";
import { X, RotateCcw, HardDrive, Palette, PlayCircle, Keyboard } from "lucide-vue-next";
import { cancelKeyCapture, closeSettings, resetKeymap, settingsOpen, toast, ui } from "../lib/store";
import { SETTINGS_DRAFT_KEY } from "../lib/preferences";
import { askConfirm } from "../lib/confirm";
import SettingsKeysTab from "./SettingsKeysTab.vue";
import SettingsLibraryTab from "./SettingsLibraryTab.vue";
import SettingsLookTab from "./SettingsLookTab.vue";
import SettingsPlayTab from "./SettingsPlayTab.vue";

type SettingsTab = "library" | "look" | "keys" | "play";
const tab = ref<SettingsTab>("look");

const TAB_META: Record<SettingsTab, { kicker: string; title: string; hint: string }> = {
  library: { kicker: "LIBRARY", title: "作品库", hint: "备份、恢复与内置写服务诊断。" },
  look: { kicker: "APPEARANCE", title: "外观", hint: "强调色、浏览器、动效与作品库网格密度。" },
  play: { kicker: "PLAYBACK", title: "播放与沉浸", hint: "进度步长、自动连播、播放页作者栏列数。" },
  keys: { kicker: "KEYS", title: "快捷键", hint: "每个播放器动作都可以改绑，Esc 取消录制。" }
};
const tabMeta = computed(() => TAB_META[tab.value]);

// 设置面板操作草稿：所有控件先改这里，点“应用/完成”才写回 ui 并持久化。
const draft = reactive(JSON.parse(JSON.stringify(toRaw(ui)))) as typeof ui;
provide(SETTINGS_DRAFT_KEY, draft);
const baseline = ref(JSON.stringify(toRaw(ui)));
const dirty = computed(() => JSON.stringify(draft) !== baseline.value);

watch(settingsOpen, (open) => {
  if (open) {
    Object.assign(draft, JSON.parse(JSON.stringify(toRaw(ui))));
    baseline.value = JSON.stringify(toRaw(ui));
  } else {
    cancelKeyCapture();
  }
});

function apply(closeAfter = false) {
  cancelKeyCapture();
  const changed = dirty.value;
  if (changed) {
    Object.assign(ui, JSON.parse(JSON.stringify(toRaw(draft))));
    baseline.value = JSON.stringify(toRaw(ui));
    toast("设置已生效", "ok");
  }
  if (closeAfter) {
    cancelKeyCapture();
    closeSettings();
  }
}

function reset() {
  Object.assign(draft, {
    sidebarCollapsed: false,
    columns: 0,
    colPresets: [4, 5, 6],
    playerAuthorCols: 4,
    sort: "date_desc",
    defaultSort: "date_desc",
    kind: "all",
    authorSort: "name",
    hoverInfo: true,
    motion: "full",
    autoplayNext: true,
    accent: "clay",
    statusStrip: true,
    maximizeOnStart: false,
    seekStep: 5,
    overviewRotateSec: 45
  });
  resetKeymap(draft);
  toast("已恢复默认值，点击应用生效", "info");
}

async function close() {
  if (dirty.value) {
    const ok = await askConfirm({
      title: "放弃未保存的设置？",
      message: "关闭设置面板会放弃本次修改。\n\n确定关闭？",
      confirmText: "放弃并关闭",
      danger: true
    });
    if (!ok) return;
  }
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
          <p class="settings-rail-hint">分类设置，点应用或完成后生效。</p>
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
            <span>
              偏好保存在本机，不写入媒体目录。
              <b v-if="dirty" class="settings-save-state is-dirty">有未保存的修改</b>
              <b v-else class="settings-save-state">已生效</b>
            </span>
            <div class="settings-foot-actions">
              <button class="btn btn-ghost btn-sm" @click="reset"><RotateCcw :size="13" />恢复默认</button>
              <button class="btn btn-ghost btn-sm" :disabled="!dirty" @click="apply(false)">应用</button>
              <button class="btn btn-primary btn-sm" @click="apply(true)">完成</button>
            </div>
          </footer>
        </div>
      </section>
    </Transition>
  </Teleport>
</template>
