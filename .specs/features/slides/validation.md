# Validation: slides M1 (T1–T16, T18)

**Result:** PARTIAL PASS — the native pipeline works end to end; 2 defects found by the verifier, T17 (`deck serve`) open.
**Verifier:** orchestrator session. The author was a separate Sonnet sub-agent (author ≠ verifier).
**Diff range:** `a5da833..205657a` on `feat/slides`, 18 commits, one per task (plus design/tasks docs).
**Date:** 2026-11-27

## Gates

| Gate | Result | Source |
|---|---|---|
| pytest, Rust core default | 3246 passed | author report (not re-run) |
| pytest, `SPINAGRAM_RUST=0` | 3223 passed, 24 skipped | author report (not re-run) |
| `spinagram-slides` cargo test | 37 unit + 3 parity pass | author report |
| `spinagram-slides-js` cargo test | 19 unit + 8 host pass | author report |
| clippy `-D warnings` (workspace minus `spinagram-core-py`) / `cargo deny` | clean / ok | author report |
| Diagram SVG parity (3 font modes) | 49/49 identical | author report |
| wasm32 build of `spinagram-slides`, `spinagram-wasm` | ok | author report |
| Commit identity / attribution | 18/18 GitHub noreply identity, 0 attribution lines | **verified** (`git log`) |
| Organisation-name hygiene grep | 0 real hits (1 false positive: the word pair "browser" + "cascade" in the css-styling spec) | **verified** |
| `deck check slide-decks/basic` | 3 slides, 0 errors, 0 findings, 0.31 s wall | **verified** |
| `deck build -f svg` / `-f pptx -o <file>` | ok | **verified** |
| PPTX vs SVG (LibreOffice → PNG, by eye) | title, KPI cards, table, native column chart with average line + highlighted bar + value labels match the SVG preview | **verified** |

Pre-existing failures reported by the author (not caused by this work, not re-checked): `tests/test_web_unit.py`
(`web/` deps not installed), `png::tests::text_is_drawn_with_the_given_font_file` (system-font dependent), clippy
`used_underscore_items` in `spinagram-core-py` under rustc 1.100.

## Spike outcome (M0, `research/slides-spike-results.md`)

Takumi chosen behind `LayoutEngine`: 0.0 px max box error vs Chromium on all three reference slides (Blitz and the
Taffy + Parley prototype were 35 px off on tables), 0.4–1.0 ms/slide native, 2.6–3.4 ms/slide WASM, 1.7 MB gz.
React 19 (effects, Suspense/`use`, timers) runs in Boa under the virtual clock; bundle eval 75–140 ms once, ~150 ms
for 12 slides. rolldown viable but rejected (16 MB, 2.4 min build) in favour of an in-memory oxc linker.

## Defects found by the verifier

| ID | Severity | Finding | Repro | Expected |
|---|---|---|---|---|
| V-01 | Medium | `deck build -f pptx -o <directory>` crashes with `IsADirectoryError` (raw traceback) | `spinagram deck build slide-decks/basic -f pptx -o out/` | Write `out/<deck-name>.pptx` when `-o` is a directory (as `-f svg` does), or a clear CLI error — never a traceback |
| V-02 | Low | QA misses a text-on-line collision: on `03-chart`, the "260" value label sits on the dashed average line | `deck check slide-decks/basic` → 0 findings | `text-on-line` finding (SLD-18), or chart geometry offsets value labels clear of reference lines |
| V-03 | Info | `-f` accepts one format only (`svg,pptx` rejected) | `deck build ... -f svg,pptx` | Diagram `render` accepts a comma list; align for consistency (nice to have) |

## Open

- T17 `deck serve` (SSE `slide` events, per-slide error payloads, Slides page in `web/src/slides/`) — needs `web/`
  dependencies installed (`bun install` in `web/`).
- Known gaps listed in `tasks.md` § "Known gaps found while building M1" (dashed/collapsed borders, `font-missing`
  end to end, shadows spread/inset, gradient angle).


## Resolution (2026-11-27, author session)

