# Slides Tasks

**Design**: `.specs/features/slides/design.md` · **Spec**: `spec.md` · **Context**: `context.md` · **Spike**: `.specs/research/slides-spike-results.md`
**Status**: M0 Done (2026-11-26) · M1 Done (2026-11-27) · M2 Done (2026-11-27; slides wasm 1.63 MB gz, budget 1.7 MB) · M3 Done (2026-11-27; open: font-missing end to end) · M4 Done (2026-11-27; P1-P6) · M2–M6 Planned
**M1 progress**: T1–T18 done (T17 `deck serve`: server SVG + SSE + Slides page; verified with a live run). V-01..V-03 fixed.

## Execution Protocol

Implement with `tlc-spec-driven` (Execute): one task, one commit (conventional commits, no attribution lines), gate before commit,
no silent test deletion, `SPEC_DEVIATION` markers where design is not followed. Never push.

**Memory safety on this machine (it freezes instead of OOM-killing):** every cargo/pytest/bun/wasm build runs through
`CAP="<repo-parent>/…/scripts/capped"` as `$CAP -m 6G -- <cmd>` with `cargo … -j 4`. Exit 137 is a result to record, not to retry larger.

**Hygiene gate (every commit):** `git grep -nI -i -E "sicr[e]di|devcons[o]le|\bser c[a]s|ep[e]pa"` prints nothing. Examples are neutral ("Example Co", synthetic numbers).

## Test Coverage Matrix (no `.specs/codebase/TESTING.md` exists; this table is the project's for slides)

| Code layer | Test type | Location | Run |
|---|---|---|---|
| `rust/spinagram-slides` (IR, layout adapter, HTML, SVG, charts, QA) | unit + golden + parity | `#[cfg(test)]`, `rust/spinagram-slides/tests/` + `tests/data/slides/` | quick-rust |
| `rust/spinagram-slides-js` (oxc, linker, Boa host, data, deck loader) | unit + integration | same pattern | quick-rust |
| PyO3 + Python (`backends/slides_pptx.py`, CLI, server) | integration | `tests/test_slides_*.py` | quick-py |
| Slide component library (TSX) | integration through the host | `slides-lib/` + `tests/test_slides_components.py` | quick-py |
| wasm exports | integration (bun) | `rust/spinagram-wasm/tests/slides.test.ts` | wasm gate |
| Docs/specs | none | - | hygiene gate |

## Gate Check Commands

| Gate | Command |
|---|---|
| quick-rust | `cd rust && $CAP -m 6G -- cargo test -j 4 -p spinagram-slides -p spinagram-slides-js` |
| full-rust | `cd rust && $CAP -m 6G -- cargo test -j 4 --workspace && $CAP -m 6G -- cargo clippy -j 4 --workspace --exclude spinagram-core-py --all-targets -- -D warnings && cargo deny check` |
| quick-py | `$CAP -m 6G -- uv run --all-extras pytest -q tests/test_slides_*.py` |
| full-py | `$CAP -m 6G -- uv run --all-extras pytest -q` and `SPINAGRAM_RUST=0 …` (existing suite stays green, golden diagram SVGs byte-identical) |
| parity | `$CAP -m 6G -- uv run --all-extras python rust/bench/svg_png_parity.py --svg-only` (diagram SVG bytes unchanged) |
| wasm | `cd rust && $CAP -m 6G -- cargo build -j 4 -p spinagram-wasm --target wasm32-unknown-unknown --release` (+ `--features slides` from M2) |
| hygiene | `git grep -nI -i -E "sicr[e]di|devcons[o]le|\bser c[a]s|ep[e]pa"` → empty |

---

## Execution Plan

```
M0 spike:   S1 → S2 ─┐
                  S3 ─┤
                  S4 ─┼→ S8 → S9 (decision)
            S1 → S5 → S6 ┤
                  S7 ────┘
M1 slice:   T1 → T2 → T3 → T4 → T5 ─────────────┐
            T6 → T7 → T8 → T9 ──────────────────┼→ T10 → T11 → T12 ─┐
                                   T4 ──────────┘          T13 → T14 ┼→ T16 → T17 → T18
                                   T4 → T15 ─────────────────────────┘
```

### Cross-check (diagram vs `Depends on`)

| Task | Depends on (task text) | Diagram predecessors | OK |
|---|---|---|---|
| T2 | T1 | T1 | yes |
| T3 | T2 | T2 | yes |
| T4 | T3 | T3 | yes |
| T5 | T4 | T4 | yes |
| T7 | T6 | T6 | yes |
| T8 | T7 | T7 | yes |
| T9 | T8, T3 | T8 (and T4 path via T3) | yes |
| T10 | T4, T9 | T4, T9 | yes |
| T11 | T10 | T10 | yes |
| T12 | T11 | T11 | yes |
| T13 | T4 | T4 | yes |
| T14 | T13, T11 | T13 (joins T11 chain) | yes |
| T15 | T4 | T4 | yes |
| T16 | T12, T14, T15, T5 | all joins | yes |
| T17 | T16 | T16 | yes |
| T18 | T17 | T17 | yes |

