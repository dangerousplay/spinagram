# State

## Decisions

- 2026-11-27 Diagram polish (QD1-QD5): the default edge route can be set at four levels (edge `route`, CSS `route`, diagram `edge_route`, theme `defaults.edge.route`), `straight` opts out, and `check` warns `diagonal-edge` (P2); the
  spinagram default theme keeps straight edges (goldens unchanged), diagrams in slides default to **ortho** with **rounded bends** (`corner_radius` 14, `scene.rounded_segments` is the reference, the Rust SVG writer mirrors it),
  32 px node padding and a 24 px margin under the slide text. Smooth edges (`corner_radius` > 0) also centre Z middles, deepen U routes and put labels on the longest run. In PowerPoint, orthogonal edges are elbow connectors
  (`bentConnector2/3`, flat elbows when aligned) with glue, so they stay orthogonal when a shape moves (checked in Impress through UNO); rounded corners exist only in the SVG family and in the freeform fallback.

- 2026-11-27 Slides quality (Q1-Q10): embedded diagrams are chrome-less and cropped to their content (`Scene.view`), one aspect-fit for SVG and PPTX, and diagram QA issues (label collisions, node text overlap) are deck findings;
  the Tailwind preset root is 24 px (slide scale, `rem` token overrides); new QA rules `min-font-size` (warn < 18 px, error < 12 px), `text-contrast` (WCAG 4.5:1, 3:1 large or bold >= 18.66 px) and `unresolved-import`;
  tables: header alignment, cell border beats row border, shared collapsed borders once; dashed/dotted borders, shadow spread (inset is a finding), gradient angle; `font-missing` reads `font-family` lists.
  The text-fit rule `node-text-overlap` was added for the verifier's `lines:` report, which did not reproduce in the layout model (see validation.md).

- 2026-11-27 Slides Tailwind (TW1-TW8): library CSS lives in low layers; the slide preset `@spinagram/slides/tailwind.css` imports tailwindcss and maps `--sp-*` tokens to Tailwind
  theme names (`@theme inline`) with a `rem` token; ignored/unsupported CSS is attributed per element and, for Tailwind, per class; the layout engine paints cell borders only in
  `border-collapse: separate`, so collapsed tables are rendered separate and row borders move to cells (`render_slide`); the example deck `slide-decks/tailwind/` is measured against
  React + react-dom in Chromium (SVG <= 0.5 %, PPTX <= 2.5 %). V-13 (shadcn) is out of scope by decision; V-16 deferred.

