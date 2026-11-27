// The slides wasm renders the shared element tree to the same SVG bytes as the native renderer (design §7, W3).
// Build first: bash rust/spinagram-wasm/build.sh
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
// eslint-disable-next-line @typescript-eslint/no-require-imports
const wasm = require("../pkg-node-slides/spinagram_wasm.js");
import { renderDeck } from "../../../web/src/slides/browserRuntime";

const D = join(import.meta.dir, "../../spinagram-slides/tests/data");
const text = (p: string) => readFileSync(join(D, p), "utf8");

describe("slidesRender", () => {
  for (const f of ["NotoSans-Regular.ttf", "NotoSans-Bold.ttf"]) wasm.slidesRegisterFont(new Uint8Array(readFileSync(join(D, "fonts", f))));
  const tree = text("slides/tree.json");
  const css = text("slides/tree.css.json");

  test("preview SVG equals the native golden byte for byte", () => {
    const out = JSON.parse(wasm.slidesRender("demo", tree, css, true, 0));
    expect(out.svg).toBe(text("slides/golden/tree.svg"));
    expect(out.findings).toEqual([]);
  });

  test("a slide renders well inside one 60 fps frame and ids are stable across times", () => {
    wasm.slidesRender("demo", tree, css, true, 0); // warm
    const t0 = performance.now();
    const a = JSON.parse(wasm.slidesRender("demo", tree, css, true, 0));
    const ms = performance.now() - t0;
    const b = JSON.parse(wasm.slidesRender("demo", tree, css, true, 250));
    console.log(`slidesRender: ${ms.toFixed(1)} ms/slide`);
    expect(ms).toBeLessThan(16);
    expect(a.slide.nodes.map((n: { id: string }) => n.id)).toEqual(b.slide.nodes.map((n: { id: string }) => n.id));
    expect(b.slide.t_ms).toBe(250);
  });

  test("an invalid tree throws with the reason", () => {
    expect(() => wasm.slidesRender("d", '{"type":"div","children":[{"type":"p","id":"x"},{"type":"p","id":"x"}]}', "[]", false, 0)).toThrow(/duplicate element id/);
  });
});

// W2: the browser path. React runs in this JS engine (the page would use a Web Worker), the tree goes to the wasm, and the SVG
// must equal what the native deck renderer wrote for the same deck (fixture made by tests/test_slides_serve.py).
describe("browser runtime + wasm = native", () => {
  const fx = JSON.parse(readFileSync(join(import.meta.dir, "golden/slides-basic.json"), "utf8"));
  const runtime = readFileSync(join(import.meta.dir, "../../spinagram-slides-js/runtime/runtime.js"), "utf8");

  test("every slide of the example deck renders to the native SVG bytes, with the page's timers untouched", async () => {
    const before = globalThis.setTimeout;
    const out = await renderDeck(runtime, fx.bundle, wasm);
    expect(globalThis.setTimeout).toBe(before);
    expect(out.map((s) => s.id)).toEqual(Object.keys(fx.svgs).sort((a, b) => fx.bundle.config.slides.findIndex((x: { id: string }) => x.id === a) - fx.bundle.config.slides.findIndex((x: { id: string }) => x.id === b)));
    for (const s of out) {
      expect(s.error).toBeNull();
      expect(s.svg).toBe(fx.svgs[s.id]);
    }
  });

  test("a missing data id is reported on that slide only", async () => {
    const bad = JSON.parse(JSON.stringify(fx.bundle));
    bad.data.facts.facts = {};
    const out = await renderDeck(runtime, bad, wasm);
    expect(out.find((s) => s.id === "kpis")?.error).toContain("data-missing");
    expect(out.find((s) => s.id === "title")?.svg).toBe(fx.svgs.title);
  });
});

describe("slidesHtml", () => {
  test("returns the document with stable ids and the example badge", () => {
    const html = wasm.slidesHtml("demo", text("slides/tree.json"), true);
    expect(html).toContain('<h1 id="demo/h1[0]"');
    expect(html).toContain("sp-example");
  });
});