### Test co-location validation

| Task | Creates | Required test | Tests field | OK |
|---|---|---|---|---|
| T1 | IR types | unit | unit | yes |
| T2 | adapter | unit + parity | unit | yes |
| T3, T4, T5 | HTML/IR/SVG | unit + golden | unit | yes |
| T6, T7, T9 | oxc/Boa/deck | unit + integration | unit | yes |
| T8 | TSX library | integration | integration | yes |
| T10–T12, T14 | PyO3/PPTX | integration | integration | yes |
| T13, T15 | chart geometry, QA | unit | unit | yes |
| T16–T18 | CLI/server/e2e | integration | integration | yes |

---

# M0: spike (Done)

Spike code is outside the shipped package: `rust/spikes/slides-layout/` (own `[workspace]`, ignored by wheels and by the main workspace).
Results: `.specs/research/slides-spike-results.md`. Decision recorded in `STATE.md`.

| ID | What | Done when | Status |
|---|---|---|---|
| S1 | Three neutral reference slides + Chromium box harness (`reference/chromium_boxes.py`, `compare.py`) | boxes JSON committed, negative control fails | Done |
| S2 | Takumi probe (measure + `paint_tree`) | box diff + ms + paint document inspected | Done |
| S3 | Blitz probe | box diff + ms | Done |
| S4 | Minimal Taffy + Parley prototype (scraper + lightningcss cascade) | box diff + ms + LOC | Done |
| S5 | React 19 + reconciler in Boa with virtual-clock host | counter, Suspense, 12-slide timing | Done |
| S6 | Animation probe (`@keyframes`, `transition`) | box at t = 0/250/500, ignored declarations | Done |
| S7 | WASM size + time for Takumi and Blitz | numbers in results | Done (own engine not built) |
| S8 | rolldown as library linker | see results R6 | Done |
| S9 | Results file, decision rule applied, STATE/context/spec updated | engine recorded | Done |

---

# M1: MVP vertical slice (deck.tsx + 1–2 slides → native render → SVG preview + editable PPTX + one native chart + `deck check`)

### T1: Slide IR crate and schema
**What**: New workspace crate `spinagram-slides` with the IR types (`SlideIr`, `IrNode`, `Paint`, `TextRun`, `Finding`, `Provenance`) and a published JSON schema.
**Where**: `rust/spinagram-slides/src/ir.rs`, `rust/Cargo.toml`, `rust/schema/slide.schema.json`, `rust/DEPENDENCIES.md`
**Depends on**: None · **Reuses**: `spinagram-core` scene schema pattern (`schemars`, stale-file test)
**Requirement**: SLD-05, SLD-28 (seams: stable id, transform, opacity)
**Done when**:
- [ ] Types serialise to the design §5.1 shape; `id`, `transform`, `opacity` are mandatory fields
- [ ] Schema file is generated and a test fails when stale (`UPDATE_SCHEMA=1`)
- [ ] clippy `-D warnings` and `cargo deny check` pass; DEPENDENCIES.md rows for new crates
**Tests**: unit · **Gate**: full-rust

### T2: LayoutEngine trait and Takumi adapter
**What**: `LayoutEngine` trait (design §4.3) and `TakumiEngine` returning our `PaintDoc` at `t_ms`; fonts registered from bytes; the three spike slides become a permanent parity fixture.
**Where**: `rust/spinagram-slides/src/layout.rs`, `src/layout/takumi.rs`, `tests/data/slides/ref/`, `tests/layout_parity.rs`
**Depends on**: T1 · **Reuses**: spike `compare.py` metric (ported to Rust test)
**Requirement**: SLD-05, SLD-06
**Done when**:
- [ ] Only `takumi.rs` names Takumi types; versions pinned with `=`
- [ ] Parity test: box error ≤ 2 px and equal line counts on the three slides vs committed Chromium boxes
- [ ] `t_ms = 250` on the animation fixture moves the box (100 → 200 px)
**Tests**: unit · **Gate**: quick-rust then full-rust

