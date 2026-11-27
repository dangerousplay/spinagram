# Research: native (Rust) renderer for slides

**Date:** 2026-11-26 · **Feature:** `features/slides/` · **Directive:** the browser is used only as a fallback or when
running on WASM; the default path renders natively in Rust for performance.

## What the browser did for us (and must now be replaced)

| Stage | Browser path (spike) | Native replacement needed |
|---|---|---|
| 1. TSX → JS | (bundler) | **oxc** (`oxc_parser`, `oxc_transformer`, `oxc_codegen`) — settled |
| 2. Run React components → element tree | V8 in Chromium | an embedded JS engine, *or* the browser's own engine when running on WASM |
| 3. CSS cascade + computed values | Blink style | `cssparser` + `selectors` (already in core) + **lightningcss** values, or Stylo |
| 4. Layout (block/flex/grid) + text shaping/line breaking | Blink layout | **Taffy** + **Parley** (both Linebender/Dioxus ecosystem), or an engine built on them |
| 5. Boxes → IR → SVG / PNG / PPTX | DOM measurement + exporter | own IR (same as spike); existing SVG/PNG (resvg) and PPTX backends |

Key consequence: on WASM the page already has a JS engine, so stage 2 only needs a Rust-embedded JS engine on the
native path. The layout engine (stages 3–5) is Rust in both modes, so **one renderer is the source of truth** for
preview, QA and export; the browser HTML render becomes the fallback only.

## Stage 2 — running React natively

| Option | What | + | − | Effort |
|---|---|---|---|---|
| **rquickjs** (QuickJS-ng) | Embed QuickJS; run the oxc output with React + a small host renderer (react-reconciler host config → element tree, no HTML string) | ~6× faster than Boa on the boa-dev V8 bench (QuickJS 1,227 vs Boa 215, secondary source); small; React SSR in QuickJS is documented by others | C code (built with `cc`, already compiled per wheel like resvg); not used on WASM (browser engine instead) | 2–3 wk |
| **boa_engine** 0.21 | Pure-Rust engine, Test262 ~94–96 % | Pure Rust, `cargo deny`-friendly, one toolchain | Slowest (no JIT); React's size makes cold start noticeable; perf is the project's current focus | 2–3 wk (+ perf risk) |
| V8 (`deno_core` / `ssr_rs`) | Embed V8 | Fastest, full compat | +tens of MB per wheel, slow builds, no WASM, heavy for a CLI | 3–4 wk incl. packaging |
| No JS: restricted TSX interpreted from the oxc AST | Treat TSX as templates (props, map, conditionals) | No engine | Not React; breaks on real component code; reimplements JS | 4–6 wk, fragile — not recommended |

## Stages 3–5 — HTML/CSS layout natively

| Option | What | + | − | Effort |
|---|---|---|---|---|
| **Blitz** (Dioxus Labs) | Full HTML/CSS renderer: html5ever + **Stylo** (Firefox CSS) + Taffy + Parley; beta 0.3.0-beta.2 | Broadest real CSS (Stylo); maintained; layout tree available to read boxes | Beta API churn; Stylo is a heavy dependency (compile time, WASM size); paints through Vello, so we'd read its layout tree and ignore its painter | 4–6 wk |
| **Takumi** | "JSX/HTML/node tree → image" engine (Satori alternative), Taffy + Parley, flex/grid/block/inline/float, SVG + raster output; Apache-2.0 | Built for exactly this job; fast (2–10× Satori+resvg, project claim); portable | Subset CSS; built to output images — reading its box tree for PPTX needs API access we must verify; one-maintainer risk | 3–5 wk (+ API risk) |
| **Own subset engine** | Reuse core `cssparser`/`selectors` cascade + lightningcss values + **Taffy** + **Parley** → IR | Exactly the slide CSS subset we already enforce (unsupported CSS fails the build); deterministic; pure Rust → same code in WASM; fits crates-first and Verus/parity culture; shares font stack (`skrifa`) with diagram text | Most code to own; text parity with browsers is our problem | 8–12 wk |
| Chromium (Playwright) | Status quo | Full CSS, already working in the spike | Slow, heavy runtime | fallback only (~1 wk to keep) |

