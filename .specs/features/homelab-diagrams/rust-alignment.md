# Homelab diagrams and the Rust core: alignment analysis

**Date**: 2026-11-29 · **Status**: Analysis (no code moved yet) · **Feature**: `homelab-diagrams` (Done in Python)

## Why

The project is moving its engine into Rust one slice at a time. Each new slice is reused by Python (PyO3), the browser
(wasm worker: editor canvas, playground) and other front ends (slides, MCP). The relevant decisions are recorded in
STATE.md: 2026-11-01 Rust core port, Rust core quality and rich editor platform, and 2026-11-26 slides. The homelab
feature landed in Python on the existing Python pipeline. It already works with every backend, but it cannot run where
there is no Python, so a homelab inventory cannot be previewed or edited in the browser worker. This note sorts each
part of the feature into "already in Rust", "should move" and "stays in Python", and proposes an order with parity
gates.

## What is already shared (no work)

Everything the feature added at the scene level was implemented in both writers, behind the existing parity
contracts:

| Addition | Rust |
|---|---|
| Symbol kinds `folder`, `jack`, `sfp`, `disk`, `cloud` (path geometry) | drawn from scene paths. The geometry is computed in `shapes.py` and reaches `svg.rs` as absolute paths |
| Edge `casing` / `casing_width`, `href` links, label `tracking`, mono font role | `svg.rs` (byte-identical SVG, `bench/svg_png_parity.py`) |
| `TabW`, `TabH`, `Tracking` edit values | `edit_values.rs` allow-list (the canvas can edit them) |
| PNG with nested icons | `png.rs` (resvg). Icon pre-rasterising for big pages is Python-side preparation |
| Text measurement used by every block | `text::measure` through `spinagram.text.measure` |

So rendering a homelab diagram is already Rust-backed. What is Python-only is turning an inventory into elements.

## The key fact: an expansion is an ordinary spec

`Homelab.expand(theme)` turns the inventory into plain model elements (nodes, labels, edges with fixed points, zones)
at absolute positions. The result dumps to an ordinary spec with `yaml_io.dump`. Measured on
`examples/homelab/reference.yaml`:

- The dump has 838 nodes, 24 edges and 2 zones.
- Rendering that dump with `-t homelab` gives the same SVG as rendering the inventory. The only differences are
  coordinates rounded to one decimal by the dump: 172 changed lines in a 558 KB file.

This is the contract across languages: **inventory in, ordinary spec (or model JSON) out**. Any port that produces
the same elements gets CSS, `check`, the edit operations, every backend and the wasm renderer for free, because
those already consume ordinary specs.

## Inventory of the Python modules

| Module | Lines | Nature | Depends on Python-only? | Verdict |
|---|---|---|---|---|
| `inventory.py` (schema, `load`, `validate`, `port_links`, `from_reference`) | 621 | data + validation | no (dataclasses, PyYAML) | **move**: serde types + JSON schema; keep `from_reference` in Python (one-off importer) |
| `place.py` (`plan`, `_device_rows`, `_row`, lanes, `_bridges`, `_balanced`, `cables_cross`) | 608 | pure geometry over measured sizes | no; it measures through `Ctx` (text only) | **move first**: deterministic, no callbacks, the hard part |
| `blocks.py` (`Ctx` + about 30 blocks) | 1026 | emits model elements; colour helpers | `Ctx` writes into a `Diagram` | **move** behind an element sink; keep a thin Python `Ctx` for hand-placed use |
| `flow.py` (flow panels: grid, orthogonal arrows, labels) | 278 | geometry + emission | no | **move** with blocks; arrows could reuse `route.rs` |
| `expand.py` (`expand`, `draw`, `services`, redaction output name) | 287 | glue | yes (mutates `Diagram`, output naming) | **split**: `draw` and `services` move; replacing elements and output naming stay in Python |
| `builder.py` (`Homelab` verbs, `from_yaml`) | 281 | Python authoring API | yes (it is the Python API) | **stays**: builds a `Lab` and hands it to the core |
| `backends/html.py` (page, pan, zoom, search) | 120 | template + JS | no | **move** to `spinagram-core::html` (the slides crate already has `html.rs`); the browser playground can then export the same page |

### Duplication the port should remove

- **Colour maths.** There are three implementations: `blocks.luminance` / `darken_to` / `mix`, `html._luminance` and
  the slides `qa.rs` contrast and palette checks (Rust). Replace them with one `spinagram-core::color` module used by
  blocks, the HTML page and slides QA.
- **Segment crossing.** `place.cables_cross` / `_cross` (axis-aligned proper crossing) and the bridge-aware
  `edge-crossings` rule in `qa.py` compute the same predicate. `route.rs` has segment helpers too. Use one kernel.
  It is discrete on axis-aligned input, so it can be a Verus candidate next to `verified/`.
- **Balanced partition.** `place._balanced` is a min-max contiguous partition (a small DP with deterministic ties).
  It is a natural Verus kernel: integer indices, and with the heights quantised to integers the proof is exact.

## Proposed Rust shape

