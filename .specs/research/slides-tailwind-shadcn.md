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