## Cross-cutting

- **Text:** whichever engine, line breaking must use the theme fonts with the same metrics as diagram text
  (`skrifa`); Parley uses `skrifa`/`swash`, which keeps one font stack.
- **Preview truth:** the preview should show the engine's own render (SVG from the IR, WASM in the browser), not the
  browser's HTML — otherwise preview and export disagree. Browser-HTML preview stays as fallback mode.
- **Charts:** geometry in the Rust core is the same work under every option (3–4 wk).
- **Future milestone (JSX/CSS diagrams):** stage 2 (element tree from JSX) and stage 3 (CSS cascade) are exactly what
  JSX-defined diagrams need; an own subset engine or Blitz both keep that seam.

## Total effort to MVP (native path + browser fallback), person-weeks

| Combination | Weeks | Risk |
|---|---|---|
| rquickjs + Takumi | ~14–18 | Takumi API access for boxes; CSS subset gaps |
| rquickjs + Blitz | ~15–20 | beta churn; Stylo weight (WASM size, build time) |
| **rquickjs + own Taffy/Parley engine** | ~19–25 | most code, best control and WASM story |
| Boa + own engine | ~19–25 (+ perf risk) | slow cold start on large decks |
| (reference) Chromium-only hybrid from the earlier plan | ~9–13 | slow, heavy runtime; not native |

Recommendation (to confirm): a 1–1.5 week **spike** rendering the same 3 reference slides through Takumi, Blitz and a
minimal Taffy+Parley prototype, measuring box-level diff vs the browser, render time and WASM size, then choose. Default
lean: **rquickjs + own subset engine on Taffy + Parley**, because the slide CSS subset is already enforced and it is the
only option that is pure Rust end to end in WASM with the same fonts as diagrams.

---

## Decisions so far (user, 2026-11-26)

| Question | Decision |
|---|---|
| Embedded JS engine (native path) | **Boa** (pure Rust). On WASM the browser's engine runs the components |
| Layout engine | **Spike first, then choose** (Takumi vs Blitz vs own Taffy + Parley) |
| Browser preview | **Engine render via WASM** (preview = export); browser-HTML only as a fallback toggle |
| React scope | **Full React** (hooks with effects, async state, Suspense) — needs an event loop in the host |

## Future: animations (planned now, built later)

Animations will reuse **CSS** (`@keyframes`, `transition`, `animation-*`, easing) and **JavaScript** (React state over
time, `requestAnimationFrame`, a Web Animations subset). This turns the renderer from `slide → boxes` into
`slide × time → boxes`, so every option is re-evaluated against these requirements:

| ID | Requirement for animation-readiness | Why |
|---|---|---|
| ANI-R1 | Style is computed **at a time t**: keyframe/transition interpolation of numbers, lengths, colours, `transform`, `opacity` | CSS animations without a browser |
| ANI-R2 | A **virtual, deterministic clock** in the JS host: `setTimeout`, `requestAnimationFrame`, `performance.now`, Promise jobs advance by frame, not wall time | Same frames every export (video/GIF), testable goldens |
| ANI-R3 | **Incremental frames**: re-cascade/re-layout only what changed; budget ≤ 16 ms per slide frame in WASM | Smooth preview at 60 fps |
| ANI-R4 | `transform` and `opacity` are first-class in the IR (not "unsupported CSS") | Most motion is transform/opacity |
| ANI-R5 | Export targets: PPTX native animations (entrance/exit/emphasis/motion path/Morph, written as `p:timing` XML — python-pptx has no API), video/GIF from rendered frames, HTML (CSS kept as-is) | Animations must survive in every output, natively where possible |
| ANI-R6 | Step-through (builds) map to PPTX click sequence and to the preview's next/prev | Presenter flow |

### How each choice scores on animation-readiness

