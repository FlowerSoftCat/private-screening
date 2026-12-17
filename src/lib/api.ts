import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { AppSettings, Library, Overrides } from "./types";

let apiPort = 0;

function hasTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function ensureApi(): Promise<number> {
  if (apiPort) return apiPort;
  if (!hasTauri()) throw new Error("该界面需要在 Private Screening 桌面窗口内运行");
  apiPort = await invoke<number>("api_port");
  return apiPort;
}

export function apiBase(): string {
  return "http://127.0.0.1:" + apiPort;
}

export async function loadLibrary(): Promise<Library> {
  await ensureApi();
  const res = await fetch(apiBase() + "/api/library", { cache: "no-store" });
  if (!res.ok) throw new Error("读取作品库失败：" + res.status);
  const data = (await res.json()) as Library;
  if (data.error) throw new Error(data.error);
  return data;
}

/**
 * 重新载入作品库。传入 `root` 表示“保存并切换作品库”：
 * Rust 侧先校验、载入成功后才写入 settings.json；失败会 reject 具体原因。
 */
export async function reloadLibrary(root?: string): Promise<number> {
  const trimmed = root?.trim();
  return invoke<number>("reload_library", { root: trimmed ? trimmed : null });
}

/** 生成按分类/作者分层的身份档案镜像，不移动原媒体或身份牌。 */
export async function buildIdentityArchive(): Promise<{ ok: boolean; root: string; authors: number; works: number; categories: string[] }> {
  return invoke("build_identity_archive");
}

/** 导出界面配置到用户选择的 JSON 文件；取消返回 null。 */
/** 导入作品库注册表（板块、分类、归属），写入 identities/registry.json。 */
export async function importLibraryRegistry(json: string): Promise<void> {
  await invoke("import_library_registry", { json });
}

export async function exportConfig(json: string): Promise<string | null> {
  return invoke<string | null>("export_config", { json });
}

/** 选择并读取 JSON 配置；取消返回 null。 */
export async function importConfig(): Promise<string | null> {
  return invoke<string | null>("import_config");
}

export interface BackupReport {
  path: string;
  files: number;
  bytes: number;
  mediaIncluded: boolean;
  safetyPath?: string | null;
  uiPreferences?: string | null;
}

/** 导出 config/ + identities/ + server/ 配置；includeMedia 时连同 media/ 一起复制。 */
export async function exportBackup(destParent: string, includeMedia: boolean, uiJson: string): Promise<BackupReport> {
  return invoke<BackupReport>("export_backup", { destParent, includeMedia, uiJson });
}

/** 导入备份文件夹；返回导入统计、导入前安全备份路径和界面偏好。 */
export async function importBackup(src: string): Promise<BackupReport> {
  return invoke<BackupReport>("import_backup", { src });
}

export interface AudioRemovalReport {
  files: number;
  bytesBefore: number;
  bytesAfter: number;
  audioRemoved: boolean;
}

/** 永久移除视频/实况文件中的音轨；视频流不重新编码。 */
export async function removeWorkAudio(rel: string, files: string[]): Promise<AudioRemovalReport> {
  return invoke<AudioRemovalReport>("remove_work_audio", { rel, files });
}

export type DirListing = { path: string; parent: string | null; dirs: { name: string; path: string }[]; files: string[]; roots: string[] };
export async function listDirectory(path?: string): Promise<DirListing> {
  return invoke<DirListing>("list_directory", { path: path || null });
}

/** 生成源文件缩略图（只读源目录），返回本机 webp 绝对路径；无图返回 null。 */
export async function thumbFile(path: string): Promise<string | null> {
  if (!hasTauri()) return null;
  try { return await invoke<string | null>("thumb_file", { path }); } catch { return null; }
}

/** 把本机绝对文件路径转成可直接 <img src> 的 URL（Tauri asset 协议）。 */
export function fileUrl(path: string): string {
  return "asset://localhost/" + encodeURIComponent(path.replace(/\\/g, "/"));
}

/** 使用 Windows 现代文件夹选择器；取消返回 null。 */
export async function pickDirectory(title = "选择作品库目录"): Promise<string | null> {
  return invoke<string | null>("pick_directory", { title });
}

/** 使用系统文件选择器选择浏览器；取消返回 null。 */
export async function pickBrowser(): Promise<string | null> {
  return invoke<string | null>("pick_browser");
}

/** 在客户端内置浏览器窗口打开链接（不调用系统浏览器）。仅 http/https，校验在 Rust 侧完成。 */
export async function openInAppBrowser(url: string): Promise<void> {
  await invoke("open_in_app_browser", { url });
}

