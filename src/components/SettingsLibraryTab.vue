<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { Download, FolderOpen, HardDrive, Upload } from "lucide-vue-next";
import { applyLibraryRoot, library, refreshLibrary, settingsInfo, stats, toast, ui } from "../lib/store";
import { formatBytes } from "../lib/format";
import { exportConfig, importConfig, importLibraryRegistry } from "../lib/api";
import { pickFolder } from "../lib/folderPicker";
import { manage } from "../lib/manage";

const currentRoot = computed(() => library.value?.root || settingsInfo.value.libraryRoot || "");
const rootInput = ref("");
const rootSaving = ref(false);
const rootStatus = ref<{ kind: "" | "ok" | "error"; text: string }>({ kind: "", text: "" });
const backend = ref<{ builtin?: boolean; running: boolean; available: boolean; rustWritePaths?: string[]; lastWrite?: [string, string] } | null>(null);
const backendBusy = ref(false);
const configBusy = ref(false);

async function chooseImportDefault() {
  try {
    const dir = await pickFolder("选择默认导入目录", ui.importDefaultPath || "");
    if (dir) ui.importDefaultPath = dir;
  } catch (e) { toast(errText(e), "error"); }
}
async function exportUiConfig() {
  configBusy.value = true;
  try {
    const raw = localStorage.getItem("lumen.ui.v1");
    const uiConfig = raw ? JSON.parse(raw) : {};
    let registry: unknown = null;
    try { registry = (await manage.registry())?.registry ?? null; } catch { /* 注册表不可用时仍导出界面配置 */ }
    const payload = JSON.stringify({
      app: "private-screening",
      schema: 1,
      exportedAt: new Date().toISOString(),
      ui: uiConfig,
      registry
    }, null, 2);
    const path = await exportConfig(payload);
    if (path) toast("配置已导出：" + path, "ok");
  } catch (e) {
    toast(errText(e), "error");
  } finally { configBusy.value = false; }
}
async function importUiConfig() {
  configBusy.value = true;
  try {
    const text = await importConfig();
    if (!text) return;
    const data = JSON.parse(text);
    if (!data || (data.app !== "private-screening" && data.app !== "lumen-desktop") || typeof data.ui !== "object") {
      throw new Error("不是有效的 Private Screening 配置文件");
    }
    if (!window.confirm("导入会覆盖当前外观、快捷键和播放设置，作品库位置不受影响。继续？")) return;
    localStorage.setItem("lumen.ui.v1", JSON.stringify(data.ui));
    if (data.registry && typeof data.registry === "object") {
      await importLibraryRegistry(JSON.stringify(data.registry));
    }
    toast("配置已导入，正在刷新界面…", "ok");
    window.setTimeout(() => window.location.reload(), 650);
  } catch (e) {
    toast(errText(e), "error");
  } finally { configBusy.value = false; }
}
async function refreshBackend() {
  backendBusy.value = true;
  try { backend.value = await manage.backendStatus(); }
  catch { backend.value = { running: false, available: false, rustWritePaths: [] }; }
  finally { backendBusy.value = false; }
}
onMounted(refreshBackend);

watch(currentRoot, (value) => { rootInput.value = value; }, { immediate: true });

function errText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}

async function chooseFolder() {
  try {
    const dir = await pickFolder("选择作品库目录", currentRoot.value);
    if (dir) { rootInput.value = dir; rootStatus.value = { kind: "", text: "" }; }
  } catch (e) {
    rootStatus.value = { kind: "error", text: errText(e) };
  }
}

async function saveRoot() {
  const value = rootInput.value.trim();
  if (!value) { rootStatus.value = { kind: "error", text: "请先选择或输入作品库目录" }; return; }
  rootSaving.value = true;
  rootStatus.value = { kind: "", text: "" };
  try {
    const applied = await applyLibraryRoot(value);
    if (!applied) { rootStatus.value = { kind: "", text: "" }; return; }
    rootStatus.value = { kind: "ok", text: "已保存并重新载入" };
    toast("作品库位置已保存并重新载入", "ok");
  } catch (e) {
    rootStatus.value = { kind: "error", text: errText(e) };
    toast(errText(e), "error");
  } finally {
    rootSaving.value = false;
  }
}
</script>

