import { describe, expect, it } from "vitest";
import { formatBytes, formatDate, kindMeta, monthDay, sortWorks, SORTS } from "./format";
import type { Work } from "./types";

function work(patch: Partial<Work>): Work {
  return {
    id: patch.id || "w1",
    authorId: patch.authorId || "a1",
    authorName: patch.authorName || "作者",
    title: patch.title || "标题",
    caption: "",
    date: patch.date || "2026-01-01",
    time: patch.time || "12:00",
    kind: patch.kind || "video",
    ext: "mp4",
    rel: patch.rel || "作者/作品/文件.mp4",
    coverRel: "",
    files: [],
    fileCount: 1,
    size: patch.size || 0,
    shelves: [],
    category: null,
    pinned: false,
    added: patch.added ?? 0,
    inOwnDir: true,
    hasMeta: true,
    ...patch
  };
}

describe("format", () => {
  it("formats bytes with human units", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(10 * 1024)).toBe("10 KB");
    expect(formatBytes(1024 * 1024 * 1.5)).toBe("1.5 MB");
  });

  it("formats dates and month/day defensively", () => {
    expect(formatDate("")).toBe("未标日期");
    expect(formatDate("2026-12-01T10:00:00")).toBe("2026.12.01");
    expect(monthDay("")).toBe("—");
    expect(monthDay("2026-12-01")).toBe("12/01");
  });

  it("maps work kinds", () => {
    expect(kindMeta("video").label).toBe("视频");
    expect(kindMeta("gallery").short).toBe("GALLERY");
    expect(kindMeta("other").label).toBe("文件");
  });

  it("sorts without mutating the source", () => {
    const list = [
      work({ id: "a", date: "2026-01-01", title: "B", size: 10, added: 2 }),
      work({ id: "b", date: "2026-02-01", title: "A", size: 30, added: 3 }),
      work({ id: "c", date: "2026-03-01", title: "C", size: 20, added: 1 })
    ];
    expect(sortWorks(list, "date_desc").map((w) => w.id)).toEqual(["c", "b", "a"]);
    expect(sortWorks(list, "date_asc").map((w) => w.id)).toEqual(["a", "b", "c"]);
    expect(sortWorks(list, "title").map((w) => w.id)).toEqual(["b", "a", "c"]);
    expect(sortWorks(list, "size").map((w) => w.id)).toEqual(["b", "c", "a"]);
    expect(sortWorks(list, "added").map((w) => w.id)).toEqual(["b", "a", "c"]);
    expect(list.map((w) => w.id)).toEqual(["a", "b", "c"]);
    expect(SORTS.map((s) => s.id)).toContain("date_desc");
  });
});