### T3: Element tree to HTML + CSS with stable ids
**What**: Convert the element tree (§5.3) to HTML + CSS strings; stable id rule (§5.2); theme tokens → custom properties; lightningcss pass keeping a `CssModel` (keyframes, transitions).
**Where**: `rust/spinagram-slides/src/html.rs`, `src/css.rs`
**Depends on**: T2 · **Reuses**: neutral default theme tokens (new `slides` section of the default theme)
**Requirement**: SLD-03, SLD-04
**Done when**:
- [ ] `style` objects become declarations; `className` becomes `class`; ids stable across two renders and `t`
- [ ] `@keyframes`/`transition` are recorded in `CssModel` and not dropped
- [ ] `var(--sp-*)` resolves from the theme tokens; light/dark swap changes only the token block (token block emitted by `css::token_css`; theme loading is Python-side, T10)
**Tests**: unit · **Gate**: quick-rust

### T4: IR builder from the paint document
**What**: `PaintDoc` + element metadata → `SlideIr` (boxes, text runs per line, table/cell nodes, opacity, transform, ids, `unsupported` list).
**Where**: `rust/spinagram-slides/src/ir_build.rs`
**Depends on**: T3 · **Reuses**: T2 fixtures
**Requirement**: SLD-05, SLD-06, SLD-19
**Done when**:
- [ ] Every element with an `id` has one IR node; text runs keep engine line breaks
- [ ] Gradient/clip-path/mask/non-translate transform/text-stroke are listed in `unsupported` with the property
- [ ] Tables produce `table` + `cell` nodes with row/col
**Tests**: unit · **Gate**: quick-rust

### T5: SVG writer and goldens
**What**: `render_svg(&SlideIr) -> String` (rects with radius/border/shadow-less fill, `<text>` per run with registered font, opacity, translate).
**Where**: `rust/spinagram-slides/src/svg.rs`, `tests/data/slides/golden/*.svg`
**Depends on**: T4 · **Reuses**: `pyfmt.rs` number formatting and escaping
**Requirement**: SLD-01, SLD-10 (preview)
**Done when**:
- [ ] Goldens for the three fixture slides are byte-compared; regenerate only with an env flag
- [ ] PNG of the SVG differs from the Chromium screenshot by ≤ 2.5 % mean on text/card slides: **moved to M3 D2** (the harness needs resvg/Chromium; T5 checked the three goldens by eye in Chromium instead, recorded in STATE)
**Tests**: unit · **Gate**: quick-rust

### T6: TSX compiler and module linker
**What**: New crate `spinagram-slides-js` with oxc (parse, TS strip, JSX automatic runtime) and the registry linker; per-file diagnostics.
**Where**: `rust/spinagram-slides-js/src/compile.rs`, `src/link.rs`
**Depends on**: None · **Reuses**: spike R6 outcome
**Requirement**: SLD-28, SLD-29
**Done when**:
- [ ] `.tsx`/`.ts` → ES module with relative imports resolved inside the deck folder only (no escape, no node builtins)
- [ ] Syntax errors yield `file:line:col` diagnostics, other modules still compile
- [ ] DEPENDENCIES.md rows for oxc crates and (if used) rolldown; `cargo deny` passes
**Tests**: unit · **Gate**: full-rust

### T7: Boa host, virtual clock and runtime bundle
**What**: `Host` with the deterministic event loop (§4.4), the committed `runtime.js` (React 19.2 + reconciler + host config) and its build script.
**Where**: `rust/spinagram-slides-js/src/host.rs`, `runtime/{host.js,entry.js,runtime.js,LICENSES}`, `scripts/build-slides-runtime.sh`
**Depends on**: T6 · **Reuses**: spike `boa-probe`
**Requirement**: SLD-28
**Done when**:
- [ ] Spike checks reproduced as tests: counter 0/1/2/4 at 0/300/600/1000 ms, Suspense, error → `slide-runtime-error`
- [ ] `run_until_settled` reports `pending-timers`; no wall-clock call (grep test on `host.js`)
- [ ] CI step rebuilds the runtime and fails on diff
**Tests**: unit · **Gate**: full-rust

### T8: Slide component library (minimal)
**What**: `Frame`, `Card`, `Stat`, `Text`, `Table` (+ `Tag`) in TSX with CSS from tokens; exports semantics via `data-sp-*`.
**Where**: `slides-lib/*.tsx`, `slides-lib/slides.css`, `tests/test_slides_components.py`
**Depends on**: T7 · **Reuses**: neutral theme tokens
**Requirement**: SLD-24 (partial), SLD-04
**Done when**:
- [ ] Each component renders through the host to an element tree and to IR without `unsupported` findings
- [ ] Library is compiled by the same oxc pipeline into the runtime
**Tests**: integration · **Gate**: quick-py

