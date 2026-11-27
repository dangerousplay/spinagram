# Slides M0 spike: results

**Date:** 2026-11-26 · **Code:** `rust/spikes/slides-layout/` (own `[workspace]`, not a member of `rust/Cargo.toml`, not shipped)
**Question (from `slides-native-renderer.md`):** which layout engine renders slides natively, with React running in Boa?
**Rule:** best box diff that meets ≤ 16 ms/frame in WASM; if two tie, prefer the one whose animation support we do not
have to write.

## Method

- Three neutral 1920×1080 reference slides (`slides/s1..s3.html`, synthetic "Example Co" content): `s1` title + wrapped
  paragraph + four flex KPI cards, `s2` a real `<table>` (collapsed borders, right-aligned numbers) + a list + a pill tag,
  `s3` a flex bar chart with absolutely positioned label, average line and legend (inline-block swatches).
- Every element carries `data-id`. Reference boxes (`reference/*.boxes.json`) come from headless Chromium
  (`getBoundingClientRect`, line count from `Range.getClientRects`). Fonts: Noto Sans Regular/Bold registered by file in
  every engine (no system fonts), so text metrics are comparable.
- `compare.py` matches each engine's boxes to Chromium (by `id` where the engine exposes it, otherwise by text sequence)
  and reports within-2 px %, median/max error, and text line-count equality. Table row groups and rows (`thead/tbody/tr`)
  are not scored (some engines do not expose them). A negative control (slide 1 boxes scored against slide 3) gives 33 %
  within 2 px, so the metric is not trivially satisfiable.
- Native timings: release build, median of 30 runs, includes HTML parse + CSS + layout (not painting). WASM: the same code as
  a `cdylib` for `wasm32-unknown-unknown`, instantiated in bun (V8), median of 12 runs, no `wasm-opt`.
- Everything ran under `capped -m 6G` with `cargo -j 4`; no run hit the cap (no exit 137).

## Box diff vs Chromium (max error in px; line counts of text leaves equal)

| Engine | s1 cards/text | s2 table/list | s3 chart | Notes |
|---|---|---|---|---|
| **Takumi 2.22.1** | 0.0 · 21/21 | **0.0** · 27/27 | 0.0 · 15/15 | exact on all matched boxes; `s2` 34 of 37 ref boxes matched by text order (3 are structural) |
| Blitz 0.3.0-beta.5 (Stylo + Taffy + Parley) | 0.4 · 21/21 | **35.5** · 30/30 | 0.5 · 15/15 | table columns 474/211 vs 509/199 px; rows 72 vs 69 px; flex and text exact |
| Own Taffy 0.16 + Parley 0.13 (+ scraper, lightningcss) | 0.4 · 21/21 | **35.5** · 30/30 | 30.1 · 14/15 | same table error as Blitz (Taffy grid ≠ CSS table sizing); `s3` miss = inline-block swatches in a text run (not implemented); 237 lines for this subset |

Reading: on flex/block/text all three agree with Chromium within half a pixel. The differences are structural: Takumi has a
CSS table algorithm; Blitz and our prototype rely on Taffy, which has no table layout (grid approximation: 35 px).

## Time per slide

| Engine | Native (parse + layout) | Native incl. paint document | WASM (bun/V8, incl. paint document JSON) | WASM size raw / gzip |
|---|---|---|---|---|
| Takumi | 0.42–1.04 ms | 1.3–2.1 ms (`paint_tree`, 49–82 nodes) | **2.6–3.4 ms** (opt-level `s`) | 6.3 MB / 2.1 MB (opt 3) · **4.6 MB / 1.7 MB** (opt `s`, stripped) |
| Blitz | 0.43–1.06 ms | n/a (we would read the layout tree and paint ourselves) | 1.6–2.5 ms (layout only) | 12.5 MB / 3.5 MB |
| Own Taffy + Parley | 0.61–1.22 ms | n/a | not built (scraper pulls `getrandom` without a `wasm_js` backend; estimate only, not measured) | not measured |

All measured engines are far inside 16 ms/frame in WASM. The existing diagram wasm is 1.9 MB / 650 KB gzip, so the slides
engine ships as a separate, lazily loaded module (feature `slides` of `spinagram-wasm`).

## Animation probe (`slides/anim.html`)

