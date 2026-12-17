import { apiBase, ensureApi } from "./api";

/**
 * 管理类写操作统一走 Rust 本地服务的 /api/write/*，
 * 由桌面端直接读写作品库（data.json / work.json / 媒体文件），
 * 不再依赖外部后端进程。
 */
async function call<T = any>(path: string, init?: RequestInit): Promise<T> {
  await ensureApi();
  const res = await fetch(apiBase() + "/api/write/" + path.replace(/^\/+/, ""), {
    cache: "no-store",
    ...init
  });
  const text = await res.text();
  let data: any = {};
  try { data = text ? JSON.parse(text) : {}; } catch { data = { ok: false, reason: text.slice(0, 200) }; }
  if (!res.ok && data && data.ok === undefined) data.ok = false;
  if (!res.ok && !data.reason) data.reason = "写服务返回 " + res.status;
  return data as T;
}

const json = (body: unknown, method = "POST"): RequestInit => ({
  method,
  headers: { "Content-Type": "application/json" },
  body: JSON.stringify(body ?? {})
});

export interface RegistryShelf { id: string; name: string; icon?: string; color?: string }

export interface ManageResult {
  ok?: boolean;
  reason?: string;
  [key: string]: any;
}

export const manage = {
  backendStatus: async () => {
    await ensureApi();
    const res = await fetch(apiBase() + "/api/backend", { cache: "no-store" });
    return (await res.json()) as { builtin?: boolean; running: boolean; available: boolean; rustWritePaths?: string[]; lastWrite?: [string, string] };
  },

  registry: () => call<{ ok: boolean; registry: any }>("api/registry"),
  setProfile: (key: string, data: { douyinId?: string; douyinUrl?: string; note?: string }) =>
    call<ManageResult>("api/profiles", json({ key, ...data })),
  shelvesMeta: () => call<{ ok: boolean; icons: any[]; colors: any[] }>("api/shelves/meta"),

  createShelf: (name: string, icon = "", color = "") => call<ManageResult>("api/shelves", json({ name, icon, color })),
  updateShelf: (id: string, patch: Record<string, unknown>) => call<ManageResult>("api/shelves/" + encodeURIComponent(id), json(patch, "PATCH")),
  deleteShelf: (id: string) => call<ManageResult>("api/shelves/" + encodeURIComponent(id), { method: "DELETE" }),
  reorderShelves: (ids: string[]) => call<ManageResult>("api/shelves/order", json({ ids })),

  setShelfBinding: (rel: string, shelves: string[]) => call<ManageResult>("api/bindings", json({ rel, shelves })),
  setShelfBindingsBulk: (items: Array<{ rel: string; shelves: string[] }>) => call<ManageResult>("api/bindings/bulk", json({ items })),
  setWorkPin: (rel: string, pinned: boolean) => call<ManageResult>("api/work/pin", json({ rel, pinned })),
  setAuthorPin: (id: string, pinned?: boolean) => call<ManageResult>("api/pins", json(pinned === undefined ? { id } : { id, pinned })),

  authorGroups: (payload: Record<string, unknown>) => call<ManageResult>("api/author-groups", json(payload)),
  linkAlias: (main: string, alt: string) => call<ManageResult>("api/aliases", json({ main, alt })),
  unlinkAlias: (id: string) => call<ManageResult>("api/aliases/" + encodeURIComponent(id), { method: "DELETE" }),
  switchMainAlias: (main: string, alt: string) => call<ManageResult>("api/aliases/switch-main", json({ main, alt })),
  renameAuthor: (from: string, to: string) => call<ManageResult>("api/authors/rename", json({ from, to })),
  mergeAuthors: (main: string, alts: string[], keepAliases = false) => call<ManageResult>("api/authors/merge", json({ main, alts, keepAliases })),

  editWork: (payload: { rel: string; title?: string; author?: string; renameFiles?: boolean; applyAuthorToAll?: boolean }) =>
    call<ManageResult>("api/work/edit", json(payload)),
  deleteWork: (rel: string) => call<ManageResult>("api/work/delete", json({ rel })),
  deleteAuthor: (name: string) => call<ManageResult>("api/author/delete", json({ name })),

  scanArchive: (fresh = false) => call<ManageResult>("api/archive/scan" + (fresh ? "?fresh=1" : "")),
  applyArchive: (authors?: string[]) => call<ManageResult>("api/archive/apply", json({ authors })),
  cleanOrphans: () => call<ManageResult>("api/archive/clean-orphans", json({})),
  classifyScan: () => call<ManageResult>("api/classify/scan"),
  classifyApply: (groups?: Array<{ dir: string; core: string }>) => call<ManageResult>("api/classify/apply", json({ groups })),

  importPreview: (src: string) => call<ManageResult>("api/import/preview", json({ src })),
  importApply: (src: string, mode: "copy" | "move", target?: string, skipDuplicates = true) => call<ManageResult>("api/import/apply", json({ src, mode, target, skipDuplicates })),

  dupList: () => call<ManageResult>("api/dups"),
  cleanDups: (rels: string[]) => call<ManageResult>("api/dups/clean", json({ rels })),

  addWorkBgm: (rel: string, files: string[], mode: "copy" | "move" = "copy") => call<ManageResult>("api/work/bgm", json({ rel, files, mode })),
  removeWorkBgm: (rel: string, file: string) => call<ManageResult>("api/work/bgm/remove", json({ rel, file })),

  /** 让 Rust 重新扫描媒体目录（fresh=1 强制重建缓存），返回最新文件清单。 */
  rescan: () => call<ManageResult>("api/scan?fresh=1")
};
