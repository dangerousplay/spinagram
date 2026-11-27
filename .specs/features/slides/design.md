# Slides Design

**Spec**: `.specs/features/slides/spec.md` · **Context**: `context.md` (locked) · **Research**: `.specs/research/slides-native-renderer.md`,
`.specs/research/slides-spike-results.md` (measured, decides the layout engine)
**Status**: Draft (written 2026-11-26, before the M0 spike ran; §0 records what the spike changed)

---

## 0. What the M0 spike decided (read first)

The layout engine is **Takumi** (`takumi` 2.22, MIT OR Apache-2.0). On the three reference slides it matched Chromium
box for box (max error < 0.05 px, 100 % of text line counts), runs in 0.4–0.7 ms per slide natively, and it ships three
things the design needs and the other options do not: a recorded **paint document** (`paint_tree`: nodes with element
id/tag/class, transform, bounds, drawables, effects, text runs with glyphs, an `unpainted` list and the CSS declarations
it ignored), `time_ms` on every render entry point (CSS `@keyframes` are interpolated by the engine) and a real table
layout. Own Taffy + Parley and Blitz both stay within 0.5 px on flex slides but miss tables by 35 px and cost far more
to own (own) or to build and ship (Blitz). Numbers: `slides-spike-results.md`. The paint document is the starting point
of our IR, so most of "own layout engine" work in the research file disappears; what we own is the React host, the IR
enrichment, the exporters and QA.

The design keeps the **layout-engine trait** (§4.3) so a better engine can replace Takumi without touching the rest.

---

## 1. Architecture Overview

```mermaid
graph TD
  subgraph Authoring
    A[deck.tsx + slides/*.tsx + data/ + specs/] 
  end
  subgraph "Native path (default, Rust)"
    A --> C1[oxc: TSX to ES modules]
    C1 --> C2[module linker + lightningcss]
    C2 --> J[Boa host: React 19 + reconciler, virtual clock]
    J --> T[element tree JSON]
    T --> H[tree to HTML + CSS]
    H --> L[LayoutEngine trait: TakumiEngine paint_tree at time t]
    L --> IR[Slide IR]
  end
  subgraph "WASM path (browser preview)"
    A2[same compiled modules] --> JS[browser JS engine runs React]
    JS --> T2[element tree JSON]
    T2 --> W[spinagram-wasm slides entry]
    W --> L2[same Rust layout + IR + SVG]
  end
  subgraph "Fallback path"
    A --> CH[Chromium via Playwright, DOM to IR in JS]
    CH --> IR
  end
  IR --> SVG[SVG writer, Rust]
  IR --> QA[QA rules, Rust]
  IR --> PPTX[PPTX writer, Python + python-pptx]
  IR --> PNG[PNG via resvg]
  D[data sources: facts, csv, json] --> J
  TH[theme dir tokens + icon resolver + Diagram scene] --> H
  TH --> IR
```

One renderer is the source of truth. Preview (SVG from the IR), QA and PPTX all read the same IR, so *preview = export*.
The browser's HTML render exists only as the Chromium fallback and as the reference in parity tests.

### Data flow of one render

1. `deck build` loads `deck.tsx`: ordered slide list, theme, data sources, metadata.
2. Every `.tsx`/`.ts` is transformed by oxc (JSX automatic runtime, TypeScript stripped, `import`/`export` kept); a small
   linker wraps each module into a registry so no filesystem or bundler is needed at runtime.
3. Boa evaluates `runtime.js` (React + reconciler + spinagram host config + virtual clock) and the deck modules, mounts
   one root per slide, and drives the host event loop until the tree is **settled** (no pending timer within the settle
   budget, Suspense resolved) or the step limit is reached (error `slide-not-settled`).
4. The reconciler host config builds a plain element tree `{type, key, id, props, children}` (no DOM, no HTML string).
5. Rust turns the tree into HTML + a CSS string (theme tokens + `slides.css` + component CSS + author CSS, parsed and
   normalised by lightningcss) and hands both to the layout engine at time `t` (always 0 in the MVP).
6. The engine's paint document is enriched into the **Slide IR** (§5): semantic nodes (chart, table, diagram, icon,
   notes), provenance, `example` badge, stable ids.
