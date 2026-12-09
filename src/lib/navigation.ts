/** 视图导航、查询与详情抽屉状态；与业务数据解耦。 */
import { ref } from "vue";
import type { ViewId, Work } from "./types";
import { ui } from "./preferences";

export const view = ref<ViewId>("overview");
export const boardId = ref("all");
export const authorName = ref("");
export const query = ref("");
export const selectedId = ref("");
export const detailOpen = ref(false);
export const detailList = ref<Work[]>([]);

const navStack: Array<{ view: ViewId; boardId: string; authorName: string }> = [];

export function go(next: ViewId, opts: { boardId?: string; authorName?: string } = {}) {
  const nextBoard = opts.boardId !== undefined ? opts.boardId : boardId.value;
  const nextAuthor = opts.authorName !== undefined ? opts.authorName : authorName.value;
  const same = view.value === next && boardId.value === nextBoard && authorName.value === nextAuthor;
  if (!same) {
    navStack.push({ view: view.value, boardId: boardId.value, authorName: authorName.value });
    if (navStack.length > 40) navStack.shift();
  }
  if (view.value !== next) ui.kind = "all";
  view.value = next;
  if (opts.boardId !== undefined) boardId.value = opts.boardId;
  if (opts.authorName !== undefined) authorName.value = opts.authorName;
  query.value = "";
  closeDetail();
}

export function back() {
  const prev = navStack.pop();
  if (!prev) return;
  if (view.value !== prev.view) ui.kind = "all";
  view.value = prev.view;
  boardId.value = prev.boardId;
  authorName.value = prev.authorName;
  query.value = "";
  closeDetail();
}

export function canBack(): boolean {
  return navStack.length > 0;
}

export function openBoard(id: string) { go("board", { boardId: id }); }
export function openAuthor(name: string) { go("author", { authorName: name }); }

export function closeDetail() {
  detailOpen.value = false;
}
