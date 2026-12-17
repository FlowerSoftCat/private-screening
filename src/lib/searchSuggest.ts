import { computed, type Ref } from "vue";
import { authorName, authors, boardId, singleWorks, view, works } from "./store";
import type { Author, Work } from "./types";

export interface SearchSuggestions {
  works: Work[];
  authors: Author[];
}

/** 根据当前页面给搜索框提供候选：作者页只给作者名，作者主页只给该作者的作品，其它页面给作品。 */
export function useSearchSuggestions(draft: Ref<string>) {
  return computed<SearchSuggestions>(() => {
    const q = draft.value.trim().toLowerCase();
    if (!q) return { works: [], authors: [] };
    const hitWork = (w: Work) =>
      (w.title || "").toLowerCase().includes(q) ||
      (w.authorName || "").toLowerCase().includes(q) ||
      (w.caption || "").toLowerCase().includes(q) ||
      (w.date || "").includes(q);
    if (view.value === "authors") {
      return { works: [], authors: authors.value.filter((a) => a.name.toLowerCase().includes(q)).slice(0, 8) };
    }
    let pool = works.value;
    if (view.value === "author") pool = works.value.filter((w) => w.authorName === authorName.value);
    else if (view.value === "singles") pool = singleWorks.value;
    else if (view.value === "board" && boardId.value !== "all") pool = works.value.filter((w) => w.shelves.includes(boardId.value));
    const list = pool.filter(hitWork);
    list.sort((a, b) => (b.date || "").localeCompare(a.date || ""));
    return { works: list.slice(0, 8), authors: [] };
  });
}