One `@keyframes` (translateX 0→200 px + opacity 0→1, 500 ms, linear) and one `transition: transform 500ms`.

- **Takumi:** passing `time_ms` interpolates the keyframe: box x = 100 / 200 / 300 px at t = 0 / 250 / 500 ms (transform
  matrix of the measured node). `paint_tree` reports the element `opacity-zero` as *unpainted* at t = 0 and exposes
  `Effects.opacity`. The `transition` declaration is reported in `ignoredDeclarations` (`unknown-property`): transitions
  need our own state diff. Cost: a full paint document at one time point ≈ 0.3 ms for this tiny slide.
- Blitz: Stylo implements CSS animations, but Blitz's public API did not expose a way to sample at an arbitrary time in the
  time-box (not evaluated further: it is out on the box-diff criterion).
- Own: nothing implemented (research estimate: 3–4 weeks for interpolation).

## React in Boa 0.22 (`boa-probe`, deterministic host)

React 19.2.0 + `react-reconciler` 0.33.0 with a host config that builds a plain element tree, bundled to one 133 KB minified
IIFE (bun is used for the spike only). `host.js` (26 lines) replaces `setTimeout/setInterval/requestAnimationFrame/
performance.now/queueMicrotask` with one queue ordered by `(virtual time, seq)`; Rust drives `__host.step(limit)` then
`Context::run_jobs()`.

| Check | Result |
|---|---|
| `useState` + `useEffect` + `setTimeout(250)` counter | `tick` = 0 / 1 / 2 / 4 at virtual t ≤ 0 / 300 / 600 / 1000 ms (ticks at 250, 500, 750, 1000) |
| Suspense + `use(promise)` resolved by a 400 ms timer | fallback until 400 ms, content after (observed at 300 vs 600 ms) |
| Cold start | context + host 1.4 ms; **bundle eval 74–136 ms** (varies by run) |
| Mount + 1 s virtual run, 1 slide (87 nodes) | 11 ms |
| 12 slides (12 roots, 87 nodes each, 165 timer steps) | **121–151 ms** |
| Determinism | no wall-clock read anywhere; repeated runs give the same trees |

Verdict: full React works in Boa, including effects, timers, Promises and Suspense, under a virtual clock. Cold start is
noticeable (~0.1 s) but paid once per process (`deck serve` keeps the context warm). QuickJS stays the documented swap if a
real deck exceeds budget.

## R6: rolldown as a library linker

`rolldown` 1.3.2 has a usable library API (`Bundler::new(BundlerOptions{input, cwd, ..}).generate().await`): a two-module TSX
project (`a.tsx` importing `b.ts`) linked into one asset in **2.8 ms**. Costs: a 2 min 24 s cold release build (5 min 48 s CPU),
a 16.4 MB probe binary, and an async (`tokio`) API. Verdict: viable, **not adopted for M1**; the sync, in-process
oxc + registry linker (design §4.2) is smaller and enough for relative imports inside a deck folder. Revisit when the linker
pass passes ~300 lines or when decks need `node_modules` resolution (task T6 records the re-evaluation).

## Decision

**Layout engine: Takumi** (via `takumi-core` `paint-tree` feature, behind our `LayoutEngine` trait).

1. Box diff: only engine exact on all three slides (0.0 px, including tables); decision rule step 1 is decisive.
2. WASM: 2.6–3.4 ms/slide, 1.7 MB gzip: meets ≤ 16 ms/frame; Blitz is 2x the size for a worse table result.
3. Animation: keyframes already interpolate at `time_ms`; the other options would be written by us (own) or are not
   reachable (Blitz). Transitions remain ours in every option.
4. It hands us a serialisable paint document with element ids, tags, classes, transforms, drawables, effects, glyph runs,
   `unpainted` and `ignoredDeclarations`: that is most of the IR and the unsupported-CSS detector.

Does the result contradict a locked decision in a user-facing way? No: the locked options were "Takumi / Blitz / own, chosen
by spike", Boa for JS, preview = export through WASM. All hold. Wording that changes (applied in context.md/spec.md): Chromium
is only the fallback path and parity reference; the "own Taffy + Parley" lean is retired.

## Risks carried forward