/** 打开外部链接；browser 为空时用系统默认浏览器。仅 http/https，校验在 Rust 侧完成。 */
export async function openUrl(url: string, browser?: string): Promise<void> {
  await invoke("open_url", { url, browser: browser || null });
}

/** 读取本地设置（settings.json）。 */
export async function getSettings(): Promise<AppSettings> {
  return invoke<AppSettings>("get_settings");
}

/** 读取本地覆盖层（overrides.json）。 */
export async function getOverrides(): Promise<Overrides> {
  return invoke<Overrides>("get_overrides");
}

/** 保存本地覆盖层，返回重新合并后的作品库生成时间。 */
export async function saveOverrides(overrides: Overrides): Promise<number> {
  return invoke<number>("save_overrides", { overrides });
}

/** 当前客户端是否以 Windows 管理员权限运行。 */
export async function isElevated(): Promise<boolean> {
  if (!hasTauri()) return false;
  return invoke<boolean>("is_elevated");
}

export async function revealPath(path: string): Promise<void> {
  await invoke("reveal_path", { path });
}

/** 把作品相对路径转换为媒体目录下的完整 Windows 路径。 */
export async function mediaAbsPath(rel: string): Promise<string> {
  if (!rel) return "";
  return invoke<string>("media_abs_path", { rel });
}

export async function toggleMaximize(): Promise<void> {
  if (!hasTauri()) return;
  const win = getCurrentWindow();
  if (await win.isMaximized()) await win.unmaximize();
  else await win.maximize();
}

/** 窗口动作串行化：F10/F11 连按、按钮与快捷键同时触发时按顺序执行，避免状态互相覆盖。 */
let windowAction: Promise<unknown> = Promise.resolve();
function queueWindowAction<T>(action: () => Promise<T>): Promise<T> {
  const next = windowAction.then(action, action);
  windowAction = next.then(() => undefined, () => undefined);
  return next;
}

/** 启动时铺满窗口：最大化但保留任务栏，不是隐藏任务栏的客户端全屏。 */
export function maximizeClientWindow(): Promise<void> {
  return queueWindowAction(async () => {
    if (!hasTauri()) return;
    if (await isFullscreen()) await setFullscreen(false);
    const win = getCurrentWindow();
    if (!(await win.isMaximized())) await win.maximize();
  });
}

/**
 * F10 / 右上角最大化按钮：仅在普通窗口状态下切换最大化/还原。
 * 如果当前是客户端全屏（F11），这一次先退出全屏，避免最大化命令在全屏窗口上无效。
 */
export function toggleClientMaximize(): Promise<void> {
  return queueWindowAction(async () => {
    if (!hasTauri()) return;
    if (await isFullscreen()) {
      await setFullscreen(false);
      return;
    }
    await toggleMaximize();
  });
}

/** F11：真正的客户端全屏切换（隐藏/显示任务栏），和最大化状态分开查询。 */
export function toggleClientFullscreen(): Promise<void> {
  return queueWindowAction(async () => {
    if (!hasTauri()) return;
    const on = await isFullscreen();
    await setFullscreen(!on);
  });
}

/** 客户端全屏（隐藏任务栏）。与播放器最大化是两件事，走 Rust 侧窗口命令。 */
export async function setFullscreen(on: boolean): Promise<void> {
  if (!hasTauri()) return;
  await invoke("set_client_fullscreen", { on });
}

export async function isFullscreen(): Promise<boolean> {
  if (!hasTauri()) return false;
  return invoke<boolean>("client_fullscreen");
}

export async function isWindowMaximized(): Promise<boolean> {
  if (!hasTauri()) return false;
  return getCurrentWindow().isMaximized();
}

export function thumbUrl(rel: string): string {
  if (!rel) return "";
  return apiBase() + "/thumb?rel=" + encodeURIComponent(rel);
}

export function mediaUrl(rel: string): string {
  if (!rel) return "";
  return apiBase() + "/media/" + rel.split("/").map(encodeURIComponent).join("/");
}

/** 导入预览缩略图：只对「最近一次预览的源目录」有效，rel 为该目录内相对路径。 */
export function importThumbUrl(rel: string): string {
  if (!rel) return "";
  return apiBase() + "/import-thumb?rel=" + encodeURIComponent(rel);
}

export async function copyText(text: string): Promise<void> {
  await navigator.clipboard.writeText(text);
}
