# Test: Tailwind CSS v4 and shadcn/ui in slide decks

**Date:** 2026-11-27 · **Branch:** `feat/slides` (HEAD `457f268`) · **Verifier:** orchestrator session
**Test decks (outside the repo, neutral content):** `~/projetos/spinagram-showcase/tw-shadcn` (main),
`tw-shadcn-fixsim` (layer-fix simulation), `tw-bisect`, `tw-cases`, `css-probe`.

## Setup

- Tailwind `4.3.5` (`@tailwindcss/cli`), compiled with `bunx tailwindcss -i src/tailwind.css -o tw.css` and imported from
  `deck.tsx`. The generated 39 KB stylesheet uses `@layer` ×7, `@property` ×61, `@supports` ×7, `oklch()` ×26,
  `color-mix()` ×10, `:where()` ×12, `@container` ×2, `calc(var(--spacing) * n)` ×37.
- shadcn/ui new-york v4 components as source (Card, Badge, Button without `asChild`, Table) with the shadcn neutral
  theme (`oklch` tokens + `@theme inline`).
- `clsx 2.1.1`, `tailwind-merge 3.7.1`, `class-variance-authority 0.7.1` **vendored** into the deck as relative files
  (cva's `clsx` import rewritten), because bare imports are not resolved.
- Baseline: the same slide TSX rendered by real React + react-dom in Chromium (Edge), same `tw.css`, same Noto Sans.
  Mean pixel difference over 1920×1080.

## Results

| Test | Result |
|---|---|
| T1 Tailwind utilities on plain elements | renders, but **all padding/margin lost** (13.14 % diff) — V-10 |
| T3 shadcn Card/Badge/Button/Table + vendored clsx/tailwind-merge/cva | links and renders; `cva` variants and `twMerge` conflict resolution work; padding lost (3.47 %) — V-10 |
| T1/T3 after simulating the V-10 fix (utilities layer unwrapped) | **0.09 % / 0.08 %** vs Chromium (native SVG) — near pixel-exact |
| T1/T3 PPTX after the simulated fix (LibreOffice render) | **1.18 % / 1.36 %**; shadcn table loses header row and badges — V-14 |
| `deck check` / `deck build` on any Tailwind deck | **fails** with 15 `unsupported-css` errors per slide from the stylesheet — V-11 |
| T2 shadcn helpers as bare npm imports (`clsx`, `tailwind-merge`) | link error `unresolved import … only relative paths and runtime modules` — V-13 |
| T4 raw `@import "tailwindcss"` (no CLI) | renders **unstyled** and `deck check` reports **0 findings** — V-12 |
| T5 Radix primitive (`@radix-ui/react-progress`) | link error; even vendored it needs `react-dom` and DOM refs — V-13 |
| What works natively | `oklch`/`color-mix` colours through theme vars, `@layer theme` vars, `calc(var())`, rem, type scale, weights, tracking, radius, `shadow-*`, `ring-*`, grid, flex, gap, arbitrary values (`w-[1920px]`), `@property`/`@supports` tolerated |

## Findings

| ID | Severity | Finding | Evidence | Proposed fix |
|---|---|---|---|---|
| V-10 | **High** | The library stylesheet's unlayered reset `*{margin:0;padding:0;box-sizing:border-box}` (`slides-lib/slides.css:2`) beats every `@layer` rule by the CSS cascade-layers rule, so all Tailwind v4 spacing utilities (always emitted in `@layer utilities`) are dropped | probe: `@layer utilities{.p-10{padding:16px}}` → 0 px; unwrapping the layer restores 40 px; full slides 13.14 % → 0.09 % | Put the library CSS in a low layer (`@layer spinagram.base, spinagram.components;`) so author layers and unlayered author CSS win; test with a layered-author-rule fixture |
| V-11 | **High** | `unsupported-css` turns every declaration the engine ignores *anywhere in the stylesheet* into an error on `(stylesheet)`, even when no element uses it. Tailwind's Preflight alone (`-webkit-text-size-adjust`, `-webkit-tap-highlight-color`, `appearance`, `resize`, `touch-action`, font smoothing, `container-*`, `mask-clip`, plus some `color`/`position`/`translate`/`overflow-x` values) makes check and build (SVG too) fail | `deck check tw-shadcn` → 30 errors, 0 on elements | Report only declarations that match a rendered element (attribute them to it); treat non-visual properties as no-ops (allowlist); keep the error for visual properties on real elements |
| V-12 | Medium | A CSS `@import` (e.g. `@import "tailwindcss"`) is silently ignored: the slide renders unstyled and `deck check` reports nothing | T4 | Finding `css-import-unresolved` (and a hint to precompile Tailwind); optionally an opt-in Tailwind compile step |
| V-13 | Medium | Bare npm imports are rejected, so shadcn needs its helpers vendored; Radix-based shadcn components (Progress, Separator, Slot/`asChild`, Dialog…) cannot run (need `react-dom`/DOM) | T2, T5 | Option A: resolve ESM packages from the deck's `node_modules` (confined to the deck, no Node built-ins, pure modules only). Option B: ship `clsx`/`tailwind-merge`/`cva` as runtime modules. Document the shadcn subset that works (non-Radix components) |
| V-14 | Medium | PPTX native table drops the `thead` header row and any element inside a cell (shadcn `Badge` in the Status column) | `cmp-pptx.png` (shadcn slide) | Emit header rows; for rich cells either draw the cell content as native shapes over the table or fall back to a shape-built table |
| V-15 | Low | Single-side borders are not drawn (SVG and PPTX): shadcn `TableRow` `border-b`, Tailwind `border-b-2` chart baseline (known M1 gap, now shown to affect shadcn tables) | probe rows h/i; tables | Carry per-side borders in the IR (`ring_widths` per edge), draw them in SVG and as line shapes / cell borders in PPTX |
| V-16 | Low | `deck serve` "browser DOM (fallback)" mode draws slides faded and without padding, so it is not a usable reference | `out/page-dom.png` | Use the same layer order as the native path; drop the error tint when the slide rendered |

## Bottom line

The engine itself handles Tailwind v4 and shadcn/ui output almost perfectly (0.08–0.09 % from Chromium once V-10 is
fixed; PPTX 1.2–1.4 %). Making it usable needs V-10 and V-11 (both small, high impact), then V-13/V-14 for a smooth
shadcn experience.

---

## Proposal: first-class Tailwind styling (2026-11-27)

### Why it is worth it

- Tailwind + shadcn/ui is the styling vocabulary coding agents write best; supporting it directly serves the AI-first
  authoring goal better than a bespoke class vocabulary.
- shadcn's design tokens are CSS variables (`--primary`, `--card`, `--radius`…), the same shape as spinagram's slide
  tokens, so one theme directory can drive diagrams, the component library and Tailwind.
- The engine already renders Tailwind v4 output within 0.08–0.09 % of Chromium once V-10 is fixed (PPTX 1.2–1.4 %).

### Evidence gathered for the design

- `tailwindcss` 4.3.5 `compile()` (251 KB ESM, imports only its own chunks, no Node built-ins) compiles the deck CSS in
  27 ms and `build(candidates)` emits rules in 11 ms (bun), with stylesheets supplied by a callback — so it can run in
  the Boa host natively and in the browser on WASM, exactly like React.
- The engine honours a root `font-size` for `rem` (probe: `1rem` 16 → 24 px with `html{font-size:24px}`, `16px`
  unchanged); every Tailwind size is `rem`, so one root setting scales web-sized shadcn components to slide size.

> **Decision (2026-11-27, user): support Tailwind; do not proceed with shadcn.** Fix 5 is dropped and fix 4
> keeps only the Tailwind theme mapping (no shadcn names). See STATE.md.

### Fixes, in order

| # | Fix | What | Effort |
|---|---|---|---|
| 1 | V-10 layer order | Library CSS in `@layer spinagram.base, spinagram.components`; author CSS (layered or not) wins | 0.5 d |
| 2 | V-11 element-scoped CSS QA | Flag only declarations that match a rendered element, attributed to it; allowlist non-visual properties (vendor-prefixed, `appearance`, `resize`, `touch-action`, `tap-highlight`, font smoothing, `container-*`); keep errors for visual properties on real elements | 1–2 d |
| 3 | Built-in Tailwind JIT | Bundle Tailwind's `compile()` into the runtime; candidates = the **class names actually present in the rendered element tree** (exact, includes classes produced by `cva`/`twMerge` at runtime, no file scanning). Cache the compiled design system per deck and the built CSS per candidate-set hash. Same JS on WASM. Opt-in by `import "tailwindcss"` / `@import "tailwindcss"` in the deck CSS. No user toolchain needed | 4–6 d |
| 4 | Slide scale preset | `@spinagram/slides/tailwind.css`: `@import "tailwindcss"` + `@theme` mapping spinagram tokens to Tailwind/shadcn names (`--color-primary: var(--sp-accent)` …, fonts, radius) + root `font-size` for a 1920×1080 canvas (e.g. 24 px = ×1.5), so shadcn components look right at slide scale and follow the deck theme incl. dark mode | 1–2 d |
| 5 | shadcn helpers as runtime modules | Ship `clsx`, `tailwind-merge`, `class-variance-authority` as built-in modules (MIT) so shadcn source works unchanged; optionally resolve pure ESM from the deck's own `node_modules` (confined, no Node built-ins). Document the supported shadcn subset (non-Radix: card, badge, button without `asChild`, table, alert, skeleton, separator as `<div>`, avatar fallback…) | 0.5 d (+2–3 d for node_modules) |
| 6 | Class-level export lint | Map `unsupported-css` back to the Tailwind class that produced it (`bg-linear-to-r`, `blur-*`, `rotate-*`, `backdrop-*` → "not exportable to PPTX, mark as image or use a solid colour") | 1–2 d |
| 7 | V-12 silent `@import` | Unresolved CSS `@import` becomes a finding (and the hint to enable the built-in JIT) | 0.5 d |
| 8 | V-14 / V-15 tables and borders | Header rows and rich cells in PPTX tables; per-side borders in IR, SVG and PPTX (shadcn `TableRow border-b`) | 4–5 d |

**Total ≈ 3–4 weeks.** Items 1–2 alone unblock precompiled Tailwind (CLI) decks; 1–5 give a no-toolchain
"write shadcn, get an editable PPTX" experience.

### Alternatives considered

| Option | Verdict |
|---|---|
| Require the official Tailwind CLI (or its standalone binary auto-downloaded into the cache) | Works after fixes 1–2; extra tool, file scanning misses classes built at runtime; keep as documented fallback |
| Rust-native utility generators (e.g. encre-css, railwind) | Fast and in-process, but v4 / shadcn coverage (`@theme`, `oklch`, `has-data-[]`, `@container`, `:where`) not verified and likely partial — not recommended without a parity spike |
| Tailwind's Rust "oxide" crate | Only scans candidates; the compiler itself is JavaScript — not sufficient alone |
| Radix-based shadcn components | Out of scope: need `react-dom` and DOM refs; static slides don't need their behaviour |
