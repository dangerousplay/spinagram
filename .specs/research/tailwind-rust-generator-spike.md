# TW3a - Rust Tailwind v4 generator spike

Code: `rust/spikes/tailwind/` (own `[workspace]`, never shipped). Reference: official Tailwind 4.3.5 CLI output, committed only as a test fixture
(`official/official-{deck,broad}.css`; the generator `bunx tailwindcss` is not a runtime dependency). Corpus: `corpus/deck.txt` (81 classes of the neutral
`slide-decks/tailwind/` deck: title, KPI cards, bars, table with row borders, dark mode) and `corpus/broad.txt` (459 candidates: utility families,
arbitrary values, `dark:`, `/opacity`, `calc(var(--spacing)*n)`, `oklch`, variants). Metrics: `analyze.py` (class -> declared properties, exact match vs official),
`parity.py` (deck through our slides engine with each generator's CSS vs the official CSS: IR box diff + mean pixel diff of the native SVG rasterised in Chromium),
`iron-wasm/` (wasm32, opt-level z, fat LTO, panic=abort).

## Candidates

| Candidate | Licence | Result |
|---|---|---|
| `ironframe` 1.0.0 | MIT OR Apache-2.0 | Tailwind v4.1 output compatible (emits `var(--spacing)`, `--tw-*` chains, nested `&:hover`/`@media` form), single maintainer |
| `encre-css` 0.21.1 (also base of `bext-css` 0.2.0, a thin wrapper) | MIT | Tailwind-compatible, not v4 output: resolved colours (`oklch(...)` literals), `calc` folded, no `--tw-*` chains, own preflight |
| `tailwind-rs-core` 0.15.4 | MIT | Much of the corpus rejected or wrong (arbitrary values, fractions, opacity, dark, translate) |
| `tailwind-css` 0.13.0 | MPL-2.0 | Not evaluated (weak copyleft licence, outside the allowed set) |
| `stillwind` | - | Not published on crates.io; not obtainable |
| own generator on lightningcss + Tailwind v4 theme/preflight data | MIT/MPL-free | Estimate below; not built |

## Numbers (native, release)

| | deck exact | broad exact | boxes > 1 px (87 nodes) | max box diff | mean pixel diff | gen time (deck / broad) |
|---|---|---|---|---|---|---|
| ironframe | 98.8 % (80/81, the miss is the non-utility marker class `dark`) | 97.4 % (12 wrong, 3 missing) | 0 | 0.0 px | 0.00 % | 0.17 / 1.04 ms |
| encre-css | 96.3 % | 90.2 % (32 wrong, 13 missing) | 0 | 0.0 px | 15.84 % (dark slide 79 %: dark variant tied to `prefers-color-scheme` semantics, class variant not honoured by the slides cascade) | 0.20 / 0.64 ms |
| tailwind-rs-core | 77.8 % | 75.2 % | 10 | 586 px | 19.86 % | 0.87 / 1.72 ms |

ironframe parity needs the official theme variables, Preflight and the `@layer properties` initial values (the `--tw-border-style` etc. defaults), which a
generator is expected to emit and ironframe does not; with them added by the harness the deck is pixel-identical (0.00 %). Remaining ironframe defects on the broad corpus:
`md:/lg:/sm:` etc. emitted as nested `@media` inside the class rule (valid CSS nesting, but our `lightningcss` flatten handles it; matches official semantics), `shadow-xs`
treated as a shadow colour (`--color-xs`), `inset-shadow-sm`, `not-sr-only` uses `clip: auto`, `grid-rows-N` missing, `ring-offset-2` emitted as a colour.

## wasm32

`iron-wasm` (ironframe `generate_with_overrides` only, opt-level z, fat LTO, panic=abort): 139,923 B raw, **128,968 B gz** standalone (wasm-opt -Oz gives the same gz).
The slides wasm is 1.66 MB gz against the 1.70 MB budget, so headroom is about 40 KB gz: ironframe does not fit even if some std/regex code is shared with the slides
wasm (a conservative estimate of the marginal cost is 90-130 KB gz). It also builds `ignore`/`notify`/`toml` into the dependency tree (unused code is removed by LTO, but the
crate cannot be used with `default-features = false` to drop them: no features are declared).

## Own generator estimate (lightningcss + Tailwind v4 data)

lightningcss is already a dependency. Needed: theme data (`theme.css` 4.3.5, 7.9 KB preflight already vendored in tests), a candidate parser (variants, modifiers, arbitrary `[]` and `()` values),
a utility table for the ~20 families the slides use (spacing, sizing, flex/grid, typography, colours with `/opacity` via `color-mix`, borders, radius, shadows/rings via `--tw-*`, gradients,
transforms), `@property`/`@layer properties` emission, ordering by Tailwind's property order. Estimate: 3-4 weeks for the slide subset with the official CSS fixture as an oracle
(parity at ~100 % on the deck corpus); 8+ weeks for ~full v4 parity. Wasm cost expected 30-80 KB gz (data tables dominate).

## Decision rule result

Rule: generator with >= 98 % coverage and <= 0.5 % pixel diff that builds for wasm32 within the 1.70 MB gz budget.

- ironframe: coverage 98.8 % (deck) / 97.4 % (broad) - borderline on the broad corpus; pixel diff 0.00 % - passes; wasm32 builds - passes, but +129 KB gz vs 40 KB headroom - **fails the budget**.
- encre-css: coverage and pixel diff fail.
- tailwind-rs-core: fails everything.

**No candidate qualifies. STOPPED** (the spike result; the decision follows). The choice between (a) raising the wasm budget / slimming ironframe (fork without scan/watch deps, trimmed tables) and adopting it, (b) the own lightningcss
generator (weeks), and (c) Tailwind JS `compile()` in Boa (previous plan, ~hundreds of KB of JS) is user-facing and is not made here.

## Decision (2026-11-27)

The user chose option (c): the official Tailwind v4 `compile()` runs in the JS runtime (Boa natively, the browser's engine on WASM), for exact parity,
100 % coverage and no WASM growth (the generator is a separate JS bundle the browser downloads only for Tailwind decks). The Rust generators are not
adopted. ironframe stays on record as the best Rust candidate for a possible later swap: 0.00 % pixel diff, 97.4 % broad coverage, about 129 KB gz,
but a single maintainer and dormant since February 2026. The spike stays in `rust/spikes/tailwind/` as evidence.

### Measured with the chosen approach (Boa 0.22, release build, `tests/tailwind_jit.rs::timings`)

| What | Result |
|---|---|
| Cold: `compile()` of `@import "tailwindcss"` plus first `build()` | 228 ms (well under the 1 s mitigation threshold: no disk cache, lazy loading is by the opt-in only) |
| Warm: `build()` for a new candidate set | 24 ms |
| Same candidate set again | cache hit, about 0 ms |
| `deck build` of the 5-slide tailwind deck (generator warm, includes React in Boa) | 172 ms |
| `tailwind.js` | 352,648 B raw, 86,641 B gz (separate file; `runtime.js` unchanged at 136,484 B) |
| wasm | unchanged: Tailwind runs as JS in the page's engine |

Parity: the generated CSS renders the deck with identical IR boxes and identical SVG bytes to the official CLI CSS (so 0 % pixel diff; limit 0.5 %).
