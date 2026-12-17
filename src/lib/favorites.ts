import { computed } from "vue";
import type { Work } from "./types";
import { refreshLibrary, shelves, toast } from "./store";
import { manage } from "./manage";

/** 约定：作品库里的“我的喜欢”板块就是收藏夹；没有则退回到名称含“喜欢”的板块。 */
export const favoriteShelf = computed(
  () => shelves.value.find((s) => s.name.trim() === "我的喜欢") || shelves.value.find((s) => s.name.includes("喜欢"))
);

export function isFavorite(work: Work | null | undefined): boolean {
  const shelf = favoriteShelf.value;
  return !!work && !!shelf && work.shelves.includes(shelf.id);
}

/** 第一次收藏时如果库里没有“我的喜欢”，自动建一个，避免按钮看起来没反应。 */
export async function ensureFavoriteShelf(): Promise<boolean> {
  if (favoriteShelf.value) return true;
  try {
    const res = await manage.createShelf("我的喜欢");
    if (res && res.ok === false) return false;
    const ok = await refreshLibrary(true);
    return ok && !!favoriteShelf.value;
  } catch {
    return false;
  }
}

/** favorite=true 加入，false 移除；同名重复操作不会重复写盘。 */
export async function setFavorite(work: Work, favorite: boolean, notify = true): Promise<boolean> {
  let shelf = favoriteShelf.value;
  if (!shelf) {
    const created = await ensureFavoriteShelf();
    shelf = favoriteShelf.value;
    if (!created || !shelf) {
      if (notify) toast("创建「我的喜欢」板块失败", "error");
      return isFavorite(work);
    }
  }
  const was = work.shelves.includes(shelf.id);
  if (was === favorite) {
    if (notify) toast(favorite ? "已经在我的喜欢里" : "不在我的喜欢里", "info");
    return was;
  }
  const next = favorite ? [...work.shelves, shelf.id] : work.shelves.filter((id) => id !== shelf.id);
  const res = await manage.setShelfBinding(work.rel, next);
  if (res && res.ok === false) throw new Error(res.reason || "保存我的喜欢失败");
  // 先本地更新，红心/按钮立即响应；再后台刷新作品库，避免整库重载卡住点击。
  work.shelves = next;
  if (notify) toast(favorite ? "已添加到我的喜欢" : "已从我的喜欢移除", favorite ? "ok" : "info");
  void refreshLibrary(true);
  return favorite;
}

export function addFavorite(work: Work, notify = true): Promise<boolean> {
  return setFavorite(work, true, notify);
}

export function removeFavorite(work: Work, notify = true): Promise<boolean> {
  return setFavorite(work, false, notify);
}

/** 详情页等旧入口仍可按状态切换。 */
export function toggleFavorite(work: Work, notify = true): Promise<boolean> {
  return setFavorite(work, !isFavorite(work), notify);
}