A new crate `rust/spinagram-homelab` depends on `spinagram-core`; it has no PyO3 or wasm code. It takes over one
stage at a time: H1 the schema, H2 the packer, H3 the blocks, H4 the HTML page. The stages:

```
inventory (YAML text or JSON)
  → spinagram_homelab::load      (serde, the same validation messages as inventory.validate)
  → plan(lab, measurer, theme)   (port of place.plan; measurer = spinagram_core::text)
  → emit(plan, sink)             (port of blocks/flow/draw; sink collects model elements)
  → ModelJson                    (versioned like scene.json; schema published in rust/schema/)
```

- **Bindings.**
  - `spinagram-core-py` exposes `homelab_expand(inventory_json, theme_json, unredacted) -> model_json`, and
    `expand.py` applies the elements to the `Diagram` (it keeps `_clear`, `canvas` and output naming).
  - `spinagram-wasm` (feature `homelab`) exposes `expandHomelab(yaml, theme) -> model_json` for the editor worker.
    A homelab inventory then previews live in the browser like any spec.
- **YAML editing.** `srcmap` / `apply_ops` work on plain-spec keys today. For inventories, the canvas should edit
  the inventory (move a device to another port, add a guest), not the expanded elements. Add homelab ops
  (`set_port`, `add_guest`, `move_guest`) on the same saphyr span machinery, rather than letting the canvas drag
  expanded nodes. Dragged nodes would be overwritten on the next expansion.
- **Theme input.** Blocks read `theme.homelab` (speeds, trunk, `accent.max_luminance`) and the palette. Pass the
  resolved theme as JSON (Python already resolves it), so the crate never reads theme files. This matches
  "fonts and icons come in as bytes" on wasm.

## Order and gates (each step lands only at 100 % parity, Python stays the reference)

| Step | What | Parity harness | Done when |
|---|---|---|---|
| H0 | `Plan` and `ModelJson` serialisation in Python (`plan_json`, `model_json`), golden files from the examples | n/a | goldens for `reference`, `small`, `multi`, `home-self-hosted`-style fixture |
| H1 | Schema in Rust (serde) + `validate` with identical messages; JSON schema published | `bench/homelab_parity.py --schema`: every example and 1,000 seeded mutated inventories give the same errors | 100 % identical |
| H2 | `plan` in Rust (packer, lanes, bridges, `_balanced`, gutters) | `--plan`: identical `Plan` JSON (float formatting via `pyfmt.rs`) on examples + 2,000 seeded random labs (switch count, port mixes, servers, zones) | 100 % identical; `SPINAGRAM_RUST=0` and default suites pass |
| H3 | blocks + flow + draw emission → `ModelJson` | `--model`: identical model JSON; `render_all.sh` SVGs byte-identical in both modes | 100 % identical |
| H4 | HTML page in Rust (`spinagram-core::html`), shared with the playground | byte-identical page per example | identical |
| H5 | wasm `expandHomelab` + inventory edit ops | bun golden tests like `rust/spinagram-wasm/tests/` | the editor previews and edits `type: homelab` live |
| H6 | Verus kernels: `_balanced`, axis-aligned crossing | `verified/` proofs; production calls the proved code | proofs pass in CI |

The random-lab generator is the main new test asset: the packer has many branches (child switches, single and
multiple servers, side columns on or off, SFP ports, LACP uplinks). The examples alone do not cover them.

## What stays in Python, and why

- **The Python API.** `Homelab` verbs and the dataclasses. Python is the API (rust/README.md). Dataclasses convert to
  the JSON the core reads.
- **The reference importer.** `from_reference`, a one-off conversion of the reference project's `build.py` data.
- **Output naming and file I/O.** `-unredacted` naming, the redaction switch from `SPINAGRAM_UNREDACTED`, and
  writing files. These are CLI concerns, the same split as the other slices.
- **Icon pre-rasterising for PNG.** It is preparation before resvg. It could move into `png.rs` later, but it is not
  homelab-specific.

## Risks

- **Float parity.** The packer sums widths from text measurement. Use the same summation order and `pyfmt` rounding
  as `route.rs`, and compare Plan JSON before model JSON so differences are found where they start.
- **Size of `blocks.py`.** About 30 blocks with many small layout constants. Port them mechanically and keep the
  constants in one table (theme JSON or a `consts.rs`) so the two languages cannot drift.
- **wasm budget.** The diagram wasm is about 700 KB gzipped. The homelab crate is geometry only, so the estimate is
  under 100 KB. Measure in H5 and keep it behind a feature, like `slides`.

## Recommendation

Start with H0 to H2 (schema and packer). That is where the logic and the risk are, and it already lets the core plan
labs for any front end. Do H3 next, which unlocks the browser editor. The HTML page (H4) and the Verus kernels (H6)
are independent and can run in parallel with H3. Until H3 lands, the "expansion = ordinary spec" contract lets any
non-Python front end render a homelab from a dumped spec today. The dump is `yaml_io.dump(h)` after
`h.expand(theme)`; there is no CLI flag for it yet, and adding one (`spinagram expand lab.yaml`) is a cheap interim.
