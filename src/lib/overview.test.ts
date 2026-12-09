import { describe, expect, it } from "vitest";
import { ACCENTS } from "./accents";
import { bumpOverview, overviewEpoch, pickOverview } from "./overview";

interface Item { id: string }
const items: Item[] = Array.from({ length: 20 }, (_, i) => ({ id: "w" + i }));

describe("accents", () => {
  it("has unique ids and valid colors", () => {
    const ids = ACCENTS.map((a) => a.id);
    expect(ids.length).toBeGreaterThanOrEqual(10);
    expect(new Set(ids).size).toBe(ids.length);
    for (const a of ACCENTS) {
      expect(a.color).toMatch(/^#[0-9a-f]{6}$/i);
      expect(a.label.length).toBeGreaterThan(0);
    }
  });
});

describe("overview random batches", () => {
  it("is deterministic for a fixed seed", () => {
    overviewEpoch.value = 12345;
    const a = pickOverview(items, 8).map((x) => x.id);
    const b = pickOverview(items, 8).map((x) => x.id);
    expect(a).toEqual(b);
  });

  it("changes after bump and never mutates the source", () => {
    overviewEpoch.value = 12345;
    const first = pickOverview(items, 8).map((x) => x.id);
    bumpOverview();
    const second = pickOverview(items, 8).map((x) => x.id);
    expect(second).not.toEqual(first);
    expect(items.map((x) => x.id)).toEqual(Array.from({ length: 20 }, (_, i) => "w" + i));
  });

  it("returns at most count items and unique ids", () => {
    const picked = pickOverview(items, 100);
    expect(picked).toHaveLength(items.length);
    expect(new Set(picked.map((x) => x.id)).size).toBe(picked.length);
    expect(pickOverview(items, 0)).toHaveLength(0);
  });
});
