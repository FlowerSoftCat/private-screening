/** 快捷键：动作定义、默认键位、持久化归一化与显示文本。独立于 store，便于单测。 */

export type KeyAction =
  | "prevWork"
  | "nextWork"
  | "seekBack"
  | "seekForward"
  | "togglePlay"
  | "removeFavorite"
  | "filePrev"
  | "fileNext"
  | "closePlayer"
  | "authorDrawer"
  | "toggleMute"
  | "revealFolder"
  | "toggleAutoplay"
  | "toggleImmersive"
  | "playerFullscreen"
  | "clientFullscreen"
  | "importWorks"
  | "togglePin"
  | "shortcutHelp";

export type KeyScope = "player" | "global";
export type KeyMap = Record<KeyAction, string[]>;

export interface KeyActionDef {
  id: KeyAction;
  label: string;
  hint: string;
  scope: KeyScope;
  required: boolean;
}

export const KEY_ACTIONS: KeyActionDef[] = [
  { id: "prevWork", label: "上一个作品", hint: "播放器内切换到列表上一件", scope: "player", required: true },
  { id: "nextWork", label: "下一个作品", hint: "播放器内切换到列表下一件", scope: "player", required: true },
  { id: "seekBack", label: "后退", hint: "播放器内后退，步长可在下方设置", scope: "player", required: true },
  { id: "seekForward", label: "前进", hint: "播放器内前进，步长可在下方设置", scope: "player", required: true },
  { id: "togglePlay", label: "播放 / 暂停", hint: "播放器内切换播放状态", scope: "player", required: true },
  { id: "removeFavorite", label: "我的喜欢（收藏 / 取消）", hint: "未收藏则添加到「我的喜欢」，已收藏则取消；播放器内生效", scope: "player", required: false },
  { id: "filePrev", label: "上一个文件", hint: "同一作品有多个文件时向前切换", scope: "player", required: false },
  { id: "fileNext", label: "下一个文件", hint: "同一作品有多个文件时向后切换", scope: "player", required: false },
  { id: "closePlayer", label: "关闭播放器", hint: "退出影院播放，回到浏览界面", scope: "player", required: true },
  { id: "authorDrawer", label: "作者栏", hint: "播放器内展开 / 收起当前作者的右侧作品栏", scope: "player", required: true },
  { id: "toggleMute", label: "静音切换", hint: "播放器内静音 / 取消静音", scope: "player", required: false },
  { id: "revealFolder", label: "在文件夹中显示", hint: "打开系统资源管理器并定位当前作品", scope: "player", required: false },
  { id: "toggleAutoplay", label: "自动连播", hint: "开启 / 关闭自动连播", scope: "player", required: false },
  { id: "toggleImmersive", label: "沉浸模式", hint: "隐藏全部控件，只保留作品；再按一次恢复", scope: "player", required: false },
  { id: "playerFullscreen", label: "客户端最大化 / 还原", hint: "等同右上角最大化按钮；保留任务栏，F10", scope: "global", required: false },
  { id: "clientFullscreen", label: "网页全屏（F11）", hint: "铺满屏幕并隐藏任务栏，全局生效", scope: "global", required: false },
  { id: "importWorks", label: "导入作品", hint: "打开导入窗口，选择媒体文件夹导入作品", scope: "global", required: false },
  { id: "togglePin", label: "快速置顶 / 取消置顶", hint: "作者页置顶当前作者；其他页面置顶当前作品/播放中的作品；再按取消", scope: "global", required: false },
  { id: "shortcutHelp", label: "快捷键说明", hint: "弹出全部快捷键及作用（可改键）", scope: "global", required: false }
];

export const DEFAULT_KEYMAP: KeyMap = {
  prevWork: ["w", "ArrowUp"],
  nextWork: ["s", "ArrowDown"],
  seekBack: ["a", "ArrowLeft"],
  seekForward: ["d", "ArrowRight"],
  togglePlay: [" ", "Enter"],
  removeFavorite: ["z"],
  filePrev: ["["],
  fileNext: ["]"],
  closePlayer: ["Escape"],
  authorDrawer: ["f"],
  toggleMute: ["m"],
  revealFolder: ["o"],
  toggleAutoplay: ["l"],
  toggleImmersive: ["i"],
  playerFullscreen: ["F10"],
  clientFullscreen: ["F11"],
  importWorks: ["Mod+i"],
  togglePin: ["p"],
  shortcutHelp: ["?"]
};

export function normalizeKeyToken(raw: string): string {
  const key = String(raw || "");
  if (!key) return "";
  if (key === " " || key === "Spacebar" || key === "Space") return " ";
  if (key === "Esc") return "Escape";
  if (key === "Up") return "ArrowUp";
  if (key === "Down") return "ArrowDown";
  if (key === "Left") return "ArrowLeft";
  if (key === "Right") return "ArrowRight";
  if (key.length === 1) return key.toLowerCase();
  return key;
}

export function normalizeKeymap(raw: unknown): KeyMap {
  const source = raw && typeof raw === "object" ? (raw as Record<string, unknown>) : {};
  const out = {} as KeyMap;
  for (const action of KEY_ACTIONS) {
    const value = source[action.id];
    const list = Array.isArray(value)
      ? value.map((k) => normalizeKeyToken(String(k))).filter(Boolean)
      : DEFAULT_KEYMAP[action.id].slice();
    out[action.id] = [...new Set(list)];
    if (!out[action.id].length && (action.required || action.id === "filePrev" || action.id === "fileNext")) {
      out[action.id] = DEFAULT_KEYMAP[action.id].slice();
    }
    if (action.id === "togglePlay" && !out[action.id].includes("Enter")) out[action.id].push("Enter");
  }
  return out;
}

export function keyFromEvent(e: KeyboardEvent): string {
  if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return "";
  let key = normalizeKeyToken(e.key);
  if (!key) return "";
  if (e.ctrlKey || e.metaKey) key = "Mod+" + key.replace(/^Mod\+/, "");
  else if (e.altKey) key = "Alt+" + key;
  return key;
}

export function keyLabel(key: string): string {
  if (!key) return "未绑定";
  if (key === " ") return "空格";
  if (key === "ArrowUp") return "↑";
  if (key === "ArrowDown") return "↓";
  if (key === "ArrowLeft") return "←";
  if (key === "ArrowRight") return "→";
  if (key === "Escape") return "Esc";
  if (key === "Enter") return "Enter";
  if (key === "Backspace") return "Backspace";
  if (key.startsWith("Mod+")) return "Ctrl/⌘ " + keyLabel(key.slice(4));
  if (key.startsWith("Alt+")) return "Alt " + keyLabel(key.slice(4));
  return key.length === 1 ? key.toUpperCase() : key;
}