<template>
  <section class="settings-block">
    <div class="settings-label"><HardDrive :size="14" />作品库位置</div>
    <p class="settings-hint">当前：<b class="lib-root-current">{{ currentRoot || '未设置' }}</b></p>
    <div class="lib-root-controls">
      <input v-model="rootInput" class="lib-root-input" type="text" spellcheck="false" placeholder="粘贴或选择作品库目录" />
      <button type="button" class="btn btn-ghost btn-sm" @click="chooseFolder"><FolderOpen :size="13" />选择文件夹</button>
    </div>
    <div class="lib-root-actions">
      <button type="button" class="btn btn-primary btn-sm" :disabled="rootSaving" @click="saveRoot">{{ rootSaving ? '正在载入…' : '保存并重新载入' }}</button>
      <span v-if="rootStatus.text" class="lib-root-msg" :class="'is-' + rootStatus.kind">{{ rootStatus.text }}</span>
    </div>
    <p class="settings-hint">请选择作品库根目录（media 的上一级）。如果直接选择 media，应用会改用父目录，并一并读取父目录下 identities/ 与 server/ 中的板块、作者与归属配置；运行设置保存在本机 config/settings.json，不会写入作品库 data.json。</p>
    <button class="btn btn-ghost btn-sm lib-refresh" @click="refreshLibrary()">刷新作品库</button>
  </section>
  <section class="settings-block">
    <div class="settings-label"><HardDrive :size="14" />作品库概况</div>
    <div class="lib-stats">
      <span><b>{{ stats?.works ?? 0 }}</b> 件作品</span>
      <span><b>{{ stats?.authors ?? 0 }}</b> 位作者</span>
      <span><b>{{ stats?.shelves ?? 0 }}</b> 个板块</span>
      <span><b>{{ formatBytes(stats?.totalBytes ?? 0) }}</b> 媒体占用</span>
    </div>
  </section>

  <section class="settings-block">
    <div class="settings-label"><FolderOpen :size="14" />导入默认目录</div>
    <p class="settings-hint">从文件夹导入作品时，浏览器默认打开这里；留空则使用系统下载目录。</p>
    <div class="lib-root-controls">
      <input v-model="ui.importDefaultPath" class="lib-root-input" type="text" spellcheck="false" placeholder="留空使用系统下载目录" />
      <button type="button" class="btn btn-ghost btn-sm" @click="chooseImportDefault"><FolderOpen :size="13" />选择目录</button>
    </div>
    <div class="lib-root-actions">
      <button type="button" class="btn btn-ghost btn-sm" :disabled="!ui.importDefaultPath" @click="ui.importDefaultPath = ''">恢复系统下载目录</button>
    </div>
  </section>

  <section class="settings-block">
    <div class="settings-label"><Download :size="14" />配置备份</div>
    <p class="settings-hint">换电脑时导出这份配置，在新机器导入即可沿用外观、快捷键、播放、列数，以及板块与作者分类数据；作品库路径和媒体文件不会写入配置。</p>
    <div class="lib-root-actions">
      <button class="btn btn-ghost btn-sm" :disabled="configBusy" @click="exportUiConfig"><Download :size="13" />导出配置</button>
      <button class="btn btn-ghost btn-sm" :disabled="configBusy" @click="importUiConfig"><Upload :size="13" />导入配置</button>
    </div>
  </section>

  <section class="settings-block">
    <div class="settings-label"><HardDrive :size="14" />写服务（Rust 内置）</div>
    <p class="settings-hint">所有管理操作（板块、归属、置顶、作者改名/合并、归档、导入、重复清理、作品编辑/删除、背景音乐）都由桌面端 Rust 直接读写作品库，不需要额外服务进程或脚本。</p>
    <div class="lib-stats">
      <span><b>{{ backend ? (backend.running ? '在线' : '异常') : '检测中' }}</b> 服务状态</span>
      <span><b>{{ backend?.rustWritePaths?.length ?? 0 }}</b> 个内置接口</span>
    </div>
    <div class="settings-hint" style="margin-top:8px">
      已接管：{{ (backend?.rustWritePaths || []).join('、') || '无' }}
      <template v-if="backend?.lastWrite"> · 最近：{{ backend.lastWrite[0] }}</template>
    </div>
    <button class="btn btn-ghost btn-sm" style="margin-top:8px" :disabled="backendBusy" @click="refreshBackend">{{ backendBusy ? '检测中…' : '重新检测写服务' }}</button>
  </section>
</template>