| Risk | Evidence | Mitigation |
|---|---|---|
| `paint-tree` is behind a feature of `takumi-core`, outside the stable `takumi` facade (the facade's own docs call `unstable` semver-exempt) | `takumi` 2.22.1 does not forward `paint-tree`; we depend on `takumi-core =0.39.0` | pin exact versions, one adapter file, parity fixtures, `LayoutEngine` trait |
| One maintainer | crates.io / repository | trait seam; own-engine prototype shows the fallback is ~1 file for flex/text but not tables |
| Three slides are a narrow sample | spike scope | M1 adds the parity fixture and grows it with every component |
| Takumi text engine ≠ PowerPoint metrics | by construction | explicit line breaks, `wrap=none`, fonts named |
| Boa cold start ~0.1 s, slower than QuickJS | measured | keep context warm; swap documented |
| Opacity not in `measure` | spike | read it from `paint_tree` `Effects` (done in design) |
| `transition` ignored by Takumi | `ignoredDeclarations` | reported as `animation-not-exported`; animation milestone owns it |

## Vendored artefacts and licences (spike only)

`fonts/NotoSans-Regular.ttf`, `NotoSans-Bold.ttf` (SIL OFL 1.1, from the system `fonts-noto-core` package, already a
dependency class of the repo via the bundled Noto symbol fonts). `boa-probe/js/node_modules` (ignored): `react` 19.2.0 (MIT),
`react-reconciler` 0.33.0 (MIT). Crates: takumi 2.22.1 / takumi-core 0.39.0 (MIT OR Apache-2.0), blitz-* 0.3.0-beta.5
(MIT OR Apache-2.0), taffy 0.16 (MIT), parley 0.13 (Apache-2.0 OR MIT), scraper 0.23 (ISC), lightningcss 1.0.0-alpha.72
(MPL-2.0), boa_engine 0.22 (Unlicense OR MIT). `cargo deny` is checked when each crate enters `rust/` (task T2).

## How to reproduce

```bash
CAP=<path to scripts/capped>
cd rust/spikes/slides-layout
uv run --extra png python reference/chromium_boxes.py          # Chromium reference boxes
$CAP -m 6G -- cargo build -j 4 --release -p takumi-probe -p blitz-probe -p own-probe -p boa-probe
./summary.sh                                                   # box diff + native ms
cd boa-probe/js && bun add react@19.2.0 react-reconciler@0.33.0 && bun build entry.js --target=browser --format=iife --minify \
  --define 'process.env.NODE_ENV="production"' --outfile=bundle.js && cd ../.. && target/release/boa-probe 12
$CAP -m 6G -- cargo build -j 4 --release --target wasm32-unknown-unknown -p takumi-wasm -p blitz-wasm && bun wasm_run.mjs target/wasm32-unknown-unknown/release/takumi_wasm.wasm
```


## M2 follow-up: shrinking the slides wasm (2026-11-27)

Measured on `web/src/wasm-slides/spinagram_wasm_bg.wasm` (wasm-bindgen output with name and producers sections removed). Boa is
not in the browser wasm (the browser's engine runs React); fonts are not embedded.

| Step | raw | gzip |
|---|---|---|
| Baseline: `spinagram-wasm --features slides`, opt-level s | 8.20 MB | 2.59 MB |
| + `wasm-opt` -Oz / -O3 / -Os on that | 7.5-7.65 MB | 2.69-2.70 MB (worse) |
| Own crate `spinagram-slides-wasm` (drops spinagram-core: edit ops, regex, saphyr, second skrifa) | 6.58 MB | 2.07 MB |
| + opt-level z, panic=abort, fat LTO | 4.98 MB | 1.73 MB |
| + `wasm-opt -Oz` on that | 4.22 MB | 1.74 MB (raw -15 %, gzip +0.1 %) |
| + drop WOFF/WOFF2 decoders (`spinagram-slides` feature `woff`, off in the wasm) | 4.73 MB | **1.62 MB** |
| Final build.sh output (with `wasm-opt -Oz` when binaryen exists) | 3.98 MB | **1.63 MB** |

CI budget: 1.70 MB gzip (achieved + ~4 %). The M2 size deviation is closed. Remaining contributors (twiggy on the unstripped
build): ICU data tables in `.rodata` (~1.1 MB raw, pulled by takumi-core), `lightningcss` property parsing, takumi layout.