### T9: Deck loader and data accessors
**What**: `defineDeck` evaluation; sources `facts` (existing format), `csv`, `json`; `fact/csv/json` accessors; generated `data.d.ts`; `DataMissing` diagnostics; provenance; `example` badge.
**Where**: `rust/spinagram-slides-js/src/deck.rs`, `src/data.rs`
**Depends on**: T8, T3 · **Reuses**: `facts.py` file format (Python passes parsed facts as JSON)
**Requirement**: SLD-15, SLD-16, SLD-17
**Done when**:
- [ ] Removing an id fails with slide name and id; non-numeric CSV cell fails with file/row/column
- [ ] Provenance entries recorded per use; `example: true` adds the badge element
**Tests**: unit · **Gate**: quick-rust

### T10: PyO3 `slides` feature
**What**: `_core.slides_render(folder, t_ms) -> json`, `slides_check`, diagnostics as data; Python wrapper `spinagram/slides.py`.
**Where**: `rust/spinagram-core-py/src/slides.rs`, `src/spinagram/slides.py`, `tests/test_slides_bridge.py`
**Depends on**: T4, T9 · **Reuses**: existing PyO3 module and `rust.py` loader
**Requirement**: SLD-28
**Done when**:
- [ ] A 1-slide fixture deck returns IR JSON validating against the schema
- [ ] Existing suite unaffected in both `SPINAGRAM_RUST` modes
**Tests**: integration · **Gate**: quick-py then full-py

### T11: PPTX writer: boxes and text
**What**: `backends/slides_pptx.py`: IR → autoshapes with fill/border/radius, text frames with runs and explicit breaks, pictures, notes with provenance; `SlideXml` layer with `append_timing` hook.
**Where**: `src/spinagram/backends/slides_pptx.py`, `tests/test_slides_pptx.py`
**Depends on**: T10 · **Reuses**: `backends/pptx.py` helpers
**Requirement**: SLD-05, SLD-06, SLD-07, SLD-09
**Done when**:
- [ ] Round-trip (python-pptx): shape/text counts and positions match IR within 1 px; zero pictures except declared
- [ ] Unsupported CSS present and not `data-export="image"` fails the build
**Tests**: integration · **Gate**: quick-py

### T12: PPTX native table and bullets
**What**: `table` + `cell` nodes → native table; CSS bullets → paragraph bullets.
**Where**: `src/spinagram/backends/slides_pptx.py`
**Depends on**: T11
**Requirement**: SLD-05, SLD-08
**Done when**:
- [ ] Table cell text, fills and column widths match IR; list items are paragraphs with bullets
**Tests**: integration · **Gate**: quick-py

### T13: Chart geometry (column) and SVG drawing
**What**: `layout_chart` for the column chart with average line, highlighted bar, value labels; SVG drawing from it; `<Chart>` host type in the library.
**Where**: `rust/spinagram-slides/src/chart.rs`, `slides-lib/Chart.tsx`
**Depends on**: T4 · **Reuses**: theme categorical palette
**Requirement**: SLD-10 (column), SLD-11, SLD-13
**Done when**:
- [ ] Plot rect, ticks, bar rects and annotation positions are returned as data; vectors tested
- [ ] SVG golden for the chart slide; ids stable
**Tests**: unit · **Gate**: quick-rust

### T14: PPTX native chart + annotations
**What**: python-pptx column chart with data embedded, manual inner plot layout from `ChartLayout`, annotation shapes (reference line, highlight, value labels) positioned from the same numbers.
**Where**: `src/spinagram/backends/slides_pptx.py`, `tests/test_slides_pptx.py`
**Depends on**: T13, T11
**Requirement**: SLD-10, SLD-11
**Done when**:
- [ ] Chart object present with workbook; annotation shapes within 2 px of the IR positions at 1920 px
- [ ] Opens without repair prompt (XML validation + LibreOffice conversion smoke, skipped without `soffice`)
**Tests**: integration · **Gate**: quick-py

### T15: QA rules (overlap, outside, unsupported-css, animation, data)
**What**: `qa.rs` rules from design §4.9 for the M1 set (`text-overlap`, `outside`, `unsupported-css`, `animation-not-exported`, `font-missing`, `data-missing`, `slide-not-settled`).
**Where**: `rust/spinagram-slides/src/qa.rs`, fixtures of known-bad slides
**Depends on**: T4
**Requirement**: SLD-18 (overlap, outside), SLD-19, SLD-21
**Done when**:
- [ ] Each known-bad fixture yields its expected finding; fixed versions pass (0 false negatives)
- [ ] `data-qa="decor"` opt-out honoured
**Tests**: unit · **Gate**: quick-rust

