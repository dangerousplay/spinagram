# Feature: Slides — HTML/CSS authoring, browser preview, editable PPTX with native charts

**Status:** Approved 2026-11-26 · Design and Tasks written; M0 spike done (engine: Takumi); M1 in progress · **Size:** Complex · **Owner:** spinagram
**Related:** `deck.py` (HTML deck from diagrams), `backends/pptx.py` (diagram PPTX), `facts.py` (traceable numbers),
`features/live-ui/` (`serve`), `features/wasm-editor/` (Rust engine in the browser), `features/annotations/`.
**Reverses a v1 non-goal:** PROJECT.md lists "Data charts" as a non-goal. This feature adds charts *for slides*;
PROJECT.md must be updated when the spec is approved.

## Problem Statement

spinagram delivers editable diagrams, but a presentation is mostly not diagrams: it is title frames, KPI cards,
tables, timelines and data charts, with a few diagrams in between. Today a deck means hand-writing a second tool
(pptxgenjs scripts, HTML mockups) that does not share spinagram's theme, facts or QA, and whose PowerPoint output
either loses editability (screenshots) or loses the design (hand-rebuilt shapes). We want one source that a person
or an agent writes as React/TSX components with HTML + CSS, previews instantly in the browser, and exports to a PowerPoint whose shapes,
text, tables **and charts** stay editable — with diagrams and chart geometry coming from the spinagram engine.

Evidence (spike, 12 slides, generic DOM → IR → PPTX, no annotations): card/text/table slides matched the HTML within
0.7–2.3 % mean pixel difference with everything editable; chart slides differed 3.4–6.6 % because native charts lost
every annotation (reference lines, bands, highlights, value and end labels, donut centre); CSS that PowerPoint cannot
draw (gradients, clip-path, outlined/gradient text, `::before` bullets) had to be rasterised or was lost.

## Goals

- [ ] A slide written as HTML + CSS with the spinagram slide vocabulary previews in the browser and exports to PPTX
      in which every text, shape, table and chart is native and editable (0 pictures except declared images/icons).
- [ ] Exported card/text/table slides match the browser render within 2.5 % mean pixel difference; chart slides
      within 3 % (measured with the same LibreOffice → PNG harness as the spike).
- [ ] Every chart exports as a native PowerPoint chart (data editable via *Edit data*) and keeps its annotations as
      native shapes aligned to the chart's plot area.
- [ ] Every number on a slide resolves from a declared data source; a missing id fails the build.
- [ ] `check` reports text collisions, overflow, unsupported CSS and palette problems before export, with 0 false
      negatives on the spike's known-bad slides.

## Out of Scope

| Feature | Reason |
|---|---|
| Arbitrary web pages → PPTX | Only the slide vocabulary is exportable; unsupported CSS is reported, not approximated |
| Animations / transitions / speaker timing | Static decks first |
| Editing slides on a canvas (drag/resize) | The `wasm-editor` canvas is diagram-only; slides edit as code in this feature |
| Google Slides / Keynote export | PPTX opens in both; native export later |
| SQL / warehouse data sources | Data adapters beyond files are a later feature (P3 hook only) |
| Organisation themes, fonts, logos, icons | Live outside this repo (theme directories), as for diagrams |
| Real-time collaboration | Not a goal |

---

## Assumptions & Open Questions

| Assumption / decision | Chosen default | Rationale | Confirmed? |
|---|---|---|---|
| Authoring surface | React + TSX: `deck.tsx` + one TSX file per slide, spinagram component library, plain HTML/CSS inside | Same stack as the `serve` UI; agents write React well | y (context.md) |
| Layout and IR | Native Rust: Takumi paint document enriched into the slide IR; headless Chromium only as `--engine chromium` fallback and parity reference | Spike M0: Takumi matches Chromium box for box; preview = export | y (spike, design) |
| PPTX writer | Python `backends/slides_pptx.py` over `backends/pptx.py` helpers (python-pptx: shapes, tables, native charts), `SlideXml` layer for future `p:timing` | One PPTX code path with diagrams (svgBlip, connectors) | y (design) |
| Unsupported CSS | Reported by `check`; export fails unless the element is marked as an image | Silent rasterisation hides lost editability | y (context.md) |
| Chart types in MVP | column/bar, stacked, line, area, doughnut, ring, waterfall, bullet, heatmap | User choice: all four groups | y (context.md) |
| Chart geometry owner | Rust `spinagram-slides::chart` computes scales/ticks/annotation positions once; SVG preview and PPTX overlay use the same numbers | Annotations stay aligned in both outputs | y (design) |
| Theme | Slide tokens (light/dark) live in the theme directory next to diagram tokens; repo ships a neutral default | Open-source boundary (PROJECT.md) | y |
| CLI | Extend `deck`: `deck serve\|build\|check\|new <folder>`; `deck deck.yaml` stays compatible | `deck` already means "presentation" | y (context.md) |
| Toolchain | Rust crates: oxc (TSX), own registry linker (rolldown evaluated), lightningcss (CSS), Boa runs React natively with a virtual clock; the browser engine runs it on WASM | User directive: web tooling and rendering native, crates first | y (context.md, spike) |
| Data access | Typed accessors (`fact(id)`, `csv(id)`) from sources declared in `deck.tsx` | Missing id = type error + build error; provenance per use | y (context.md) |