| ID | Status | Commit |
|---|---|---|
| V-01 | Resolved: `-o` may be a directory (`<dir>/<deck>.pptx`, trailing `/` accepted) or a file; an unwritable path is a one-line error, exit 2; tests for both | 986da65 |
| V-03 | Resolved: `-f svg,pptx` builds several formats (`-o` must then be a directory) | 986da65 |
| V-02 | Resolved on both sides: chart geometry moves a value label inside its bar when above it would touch the reference line (the example's 280 and 260), and the new `text-on-line` QA rule (failing test first, then fix) catches a label crossing a reference line | 58dd2af |

Also: `tests/test_web_unit.py` now passes (`bun install --frozen-lockfile` in `web/`); the earlier failure was only the missing install.
Still failing here and unrelated to slides: `spinagram-core` `png::tests::text_is_drawn_with_the_given_font_file` (system fonts already draw the
glyph) and clippy `used_underscore_items` in `spinagram-core-py` under rustc 1.100.


## M3 verification notes (author session, 2026-11-27)

- Chart types: column, bar, stacked, line, area, waterfall, doughnut, ring, bullet, heatmap on `slide-decks/basic` slides 04-06; each builds as a
  native PowerPoint chart (heatmap: native shapes), annotations as native shapes aligned to the pinned plot area; `deck check` is clean.
- LibreOffice vs Chromium-SVG mean pixel difference (`tests/test_slides_pixel_diff.py`): title 0.46 %, kpis 0.80 %, chart 1.00 %,
  trends 0.65 %, parts 2.43 %, compare 1.22 % (targets 2.5 % / 3 %).
- Known deviations: the bullet chart's measure bar has the same thickness as the range bars in PowerPoint (one chart cannot vary bar
  thickness per series), the preview draws it thinner; line forecast segments are dashed in the preview, dash styling of PowerPoint line
  points is best effort.

## M3 verification (2026-11-27, orchestrator — author ≠ verifier)

**Diff range:** `1ca4c97..85bc403` (8 commits). Verified: identity (noreply) and 0 attribution lines on all 33 branch
commits; hygiene grep 0 hits; `deck check slide-decks/basic` → 6 slides, 0 errors, 0 findings; `deck build -f svg,pptx`
ok; LibreOffice PPTX render compared by eye with the SVG for `trends`, `parts`, `compare`. Gates (pytest 3263/3225+38
skipped, cargo, clippy, deny, bun 254/30, diagram parity 49/49, D2 pixel diff ≤ 2.43 %) are author-reported, not re-run.
Slides wasm 1.66 MB gz with a 1.70 MB CI budget → M2 size deviation closed.