### T16: CLI `deck build|check|new`
**What**: extend `cli.py`: folder argument → new mode, `.yaml` argument → old mode; `build -f svg|png|pptx`, `check` exit codes, `new` scaffold.
**Where**: `src/spinagram/cli.py`, `src/spinagram/slides.py`, `src/spinagram/data/slides_template/`, `tests/test_slides_cli.py`
**Depends on**: T12, T14, T15, T5
**Requirement**: SLD-01, SLD-21, SLD-25 (scaffold)
**Done when**:
- [ ] `deck new demo && deck check demo && deck build demo -f pptx` works on a temp folder; exit codes per SLD-21
- [ ] `deck deck.yaml` behaves exactly as before (existing deck tests unchanged)
**Tests**: integration · **Gate**: full-py

### T17: `deck serve` (server SVG preview)
**What**: slide endpoints + SSE `slide` events in `ui/server.py`; a Slides page in the SPA listing slides at 1920×1080 scaled; per-slide error payload.
**Where**: `src/spinagram/ui/server.py`, `web/src/slides/`, `tests/test_slides_serve.py`
**Depends on**: T16
**Requirement**: SLD-01, SLD-02 (via file watch), SLD-29
**Done when**:
- [ ] Editing a slide file emits an event with new SVG within 1 s in the test; a compile error is shown on that slide only
- [ ] `bun test` and `bun run build` pass (CI builds the bundle)
**Tests**: integration · **Gate**: full-py + web build

### T18: M1 acceptance: example deck, docs, STATE
**What**: neutral two-slide example deck (`examples/slides-basic/`), docs page, M1 acceptance test, STATE.md lessons, tasks status.
**Where**: `examples/slides-basic/`, `docs/`, `tests/test_slides_e2e.py`, `.specs/`
**Depends on**: T17
**Requirement**: all M1 items
**Done when**:
- [ ] e2e: check → build svg + pptx; PPTX has native text, a table and one native chart; hygiene gate clean
- [ ] Full gate: full-rust, full-py (both modes), parity, wasm gate
**Tests**: integration · **Gate**: full-py + full-rust + wasm

---

# M2: Browser preview in WASM (preview = export)

| ID | What | Where | Depends | Gate |
|---|---|---|---|---|
| W1 | `spinagram-wasm` feature `slides`: `renderSlide(tree, css, t)`, fonts from bytes, Takumi without rayon | `rust/spinagram-wasm` | T18 | wasm + bun |
| W2 | Browser runtime: load `runtime.js` + deck modules, same `host.js` in a worker, tree → WASM | `web/src/slides/` | W1 | bun test |
| W3 | Native vs WASM identity test (same tree → same SVG bytes) | `tests/` + bun | W1 | quick-py + bun |
| W4 | Hot reload of one slide ≤ 1 s, per-slide error, light/dark switch, HTML-fallback toggle | `web/` | W2 | bun |
| W5 | Size/time budget in CI (**≤ 1.7 MB gzip**, measured 1.63 MB after the size pass in slides-spike-results.md; ≤ 16 ms/slide measured 4-6 ms) | `.github/workflows/ci.yml` | W1 | CI |