---

## User Stories

### P1: Author a slide in HTML/CSS and see it in the browser ⭐ MVP

**User Story**: As a deck author (person or coding agent), I want to write slides as React/TSX components with
spinagram's slide library and a theme, and see them live in the browser, so that I iterate with the tools I already know.

**Acceptance Criteria**:
1. WHEN a deck folder contains `deck.tsx` and `slides/*.tsx` THEN `spinagram deck serve <folder>` SHALL show every
   slide listed in `deck.tsx` at 1920×1080, scaled to the window, in declared order.
2. WHEN a slide file or stylesheet is saved THEN the preview SHALL hot-reload that slide within 1 s without a full page reload.
3. WHEN the theme directory has slide tokens THEN slides SHALL use them through CSS custom properties
   (`var(--…)`), and a light/dark switch SHALL swap the token set without changing the HTML.
4. WHEN no theme is given THEN slides SHALL render with the neutral default theme shipped in the repo.
5. WHEN a slide fails to compile (TS/JSX error) THEN the preview SHALL show the error on that slide and keep the others.
6. WHEN a deck command runs THEN it SHALL compile TSX/CSS and run React with the Rust toolchain in-process (no Node/bun,
   no browser needed); Chromium (existing `png` extra) is required only for `--engine chromium` and SHALL fail with its
   install hint when missing.

**Independent Test**: Create a two-slide folder, run `deck serve`, edit a title, see it change in the browser.

---

### P1: Export the deck to an editable PPTX ⭐ MVP

**User Story**: As a deck author, I want `spinagram deck build -f pptx` to produce a PowerPoint where text, shapes
and tables are native, so that reviewers can edit the deck without me.

**Acceptance Criteria**:
1. WHEN `deck build -f pptx` runs THEN each slide SHALL become one 16:9 PPTX slide whose elements come from the
   rendered DOM: boxes with fill/border/radius/shadow → native shapes; text blocks → native text with per-run
   font, size, weight, italic, colour, letter-spacing and case; `<table>` → native table.
2. WHEN a text box would wrap earlier in PowerPoint than in the browser THEN the exporter SHALL keep the browser's line
   breaks (explicit breaks or a non-wrapping box) so the line count matches.
3. WHEN an element is an `<img>`/inline SVG icon or is marked `data-export="image"` THEN it SHALL be exported as a
   picture (SVG with PNG fallback, like diagram PPTX) with a transparent background.
4. WHEN list items use CSS bullets (`::marker`/`::before`) THEN the exporter SHALL emit native paragraph bullets
   with the same glyph colour.
5. WHEN the deck is exported THEN slide notes SHALL contain the slide's speaker notes and the provenance of every
   number on it.

**Independent Test**: Export the reference deck; open in PowerPoint/LibreOffice; every title/card/table is
selectable and editable; harness diff ≤ 2.5 %.

---

### P1: Native charts with aligned annotations ⭐ MVP

**User Story**: As a deck author, I want to declare a chart once (type, data, annotations) and get an interactive SVG
in the browser and a native, data-editable chart in PowerPoint, with the same annotations in both.

**Acceptance Criteria**:
1. WHEN a slide contains a `<Chart>` component with type ∈ {column, bar, stacked, line, area, doughnut, ring,
   waterfall, bullet, heatmap} and a data reference THEN the preview SHALL draw it as SVG and the PPTX SHALL contain
   a native chart with that data embedded (waterfall = stacked column with invisible base; bullet = overlaid bars;
   heatmap = native shape cells).