7. Writers and checks consume the IR.

---

## 2. Code Reuse Analysis

### Existing Components to Leverage

| Component | Location | How to use |
|---|---|---|
| CSS parse + `selectors` cascade | `rust/spinagram-core/src/css.rs` | Keep for diagrams; slide CSS goes through lightningcss + Takumi. `css.rs` stays the owner of diagram CSS; a shared `Theme tokens → CSS custom properties` function feeds both |
| Font metrics (`skrifa`) | `rust/spinagram-core/src/font.rs` | Takumi registers the same theme font files; QA glyph boxes use the Takumi runs. No second font stack for slides beyond Takumi's own (Parley/Swash), recorded as a deviation risk in §10 |
| SVG writer | `rust/spinagram-core/src/svg.rs` | Reuse escaping/number formatting helpers (`pyfmt.rs`); slide SVG is a new writer over the IR |
| PNG (resvg) | `rust/spinagram-core/src/png.rs` | IR → SVG → PNG for thumbnails, goldens and pictures in PPTX |
| Icon resolver and packs | `src/spinagram/icons.py` | `<Icon name="pack:name">` resolves through it (Python side, on the IR's `icon` nodes); fetched SVG becomes a picture |
| Theme directory | `src/spinagram/theme.py`, `themes/` | Slide tokens live in the same `theme.yaml`/`theme.css`; neutral default theme gains a `slides` section |
| Diagram pipeline | `src/spinagram/model.py`, `scene.py`, `backends/{svg,pptx}.py` | `<Diagram src>` nodes are rendered by the existing builder; SVG for preview, `backends/pptx.py` shape emitters for PPTX, scaled into the node box |
| PPTX backend | `src/spinagram/backends/pptx.py` | Slide writer reuses its helpers (colour, svgBlip picture, connector binding); new module `backends/slides_pptx.py` |
| Facts | `src/spinagram/facts.py` | `fact(id)` reads the same file format; provenance and `{{id}}` formatting reused |
| Deck CLI and HTML deck | `src/spinagram/deck.py`, `cli.py` | `deck` gains subcommands; `deck <yaml>` stays |
| Live UI server | `src/spinagram/ui/server.py`, `web/` | `deck serve` mounts slide endpoints beside the diagram ones; the SPA gets a Slides page |
| WASM crate | `rust/spinagram-wasm` | New `slides` exports behind a cargo feature so the diagram bundle does not grow |
| PyO3 crate | `rust/spinagram-core-py` | New `slides` cargo feature exposes compile/render/check to Python |
| QA rules | `src/spinagram/qa.py` | Slide checks are a separate Rust module; the CLI prints with the same formatter |

### Integration Points

| System | Integration Method |
|---|---|
| Python CLI | `spinagram deck build|check|serve|new` call `spinagram._core` slide functions (JSON in/out) |
| MCP server | tools `slide_check`, `deck_build` call the same functions (P2) |
| Live UI | SSE `slides` events carry `{slide, version, svg | error}`; browser preview later swaps to WASM (§7) |
| CI | new cargo features are built in the existing Rust job; the spike workspace is excluded |

---

## 3. Crates and where they live

| Crate | New? | Target | Contents |
|---|---|---|---|
| `spinagram-slides` | new, workspace member | native + wasm32 | IR types (serde, JSON schema), `LayoutEngine` trait and `TakumiEngine`, tree→HTML/CSS, IR enrichment, SVG writer, QA rules, chart geometry, data-layer types, theme token CSS. **No JS engine, no oxc, no filesystem** so it compiles to wasm |
| `spinagram-slides-js` | new, workspace member | native only | oxc compile + module linker, lightningcss CSS pre-pass, Boa host (`Host`, virtual clock), runtime bundle loader, data accessors codegen (`.d.ts`), deck loader. Depends on `spinagram-slides` |
| `spinagram-core-py` | existing | native | feature `slides`: `slides_compile`, `slides_render`, `slides_check` |
| `spinagram-wasm` | existing | wasm32 | feature `slides`: `renderSlide(treeJson, cssJson, t)`, `checkSlide(...)` |
| `spinagram-core` | existing | both | untouched in M1 (css.rs and font.rs are reused by calling, not by moving) |
| `rust/spikes/slides-layout` | M0 only | native | measurement code, own `[workspace]`, not shipped |

Why two new crates: wasm cannot link Boa/oxc/lightningcss-with-fs, and the browser already has a JS engine. The split is
exactly the native-only / shared boundary of the research file.

New dependencies (each gets a row in `rust/DEPENDENCIES.md`): `takumi` (+`from-html`, `unstable`), `oxc_*`
(`oxc_parser`, `oxc_semantic`, `oxc_transformer`, `oxc_codegen`, `oxc_allocator`, `oxc_span`), `lightningcss`,
`boa_engine`. Rolldown was evaluated for linking and is **not** adopted in M1 (§4.2, spike result R6).

---

## 4. Components and Interfaces

### 4.1 Deck loader (`spinagram-slides-js::deck`)

- **Purpose**: read a deck folder, resolve slide order, theme and sources.
- **Interfaces**: `load(folder) -> Deck { slides: Vec<SlideRef>, theme, sources, meta }`, `diagnostics`.
- **How**: evaluates `deck.tsx` in Boa with a *config-only* host (`defineDeck({...})` returns the object; no React render).
- **Reuses**: theme loader (Python resolves the theme dir and passes tokens as JSON; the loader never reads YAML).

### 4.2 TSX compiler (`spinagram-slides-js::compile`)

- **Purpose**: TSX/TS/CSS → modules Boa can run, with per-file diagnostics.
- **Interfaces**: `compile_module(path, source) -> Result<Module, Diagnostics>`; `link(modules, entry) -> Script`.
- **How**: `oxc_parser` → `oxc_semantic` → `oxc_transformer` (TS strip, JSX automatic runtime with `react/jsx-runtime` mapped to
  the runtime bundle) → `oxc_codegen`. ESM is rewritten to a registry form by a small AST pass (`import`/`export` →
  `__sp.require` / `__sp.exports`), because oxc has no ESM→CJS transform. Type errors are **not** reported by oxc; the
  data-accessor type check is done by generating `data.d.ts` and by the build-time id check (SLD-16), see §9.
- **Alternative kept open**: rolldown as the linker. Decision R6 in the spike results; revisit if the AST pass grows beyond
  ~300 lines.

### 4.3 Layout engine (`spinagram-slides::layout`)

```rust
pub trait LayoutEngine {
    /// HTML + CSS (+ images, fonts) at time `t_ms` -> engine-neutral paint document.
    fn paint(&self, input: &LayoutInput, t_ms: u64) -> Result<PaintDoc, LayoutError>;
    /// Registered fonts (family, weight) so QA can report missing fonts.
    fn fonts(&self) -> &[FontFace];
}
pub struct LayoutInput<'a> { pub html: &'a str, pub css: &'a [String], pub viewport: (u32, u32), pub images: &'a ImageMap }
```

- `PaintDoc` is our own serde type (a thin subset mirror of Takumi's `PaintDocument`) so engine types never leak.
- `TakumiEngine` implements it with `takumi::unstable::base::paint_tree`. `unstable` is semver-exempt: the crate is pinned
  with `=` and the adapter is the only file that names Takumi types (one file to fix on upgrade).
- Test: the three spike slides are a permanent parity fixture (`tests/data/slides/ref/*.boxes.json` from Chromium, tolerance 2 px).

### 4.4 Boa host (`spinagram-slides-js::host`)

- **Purpose**: run React with a deterministic event loop and a virtual clock (ANI-R2).
- **Interfaces**: `Host::new(runtime) -> Host`, `eval_modules`, `mount(slide, props)`, `run_until_settled(limit_ms) -> Settle`, `tree(slide) -> Tree`.
- **How** (proven in the spike): `host.js` defines `setTimeout/setInterval/requestAnimationFrame/performance.now/queueMicrotask`
  over one queue ordered by `(time, seq)`; Rust calls `__host.step(limit)` then `Context::run_jobs()` (Promise jobs) until
  the queue is empty or past the limit. No wall clock is ever read. Timers still pending at the limit are reported
  (`pending-timers`) because they would change the slide later.
- **Runtime bundle** (`runtime.js`): React 19.2, `react-reconciler` 0.33, spinagram host config, built by
  `scripts/build-slides-runtime.sh` (bun, contributor tool) from pinned npm versions and **committed** (≈130 KB min), with
  `runtime.LICENSES` (MIT). CI rebuilds it and fails on diff. Component library (`Frame`, `Card`, `Stat`, `Chart`, ...) is
  authored in TSX under `slides-lib/` and compiled by the same oxc pipeline at build time into the runtime.
- **Boa is not `Send`**: one host thread per process, requests over a channel; `deck serve` keeps the context warm
  (cold start 75–140 ms is paid once).
- **Isolation**: no `fetch`, no `require` of node builtins, no fs. Data enters only through `fact/csv/json` host functions
  returning plain values; `Date.now()` is virtual.

### 4.5 Tree to HTML/CSS (`spinagram-slides::html`)

- Element tree → HTML string with `id` = stable id (§5.2), `class`, `style` from the `style` prop (camelCase → kebab),
  `data-sp-*` for semantic nodes. CSS = theme custom properties (`:root{--sp-…}` from the theme tokens) + library CSS +
  deck CSS imported from TSX (`import "./x.css"` handled by the linker). lightningcss parses and minifies; its parsed
  `@keyframes`, `@media` and `transition` declarations are kept in a `CssModel` (animation seam, §8).
- **Unsupported CSS**: Takumi reports `ignored_declarations` and `unpainted`; the IR builder adds our own list
  (gradient paints, `clip-path`, `mask`, `-webkit-text-stroke`, `background-clip:text`, non-translate `transform`) →
  `unsupported-css` findings (SLD-19) with element id + property. `data-export="image"` marks the element as a deliberate
  picture (§6.2).

### 4.6 IR enrichment (`spinagram-slides::ir`)

- Converts `PaintDoc` + element metadata into the IR (§5), resolves semantic nodes (`sp-chart`, `sp-diagram`, `sp-icon`,
  `table`), attaches provenance and the `example` badge, and assigns stable ids.

### 4.7 SVG writer (`spinagram-slides::svg`)

- IR → SVG string (shapes, text as `<text>` with the registered font and the engine's line breaks, one `<tspan>` per run;
  glyph outlines are *not* used so the SVG stays text). Charts draw from chart geometry. Used for preview, goldens and PNG.
- Interface: `render_svg(ir: &SlideIr) -> String`.

### 4.8 Chart geometry (`spinagram-slides::chart`)

- **Purpose**: one place that computes scales, ticks, plot rectangle, marks and annotation positions (SLD-10/11).
- **Interfaces**: `layout_chart(spec: &ChartSpec, rect: Rect, theme: &Tokens) -> ChartLayout { plot: Rect, axes, marks, annotations, legend }`.
  `ChartLayout` is data: SVG writer draws it; Python PPTX writer builds the native chart from `spec` + `plot` and places
  the annotation shapes from the same numbers (≤ 2 px at 1920 px).
- **Native chart mapping** (python-pptx `XL_CHART_TYPE`): column/bar/stacked → clustered/stacked; line → line with markers
  off; area → area; doughnut/ring → doughnut with hole size (ring = one value + remainder); waterfall = stacked column with
  an invisible base series; bullet = overlaid clustered bars (overlap 100); heatmap = native rectangles (no chart object).
- The plot area is fixed explicitly in the chart XML (`c:layout` manual, inner plot area) so PowerPoint cannot re-flow it;
  this is what makes annotation shapes line up.

### 4.9 QA (`spinagram-slides::qa`)

Rules over the IR, each `Finding { rule, severity, slide, element, rect, message }`:

| Rule | Source |
|---|---|
| `text-overlap` | glyph boxes (font-size × 0.92 centred in the run's line box) of different runs intersect |
| `text-on-line` | sampled strokes (chart lines, rules) pass through a glyph box |
| `outside` | any painted bound outside 0..1920 × 0..1080 |
| `clipped` | text bounds exceed an ancestor with `overflow:hidden` |
| `unsupported-css` | §4.5 |
| `animation-not-exported` | `@keyframes`/`transition`/`animation` present in the CSS model (info) |
| `font-missing` | requested family not registered (warn; PPTX still names the font) |
| `palette` | theme categorical palette: lightness band, chroma floor, adjacent CVD ΔE ≥ 8, contrast vs surface |
| `data-missing` | accessor id absent (also a build error) |
| `slide-not-settled` | pending timers or unresolved Suspense at the limit |

`data-qa="decor"` removes an element from `text-overlap`/`text-on-line`. Exit code 0 only when there are no findings of
severity error (SLD-21).

### 4.10 Data layer

- `deck.tsx`: `defineDeck({ data: { facts: facts("data/facts.yaml"), leadTime: csv("data/lead-time.csv"), cfg: json("data/cfg.json") } })`.
- Build generates `.spinagram/data.d.ts` so `fact("lead_tme")` is a **TypeScript error in the editor** and a **build error
  in `deck build`/`check`** (the host function throws `DataMissing{slide,id}`, the loader maps it to a diagnostic). oxc does
  not type-check; editor feedback comes from `tsc` in the author's tooling, the guarantee comes from the build.
- Every call records `{slide, id, source, value, format}`; the writer puts them in notes. `example: true` sources add the
  `EXAMPLE` badge element to every slide that read them.

### 4.11 PPTX writer (`src/spinagram/backends/slides_pptx.py`)

- **Language**: Python (python-pptx) consuming IR JSON — one PPTX path with diagrams, native charts from python-pptx.
- **Layering for animation**: all slide XML goes through `SlideXml` (a thin wrapper owning the `p:sld` tree); `append_timing(slide, nodes)`
  exists as a no-op hook so `p:timing` can be appended later without touching shape code.
- **Mapping**: box with fill/border/radius/shadow → `autoshape` (rounded rect adjustments from the IR radii); text → one text
  frame per IR text block, one run per IR run (font, size, weight, italic, colour, letter-spacing, case), line breaks from
  the engine kept as explicit breaks with `wrap="none"`; table nodes → native table (cell fills, borders, per-cell text);
  CSS bullets → paragraph bullets; icons/images/`data-export="image"` → picture (SVG+PNG fallback, shared with diagrams);
  `Diagram` nodes → the diagram's shapes through `backends/pptx.py` scaled into the box; charts → §4.8; notes = speaker notes
  + provenance table.
- Opacity and `transform: translate` are written (static); other transforms fail at check time.

### 4.12 CLI and server

- `spinagram deck serve|build|check|new <folder>`; `deck <deck.yaml>` keeps the old HTML-deck mode (argument is a file, not a folder).
- `build -f svg|png|pptx|pdf?` (pdf is out of scope), `--engine native|chromium` (default native).
- `check`: runs compile + render + QA, prints findings, exit code per SLD-21.
- `serve`: file watcher recompiles only the changed slide module, re-renders that slide, SSE `slide` event; compile error →
  per-slide error payload (SLD-29).
- `new`: scaffolds `deck.tsx`, `slides/01-title.tsx`, `data/`, `specs/`, neutral theme reference.

---

## 5. Data Models

### 5.1 Slide IR (`spinagram-slides::ir`, JSON schema published beside `scene.schema.json`)

```typescript
interface DeckIr { version: 1; slides: SlideIr[]; theme: string; fonts: FontFace[]; findings: Finding[] }

interface SlideIr {
  id: string;                 // from deck.tsx
  width: 1920; height: 1080;
  t_ms: number;               // time argument; 0 in the MVP
  nodes: IrNode[];            // paint order
  notes: string; provenance: Provenance[];
  css: { keyframes: string[]; transitions: number; unsupported: UnsupportedCss[] };
}

interface IrNode {
  id: string;                 // STABLE across renders (animation seam, ANI): author id/key path, never a counter
  parent: string | null;
  tag: string; class?: string;
  rect: Rect;                 // absolute, px, post-transform bounds
  transform: [number, number, number, number, number, number];   // first-class (ANI-R4)
  opacity: number;            // first-class (ANI-R4)
  clip?: Shape;
  fills: Paint[]; borders: Stroke[]; radii?: CornerRadii; shadows: Shadow[];
  text?: { runs: TextRun[] };           // per line run: text, rect, font ref, size, weight, italic, color, spacing, case, line
  kind: "box" | "text" | "table" | "cell" | "image" | "icon" | "chart" | "diagram" | "badge";
  table?: { rows: number; cols: number };  cell?: { row: number; col: number; rowspan: number; colspan: number };
  chart?: ChartSpec & { layout: ChartLayout };
  diagram?: { src: string; scene?: unknown };
  export?: "native" | "image";
}
```

`Paint` includes `solid | linear | radial | image`; gradients are kept in the IR so `check` can name them and `export:"image"`
can rasterise them. `Provenance { slide, id, source, kind, value, format, example }`.

### 5.2 Stable identity rule

`id` = `slide-id/` + the explicit `id` prop if present, else the component path of `key`s (`stat:lead_time/label`), else
`tag[index among same-key siblings]`. Never a global counter. Identical across renders of the same source and across `t`.

### 5.3 Element tree (JS to Rust)

`{ type: string, id?: string, key?: string, props: {class?, style?, ...data-*}, children: (Tree | string)[] }`; components never
appear (React resolved them). `sp-chart`, `sp-diagram`, `sp-icon` are host types with typed `props`.

---

## 6. Behaviour Decisions

### 6.1 Text and line breaks (SLD-06)
Takumi's line breaks are authoritative. Every IR text run is one engine line; PPTX gets one paragraph per block with explicit
`<a:br/>` at engine breaks and `wrap="none"` so PowerPoint never re-wraps. Font fallback differences are reported by
`font-missing`.

### 6.2 Pictures
`<img>`, `<Icon>`, inline `<svg>` and `data-export="image"` become pictures; everything else must be native or fail.

### 6.3 Preview in the browser (SLD-01..04)
M1: server renders SVG natively, UI shows it. M2: the browser runs React itself (same runtime bundle) and calls the WASM
`renderSlide`, so edits show without a server round-trip; native result and WASM result are asserted identical in tests
(§11). A "HTML fallback" toggle renders the same tree as real DOM in an iframe, for comparison only.

---

## 7. WASM path

- `spinagram-slides` compiles for `wasm32-unknown-unknown` (no fs, no threads: Takumi built with `default-features=false` plus
  `from-html`, no `rayon`; fonts registered from bytes). Size and per-frame time are measured in the spike and gated in CI
  (budget in the spike results; the diagram wasm stays separate behind the cargo feature).
- The page loads `runtime.js` (the same file Boa runs), compiled deck modules from `/api/deck/modules`, evaluates them in the
  browser engine and posts the element tree to `renderSlide`. Virtual clock: the same `host.js` replaces `setTimeout`/rAF in
  a worker so frames are deterministic and equal to native.

## 8. Animation seams (MVP obligations, ANI-1..5 of the research file)

| Seam | Where it is satisfied | Test |
|---|---|---|
| Stable element identity | IR `id` rule §5.2 | render twice and at t=250: same ids |
| `transform`/`opacity` in IR | `IrNode` fields; `check` accepts translate and opacity | unit |
| Time argument | `LayoutEngine::paint(…, t_ms)`, `render_svg(ir)`, CLI/PyO3 `t_ms=0` | spike animation probe becomes a unit test: translate 100→200→300 at 0/250/500 ms |
| Parsed keyframes/transitions kept | `CssModel` from lightningcss; `animation-not-exported` finding | unit |
| PPTX writer layered | `SlideXml.append_timing` hook | unit: hook exists, output unchanged |
| Virtual clock | `host.js` | spike React probe becomes a test: counter 0/1/2/4 at 0/300/600/1000 ms |

Known gap from the spike: Takumi does not expose `opacity` in `measure` and has no style-change transitions; `paint_tree`
exposes `Effects.opacity`, and transitions need our own state diff (JS-driven or a two-render diff) — animation milestone.

## 9. Future seam: diagrams defined by JSX/CSS (SLD-32)

`spinagram-slides-js` stops at "element tree". A later `diagram-jsx` crate lowers `<Diagram><Node/><Edge/><Zone/></Diagram>`
trees to `spinagram-core`'s diagram model: (1) Boa runs the same React runtime, (2) `Node/Edge/Zone` host types are plain
elements, (3) the lowering walks the element tree and calls the existing builder, (4) CSS on those elements goes through the
existing `css.rs` cascade (the diagram selectors are `node`, `edge`, `zone`, not HTML). The seam is the tree contract in §5.3 and
the registry linker in §4.2: nothing in M1 may assume that every host type is HTML.

## 10. Error Handling Strategy

| Scenario | Handling | User impact |
|---|---|---|
| TSX syntax/transform error | oxc diagnostic → `slide-compile-error` with file:line | preview shows the error on that slide, others render; `build` fails |
| Missing data id | host throws `DataMissing` → diagnostic with slide + id | build/check fail |
| React error / exception | caught at mount, `slide-runtime-error` with stack | same as compile error |
| Boa limit/timeouts | step and time limits, `slide-not-settled` | error finding |
| Unsupported CSS | finding; PPTX build fails unless `data-export="image"` | actionable message |
| Engine error / missing font | `font-missing` warn, SVG still renders | PPTX names theme font |
| Chromium missing (fallback) | install hint for the `png` extra | only when `--engine chromium` |

## 11. Test strategy

| Layer | Tests |
|---|---|
| `spinagram-slides` | unit: tree→HTML, IR build, stable ids, SVG writer goldens (`tests/data/slides/golden/*.svg`, byte-compared), chart layout vectors, QA rules incl. the spike's known-bad slides |
| Parity | `tests/slides_parity.py`: Chromium boxes (committed JSON) vs Takumi IR, ≤ 2 px, line counts equal; same harness as the spike |
| `spinagram-slides-js` | unit: oxc transform vectors, linker, Boa host (virtual clock, Suspense, effects), data accessors, error mapping |
| Native vs WASM | same tree → same SVG bytes (M2 gate) |
| PPTX | python-pptx round-trip: shape/text/table/chart counts and positions from IR; no picture except declared; XML schema-valid; LibreOffice → PNG diff harness (≤ 2.5 % / 3 %) in an opt-in test |
| CLI | `deck new` → `deck check` → `deck build` on a temp folder; exit codes |
| Regression | existing pytest, cargo tests, parity harnesses and diagram golden SVGs stay byte-identical |
| Hygiene | `git grep -nI -i -E "sicr[e]di|devcons[o]le|\bser c[a]s|ep[e]pa"` must print nothing |

## 12. Tech Decisions (non-obvious)

| Decision | Choice | Rationale |
|---|---|---|
| Layout engine | Takumi (pinned, adapter-isolated) | spike: 0 px error, paint_tree IR, time_ms, tables; own engine misses tables and costs 8–12 wk |
| IR source | Takumi paint document, enriched | recorded, serialisable, has element ids and `unpainted` |
| JS engine | Boa (locked) | spike: React 19 + Suspense/`use` + effects + timers run under virtual clock; 12 slides in ~150 ms after 75–140 ms cold start |
| Module linking | oxc + own registry pass | no bundler dependency at runtime; rolldown deferred |
| PPTX writer | Python/python-pptx | native charts and svgBlip already solved there |
| Runtime bundle | committed, rebuilt in CI | wheel needs no Node; reproducible check |
| Preview M1 | server SVG | WASM preview is M2 (needs the browser React runtime wiring) |

## 13. Concerns and mitigations

| Concern | Mitigation |
|---|---|
| Takumi `unstable` API churn, single maintainer | pin `=`, adapter file, parity fixtures catch drift, engine trait allows replacement |
| Takumi/Parley text vs PowerPoint metrics | line breaks exported explicitly, `wrap=none`; fonts named, not embedded |
| Boa performance on large decks | measured; keep the context warm; limits; QuickJS (`rquickjs`) is the documented swap if a deck exceeds budget |
| `takumi` MSRV 1.91 / edition 2024 | repo toolchain is newer; workspace stays edition 2021 |
| Licences | takumi MIT/Apache, boa MIT/Unlicense, oxc MIT, lightningcss MPL-2.0 (already allowed) — `cargo deny` gates |
