import { describe, expect, it } from "vitest";
import { DEFAULT_KEYMAP, KEY_ACTIONS, keyLabel, normalizeKeymap, normalizeKeyToken } from "./keymap";

describe("keymap", () => {
  it("normalizes aliases and case", () => {
    expect(normalizeKeyToken("Esc")).toBe("Escape");
    expect(normalizeKeyToken("Up")).toBe("ArrowUp");
    expect(normalizeKeyToken("A")).toBe("a");
    expect(normalizeKeyToken("Spacebar")).toBe(" ");
  });

  it("falls back to defaults and dedupes", () => {
    const map = normalizeKeymap({ prevWork: ["W", "w", "ArrowUp"] });
    expect(map.prevWork).toEqual(["w", "ArrowUp"]);
    expect(map.closePlayer).toEqual(DEFAULT_KEYMAP.closePlayer);
    expect(map.authorDrawer).toEqual(["f"]);
  });

  it("keeps required actions bound and preserves file-switch defaults", () => {
    const map = normalizeKeymap({ prevWork: [], filePrev: [] });
    expect(map.prevWork.length).toBeGreaterThan(0);
    expect(map.filePrev).toEqual(DEFAULT_KEYMAP.filePrev);
  });

  it("renders readable key labels", () => {
    expect(keyLabel(" ")).toBe("空格");
    expect(keyLabel("ArrowLeft")).toBe("←");
    expect(keyLabel("Escape")).toBe("Esc");
    expect(keyLabel("a")).toBe("A");
    expect(keyLabel("Mod+k")).toBe("Ctrl/⌘ K");
    expect(keyLabel("")).toBe("未绑定");
  });

  it("defines every action exactly once", () => {
    const ids = KEY_ACTIONS.map((a) => a.id);
    expect(new Set(ids).size).toBe(ids.length);
    for (const id of ids) expect(DEFAULT_KEYMAP[id]).toBeDefined();
  });
});