2. WHEN a chart declares annotations (reference line, band, highlighted point/bar, value label, end-of-line label,
   event marker, forecast segment, centre label) THEN both outputs SHALL show them; in PPTX as native shapes/text
   positioned on the chart's plot area within 2 px at 1920 px width.
3. WHEN a chart has ≥ 2 series THEN a legend SHALL be present; WHEN ≤ 4 series THEN end labels SHALL be available.
4. WHEN categorical colours are assigned THEN they SHALL follow the theme's fixed order and never be re-assigned
   when series are filtered out.
5. WHEN the preview pointer is over a mark THEN a tooltip SHALL show its series, category and value.

**Independent Test**: A column chart with an average line and one highlighted bar: in PowerPoint, *Edit data* changes
a bar, the average line shape is at the same position as in the browser screenshot.

---

### P1: Traceable data ⭐ MVP

**User Story**: As a reviewer, I want every number on a slide to come from a declared source so that I can trust
and update the deck.

**Acceptance Criteria**:
1. WHEN `deck.tsx` declares sources of kind `facts` (existing `facts.py` format), `csv` or `json` THEN slides SHALL
   read them through typed accessors (`fact(id)`, `csv(id)`, `json(id)`) and format values with the fact's format.
2. WHEN a referenced id or column does not exist THEN type-checking, `deck build` and `deck check` SHALL fail naming
   the slide and id.
3. WHEN a source is marked `example: true` THEN every slide that uses it SHALL carry a visible "EXAMPLE" badge.

**Independent Test**: Remove one fact id → build fails with the slide name; mark a CSV as example → badge appears.

---

### P1: Slide QA ⭐ MVP

**User Story**: As a deck author, I want `deck check` to catch layout and export problems before anyone sees them.

**Acceptance Criteria**:
1. WHEN two text glyph boxes on a slide overlap, text crosses a chart line, or text leaves the slide or its clipping
   card THEN `deck check` SHALL report it with slide, element and position (rules proven on the spike: glyph-box
   overlap, text-on-line, outside, clipped).
2. WHEN an element uses CSS the exporter cannot make native (gradient fill, clip-path, mask, text-stroke,
   background-clip:text, transforms other than translate) and is not marked as an image THEN `deck check` SHALL
   report it as `unsupported-css` with the property name.
3. WHEN the theme's categorical palette fails the colour checks (lightness band, chroma floor, adjacent CVD ΔE ≥ 8,
   contrast vs surface) THEN `deck check` SHALL report each failing pair or slot.
4. WHEN `deck check` finds no problem THEN it SHALL exit 0; otherwise non-zero.

**Independent Test**: The spike's known-bad slides each produce their expected finding; the fixed versions pass.

---

### P1: Tailwind CSS styling ⭐ (added 2026-11-27)

**User Story**: As a deck author, I want to style slides with Tailwind CSS v4 utility classes, with no extra tool to
install, and get the same result in the preview and an editable PowerPoint.

**Acceptance Criteria**:
1. WHEN the deck CSS contains `@import "tailwindcss"` (or the slide preset) THEN the build SHALL compile Tailwind in
   the runtime from the class names present in the rendered element tree (classes built at runtime included), natively
   and on WASM, with no Node/bun/CLI required.
2. WHEN Tailwind utilities live in `@layer utilities` THEN they SHALL override the library's base styles (library CSS in
   a lower layer); unlayered author CSS SHALL also win over the library.
3. WHEN the stylesheet contains declarations the engine ignores THEN `deck check` SHALL report only those that apply to
   a rendered element (attributed to it) and SHALL ignore non-visual properties; a Tailwind reset alone SHALL NOT fail
   a deck.
4. WHEN a Tailwind class produces CSS that PowerPoint cannot draw natively THEN the finding SHALL name the class.
5. WHEN the slide preset is imported THEN spinagram theme tokens SHALL be available as Tailwind theme values (colours,
   fonts, radius, light/dark) and the root font-size SHALL scale rem-based utilities to the 1920×1080 canvas.
6. WHEN a CSS `@import` cannot be resolved THEN `deck check` SHALL report it (no silent unstyled slide).
7. WHEN an element has per-side borders (e.g. `border-b`) THEN SVG and PPTX SHALL draw them; PPTX tables SHALL keep
   header rows and draw non-text cell content.

**Out of scope**: shadcn/ui (helpers, Radix, docs) — user decision 2026-11-27.

