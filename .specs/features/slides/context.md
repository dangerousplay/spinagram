# Slides Context

**Gathered:** 2026-11-24
**Spec:** `.specs/features/slides/spec.md`
**Status:** Approved 2026-11-26 — design and tasks written; layout engine decided by spike (Takumi)

---

## Feature Boundary

Slides authored as React/TSX components with HTML/CSS, previewed live in the browser, exported to a PowerPoint
whose text, shapes, tables and charts are native and editable, with traceable data and slide QA. spinagram supplies
diagrams and the shared chart/annotation geometry. Neutral default theme only; organisation themes live outside the repo.

---

## Implementation Decisions

### Authoring surface
- **React + TSX** components (same stack as the `serve` UI: React, TypeScript, Vite, bun).
- Deck on disk: `deck.tsx` (order, theme, data sources, metadata) + **one TSX file per slide** in `slides/`,
  `data/` for sources, `specs/` for spinagram diagrams.
- spinagram ships a component library (frame, card, stat, tag, badge, banner, timeline, progress, chevron, rail,
  Chart, Diagram, Table) whose elements carry the export semantics; plain HTML/CSS is allowed inside them.

### Data access
- Typed accessors from sources declared in `deck.tsx`: e.g. `fact("lead_time")`, `csv("lead-time")`.
  A missing id is a TypeScript error and a build error; provenance is recorded per use and goes to PPTX notes.

### Unsupported CSS
- `deck check` reports `unsupported-css`; `deck build -f pptx` **fails** unless the element is explicitly marked
  as an image (export as picture). Editability loss is always deliberate.

### Charts in the MVP (all four groups)
- Column/bar + stacked (reference/average line, highlighted bar, value labels).
- Line + area (goal bands, event markers, forecast segment, end labels).
- Doughnut + ring (centre label, single-value progress).
- Waterfall, bullet, heatmap — native where PowerPoint has an equivalent (waterfall as stacked column with an
  invisible base; bullet as overlaid bars), otherwise native shapes (heatmap cells); never pictures.

### CLI
- Extend `deck`: `spinagram deck serve|build|check|new <folder>`. The existing `deck deck.yaml` (diagram-only HTML
  deck) keeps working as a compatible mode.

### Toolchain (revised 2026-11-26, user directive)
- **Rust-native web tooling, reused as crates** — no JS build tool required at runtime:
  TSX/TS/JSX parse + transform with **oxc** (`oxc_parser`, `oxc_transformer` React JSX runtime, `oxc_codegen`),
  module bundling/resolution with **rolldown** (Rust, built on oxc) or, if its library API is not usable,
  oxc-transformed ES modules served with an import map; CSS parse/minify/nesting with **lightningcss** (shares
  `cssparser` with the existing CSS core). Crates-first rule of `rust/DEPENDENCIES.md` applies.
- (Superseded 2026-11-26) ~~React executes only in a browser~~ — see "Native renderer" below.
- Supersedes the earlier "bun auto-installed into the cache" decision. bun stays a contributor tool for the repo's
  own web UI build (CI), not a user requirement.

### Native renderer (user, 2026-11-26 — supersedes "React executes only in a browser")
- Default path is **native Rust**: oxc compiles TSX; **Boa** runs full React (host event loop + virtual clock);
  **Takumi** (chosen by the M0 spike, `research/slides-spike-results.md`) produces the paint document → IR → SVG/PNG/PPTX.
- Browser only as a **fallback** (Chromium DOM path) or on **WASM**, where the browser's JS engine runs the components
  and the same Rust layout engine (WASM) renders the preview — preview = export.
- Future **animations** reuse CSS and JS; MVP keeps the seams (see `research/slides-native-renderer.md`).

### Reuse goals (user directive)
- Slides reuse spinagram's **icon packs, themes and diagrams** through the Rust core with no copy: icon references
  (`pack:name`, tones) resolve through the same resolver as diagrams; theme tokens (colours, fonts, CSS) are the same
  theme directory; `<Diagram>` renders through the existing scene → SVG/PPTX path.
- **Future milestone (planned now, built later): diagrams defined by CSS / TSX / React.** The JSX → model lowering
  built for slides must be reusable so `<Node/>`, `<Edge/>`, `<Zone/>` JSX elements (and CSS on them) can produce the
  spinagram diagram model and run through the existing layout/route/scene pipeline. Design keeps that seam explicit.

### Agent's Discretion
- Decided in Design (2026-11-26): IR from Takumi's paint document (no DOM extraction on the default path; Chromium DOM → IR is the
  `--engine chromium` fallback), PPTX writer in Python (`backends/slides_pptx.py`), chart geometry in Rust
  (`spinagram-slides::chart`). Still open: exact component API names (decided per component in M1/M4).

---

## Specific References

- Spike evidence (outside this repo): generic DOM → IR → PPTX over 12 slides — text/card/table slides 0.7–2.3 % mean
  pixel diff, chart slides 3.4–6.6 % because native charts dropped annotations; `::before` bullets lost; gradients,
  clip-path and outlined/gradient text needed rasterising.
- Collision checker rules proven on the spike: glyph-box overlap (font-size × 0.92 centred in the line box),
  text-on-line (sample stroked paths), outside slide, clipped by an `overflow:hidden` card; `data-qa="decor"` opt-out.
- Validated colour method (dataviz six checks: lightness band, chroma floor, adjacent CVD ΔE ≥ 8, normal-vision
  floor, contrast) for the theme's categorical palette.

---

## Deferred Ideas

- Canvas (drag/resize) editing of slides — `wasm-editor` stays diagram-only for now.
- SQL / HTTP data adapters (P3 hook only).
- Animations / transitions; Google Slides / Keynote native export.
- MDX text-heavy slides (considered, not chosen).
