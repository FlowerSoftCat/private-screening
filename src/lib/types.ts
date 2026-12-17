export type WorkKind = "video" | "gallery" | "image" | "live" | "audio" | "other";

export interface FileInfo {
  name: string;
  size: number;
}

export interface WorkAudio {
  file?: string;
  title?: string;
  kind?: string;
  lib?: boolean;
  ref?: string;
}

export interface Work {
  id: string;
  authorId: string;
  authorName: string;
  title: string;
  caption: string;
  date: string;
  time: string;
  kind: WorkKind;
  ext: string;
  rel: string;
  coverRel: string;
  files: FileInfo[];
  fileCount: number;
  size: number;
  shelves: string[];
  category: string | null;
  pinned: boolean;
  added: number | null;
  /** 作品级置顶时间戳（毫秒），来自 work.json 的 pinnedAt。 */
  pinnedAt?: number | null;
  /** 已永久移除视频音轨（work.json 的 audioRemoved）。 */
  audioRemoved?: boolean;
  /** 图文作品目录里附带的背景音轨（work.json 的 audio）。 */
  audio?: WorkAudio[];
  audioCount?: number;
  inOwnDir: boolean;
  hasMeta: boolean;
}

export interface Author {
  id: string;
  name: string;
  count: number;
  coverRel: string;
  latestDate: string;
  pinned: boolean;
  group: string | null;
  /** 来自作品库 data.json 的 profiles（只读）；覆盖层编辑在阶段三叠加。 */
  douyinId?: string;
  douyinUrl?: string;
  note?: string;
}

export interface Shelf {
  id: string;
  name: string;
  icon: string;
  color: string;
  count: number;
}

export interface Stats {
  works: number;
  authors: number;
  singles: number;
  multiAuthors: number;
  shelves: number;
  totalBytes: number;
  latestDate: string;
  byKind: Record<string, number>;
}

export interface Library {
  root: string;
  mediaDir: string;
  works: Work[];
  authors: Author[];
  shelves: Shelf[];
  pins: string[];
  stats: Stats;
  generatedAt: number;
  error: string | null;
}

export type SortKey = "date_desc" | "date_asc" | "title" | "author" | "size" | "added" | "files" | "kind";

export interface HistoryEntry {
  workId: string;
  at: number;
}

export type ViewId = "overview" | "board" | "authors" | "singles" | "author" | "search" | "about";

/** 客户端本地设置（保存在运行目录 settings.json，不写入共享作品库）。 */
export interface AppSettings {
  version: number;
  libraryRoot: string | null;
}

/** 本地覆盖层（运行目录 overrides.json）：第三阶段所有用户自定义的落脚点。 */
export interface ModuleOverride {
  id: string;
  name: string;
  icon: string;
  color: string;
  /** 展示顺序：越小越靠前；0 表示追加到库中板块之后。 */
  order: number;
}

export interface ShelfOverride {
  /** true = 隐藏 / 删除该板块（tombstone），不改库文件。 */
  deleted: boolean;
  name?: string | null;
  icon?: string | null;
  color?: string | null;
  order?: number | null;
}

export interface BindingOverride {
  addShelves: string[];
  removeShelves: string[];
  /** Some 覆盖分类；空串表示清空。 */
  category?: string | null;
}

export interface ProfileOverride {
  douyinId?: string | null;
  douyinUrl?: string | null;
  note?: string | null;
}

export interface Overrides {
  version: number;
  modules: ModuleOverride[];
  shelfOverrides: Record<string, ShelfOverride>;
  bindings: Record<string, BindingOverride>;
  profiles: Record<string, ProfileOverride>;
}