---

### P2: Diagrams inside slides

**User Story**: As a deck author, I want to place a spinagram diagram on a slide and get the editable diagram in PPTX.

**Acceptance Criteria**:
1. WHEN a slide contains `<Diagram src="specs/x.yaml"/>` THEN the preview SHALL render it with the deck theme without
   its own page chrome, and the PPTX SHALL contain the diagram's native shapes and bound connectors (existing backend),
   scaled into the element's box.
2. WHEN the deck switches to dark THEN the diagram SHALL render with the theme's dark variant.

---

### P2: Slide components and archetypes

**User Story**: As a deck author, I want ready components (frame, card, stat, tag, badge, banner, timeline, progress,
chevron, rail) and layout archetypes so that I write content, not CSS.

**Acceptance Criteria**:
1. WHEN a slide uses a documented library component THEN it SHALL render from theme tokens and export natively.
2. WHEN `spinagram deck new --archetype <name>` runs THEN it SHALL scaffold a slide from a neutral template.

---

### P2: Agent authoring through MCP

**User Story**: As a coding agent, I want MCP tools to add, check and build slides so that I can produce decks safely.

**Acceptance Criteria**:
1. WHEN an agent calls `slide_check` / `deck_build` THEN the tools SHALL return the same findings/paths as the CLI,
   confined to `--root` like the existing MCP tools.

---

### P2: Shared icons and themes ⭐ reuse

**User Story**: As a theme owner, I want slides to use the same icon packs and theme directory as diagrams.

**Acceptance Criteria**:
1. WHEN a slide uses `<Icon name="pack:name" tone="light|dark"/>` THEN it SHALL resolve through the same icon
   resolver/cache as diagrams (aliases, tones, fetch) and export as SVG+PNG picture.
2. WHEN a theme directory has `theme.yaml`/`theme.css` THEN slide tokens SHALL be read from it (no second theme format).

---

### P3 (future milestone): Diagrams defined by CSS / TSX / React

**User Story**: As a diagram author, I want to write diagrams as JSX (`<Node/>`, `<Edge/>`, `<Zone/>`) styled with CSS
and get the same layout, routing and outputs as YAML/Python diagrams.

**Acceptance Criteria** (planned; built after slides):
1. WHEN a `.tsx` diagram is rendered THEN its JSX SHALL lower to the existing diagram model and produce output
   identical to the equivalent YAML spec.

---

### P3: More chart forms and data adapters

Small multiples, scatter, sparklines in tables; a data adapter interface so SQL/HTTP sources can be added outside the core.

---

## Edge Cases

- WHEN a web font is missing on the export machine THEN `deck check` SHALL warn and the PPTX SHALL still name the theme font (PowerPoint substitutes).
- WHEN a slide overflows 1920×1080 THEN `deck check` SHALL report `outside` and export SHALL clip nothing silently.
- WHEN a chart has more categories than fit the axis THEN labels SHALL thin out (same rule in SVG and PPTX), never overlap.
- WHEN a CSV value is non-numeric in a numeric series THEN build SHALL fail naming file, row and column.
- WHEN `--engine chromium` is requested and Chromium is not installed THEN `deck build` SHALL fail with the install command for the `png` extra.
- WHEN two elements overlap by design (decorative) THEN `data-qa="decor"` SHALL exclude them from collision checks.

---

## Requirement Traceability