| ID | Severity | Finding | Expected |
|---|---|---|---|
| V-04 | Medium | Doughnut slice value labels (70 / 33 / 18) are drawn in the SVG but missing in the PPTX doughnut | Native data labels on the doughnut series (or aligned native text shapes) so both outputs show them |
| V-05 | Low | Bullet chart in PPTX: the measure bar has the full band thickness and hides the qualitative ranges (Revenue row), so the chart reads as a plain bar (author's SPEC_DEVIATION) | Keep the ranges visible: e.g. measure as a separate overlaid native chart/series on the secondary axis with a narrower gap width, or measure drawn as a native shape over the range chart |
| V-06 | Low | Waterfall value labels sit inside the bars in PPTX, above them in the SVG; chart legends are centred in PPTX and left-aligned in the SVG | Same label position and legend alignment in both outputs |
| V-07 | Repo hygiene | `30c0474` committed `rust/target-slides-z/…/spinagram_slides_wasm.wasm` (6.4 MB) and other build output, removed in `2bccc6e`; the blobs stay in history (`.git` ≈ 37 MB). Branch never pushed | Before the first push, drop the blobs from the branch history (user decision) |


## Resolution of V-04 to V-07 (author session)

| ID | Status |
|---|---|
| V-04 | Resolved: doughnut series write `showVal=1` (python-pptx writes none by default); read-back test on the 70 / 33 / 18 values |
| V-05 | Resolved: the bullet chart holds only the ranges; the measure is a native shape per row aligned to the plot, under half the band thickness (a secondary-axis bar group with its own gap was tried first: LibreOffice ignores it, so it could not be verified). No SPEC_DEVIATION remains except that the measure is not chart data |
| V-06 | Resolved: waterfall value labels are native text shapes above each step (stacked charts allow no outside-end labels); legends carry a manual layout left-aligned over the plot like the SVG |
| V-07 | Resolved: history rewritten by the orchestrator, blobs dropped from the branch; backup branch `backup/feat-slides-pre-rewrite` is kept until the user deletes it |

D2 after the fixes: title 0.46 %, kpis 0.80 %, chart 1.00 %, trends 0.62 %, parts 2.36 %, compare 0.52 %.


## M4 verification notes (author session)

D2 after M4 (8 slides): title 0.46 %, kpis 0.80 %, chart 1.00 %, trends 0.62 %, parts 2.36 %, compare 0.52 %, flow 0.83 %, components 0.79 %.
Limitation: the browser (wasm) preview does not draw `<Diagram>` / `<Icon>` (server preview and exports do).

## M4 verification (2026-11-27, orchestrator — author ≠ verifier)

**Diff range:** `f9f65ed..3383765` (9 commits). Verified: 45 branch commits on the noreply identity, 0 attribution
lines, hygiene grep 0 hits, no blob > 200 KB added; `deck check slide-decks/basic` → 8 slides, 0 errors, 0 findings;
`deck build -f svg,pptx` ok; LibreOffice render compared by eye with the SVG for `parts`, `compare`, `flow`,
`components`. V-04 (doughnut labels 70/33/18), V-05 (thin bullet measure, ranges visible), V-06 (waterfall labels above
the steps, legends left-aligned) confirmed fixed in the PPTX. Components slide matches. Gates are author-reported.

| ID | Severity | Finding | Expected |
|---|---|---|---|
| V-08 | Medium | `<Diagram src>` on the `flow` slide renders the diagram **with its own page chrome** (top rule, "Release flow" title, `release-flow` id, footer rule) under the slide's title — SLD-22 says "without its own page chrome" | Embedded diagrams render chrome-less (no bar/title/kicker/footer), like the `theme-slide` variant idea; the slide owns title and source |
| V-09 | Low | Diagram geometry differs between outputs: in the PPTX the diagram title and boxes are larger than in the SVG, and the `approval` edge label overlaps the arrow and the Review/Ship box edges; the diagram fills only ~⅓ of the slide height, leaving ~40 % empty | Same scale and label placement in SVG and PPTX (one fit rule); the diagram scales to its element box; `deck check` flags a diagram label colliding with an edge/box |


## Tailwind milestone TW (author session, 2026-11-27)

Evidence and the proposal: `research/slides-tailwind-shadcn.md`; generator choice: `research/tailwind-rust-generator-spike.md`
(user decision: the official Tailwind v4 `compile()` in the runtime; Rust generators not adopted).

| ID | Status |
|---|---|
| V-10 | Resolved (TW1): library CSS in `@layer spinagram.base, spinagram.components`; layered Tailwind utilities beat it (`p-10` gives 40 px) |
| V-11 | Resolved (TW2): ignored declarations are attributed to rendered elements by a selector matcher (nested rules included); non-visual properties are no-ops; a full Preflight + utilities sheet gives 0 findings |
| V-12 | Resolved (TW6): a CSS `@import` nothing resolved is an `unresolved-import` error (once per deck, native and wasm); `@import "tailwindcss"` and the slide preset resolve |
| V-13 | Won't do: shadcn/ui is out of scope (no built-in clsx / tailwind-merge / cva, no `node_modules` resolution, no shadcn examples) |
| V-14 | Resolved (TW7): `thead`/`tbody` rows are numbered together (the header row was overwritten by the first body row), painted or text-bearing elements inside a cell (badges) are drawn as native shapes over the PPTX table |
| V-15 | Resolved (TW7): single-side borders are in the IR (one-bar border drawables merged per side), drawn in SVG as bars and in PPTX; the engine paints cell borders only in `border-collapse: separate` tables, so collapsed tables (Preflight default) are rendered `separate` with no spacing and a `tr` border is handed to its cells (`:where(sel) > td`, specificity-neutral) |
| V-16 | Deferred: the "browser DOM (fallback)" preview mode is unchanged (not a gate; M5 territory) |

Tailwind itself (TW3): `tailwind.js` (4.3.5, 352,648 B raw / 86,641 B gz, MIT, separate from `runtime.js` which is unchanged at 136,484 B) is evaluated only when a
deck's CSS imports `tailwindcss` or `@spinagram/slides/tailwind.css`. Candidates are the `className` tokens of every rendered tree (runtime-built classes included).
The design system is cached per sheet and the built CSS per candidate set (a process-wide worker thread with a 128 MiB stack keeps both warm for `deck serve`).
Boa 0.22, release: cold `compile()` + first build 228 ms (below the 1 s threshold, so no disk cache), warm build for a new candidate set 24 ms, `deck build` of the
5-slide tailwind deck 172 ms with the generator warm. The browser runs the same `tailwind.js` in the page's engine; the slides wasm is unchanged.
Parity: generated CSS renders the deck with identical IR boxes and byte-identical SVG vs the official CLI CSS (`tests/tailwind_jit.rs`).

Tailwind deck vs real React + react-dom in Chromium (`tests/test_slides_tailwind_baseline.py`, official Tailwind CSS): native SVG title 0.46 %, kpis 0.12 %, bars 0.10 %,
table 0.15 %, dark 0.04 % (limit 0.5 %); PPTX 1.11 / 0.50 / 0.33 / 0.42 / 0.32 % (limit 2.5 %). D2 (PPTX vs SVG): basic title 0.46, kpis 1.04, chart 1.00, trends 0.62,
parts 2.36, compare 0.52, flow 0.83, components 0.79 %; tailwind title 1.00, kpis 0.49, bars 0.30, table 0.31, dark 0.31 %.

SPEC_DEVIATIONs: (1) the preset keeps Tailwind's own spacing scale and exposes the `rem` token (default 16 px) instead of rescaling the canvas; (2) Tailwind runs on a dedicated
worker thread (Boa's `compile()` overflows a 2 MiB stack); (3) collapsed tables are laid out `separate` for the engine (see V-15); (4) `UnsupportedCss` gained an optional `class`
(schema regenerated); (5) the baseline test needs bun, Playwright Chromium, soffice and pdftoppm and skips otherwise.

### TW gates (author session, final)

pytest 3286 passed (Rust core) and 3225 passed / 61 skipped (`SPINAGRAM_RUST=0`); `cargo test` all green except `spinagram-core png::tests::text_is_drawn_with_the_given_font_file`
(crate untouched by TW, environment font issue); clippy `-D warnings` clean for the slides crates (`spinagram-core-py` has an existing `used underscore-prefixed item` lint on
the toolchain here, untouched); `cargo deny check` ok; bun 32 (wasm) + 254 (web) pass; diagram SVG parity 49/49 in all font modes; slides wasm 1,673,981 B gz against the
1,700,000 budget (the first TW build was 1,727,037: the typed CSS printer pulled in by the rule matcher cost about 53 KB, so the matcher uses a small tokenizer).
`rust/spinagram-core-py` lint and the png test predate this milestone.

## TW verification (2026-11-27, orchestrator — author ≠ verifier)

**Diff range:** `96e7108..d8cafe6` (8 commits). Verified: all branch commits on the noreply identity, 0 attribution
lines, hygiene grep 0 hits, clean tree; the only large blob is the intended `runtime/tailwind.js` (0.35 MB, pinned
Tailwind 4.3.5 bundle, licence recorded). `slide-decks/tailwind` needs only `@import "@spinagram/slides/tailwind.css"`
(no CLI, no node_modules): `deck check` → 5 slides, 0 findings, 0.73 s wall incl. the Tailwind compile in Boa;
`deck build -f svg,pptx` ok; LibreOffice PPTX matches the SVG by eye for `kpis`, `table` (row and header rules now drawn)
and `dark`. Gates and parity numbers (SVG 0.04–0.46 %, PPTX 0.32–1.11 % vs React+Chromium) are author-reported.

| ID | Severity | Observation | Suggestion |
|---|---|---|---|
| V-17 | Low | The example deck uses web-scale type (`text-lg` labels, small deltas) on a 1920×1080 canvas; labels are hard to read at presentation distance. The preset keeps Tailwind's scale (`rem` token default 16 px, author SPEC_DEVIATION) | Default the preset's root to a slide scale (e.g. 24 px) or document the `rem` token prominently; size the example deck for slides |
| V-18 | Low | `table` slide: the first column header ("Region") sits indented/centred relative to its left-aligned cells (same in SVG and PPTX) | Check `th` alignment default vs Tailwind Preflight (`text-align: inherit`) in the example and the table mapping |
| V-19 | Low | `dark` slide: the badge text is dark blue on a dark blue fill (low contrast) in both outputs and `deck check` does not flag it | Add a text-contrast QA rule (WCAG ≥ 4.5:1 for text) or fix the example colours |


## Quality milestone Q (author session, 2026-11-27)

| ID | Resolution |
|---|---|
| V-08 | Resolved (Q1): an embedded `<Diagram>` drops `chrome-*` (bar, title, kicker, footer, logo), is transparent and cropped to its content (`Scene.view`); the slide owns title and source |
| V-09 | Resolved (Q1, Q2): SVG nests the cropped viewBox, PPTX scales the group by the same `min(w/vw, h/vh)` and centres it (test: same aspect, group size within 1.5 px); the element fills the space left in the frame; `deck check` reports `diagram-label-collision` (error) from the diagram QA (`label hides its own arrowhead`) and `diagram-issue` for other P0/P1; the example flow now has gaps wide enough for its label |
| V-16 | Resolved (Q8): the DOM fallback gets the style sheets the slides were drawn with (Tailwind already built) and the same html; bun test checks it |
| V-17 | Resolved (Q4): preset root 24 px (`--sp-rem`, overridable by the `rem` token); both example decks re-sized (body 24+ px, labels 18+ px); `min-font-size` rule |
| V-18 | Resolved (Q6): PPTX cell alignment is left, centre or right as the engine placed the text |
| V-19 | Resolved (Q5): `text-contrast` flags the dark-blue-on-dark-blue badge (1.8:1); example colours fixed (emerald-700, blue-100/800 and dark variants) |
| `lines:` overlap | Not reproduced (Q3): the layout reserves wrapped lines in 96 model configurations (width 300-420, height 200-430, body 16-22 px, icon) and 72 rendered ones (width 260-400, left/centre, box/note/quote) and Chromium text boxes never intersect. Added `node-text-overlap` (a line wider than its text area, which a reflowing renderer wraps over the next line, or intersecting blocks; P0, deferring to overflow findings) with tests; no diagram golden changed (parity 49/49) |

Q7 fidelity: dashed/dotted borders (IR style, SVG dash pattern, PPTX `prstDash` dash/sysDot), shadow spread (IR, SVG, PPTX `sx`/`sy`), inset shadow = `unsupported-css`, gradient angle from the engine's start/end points (SVG userSpaceOnUse; PPTX stays `unsupported-css` unless an image), `font-missing` from the first-choice `font-family` of rendered elements against the engine's registered families.
Side effects found while measuring: the PPTX line pitch was the glyph box, not the CSS line-height (multi-line text was 15 % tighter than the SVG): fixed (`_pitch`); the dashed `avg` line of the chart golden was drawn as a solid ring: now dashed; chart reference labels move to the left end when the right end would sit on a bar.

### Professional review pass (Q9)

Every slide of `slide-decks/basic` (8) and `slide-decks/tailwind` (5) was rendered to PNG (SVG through Chromium and PPTX through LibreOffice) and inspected. Defects found and fixed in the decks/components:

| Slide | Defect seen | Fix |
|---|---|---|
| basic title | a title and one line in the top-left corner of an empty slide | large title centred vertically with an accent rule |
| basic kpis | second card had no delta line (uneven cards), a third of the slide empty | three cards with deltas, tighter gaps |
| basic chart | `avg 288` label printed over the highlighted Q6 bar (red on orange) | the label moves to the left end of the line (layout rule); chart 1680 x 700 |
| basic trends, parts, compare | charts stopped at 60 % of the height, widths summed past the frame | heights 700, widths fit the 1680 px frame |
| basic components | bottom fifth empty | gap 52 px |
| basic flow | diagram with its own title/footer/id chrome, a third of the slide, label on its arrowhead | chrome-less, 6 nodes in a snake layout that fills the box, wide gap for `approved` |
| tailwind kpis | cards in the upper half, nothing below | takeaway bar anchored to the bottom |
| tailwind bars | bars left-aligned with an empty right fifth, large gap under the subtitle | bars spread across the width, container fills the frame |
| tailwind table | bottom third empty | taller rows and a footnote |
| tailwind dark | card in the top-left, badge unreadable (V-19) | content centred vertically, readable badge |

Before/after (640 px JPEGs): `.specs/features/slides/q-review/`.
Numbers after the pass: tailwind vs React+Chromium, native SVG title 0.40 %, kpis 0.31 %, bars 0.12 %, table 0.14 %, dark 0.14 % (limit 0.5 %); PPTX 1.41 / 1.78 / 0.71 / 0.76 / 0.80 % (limit 2.5 %).
D2 (PPTX vs SVG): basic title 1.18, kpis 1.30, chart 1.02, trends 0.63, parts 2.31, compare 0.51, flow 0.90, components 0.79 %; tailwind title 1.67, kpis 1.66, bars 0.66, table 0.67, dark 0.69 %. Limits unchanged (2.5 % card/text/table, 3 % chart).
SPEC_DEVIATIONs: Q1 and Q2 and Q4 and Q5 share commits (their code is interleaved); the contrast rule treats bold text >= 18.66 px as large (WCAG), not only >= 24 px; the baseline harness sets `text-rendering: geometricPrecision` so Chromium DOM text matches SVG text (hinting, not layout).

### Q gates (author session, final)

pytest 3294 passed (Rust core), 3227 passed / 67 skipped (`SPINAGRAM_RUST=0`); `cargo test` 376 passed, 0 failed (the png font test is now independent of system fonts); `cargo clippy --workspace --all-targets -D warnings` clean
(the `used_underscore_items` lint of `spinagram-core-py` is allowed on the pyo3 init function, with a comment); `cargo deny check` ok; bun 33 (wasm) + 254 (web) pass, `tsc` clean; diagram SVG parity 49/49 in subset, embed and link font modes;
slides wasm 1,682,853 B gz against the 1,700,000 budget (was 1,673,981 before Q: +8.9 KB for the new QA rules, dashes, gradients and table CSS); D2 and React+Chromium numbers above.

## Q verification (2026-11-27, orchestrator — author ≠ verifier)

**Diff range:** `e0d1b52..HEAD` (12 commits). Verified: noreply identity on all branch commits, 0 attribution lines,
hygiene grep 0 hits, clean tree, no new blob > 150 KB (q-review JPEGs 200 KB total). Before/after review images
(`q-review/`) confirm: embedded diagram without chrome and filling its box, edge label clear of the arrows; chart scaled
to the slide with `avg 288` clear of the bars; Tailwind KPIs at slide scale with a takeaway banner. Gates are
author-reported (pytest 3294 / 3227+67 skipped, cargo 376/0, workspace clippy clean, deny ok, bun 33/254, parity 49/49,
slides wasm 1,682,853 B gz).

**Q3 / `lines:` overlap — closed, not a layout bug.** Reproduced with the original spec (node 400×430 px,
`lines: [Repositório e pipeline criados, Segredos e observabilidade embutidos, Políticas checadas no MR]`, a private
theme with Nunito body text) on spinagram 0.6.0 and on this branch: the wrapped line reserves its height and nothing
overlaps in the PNG (`spinagram check` 0 issues, correctly). The overlap seen earlier came from viewing the SVG through
an HTML `<img>`, where the browser cannot load the theme's web font, falls back to a wider face and the pre-wrapped lines
(measured with Nunito) overflow. Follow-up idea (low): when an SVG is meant to be embedded as an image, default to the
`embed`/`subset` font mode or warn in `check` when the font mode is `link`.


## Diagram polish QD (author session, 2026-11-27)

| Finding | Resolution |
|---|---|
| 1. Edges without `route:` go diagonal | QD1: `route` on the edge, CSS `route`, diagram `edge_route`, theme `defaults.edge.route`, in that precedence; `straight` is explicit; `diagonal-edge` (P2) in `check` and `deck check`; slide diagrams default to ortho; examples that rely on diagonals now say `edge_route: straight` (no output change) |
| 2. PPTX connectors are `line` | QD3: `bentConnector2/3` with `adj1`, flips/rotation solved by search so the read-back polyline equals the route (16 orientations tested), glue idx on both ends; aligned ortho edges are flat elbows; more than two bends or a U with vertically aligned ends fall back to a freeform (rounded bends sampled from the quadratics). Impress via UNO: moving Validate keeps all five connectors orthogonal (before QD3 the flat edge turned into a diagonal) |
| 3. Sharp bends | QD2: `corner-radius` (CSS, theme `defaults.edge.corner_radius`; slides 14 px) clamped to half the shorter segment; round joins, round caps on solid lines; SVG (Python reference and Rust, parity), PNG, Excalidraw `roundness`, Figma curved segments. PPTX elbows stay sharp by design (PowerPoint has no rounded elbow) |
| 4. Cramped nodes | QD4: slide diagrams use 32 px node padding (theme 22), 14 px title/body gap, 24 px margin under the text; default-theme goldens unchanged |

Router quality (smooth edges only, so goldens stay): a Z route's middle segment moves to the midpoint between the ends when clear of every box, a U route runs 36 px from the boxes, the label is centred on the longest straight run.
Not done: parallel-edge spacing beyond the existing shared-trunk behaviour (fan-out and fan-in draw one trunk), arrowhead scaling (SVG markers already scale with the stroke width; PPTX uses `med`).
Example: `slide-decks/basic/specs/flow.yaml` (staggered nodes, fan-out, fan-in, `approved`, `rollback` return edge) and `examples/orthogonal/orthogonal.yaml` (counted by the parity harness: 50 of 50 identical; the 49 existing goldens did not change).
Before/after (640 px): `.specs/features/slides/q-review/qd-flow-before.jpg`, `qd-flow-after-svg.jpg`, `qd-flow-after-pptx.jpg`, `qd-orthogonal-after.jpg`.
D2 after QD (PPTX vs SVG): basic flow 0.88 %, others unchanged (title 1.18, kpis 1.30, chart 1.02, trends 0.63, parts 2.31, compare 0.51, components 0.79); tailwind 1.67 / 1.66 / 0.66 / 0.67 / 0.69 %.
SPEC_DEVIATIONs: the QD3 commit precedes QD2 and imports `rounded_segments` that lands with QD2 (the pair is green together); QD1 and QD5 touched example files (`edge_route: straight`) so `check` stays clean; the rounded freeform fallback replaces arcTo with sampled quadratics.

### QD gates (author session, final)

pytest 3332 passed (Rust core), 3263 passed / 69 skipped (`SPINAGRAM_RUST=0`); `cargo test` 377 passed, 0 failed; workspace clippy `-D warnings` clean; `cargo deny` ok; bun 33 (wasm) + 254 (web), `tsc` clean;
diagram SVG parity 50/50 in subset, embed and link font modes (the 49 existing goldens did not change; the 50th is `examples/orthogonal/`); slides wasm 1,682,853 B gz (unchanged, budget 1,700,000; the main wasm is 661,574 B);
D2 above. The scene JSON carries `corner_radius` only when it is non-zero, so scenes of existing diagrams serialise as before (schema regenerated).
