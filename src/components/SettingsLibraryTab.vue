<script setup lang="ts">
import { computed, inject, onMounted, ref } from "vue";
import { Download, FolderOpen, HardDrive, Upload } from "lucide-vue-next";
import { library, refreshLibrary, stats, toast } from "../lib/store";
import { SETTINGS_DRAFT_KEY } from "../lib/preferences";
import { formatBytes } from "../lib/format";
import { exportBackup as exportBackupApi, importBackup as importBackupApi, importConfig, importLibraryRegistry } from "../lib/api";
import { pickFolder } from "../lib/folderPicker";
import { manage } from "../lib/manage";
import { askConfirm } from "../lib/confirm";

const ui = inject(SETTINGS_DRAFT_KEY)!;
const currentRoot = computed(() => library.value?.root || "");
const backend = ref<{ builtin?: boolean; running: boolean; available: boolean; rustWritePaths?: string[]; lastWrite?: [string, string] } | null>(null);
const backendBusy = ref(false);
const backupBusy = ref(false);
const backupMsg = ref("");

async function chooseImportDefault() {
  try {
    const dir = await pickFolder("选择默认导入目录", ui.importDefaultPath || "");
    if (dir) ui.importDefaultPath = dir;
  } catch (e) { toast(errText(e), "error"); }
}
async function exportBackup(includeMedia: boolean) {
  try {
    if (includeMedia) {
      const ok = await askConfirm({
        title: "导出完整备份",
        message: "会复制 media/ 下的全部媒体文件，可能耗时并占用大量磁盘。\n\n继续导出？",
        confirmText: "继续导出"
      });
      if (!ok) return;
    }
    const dir = await pickFolder("选择备份保存位置", "");
    if (!dir) return;
    backupBusy.value = true;
    const uiJson = localStorage.getItem("lumen.ui.v1") ?? "{}";
    const report = await exportBackupApi(dir, includeMedia, uiJson);
    backupMsg.value = `已导出：${report.path}（${report.files} 个文件，${formatBytes(report.bytes)}）`;
    toast("备份已导出", "ok");
  } catch (e) {
    toast(errText(e), "error");
  } finally {
    backupBusy.value = false;
  }
}

async function importBackup() {
  try {
    const dir = await pickFolder("选择备份文件夹，或包含备份的上级文件夹", "");
    if (!dir) return;
    const ok = await askConfirm({
      title: "导入备份",
      message: "会自动识别所选文件夹（或其子文件夹）中的备份/作品库。\n\n导入会覆盖当前 config/ 与 identities/；如果备份包含 media/，同名媒体也会被覆盖。\n\n导入前会自动备份当前配置。",
      confirmText: "开始导入",
      danger: true
    });
    if (!ok) return;
    backupBusy.value = true;
    const report = await importBackupApi(dir);
    if (report.uiPreferences) localStorage.setItem("lumen.ui.v1", report.uiPreferences);
    backupMsg.value = `已从 ${report.path} 导入 ${report.files} 个文件；导入前备份：${report.safetyPath ?? "无"}`;
    await refreshLibrary(true);
    toast("备份已导入，正在刷新…", "ok");
    window.setTimeout(() => window.location.reload(), 650);
  } catch (e) {
    toast(errText(e), "error");
  } finally {
    backupBusy.value = false;
  }
}
async function importLegacyJson() {
  try {
    const text = await importConfig();
    if (!text) return;
    const data = JSON.parse(text);
    if (!data || (data.app !== "private-screening" && data.app !== "lumen-desktop") || typeof data.ui !== "object") {
      throw new Error("不是有效的旧版配置文件");
    }
    const ok = await askConfirm({
      title: "导入旧版 JSON",
      message: "旧版 JSON 只包含界面偏好与板块/作者登记表，不包含 media/、author.json、work.json。\n\n要恢复完整作品库，请使用上面的文件夹备份。",
      confirmText: "只导入旧 JSON",
      danger: true
    });
    if (!ok) return;
    localStorage.setItem("lumen.ui.v1", JSON.stringify(data.ui));
    if (data.registry && typeof data.registry === "object") {
      await importLibraryRegistry(JSON.stringify(data.registry));
    }
    await refreshLibrary(true);
    toast("旧版配置已导入，正在刷新…", "ok");
    window.setTimeout(() => window.location.reload(), 650);
  } catch (e) {
    toast(errText(e), "error");
  }
}

async function refreshBackend() {
  backendBusy.value = true;
  try { backend.value = await manage.backendStatus(); }
  catch { backend.value = { running: false, available: false, rustWritePaths: [] }; }
  finally { backendBusy.value = false; }
}
onMounted(refreshBackend);

function errText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}




</script>

<template>
  <section class="settings-block">
    <div class="settings-label"><HardDrive :size="14" />作品库位置</div>
    <p class="settings-hint">固定在程序目录：<b class="lib-root-current">{{ currentRoot || '程序目录' }}</b></p>
    <p class="settings-hint">作品、作者与配置都保存在程序目录：media/、identities/、config/；缓存与 WebView2 数据在 data/。添加作品或作者时会直接写入这些目录，不再从别处索引。</p>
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
    <p class="settings-hint">导出 config/、identities/、server/ 配置和界面偏好；“完整备份”还会复制 media/ 媒体。导入会覆盖当前配置，并在导入前自动备份当前 config/ 与 identities/。</p>
    <div class="lib-root-actions">
      <button class="btn btn-ghost btn-sm" :disabled="backupBusy" @click="exportBackup(false)"><Download :size="13" />导出配置备份</button>
      <button class="btn btn-ghost btn-sm" :disabled="backupBusy" @click="exportBackup(true)"><Download :size="13" />导出完整备份（含媒体）</button>
      <button class="btn btn-ghost btn-sm" :disabled="backupBusy" @click="importBackup"><Upload :size="13" />导入备份</button>
      <button class="btn btn-ghost btn-sm" :disabled="backupBusy" @click="importLegacyJson">导入旧版 JSON</button>
    </div>
    <p class="settings-hint">旧版 JSON 只含界面偏好与板块/作者登记表，不含媒体、author.json、work.json；完整恢复请用文件夹备份。</p>
    <p v-if="backupMsg" class="settings-hint">{{ backupMsg }}</p>
  </section>

  <section class="settings-block">
    <div class="settings-label"><HardDrive :size="14" />写服务（内置诊断）</div>
    <p class="settings-hint">管理操作由桌面端 Rust 直接读写作品库；下面是当前接管的内置接口，仅供排查，不需要手动配置。</p>
    <div class="lib-stats">
      <span><b>{{ backend ? (backend.running ? '在线' : '异常') : '检测中' }}</b> 服务状态</span>
      <span><b>{{ backend?.rustWritePaths?.length ?? 0 }}</b> 个内置接口</span>
      <span v-if="backend?.lastWrite"><b>{{ backend.lastWrite[0] }}</b> 最近调用</span>
    </div>
    <details class="settings-api-details">
      <summary>查看内置接口列表（{{ backend?.rustWritePaths?.length ?? 0 }}）</summary>
      <div class="settings-api-list">
        <code v-for="p in (backend?.rustWritePaths || [])" :key="p">{{ p }}</code>
      </div>
    </details>
    <button class="btn btn-ghost btn-sm" :disabled="backendBusy" @click="refreshBackend">{{ backendBusy ? '检测中…' : '重新检测写服务' }}</button>
  </section>
</template>
