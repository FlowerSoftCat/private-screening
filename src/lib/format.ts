import type { SortKey, Work, WorkKind } from "./types";

export function formatBytes(n: number): string {
  if (!n) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const i = Math.min(units.length - 1, Math.floor(Math.log(n) / Math.log(1024)));
  const v = n / Math.pow(1024, i);
  return (v >= 10 || i === 0 ? v.toFixed(0) : v.toFixed(1)) + " " + units[i];
}

export function formatDate(s: string): string {
  if (!s) return "未标日期";
  return s.slice(0, 10).replace(/-/g, ".");
}

export function monthDay(s: string): string {
  if (!s) return "—";
  const p = s.slice(0, 10).split("-");
  return p.length === 3 ? p[1] + "/" + p[2] : s;
}

export function relativeDate(s: string): string {
  if (!s) return "日期未知";
  const t = Date.parse(s + "T00:00:00");
  if (Number.isNaN(t)) return formatDate(s);
  const days = Math.floor((Date.now() - t) / 86400000);
  if (days <= 0) return "今天";
  if (days === 1) return "昨天";
  if (days < 30) return days + " 天前";
  if (days < 365) return Math.floor(days / 30) + " 个月前";
  return Math.floor(days / 365) + " 年前";
}

export function clockTime(ts: number): string {
  const d = new Date(ts);
  const now = new Date();
  const sameDay = d.toDateString() === now.toDateString();
  const hh = String(d.getHours()).padStart(2, "0");
  const mm = String(d.getMinutes()).padStart(2, "0");
  if (sameDay) return "今天 " + hh + ":" + mm;
  return d.getMonth() + 1 + "月" + d.getDate() + "日 " + hh + ":" + mm;
}

export function kindMeta(kind: WorkKind): { label: string; short: string } {
  switch (kind) {
    case "video": return { label: "视频", short: "VIDEO" };
    case "gallery": return { label: "图集", short: "GALLERY" };
    case "image": return { label: "图片", short: "IMAGE" };
    case "live": return { label: "实况", short: "LIVE" };
    case "audio": return { label: "音频", short: "AUDIO" };
    default: return { label: "文件", short: "FILE" };
  }
}

export function authorInitial(name: string): string {
  const s = (name || "").trim().replace(/^[@#.·•\-_\s]+/, "");
  if (!s) return "#";
  const ch = s[0];
  if (/[0-9]/.test(ch)) return "#";
  if (/[A-Za-z]/.test(ch)) return ch.toUpperCase();
  const anchors: Array<[string, string]> = [
    ["A", "阿"], ["B", "八"], ["C", "擦"], ["D", "搭"], ["E", "鹅"], ["F", "发"],
    ["G", "嘎"], ["H", "哈"], ["J", "击"], ["K", "咔"], ["L", "拉"], ["M", "妈"],
    ["N", "拿"], ["O", "哦"], ["P", "啪"], ["Q", "七"], ["R", "然"], ["S", "撒"],
    ["T", "他"], ["W", "挖"], ["X", "西"], ["Y", "呀"], ["Z", "匝"]
  ];
  const coll = new Intl.Collator("zh-Hans-CN", { sensitivity: "base" });
  let hit = "#";
  for (const [letter, anchor] of anchors) {
    if (coll.compare(ch, anchor) >= 0) hit = letter;
  }
  return hit;
}

export const KIND_FILTERS = [
  { id: "all", label: "全部" },
  { id: "video", label: "视频" },
  { id: "gallery", label: "图集" },
  { id: "image", label: "图片" },
  { id: "live", label: "实况" }
] as const;

export const SORTS: Array<{ id: SortKey; label: string }> = [
  { id: "date_desc", label: "最新拍摄日期" },
  { id: "date_asc", label: "最早拍摄日期" },
  { id: "added", label: "最近入库（加入时间）" },
  { id: "files", label: "文件数从多到少" },
  { id: "kind", label: "按类型" },
  { id: "title", label: "标题 A–Z" },
  { id: "author", label: "作者 A–Z" },
  { id: "size", label: "体积从大到小" }
];

export function sortWorks(list: Work[], key: SortKey): Work[] {
  const out = list.slice();
  const coll = new Intl.Collator("zh-Hans-CN", { sensitivity: "base", numeric: true });
  switch (key) {
    case "date_asc":
      out.sort((a, b) => (a.date || "9999").localeCompare(b.date || "9999") || coll.compare(a.title, b.title));
      break;
    case "title":
      out.sort((a, b) => coll.compare(a.title, b.title));
      break;
    case "author":
      out.sort((a, b) => coll.compare(a.authorName, b.authorName) || (b.date || "").localeCompare(a.date || ""));
      break;
    case "size":
      out.sort((a, b) => b.size - a.size);
      break;
    case "added":
      out.sort((a, b) => (b.added || 0) - (a.added || 0));
      break;
    case "files":
      out.sort((a, b) => (b.fileCount || 0) - (a.fileCount || 0) || (b.date || "").localeCompare(a.date || ""));
      break;
    case "kind":
      out.sort((a, b) => (a.kind || "").localeCompare(b.kind || "") || (b.date || "").localeCompare(a.date || ""));
      break;
    default:
      out.sort((a, b) => (b.date || "").localeCompare(a.date || "") || (b.time || "").localeCompare(a.time || ""));
  }
  return out;
}