| Requirement ID | Story | Phase | Status |
|---|---|---|---|
| SLD-01 | P1 author: slide discovery + 1920×1080 preview | Specify | Done (T5,T16,T17) |
| SLD-02 | P1 author: live reload ≤ 1 s | Specify | Done (T17,W4) |
| SLD-03 | P1 author: theme tokens + light/dark | Specify | Done (T3,P5) |
| SLD-04 | P1 author: neutral default theme | Specify | Done (T3,T8) |
| SLD-05 | P1 export: shapes/text runs/tables native | Specify | Done (T1,T4,T11,T12) |
| SLD-06 | P1 export: browser line breaks preserved | Specify | Done (T2,T4,T11) |
| SLD-07 | P1 export: images/icons as SVG+PNG pictures | Specify | Done (T11,P4) |
| SLD-08 | P1 export: native bullets | Specify | Done (T12,Q3) |
| SLD-09 | P1 export: notes + provenance | Specify | Done (T11,D1) |
| SLD-10 | P1 charts: SVG preview + native PPTX chart (10 types incl. waterfall/bullet/heatmap) | Specify | Done (T13,T14,C1-C4) |
| SLD-11 | P1 charts: annotations aligned in both outputs | Specify | Done (T13,T14,C5) |
| SLD-12 | P1 charts: legend / end labels rules | Specify | Done (C5) |
| SLD-13 | P1 charts: fixed categorical order | Specify | Done (T13,C6) |
| SLD-14 | P1 charts: preview tooltips | Specify | Done (C8) |
| SLD-15 | P1 data: facts/csv/json sources + `{{id}}` | Specify | Done (T9) |
| SLD-16 | P1 data: missing id fails build | Specify | Done (T9) |
| SLD-17 | P1 data: example badge | Specify | Done (T9) |
| SLD-18 | P1 QA: collisions/text-on-line/outside/clipped | Specify | Done (T15,Q1) |
| SLD-19 | P1 QA: unsupported-css | Specify | Done (T4,T15) |
| SLD-20 | P1 QA: palette checks | Specify | Done (Q2) |
| SLD-21 | P1 QA: exit codes | Specify | Done (T15,T16) |
| SLD-22 | P2 diagrams in slides | - | Done (P1) |
| SLD-23 | P2 diagrams dark variant | - | Done (P1) |
| SLD-24 | P2 components from tokens, native export | - | Done (T8,P2) |
| SLD-25 | P2 `deck new --archetype` | - | Done (T16,P3) |
| SLD-26 | P2 MCP tools | - | Done (P6) |
| SLD-27 | P3 more chart forms + data adapters | - | Deferred (hook only) |
| SLD-28 | P1 author: in-process Rust TSX/CSS toolchain, no Node/bun | Design | Done (T1,T6,T7,T10) |
| SLD-29 | P1 author: per-slide compile error, others keep rendering | Specify | Done (T6,T17) |
| SLD-30 | P2 reuse: icons through the shared resolver | - | Done (P4) |
| SLD-31 | P2 reuse: one theme directory for slides + diagrams | - | Done (P5) |
| SLD-33 | P1 Tailwind: official Tailwind v4 compile() in the runtime (Boa native, browser JS engine on WASM), candidates from the element tree | - | Done (TW3) |
| SLD-34 | P1 Tailwind: library CSS in a low layer | - | Done (TW1) |
| SLD-35 | P1 Tailwind: element-scoped CSS QA, non-visual allowlist | - | Done (TW2) |
| SLD-36 | P1 Tailwind: class-level export findings | - | Done (TW5) |
| SLD-37 | P1 Tailwind: slide preset (tokens → theme, rem scale) | - | Done (TW4) |
| SLD-38 | P1 Tailwind: unresolved @import finding | - | Done (TW6) |
| SLD-39 | P1 Tailwind: per-side borders, PPTX table headers and rich cells | - | Done (TW7, TW8) |
| SLD-40 | P1 QA: diagram label collisions with edges/boxes and node text overlap are findings | Q | Done (Q2, Q3) |
| SLD-41 | P1 QA: `min-font-size` (warn < 18 px, error < 12 px at 1920 width) | Q | Done (Q4) |
| SLD-42 | P1 QA: text contrast (WCAG 4.5:1, 3:1 large) | Q | Done (Q5) |
| SLD-43 | P1 diagrams: default edge route (theme, diagram, CSS, edge), explicit `straight`, `diagonal-edge` check, ortho in slides | QD | Done (QD1) |
| SLD-44 | P1 diagrams: smooth orthogonal edges (rounded bends, round joins, centred middle segments, labels on the longest run) | QD | Done (QD2) |
| SLD-45 | P1 diagrams: PPTX connectors stay orthogonal when a shape moves | QD | Done (QD3) |
| SLD-46 | P2 diagrams: padding and spacing for slide diagrams | QD | Done (QD4) |
| SLD-32 | P3 future: JSX/CSS-defined diagrams lower to the diagram model | - | Planned seam (design §9) |

**Coverage:** 46 total, 44 mapped to tasks (`tasks.md`; SLD-27 deferred, SLD-32 future seam).

---

## Success Criteria

- [ ] A 12-slide reference deck (neutral content) builds to PPTX with 0 rasterised text/shapes/charts and the diff
      targets above.
- [ ] An agent with only the skill docs produces a 5-slide deck that passes `deck check` on the first or second try.
- [ ] Opening the PPTX in PowerPoint and LibreOffice shows no repair prompt.