- 2026-11-27 Slides Tailwind generator: the official Tailwind v4 `compile()` runs in the JS runtime (Boa natively, the page's engine on WASM), bundled as a separate `tailwind.js`
  and evaluated only for decks whose CSS imports `tailwindcss`. A Rust generator spike (ironframe, encre-css, tailwind-rs-core) found none within the 98 % / wasm budget;
  ironframe (0.00 % pixel diff, 97.4 % coverage, ~129 KB gz, single maintainer, dormant since Feb 2026) is the candidate for a later swap. Evidence: `research/tailwind-rust-generator-spike.md`.
- 2026-10-08 · PNG→SVG uses vtracer (colour tracing) + resvg-py (verification), default on with a
  fidelity gate (mean Δ ≤ 8, strong ≤ 1 %). See `features/png-to-svg/spec.md`.
- 2026-10-08 · Icon packs: AWS via npm `aws-icons` (official asset-package URL rotates and 403s).

- 2026-10-08 · PPTX SVG: `asvg:svgBlip` + PNG fallback (sibling → resvg 4× → 1×1), deduped per deck.
  Opt-out by argument/env only (backend has no theme access — PSVG-06 deviation).
- 2026-10-08 · Auto layout: pluggable engines (flex built-in, dot, elk, d2) behind `LGraph → LResult`;
  user asked for all four. `build_scene` applies layout itself; laid-out copy has `layout=None`.

- 2026-10-09 · Live UI (`spinagram serve`): Starlette + uvicorn + watchfiles (extra `ui`), SSE events,
  React + TS + Vite + Tailwind v4 SPA built with bun into `src/spinagram/ui/static` (not committed: CI builds it, the wheels and sdist ship it).
  `icons.AUTO_FETCH=False` under serve: packs are fetched explicitly from the UI. See `features/live-ui/`.
- 2026-10-12 · Diagram import (D2, PlantUML): toolchain-backed parsing — D2 via official D2.js (WASM) under
  bun/node installed into the cache like elkjs; PlantUML via own description-grammar parser over `--preproc`
  (Java optional). Imports re-layout with spinagram engines. Native shape kinds (cylinder, ellipse, hexagon,
  cloud, person, document) join the core model in the MVP. D2 ships first. See `features/diagram-import/`.
- 2026-10-12 · Focus shifts to behavior diagrams (flow, activity, state) and CSS-like styling. Specs:
  `features/layered-layout/` (built-in pure-Python Sugiyama engine, prerequisite), `features/behavior-diagrams/`
  (specialized builders, embeddable as typed regions in one diagram), `features/css-styling/` (real CSS subset).
  `features/diagram-import/` is parked (spec kept; native shapes and layered layout make it cheaper later).
- 2026-10-12 · Layered engine (`layered`, pure Python Sugiyama) is the default for Flowchart/StateMachine/Activity
  and typed regions; `flex` stays the default for plain diagrams. Right-flowing gaps are sized per label.
  Determinism is pinned by a golden hash across PYTHONHASHSEED 0-9.
- 2026-10-12 · Behavior symbols: geometry defined once in `spinagram.shapes` (absolute M/L/C/Z paths) and consumed
  by scene, SVG, PPTX (presets / group / freeform) and Figma (vector networks). Regions are groups with an
  `engine` hint laid out first and placed as blocks; crossing edges use the obstacle router.
- 2026-10-12 · CSS: tinycss2 + own selectors/cascade; inline CSS is `css=` (style= keeps naming theme styles and
  also matches as a class). Cascade: theme.css chain < _defaults stylesheets < diagram sheets/css < inline.
  Resolved once in `css.prepare` before layout; unstyled diagrams skip it (golden SVG unchanged).
- 2026-10-12 · CSS inspector: one trace (`css.compute(trace=)` → `css.inspect`) feeds `check --styles` and the
  live UI. The UI hit-tests with scene geometry from `api/diagrams/<key>.styles`, so the SVG stays untouched.
  `serve` maps saved `.css` files to diagrams through their cascade and watches external stylesheet folders.
  See `features/css-inspector/`.
- 2026-10-12 · Diagram catalog: diagrams carry `category` + `tags` (`group` is taken by layout zones). Effective
  metadata (declared + provider tags inferred from vendor icon packs; category = dominant provider) lives in
  `spinagram.metadata` and feeds both the CLI filters and `serve`. UI search/grouping/recents are pure TS in
  `web/src/catalog.ts`, tested with `bun test` (run by pytest when bun exists). See `features/diagram-catalog/`.
- 2026-10-12 · Catalog previews: Themes and Icon packs pages reuse the Diagrams card layout (`CatalogShell`).
  Theme cards render a built-in sample diagram per theme (`/api/themes/<ref>/thumbnail.svg`); pack cards show
  12 icons sampled from the name-sorted list (`packSample`). See `features/catalog-previews/`.
- 2026-10-12 · Annotations: legends, numbered steps, callouts and note variants are model data turned into plain
  scene primitives by `spinagram.annotate`, so every backend renders them natively with no backend code. Legend and
  steps live in a reserved right/bottom band subtracted from the layout area; callouts place greedily (sides top,
  right, bottom, left × centre/start/end alignment). CSS reaches them as `legend`, `step`, `callout`, `note.<variant>`.
  See `features/annotations/`.
- 2026-10-12 · Self-hosted and network packs: `selfhosted` (homarr-labs/dashboard-icons, Apache-2.0; `-light` files are
  the dark-fill variant) and `network` (ecceman/affinity, Unlicense; `name[-colour]`, `-circle`, `-plain`), both pinned
  GitHub sources fetched file by file. Their icons infer the `self-hosted` / `network` catalog tags. See
  `features/selfhosted-icons/`.
- 2026-10-12 · Legend from CSS: `legend { placement; width; columns; gap; padding; swatch-width; swatch-height;
  display }` and `legend::body { font-size }` drive the annotation band (right, left, top, bottom); an explicit
  `add_legend(position=...)` beats the stylesheet like inline style. See `features/legend-css/`.
- 2026-10-13 · Brand packs: `ai` (lobehub/lobe-icons, MIT), `cncf` (cncf/artwork) and `logos` (gilbarbara/logos,
  CC0), pinned GitHub sources. `current_color` paints `currentColor` SVGs per tone (an `<image>` draws them black)
  and adds the white dark-fill copy. `ai:`/`cncf:` infer catalog tags; `logos:` does not. See `features/brand-icons/`.

- 2026-11-28 · Homelab diagrams (`features/homelab-diagrams/`): `type: homelab` inventories (YAML) and the `Homelab`
  builder (Python) expand before layout into ordinary model elements placed by a dedicated packer (`homelab/place.py`),
  so CSS, `check`, every backend and the Rust core apply unchanged. Design after Goblinmine/homelab-diagram (MIT);
  open PRs folded in: #4 light mode (`homelab-light`, same geometry) and #6 HTML page (`-f html`). Engine additions:
  folder/jack/sfp/disk/cloud symbols, edge casing, href links, mono font role, `Diagram.canvas`, `Diagram.theme`
  (a spec's preferred theme; -t and SPINAGRAM_THEME win), bridge-aware edge-crossings, PNG icon pre-rasterising on
  big pages. NetBox importer (#3) and label i18n (#7) are out of scope.
- 2026-11-29 · Homelab ↔ Rust alignment (`features/homelab-diagrams/rust-alignment.md`, analysis only): rendering is
  already Rust-backed; the inventory → elements expansion is Python-only. Contract across languages: an expansion is an
  ordinary spec (reference lab dumps to 838 nodes and renders the same SVG up to coordinate rounding). Proposed crate
  `spinagram-homelab`: H1 schema, H2 packer, H3 blocks → model JSON, H4 HTML page in core, H5 wasm `expandHomelab` +
  inventory edit ops, H6 Verus kernels (balanced partition, axis-aligned crossing); one colour module replaces three.
- 2026-11-30 · Homelab in Rust done (`features/homelab-rust/`): crate `spinagram-homelab` (schema + validation, packer,
  blocks, flow panels, draw) behind `expand()` when the core is active; parity 1,202/1,202 schema, 2,000/2,000 plan and
  model on seeded random labs. `spinagram-core::html` (the `-f html` page) and `spinagram-core::color` are shared.
  wasm: `expandHomelab`/`validateHomelab` behind the opt-in `homelab` feature (+240 KB gz), `htmlPage` always. Verus
  kernels dropped from this round. Open: spec → scene layout is still Python, so the browser cannot draw a homelab
  without the server; Python reference quirks (0.5 px lane KeyError, server width ignores a grown canvas) kept.
- 2026-10-17 · Live editor: `serve` shows and saves a diagram's spec and cascade stylesheet files (CodeMirror 6 in a
  lazy chunk) and can open another folder (recursive scan, skip list, 2,000-spec cap). Every source/write/folder
  endpoint requires `X-Spinagram: 1` (no CORS, so other origins cannot send it); writes go only to files listed by
  loaded diagrams, are version-checked (SHA-256) and atomic. See `features/live-editor/`.

- 2026-10-19 · Inspector declarations: the styles report lists unstyled diagrams' elements (`css.inspect(all_elements=True)`;
  the CLI keeps the old call) and gives each element a `declaration` found by a text search of its spec
  (`spinagram.ui.declare.locate`), which also drives the code panel's click-to-line. Hover chip in screen px; Recent
  sidebar and code panel both fold to rails. See `features/inspector-declarations/`.

- 2026-10-19 · Excalidraw backend accepted by the user after 4 Verifier passes found only test gaps (no
  behaviour bug); the last gaps got tests (T16) but no 5th pass. Clean style, native shapes, bound arrows.
  See `features/excalidraw-backend/validation.md`.

- 2026-10-19 · MCP server (`spinagram mcp`, official `mcp` SDK v2 `MCPServer`, stdio + streamable HTTP;
  `spinagram mcp install -a <agent>` writes claude/codex/copilot/cursor/gemini/opencode configs). Tool paths
  confined to `--root`; the server `-t` is not. Accepted by the user after 4 Verifier passes found only test gaps
  after iteration 2; see `features/mcp-server/validation.md`.

- 2026-10-21 · Layout engine (`features/layout-engine/`): staged passes in `spinagram.engine` (model passes →
  builder helpers → route → labels → annotations → legend). New behaviour is default-on only where 0.3 output was
  broken (text fitting, label avoidance, inset zone headers, glyph fallback); everything else is opt-in. Fixed-layout
  checks (label-collision, edge-through-box, safe area, icon/zone checks) skip engine-laid-out diagrams. Glyph
  coverage only from a font's cmap; bundled Noto Sans Symbols 2 + Noto Sans Math (OFL subsets). `check --fix` never
  writes the source (`<stem>.fixed.yaml`, suggestions for `.py`). low-contrast defaults: text < 2.0, icon < 1.5
  (user choice; theme raises to WCAG). Auto legend is `add_legend(items="auto")` (`Diagram.legend` is taken).

- 2026-11-01 · Rust core port (`features/rust-core-routing/`): the engine moves to Rust one slice at a time as the
  `spinagram-core` crate with PyO3 bindings (`rust/`), opt-in via `SPINAGRAM_RUST=1` (`src/spinagram/rust.py`). Python
  stays the reference: a slice lands only when the Python suite passes in both modes, its parity harness is 100 %
  and every example SVG is byte-identical. Python callbacks never cross into Rust hot loops: they become data
  (e.g. `Crossings(cost, drawn)`). First slices: text (spike), then edge routing. YAML stays in Python on libyaml.

- 2026-11-01 · Rust core quality (user directive, `features/rust-core-quality/`): crates over hand-written code (a
  hand-written piece stays only when no crate keeps parity, recorded in `rust/DEPENDENCIES.md`); clippy `all` deny +
  `pedantic` warn with `#[expect(..., reason)]` exceptions; `cargo deny` (permissive licences, crates.io only); Verus
  `0.2026.10.26.d17fbd0` (toolchain 1.99.1) proves the core's discrete kernels in `spinagram-core/src/verified/`, which
  production code calls (no drift); floating-point geometry stays covered by parity harnesses, not proofs.

- 2026-11-01 · Rich editor platform (user decisions, `features/wasm-editor/`): the canvas edits YAML only (Python
  specs convert one way through `yaml_io.dump`; Python stays in code editing and preview). The Rust core grows into
  the whole YAML → scene pipeline and runs in a Web Worker (wasm-bindgen), with the server render as fallback.
  Targets: local `serve` and a static web playground. Edit operations and the YAML patch that keeps comments live in
  Rust, shared by canvas, MCP, CLI and Python. The worker sends scene diffs keyed by element id; React updates only
  those SVG elements. First features: live reflow + smart edges, code↔canvas sync + live QA, AI edits via the same
  operations. RustPython and Pyodide dropped (no user Python in the browser). See
  `research/web-editor-wasm-runtime.md` §8.

- 2026-11-02 · Rust hardening (user directive, `features/rust-hardening/`): YAML spans stay on `saphyr-parser`
  events in a `yaml_span` module (the `saphyr` loader gives char spans, flow ends before the bracket, no flow flag and
  no scalar style, so it needs the same fix-ups and loses information); the edge DSL and endpoints move to one
  `winnow` grammar checked against Python `parse_edge` through shared vectors (`logos` cannot express its
  backtracking); closed string sets become `strum` enums with today's serialised strings; `thiserror` errors keep the
  op index across PyO3 and wasm. The built UI bundle is no longer committed: CI builds it and ships it in wheels and
  the sdist.

- 2026-11-24 · Slides (`features/slides/`, Complex, Specify): hybrid approach — decks authored as **React + TSX**
  (`deck.tsx` + one TSX per slide, spinagram component library, plain HTML/CSS inside), live browser preview, export
  through DOM → IR → native PPTX (shapes, text runs, tables, **native charts** with annotations as native shapes);
  spinagram supplies diagrams and shared chart/annotation geometry. User choices: unsupported CSS fails the build unless
  marked as an image; MVP charts = column/bar, stacked, line, area, doughnut, ring, waterfall, bullet, heatmap; CLI
  extends `deck` (`serve|build|check|new <folder>`, `deck deck.yaml` stays); typed data accessors (`fact(id)`,
  `csv(id)`) from `deck.tsx`; bun auto-installed (pinned) into the cache. Reverses the v1 "Data charts" non-goal —
  PROJECT.md to be updated on spec approval. See `features/slides/context.md`.

- 2026-11-26 · Slides approved (spec + context). Toolchain revised by the user: Rust crates for web tooling — oxc
  (TSX parse/transform), rolldown (or oxc + import map) for bundling, lightningcss for CSS; React runs only in a browser
  / headless Chromium; bun is no longer a user requirement. Reuse goals: slides share icon packs, themes and diagrams
  through the Rust core; future milestone: diagrams defined by CSS/TSX/React lowering to the same model.

- 2026-11-26 · Slides native renderer (user, `research/slides-native-renderer.md`): browser only as fallback or on
  WASM; native path in Rust. JS engine **Boa** (pure Rust) for the native path; layout engine chosen after a ~2 wk
  **spike** (Takumi vs Blitz vs own Taffy + Parley); preview = **engine render via WASM** (preview = export); **full
  React** (host event loop with a virtual clock). Future **animations** reuse CSS (`@keyframes`, transitions) and JS
  (React state, rAF): MVP keeps stable element ids, `transform`/`opacity` in the IR, a time argument (t = 0), parsed
  keyframes, and a PPTX writer that can append `p:timing`.

- 2026-11-26 · Slides M0 spike done (`research/slides-spike-results.md`): layout engine = **Takumi** (via `takumi-core` `paint-tree`
  behind our `LayoutEngine` trait). Reason: 0.0 px max error vs Chromium on all three reference slides (Blitz and an own
  Taffy+Parley prototype: 0.4 px on flex/text, 35 px on tables, no table layout in Taffy), 2.6-3.4 ms/slide in WASM (1.7 MB
  gzip at opt-level s), `time_ms` interpolates CSS keyframes, and its paint document is the IR starting point. Boa runs
  React 19 + Suspense + effects under a virtual clock (bundle eval 74-136 ms, 12 slides ~150 ms). Chromium is only the
  fallback engine and the parity reference; the "own Taffy+Parley lean" is retired. Design: `features/slides/design.md`;
  tasks: `features/slides/tasks.md`.

- 2026-11-27 · Slides T3: `CssModel` parses with lightningcss for analysis only; the engine gets the author's CSS text
  unchanged (no minify/nesting lowering in M1; deviation from design §4.5 "parsed and normalised"). `getrandom` `wasm_js` backend is set in
  `rust/.cargo/config.toml` so lightningcss builds for wasm32.
- 2026-11-27 · `cargo clippy --workspace --all-targets -D warnings` fails on `spinagram-core-py` with rustc 1.100
  (`used_underscore_items` on the `#[pymodule] fn _core`), unrelated to slides; slide gates exclude that crate.

- UI: QA panel, export buttons, re-theme current spec, extends diff, icon copy-ref /
  tone / vector badges, theme alias map, LAN sharing (from live-ui discussion).
- UI: fetch progress is status-only (fetching/done/failed); per-file progress needs a callback in `icons.fetch`.
- PPTX: honour a theme `pptx: {svg: raster}` key (needs theme access in backends).
- Layout: d2 spacing is looser than dot/elk (example overflows by ~90 px); ELK intra-group layer gap is tight.
- Layout: edge-label placement by engines; stable layout across edits.
- Behavior: dashed dividers for orthogonal regions; YAML regions (BHV-27); connectors, interruptible regions.
- CSS: `font-family` switching between theme fonts, remaining CSS-08..11 properties (padding, text-align,
  icon-*), gradients, editing CSS from the inspector.
- Layout: obstacle router port spreading (two edges into one side share a point); tracks may collapse (F4).
- Icons: curated pack aliases are baked into the cached index at fetch time; apply them at resolve time so alias
  changes reach existing caches without a re-fetch.
- Annotations: callouts on groups/edges; animated step-through; free-corner panels; legend entries for group classes.
- Import (parked 2026-10-12): D2/PlantUML spec in `features/diagram-import/`; Mermaid / draw.io / Structurizr frontends; remote icon URLs; PlantUML sprites → icon packs.

## Lessons
- GitHub raw URLs must quote the path: one file name with a space fails the whole pack fetch.
- A CSS stylesheet that repaints a node does not change its icon tone: keep `style: dark` (CSS matches the style
  as a class) instead of a lookalike class, or the dark-tone artwork lands on a white fill.
- dot cluster margin is uniform: reserve the label band with a blank top label sized by fontsize.
- d2 blank labels reserve no space: use label "M" near top-center sized to the band.
- elkjs bundled worker under bun needs a stub `document`.
- FigJam connector `position` is in pixels; use `magnet` for side centres.
- `setPluginData` is unavailable in `use_figma`.
- `icons.fetch` must be serialised per pack: concurrent callers share one `.tmp` dir (fixed with a lock).
- A long-running process must drop `Theme` icon caches after a pack download (reload the theme).
- `.py` specs under a watcher: purge helper modules (by folder and by name) and skip `.pyc` writes,
  or a same-size edit within one second reuses stale bytecode.
- Static SPA under `serve`: a hash route change does not reload `index.html`; reload the page after a rebuild.
- Starlette `TestClient` needs `base_url="http://127.0.0.1"` behind `TrustedHostMiddleware`.
