// Slides page reducer (SLD-02, SLD-29). Run: `bun test`.
import { describe, expect, test } from "bun:test";
import { apply, empty, fromSummary, inlineSvg, scale, svgUrl, tooltips } from "./state";

const base = fromSummary({ title: "T", slides: [
  { type: "slide", id: "a", version: 1, error: null },
  { type: "slide", id: "b", version: 1, error: null },
] });

describe("slides state", () => {
  test("summary keeps the declared order", () => expect(base.slides.map((s) => s.id)).toEqual(["a", "b"]));
  test("a newer version replaces only that slide", () => {
    const s = apply(base, { type: "slide", id: "b", version: 2, error: null });
    expect(s.slides.map((x) => x.version)).toEqual([1, 2]);
  });
  test("an error on one slide leaves the others untouched (SLD-29)", () => {
    const s = apply(base, { type: "slide", id: "a", version: 2, error: "slides/a.tsx:1:5: syntax" });
    expect(s.slides[0].error).toContain("a.tsx");
    expect(s.slides[1]).toEqual(base.slides[1]);
  });
  test("stale events are ignored and unknown slides appended", () => {
    expect(apply(base, { type: "slide", id: "a", version: 1, error: "x" })).toBe(base);
    expect(apply(base, { type: "slide", id: "c", version: 1, error: null }).slides).toHaveLength(3);
  });
  test("other events and the empty state are harmless", () => {
    expect(apply(empty, { type: "hello" })).toBe(empty);
    expect(apply(empty, { type: "deck-error", message: "m" }).error).toBe("m");
  });
  test("url carries the version and the scale maps 1920 to the width", () => {
    expect(svgUrl({ id: "a b", version: 3, error: null })).toBe("/api/slides/a%20b.svg?v=3");
    expect(scale(960)).toBe(0.5);
  });
});

describe("inline svg and tooltips (SLD-14)", () => {
  const svg = '<svg xmlns="http://www.w3.org/2000/svg" width="1920" height="1080" viewBox="0 0 1920 1080"><g><title>Deploys · Q4: 420</title><path d="M0 0"/></g></svg>';
  test("the root scales by width and keeps the viewBox", () => {
    const out = inlineSvg(svg, 960);
    expect(out).toContain('viewBox="0 0 1920 1080"');
    expect(out).toContain('width="960"');
    expect(out).not.toContain('height="1080"');
  });
  test("every mark's title is readable as a tooltip", () => expect(tooltips(svg)).toEqual(["Deploys · Q4: 420"]));
});