| Option | ANI-R1 keyframes/transitions | ANI-R2 clock | ANI-R3 per-frame cost | Notes |
|---|---|---|---|---|
| **Boa** (chosen) | n/a | Host owns the job queue and timers (Boa exposes a job-queue hook; timers/rAF are host functions we write) → deterministic by construction | Slower JS than QuickJS; per-frame JS must stay small (React commit only for changed state) | Full React needs the job queue anyway; the same loop drives animations |
| **Blitz** (Stylo) | Stylo implements CSS animations/transitions as in Servo/Firefox (to verify which parts Blitz exposes) | ours | Stylo restyle is incremental by design | Best CSS-animation coverage for free; heaviest WASM |
| **Takumi** | Static-image focus; animation support to verify | ours | Fast single frames | Risky if keyframes are absent |
| **Own Taffy + Parley** | We implement interpolation: lightningcss parses `@keyframes`/easing; interpolate a closed property set (numbers, lengths, colours, transform lists, opacity) | ours | Taffy layout is fast; we control dirty-tracking | ~3–4 wk extra for ANI-R1/R3; exactly the properties PPTX can also express |
| Chromium fallback | Native | Virtual time via CDP | Slow | Reference for parity of animated frames |

### Effort deltas for animation-readiness (to add to the MVP totals above; built in the animation milestone)

| Work | Weeks |
|---|---|
| Virtual clock + timers/rAF/job queue in the Boa host (needed for Full React anyway; reused) | 1–2 (shared with MVP) |
| Keyframe/transition interpolation (own engine) / wiring Stylo animations (Blitz) | 3–4 / 1–2 |
| Incremental frame pipeline + WASM preview at 60 fps | 2–3 |
| PPTX native animations (`p:timing`: entrance/exit/emphasis/motion/Morph) from a mapped CSS subset | 3–4 |
| Video/GIF export from frames (tiny-skia/resvg + encoder) | 1–2 |

### What the MVP must do now so animations do not force a rewrite

1. The IR carries an **element identity** stable across renders (key/id), plus `transform` and `opacity`.
2. The render entry point takes a **time** argument (MVP always passes t = 0).
3. The Boa host is built around an explicit **event loop with a virtual clock** from day one (Full React needs it).
4. The CSS layer keeps `@keyframes`/`transition` rules in its parsed model (ignored at t = 0, reported as
   "animation (not yet exported)" by `deck check`).
5. The PPTX writer emits slide XML through a layer that can later append `p:timing`.

### Spike scope update (1–1.5 wk → ~2 wk)

Render the same 3 reference slides through Takumi, Blitz and a minimal Taffy + Parley prototype, with React executed
in **Boa**, and measure:
- box-level diff vs the browser (text line breaks, card geometry);
- native render time per slide and WASM bundle size;
- **animation probe:** one `@keyframes` (translate + opacity) and one `transition` sampled at t = 0, 250, 500 ms;
  per-frame time; whether the engine interpolates or we must;
- **React probe:** a component with `useState` + `useEffect` + a `setTimeout` advancing under the virtual clock in Boa;
  cold-start and per-render time for a 12-slide deck.

Decision rule: pick the layout engine with the best box diff that meets ≤ 16 ms/frame in WASM; if two tie, prefer the
one whose animation support we do not have to write.

## Sources

- Blitz on lib.rs: https://lib.rs/crates/blitz-html · https://lib.rs/crates/blitz
- Blitz slides (Web Engines Hackfest 2024): https://webengineshackfest.org/2024/slides/blitz_a_truly_modular_hackable_web_renderer_by_nico_burns.pdf
- Takumi: https://github.com/kane50613/takumi · https://docs.rs/crate/takumi/0.73.0/source/src/lib.rs · https://nuxtseo.com/docs/og-image/renderers/takumi
- Boa 0.21 release: https://boajs.dev/blog/2025/10/22/boa-release-21 · conformance/bench article: https://www.issoh.co.jp/tech/details/3100/
- QuickJS SSR: https://sebastianwessel.github.io/quickjs/use-cases/serverside-rendering.html · https://wasmedge.org/docs/develop/javascript/ssr
- V8 from Rust (ssr_rs): https://github.com/Valerioageno/ssr-rs
- React renderToString limits: https://react.dev/reference/react-dom/server/renderToString
- Boa job queue / async (to verify in docs during the spike): https://docs.rs/crate/boa_engine/latest
