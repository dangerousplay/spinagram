// The opt-in homelab exports (feature `homelab`, pkg-node is built with it): an inventory expands in the browser to
// the same spec the server's expansion gives. Goldens from tests/gen_homelab_golden.py. Build first: build.sh
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
// eslint-disable-next-line @typescript-eslint/no-require-imports
const wasm = require("../pkg-node/spinagram_wasm.js");

const ROOT = join(import.meta.dir, "..", "..", "..");
const G = join(import.meta.dir, "golden", "homelab");
const read = (name: string) => readFileSync(join(G, name), "utf8");

/** The theme JSON with every font file it names registered under that (repo-relative) name. */
function theme(name: string): string {
  const json = read(`${name}.theme.json`);
  const t = JSON.parse(json);
  const files = new Set<string>([...t.fallbacks, ...Object.values(t.fonts).flatMap((ws) => Object.values(ws as object))]);
  for (const f of files) if (f) wasm.registerFont(f, new Uint8Array(readFileSync(join(ROOT, f))));
  return json;
}

describe("expandHomelab", () => {
  for (const th of ["homelab", "homelab-light"]) {
    for (const lab of ["small", "reference"]) {
      test(`${lab} in ${th}: the same spec as the server`, () => {
        const t0 = performance.now();
        const got = JSON.parse(wasm.expandHomelab(read(`${lab}.inventory.json`), theme(th), 2400, false));
        const ms = performance.now() - t0;
        expect(got).toEqual(JSON.parse(read(`${lab}.${th}.expanded.json`)));
        console.log(`expandHomelab ${lab} ${th}: ${ms.toFixed(1)} ms, ${got.nodes.length} nodes`);
      });
    }
  }

  test("an invalid inventory throws the loader's message", () => {
    expect(() => wasm.validateHomelab(JSON.stringify({ vlans: [{ key: "a", name: "A" }, { key: "a", name: "B" }] })))
      .toThrow("homelab inventory: VLAN 'a' is listed twice");
    expect(() => wasm.validateHomelab(JSON.stringify({ devices: [{ id: "x", name: "X", vlan: "nope" }] })))
      .toThrow("homelab inventory: 'x' uses unknown VLAN 'nope'");
    expect(JSON.parse(wasm.validateHomelab(read("small.inventory.json")))).toHaveProperty("switches");
  });
});

describe("htmlPage", () => {
  test("a dark page with a search box when there are services", () => {
    const page: string = wasm.htmlPage("<svg/>", "Lab & co", "#0b0f15", JSON.stringify([{ name: "Grafana", target: "x" }]));
    expect(page.startsWith("<!doctype html>\n")).toBe(true);
    expect(page).toContain("<title>Lab &amp; co</title>");
    expect(page).toContain('id="q"');
    expect(page).toContain('const SERVICES=[{"name": "Grafana", "target": "x"}];');
  });
});
