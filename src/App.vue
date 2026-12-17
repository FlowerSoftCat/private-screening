<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted } from "vue";
import TitleBar from "./components/TitleBar.vue";
import Sidebar from "./components/Sidebar.vue";
import TopBar from "./components/TopBar.vue";
import DetailPanel from "./components/DetailPanel.vue";
import PlayerOverlay from "./components/PlayerOverlay.vue";
import Toasts from "./components/Toasts.vue";
import ConfirmDialog from "./components/ConfirmDialog.vue";
import OperationProgress from "./components/OperationProgress.vue";
import SettingsPanel from "./components/SettingsPanel.vue";
import ManagePanel from "./components/ManagePanel.vue";
import WorkManageModal from "./components/WorkManageModal.vue";
import ContextMenu from "./components/ContextMenu.vue";
import FolderBrowser from "./components/FolderBrowser.vue";
import OverviewView from "./views/OverviewView.vue";
import BrowseView from "./views/BrowseView.vue";
import AuthorsView from "./views/AuthorsView.vue";
import AboutView from "./views/AboutView.vue";
import MessageBar from "./components/ui/MessageBar.vue";
import ShortcutSheet from "./components/ShortcutSheet.vue";
import {
  accentTheme, authors, authorName, back, boardId, boot, canBack, closeDetail,
  closeManage, closeSettings, closeShortcuts, closeWorkManage, detailOpen, fatalError, keyCaptureActive, library, loading,
  manageOpen, matchesKey, openManage, openShortcuts, player, playerWork, query, searching, selectedWork, settingsOpen, shortcutsOpen, toast,
  toggleAuthorPin, toggleWorkPin, ui, view, bootMs, workManage
} from "./lib/store";
import { installWheelRouter } from "./lib/wheel";
import { maximizeClientWindow, toggleClientFullscreen, toggleClientMaximize } from "./lib/api";

async function quickTogglePin() {
  if (player.open && playerWork.value) {
    await toggleWorkPin(playerWork.value);
    return;
  }
  if (view.value === "author" && authorName.value) {
    const author = authors.value.find((a) => a.name === authorName.value);
    if (author) {
      await toggleAuthorPin(author);
      return;
    }
  }
  if (selectedWork.value) {
    await toggleWorkPin(selectedWork.value);
    return;
  }
  toast("先选中一个作品；或在作者页按 " + "P 置顶当前作者", "info");
}
const searchAsBrowse = computed(() => searching.value && view.value !== "authors");
const current = computed(() => (searchAsBrowse.value ? "search" : view.value));
const viewKey = computed(() => {
  if (searchAsBrowse.value) return "search";
  if (view.value === "board") return "board-" + boardId.value;
  return view.value;
});
const appStyle = computed(() => ({
  "--sidebar-w": ui.sidebarWidth + "px",
  "--accent": accentTheme.value.color,
  "--accent-deep": accentTheme.value.deep,
  "--accent-soft": accentTheme.value.soft
}));

let uninstallWheel: (() => void) | null = null;

function isTyping(e: KeyboardEvent): boolean {
  const el = e.target as HTMLElement | null;
  if (!el) return false;
  return ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName) || el.isContentEditable;
}