M2 notes (2026-11-27): W1/W2/W3 landed in one commit (they share the render pipeline and fixtures). The slides wasm is built by
`rust/spinagram-wasm/build.sh` (feature `slides`, opt-level s) into `web/src/wasm-slides` and is only loaded by the Slides page
worker; the diagram wasm stays 698 KB gz. The browser runs React in a sandboxed scope (`web/src/slides/browserRuntime.ts`:
`with`-scoped globals, `setImmediate`/`MessageChannel` hidden so React's scheduler uses the virtual timers) and the result equals
the native SVG byte for byte on the example deck (`rust/spinagram-wasm/tests/slides.test.ts`, fixture from `tests/test_slides_serve.py`).
W4: hot reload measured under 1 s (pytest), per-slide errors, light/dark through `PUT /api/deck/mode`, browser-DOM fallback in an
iframe; verified in Chromium (server, browser WASM, dark, DOM fallback). Open: shrink the slides wasm (wasm-opt -Oz, drop unused
spinagram-core parts) toward 1.7 MB.

# M3: Remaining P1 (charts, QA, data)

Progress: C1-C7 landed in one commit (one geometry rewrite, ten chart types; example deck slides 04-06 show every type). D2 done (opt-in pixel-diff harness `tests/test_slides_pixel_diff.py`: title 0.46 %, kpis 0.80 %, chart 1.00 %, trends 0.65 %, parts 2.43 %, compare 1.22 % mean difference). C8 done (`<title>` tooltips per mark, inline SVG in the page). Q1 done (`clipped` via `overflow: hidden` clip rects in the IR; chart `text-on-line` since M1), Q2 done (`palette`: lightness, chroma, contrast, adjacent Delta E under protan/deutan/tritan; the first default palette FAILED three checks and was retuned). D1 done (`tpl("…{{id}}…")`, provenance per use). Q3 done except font-missing end to end: native list bullets with hanging indent, letter-spacing and case verified in PPTX; `font-missing` still needs the requested `font-family` lists (open). **M3 is complete apart from that item.**

| ID | What | Depends | Gate |
|---|---|---|---|
| C1 | Stacked, bar, line, area geometry + SVG + native PPTX | T14 | quick-rust + quick-py |
| C2 | Doughnut/ring (centre label, single-value ring) | C1 | same |
| C3 | Waterfall (stacked + invisible base), bullet (overlaid bars) | C1 | same |
| C4 | Heatmap as native shapes | C1 | same |
| C5 | Annotations: band, event marker, forecast segment, end labels, legend rules (≥ 2 series legend, ≤ 4 end labels) | C1 | same |
| C6 | Fixed categorical order never re-assigned when filtered | C1 | unit |
| C7 | Axis label thinning (same rule in SVG and PPTX) | C1 | unit |
| C8 | Preview tooltips (series, category, value) | W4 | bun |
| Q1 (done) | `text-on-line`, `clipped` rules | T15 | unit |
| Q2 (done) | Palette checks (lightness band, chroma floor, adjacent CVD ΔE ≥ 8, contrast) | T15 | unit |
| Q3 (done) | Bullets/`::before`, letter-spacing, case in PPTX; fonts missing path | T12 | quick-py |
| D1 | Slide notes + provenance tables complete; `{{id}}` interpolation | T9 | unit |
| D2 | LibreOffice → PNG diff harness (≤ 2.5 % / 3 %) as opt-in CI job | T14 | CI |

# M4: P2 (diagrams, components, icons, themes, MCP)

| ID | What | Depends | Gate |
|---|---|---|---|
| P1 | `<Diagram src>`: scene → SVG for preview, shapes + bound connectors for PPTX, dark variant | T18 | quick-py |
| P2 | Component library completion: banner, timeline, progress, chevron, rail, badge | T8 | integration |
| P3 | `deck new --archetype` scaffolds | T16 | integration |
| P4 | `<Icon pack:name tone>` through the shared resolver (SVG + PNG picture) | T11 | integration |
| P5 | Theme directory: slide tokens read from `theme.yaml`/`theme.css`, no second format | T3 | unit |
| P6 | MCP tools `slide_check`, `deck_build` confined to `--root` | T16 | integration |

# TW: Tailwind CSS v4 support (SLD-33..39; shadcn/ui is out of scope, user decision 2026-11-27)

Research and evidence: `.specs/research/slides-tailwind-shadcn.md` (V-10..V-16). Order matters: TW1 and TW2 unblock precompiled Tailwind;
TW3-TW4 give the no-toolchain experience; TW5-TW7 close the export gaps; TW8 proves it against Chromium.

| ID | What | Where | Depends | Done when | Gate |
|---|---|---|---|---|---|
| TW1 (done) | V-10 layer order: library CSS in `@layer spinagram.base, spinagram.components` | `slides-lib/slides.css`, `render.rs` | M3 | `@layer utilities{.p-10{padding:calc(var(--spacing)*10)}}` with `--spacing` in `@layer theme` gives 40 px (was 0); example-deck goldens unchanged or re-blessed only when visually identical | quick-rust, quick-py |
| TW2 (done) | V-11 element-scoped CSS QA | `ir_build.rs`, `qa.rs` | TW1 | ignored/unsupported declarations reported only when they apply to a rendered element (attributed to it); non-visual properties are no-ops; a full Preflight + utilities sheet gives 0 findings; visual unsupported CSS on a real element still fails | quick-rust |
| TW3 (3a spike: no Rust generator qualifies, see research/tailwind-rust-generator-spike.md; 3b: user chose the official `compile()` in Boa, DONE) | Built-in Tailwind JIT | `runtime/` (bundle `tailwindcss` 4.x `compile()`), `host.rs`, `render.rs`, browser runtime | TW1, TW2 | opt-in by `@import "tailwindcss"` in deck CSS; candidates = classes in the rendered tree; design system cached per deck CSS, built CSS per candidate hash; native (Boa) and browser (same JS); `loadModule` refused; Boa compile/build ms recorded | quick-rust, bun |
| TW4 (done) | Slide preset `@spinagram/slides/tailwind.css` | `slides-lib/`, `link.rs` | TW3 | `@theme` maps `--sp-*` to Tailwind theme names (colours light/dark, fonts, radius); root font-size scales rem to 1920x1080 | quick-rust |
| TW5 (done) | Class-level export lint | `qa.rs`, `ir_build.rs` | TW3 | `bg-linear-to-r`, `blur-*`, `rotate-*`, `backdrop-*` findings name the class | quick-rust |
| TW6 (done) | Unresolved `@import` finding (V-12) | `render.rs`, `qa.rs` | TW3 | `deck check` reports a CSS `@import` it cannot resolve | quick-rust |
| TW7 (done) | Per-side borders and PPTX table headers/rich cells (V-14, V-15) | `ir_build.rs`, `svg.rs`, `slides_pptx.py` | TW1 | `border-b` rows and `border-b-2` baselines drawn in IR, SVG and PPTX; header rows kept; non-text cell content drawn | quick-rust, quick-py |
| TW8 (done) | Neutral example `slide-decks/tailwind/` + D2 vs a Chromium React baseline | `slide-decks/`, `tests/` | TW1-TW7 | title, KPI cards, bars, table with row borders, dark check; native SVG <= 0.5 %, PPTX <= 2.5 % mean diff; `deck check` clean | full-py |

# Q: quality, presentation-ready output (V-08, V-09, V-16..V-19 and the known gaps)

Order: diagrams first (the visible defects), then type and contrast QA, tables, fidelity gaps, the serve fallback, a visual review of every example, clean gates.

| ID | What | Depends | Done when | Gate |
|---|---|---|---|---|
| Q1 | V-08/V-09 embedded diagram: no page chrome, one fit rule for SVG and PPTX, fills its element box | M4 | `flow` slide shows no top rule/title/id/footer; SVG and PPTX place the diagram within 1 px; test on both | quick-py |
| Q2 | Edge labels never overlap arrows or box edges (embedded case included); `deck check` reports `diagram-label-collision` | Q1 | label placement avoids edges/boxes; the rule flags a forced collision (SLD-40) | quick-py |
| Q3 | Diagram engine: wrapped `lines:` entries reserve their height; new `node-text-overlap` check; regression test | - | repro (400x430 node, three long lines at 18 px) has no overlap and `spinagram check` flags the old layout; parity goldens change only for diagrams with the bug | full-py, parity |
| Q4 (done) | Slide scale: preset root rem 24 px (documented, `rem` token overrides); example decks re-sized (body >= 24 px, labels >= 18 px); `min-font-size` QA rule (warn < 18 px, error < 12 px) | TW | rule fires on a 14 px label; examples clean (SLD-41) | quick-rust |
| Q5 (done) | Text contrast QA (WCAG 4.5:1, 3:1 large or bold >= 24 px); example colours fixed (V-19) | Q4 | rule fires on dark-blue-on-dark-blue; examples pass (SLD-42) | quick-rust |
| Q6 (done) | Table fixes: header alignment (V-18), cell border beats the row border from `tr`, shared collapsed borders drawn once | TW7 | alignment equal in SVG and PPTX; both edge cases tested | quick-rust, quick-py |
| Q7 (done) | Fidelity: dashed/dotted borders (`prstDash`), shadow spread/inset where PPTX can, gradient angle in IR and SVG, `font-missing` from `font-family` lists | - | each has IR, SVG and PPTX tests or a finding | quick-rust, quick-py |
| Q8 (done) | V-16: `deck serve` DOM fallback uses the native layer order and no error tint when the slide rendered | - | screenshot of the fallback matches the native preview | quick-ts |
| Q9 (done) | Professional review of every example slide (basic, tailwind, diagram examples): render, inspect each PNG, fix decks/components/theme, record before/after | Q1-Q8 | validation.md has per-slide findings, fixes, numbers; D2 within limits | full-py |
| Q10 (done) | Clean gates: png font test independent of system fonts; `used_underscore_items` in `spinagram-core-py` | - | workspace clippy and `cargo test` are green | full-rust |

# QD: diagram polish (orthogonal by default, smooth bends, editable connectors, breathing room)

Requested by the user: more padding, no diagonal arrows, prefer orthogonal, smooth look. Python is the reference; the Rust core stays byte-identical (parity 100 %).

| ID | What | Req | Done when |
|---|---|---|---|
| QD1 (done) | Default edge route: theme `defaults.edge.route`, diagram `edge_route`, CSS `route`, edge `route`; explicit `straight`; `diagonal-edge` check; slide diagrams default ortho | SLD-43 | each level and the precedence tested; default-theme output unchanged; examples that rely on diagonals say `straight` |
| QD2 (done) | Smooth orthogonal edges: rounded bends (`corner-radius`), round joins and caps, proportional arrowheads; router prefers fewer bends and centred middle segments | SLD-44 | SVG (Python and Rust, parity), PNG, wasm, Figma, Excalidraw; goldens change only with an explicit radius |
| QD3 (done) | PPTX connectors stay orthogonal when edited: `bentConnector2/3` with glue and `adj`, freeform fallback | SLD-45 | read back (prst, stCxn/endCxn, adj consistent), LibreOffice render matches the SVG |
| QD4 (done) | Padding and spacing: node inner padding token, title/body gap, spacing around embedded diagrams | SLD-46 | slide diagrams breathe; min-font-size/contrast pass; default-theme goldens stable |
| QD5 (done) | Example and review: flow with non-aligned nodes, fan-out/fan-in, labelled and return edges; before/after images; D2 in limits | - | images in q-review, numbers in validation.md |

# M5: Chromium fallback engine and hardening

| ID | What | Depends |
|---|---|---|
| F1 | `--engine chromium`: Playwright renders the same React tree to DOM; DOM → IR extractor (spike method) | T18 |
| F2 | Parity test native vs Chromium on the reference deck | F1 |
| F3 | Boa limits, resource quotas, malicious-deck tests (no fs/net), fuzz of linker | T7 |
| F4 | Verus/kernel review of the stable-id rule (if worthwhile) | T3 |

# M6: Animation (planned, not part of this feature's MVP)

Keyframe/transition export (`p:timing`), step builds, frame pipeline at 60 fps in WASM, video/GIF export. Seams built in M1:
stable ids (T1/T3), transform+opacity in IR (T1/T4), `t_ms` (T2), `CssModel` (T3), `SlideXml.append_timing` (T11), virtual clock (T7).

# Future: JSX/CSS diagrams (SLD-32)

`diagram-jsx` crate lowering `<Node/><Edge/><Zone/>` to the diagram model (design §9). Not built in this feature.

---

## Requirement coverage (milestone map)

| Requirement | Milestone / tasks |
|---|---|
| SLD-01 | M1 T5, T16, T17 |
| SLD-02 | M1 T17 (file watch), M2 W4 (hot reload in browser) |
| SLD-03 | M1 T3, M4 P5 |
| SLD-04 | M1 T3, T8 |
| SLD-05 | M1 T1, T4, T11, T12 |
| SLD-06 | M1 T2, T4, T11 |
| SLD-07 | M1 T11, M4 P4 |
| SLD-08 | M1 T12, M3 Q3 |
| SLD-09 | M1 T11, M3 D1 |
| SLD-10 | M1 T13, T14 (column), M3 C1–C4 |
| SLD-11 | M1 T13, T14, M3 C5 |
| SLD-12 | M3 C5 |
| SLD-13 | M1 T13, M3 C6 |
| SLD-14 | M3 C8 |
| SLD-15 | M1 T9 |
| SLD-16 | M1 T9 |
| SLD-17 | M1 T9 |
| SLD-18 | M1 T15 (overlap, outside), M3 Q1 (text-on-line, clipped) |
| SLD-19 | M1 T4, T15 |
| SLD-20 | M3 Q2 |
| SLD-21 | M1 T15, T16 |
| SLD-22, SLD-23 | M4 P1 |
| SLD-24 | M1 T8, M4 P2 |
| SLD-25 | M1 T16 (scaffold), M4 P3 |
| SLD-26 | M4 P6 |
| SLD-27 | later (P3 hook) |
| SLD-28 | M1 T1, T6, T7, T10 |
| SLD-29 | M1 T6, T17 |
| SLD-30 | M4 P4 |
| SLD-31 | M4 P5 |
| SLD-32 | Future (design §9) |


## Known gaps found while building M1

- Dashed/dotted borders arrive from Takumi as painted dashes, not as a style: `ring_widths` yields a solid ring (average line of the reference chart draws solid). Needs a `Stroke`-based path in T4 follow-up or the chart geometry draws its own lines (T13 does).
- Collapsed table borders (`border-collapse` + `th`/`td` `border-bottom`) are not in the IR: neither the SVG preview nor the PPTX table draws the header rule yet (the engine paints them on the table, not the cell; follow-up in T4/T12).
- LibreOffice check (T11/T12): a 1-slide deck (title, wrapped paragraph, two KPI cards, table) converted PPTX to PDF matches the SVG preview by eye (text, cards, table alignment); the EXAMPLE badge and cards need `p:style` removed or LibreOffice adds theme shadows (done in `_unstyle`).
- `font-missing` is unit-tested but cannot fire end to end yet: the engine falls back silently to a registered face, so the IR only ever names registered families. Detecting a requested-but-unregistered family needs the CSS `font-family` lists (follow-up in T15/Q3).
- SVG shadows use `feGaussianBlur` (blur/2); inner shadows and spread are not drawn.
- Gradient angle is not carried into the IR (`Paint::Linear.angle` is 0); gradients are only reported as `unsupported-css`.