function onKey(e: KeyboardEvent) {
  if (e.defaultPrevented || keyCaptureActive.value) return;

  // F10 / F11 都走全局窗口动作，独立于播放器焦点和窗口状态；串行队列避免连按互相覆盖。
  if (matchesKey(e, "clientFullscreen")) {
    e.preventDefault();
    void toggleClientFullscreen().catch(() => {});
    return;
  }
  if (matchesKey(e, "playerFullscreen")) {
    e.preventDefault();
    void toggleClientMaximize().catch(() => {});
    return;
  }

  // 全局导入入口：Ctrl/⌘ + I，浏览界面和播放器内都可直接打开导入窗口。
  if (matchesKey(e, "importWorks") && !isTyping(e)) {
    e.preventDefault();
    if (!settingsOpen.value && !workManage.value) openManage("import");
    return;
  }

  // 快速置顶：作者页置顶作者；播放器/详情/选中作品置顶作品。P 可再次取消。
  if (matchesKey(e, "togglePin") && !isTyping(e) && !settingsOpen.value && !manageOpen.value && !workManage.value) {
    e.preventDefault();
    void quickTogglePin();
    return;
  }

  // 快捷键弹窗优先级最高：即使播放器开着，Esc 也只关弹窗。
  if (shortcutsOpen.value && e.key === "Escape") { e.preventDefault(); closeShortcuts(); return; }

  // 播放器内 Esc 由 PlayerOverlay 自己逐层处理（先收作者栏、再退播放器）；
  // 这里不能再兜底，否则一次 Esc 会把两层一起关掉。
  if (player.open) return;

  if (e.key === "Escape") {
    if (shortcutsOpen.value) { closeShortcuts(); return; }
    if (workManage.value) { closeWorkManage(); return; }
    if (manageOpen.value) { closeManage(); return; }
    if (settingsOpen.value) { closeSettings(); return; }
    if (detailOpen.value) { closeDetail(); return; }
    if (query.value) { query.value = ""; return; }
    if (canBack()) back();
    return;
  }

  if (isTyping(e) || settingsOpen.value || manageOpen.value || workManage.value || player.open) return;
  if (matchesKey(e, "shortcutHelp")) { e.preventDefault(); openShortcuts(); return; }
}

onMounted(() => {
  window.addEventListener("keydown", onKey);
  uninstallWheel = installWheelRouter();
  void boot();
  if (ui.maximizeOnStart) void maximizeClientWindow().catch(() => {});
});
onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKey);
  uninstallWheel?.();
});
</script>

<template>
  <div class="app" :class="{ 'sidebar-collapsed': ui.sidebarCollapsed }" :style="appStyle" :data-motion="ui.motion">
    <TitleBar />
    <div class="shell">
      <Sidebar />
      <main class="main">
        <TopBar v-if="library && view === 'overview'" />
        <div class="stage">
          <div v-if="loading && !library" class="boot">
            <div class="boot-mark"><span></span></div>
            <h2>Private Screening</h2>
            <p>正在读取本地索引与缩略图缓存…</p>
            <div class="boot-bar"><i></i></div>
          </div>
          <div v-else-if="fatalError" class="boot is-error">
            <div class="boot-mark is-error"><span></span></div>
            <h2>无法打开作品库</h2>
            <p>{{ fatalError }}</p>
            <div class="boot-actions">
              <button class="btn btn-primary" @click="boot()">重试</button>
            </div>
          </div>
          <template v-else>
            <Transition name="view" mode="out-in">
              <OverviewView v-if="current === 'overview'" key="overview" />
              <BrowseView v-else-if="current === 'board' || current === 'singles' || current === 'author' || current === 'search'" :key="viewKey" />
              <AuthorsView v-else-if="current === 'authors'" key="authors" />
              <AboutView v-else-if="current === 'about'" key="about" />
            </Transition>
          </template>
        </div>
      </main>
      <DetailPanel />
    </div>
    <PlayerOverlay />
    <SettingsPanel />
    <ManagePanel />
    <WorkManageModal />
    <ContextMenu />
    <FolderBrowser />
    <ConfirmDialog />
    <OperationProgress />
    <Toasts />
    <MessageBar />
    <ShortcutSheet />
    <div v-if="library && ui.statusStrip" class="status-strip">
      <span>Private Screening · {{ bootMs }} ms 启动</span>
      <span>·</span>
      <span>{{ library.stats.works }} 件 / {{ library.stats.authors }} 位</span>
      <span>·</span>
      <span>本地服务 127.0.0.1</span>
    </div>
  </div>
</template>
