# Homelab in Rust: tasks

**Design**: `../homelab-diagrams/rust-alignment.md` · **Status**: In progress (started 2026-11-30)
**Rule** (STATE 2026-11-01): Python stays the reference. A step lands only at 100 % parity, with the Python suite
passing in both modes (`SPINAGRAM_RUST=0` and the default).

## Contract

`expand(inventory, theme) → model JSON`. Model JSON is `yaml_io.dump(h, exact=True)` of the expanded `Homelab`: an
ordinary spinagram spec with full-precision floats and no rounding. Any front end that produces it gets CSS, `check`,
the edit operations and every backend.

## Gate commands

| Gate | Command |
|---|---|
| quick-rust | `cd rust && cargo test -p spinagram-homelab && cargo clippy -p spinagram-homelab --all-targets -- -D warnings` |
| quick-py | `uv run pytest -q tests/test_homelab_*.py tests/test_html_backend.py` (default and `SPINAGRAM_RUST=0`) |
| parity | `uv run python rust/bench/homelab_parity.py` (exits 1 on any difference) |

## Tasks

| ID | What | Where | Depends | Done when | Status |
|---|---|---|---|---|---|
| H0 | `dump(d, exact=True)` (no rounding); `place.plan_json(plan)`; plan goldens for the examples (model JSON is compared live by the parity harness) | `yaml_io.py`, `homelab/place.py`, `tests/fixtures/homelab/plans/` | – | goldens regenerate byte-identically; test compares them | ✅ |
| H1 | Crate `spinagram-homelab`: serde inventory types, `load`/`validate` with the same messages, `port_links`; JSON schema in `rust/schema/` | `rust/spinagram-homelab` | H0 | parity `--schema` 100 % over examples + seeded mutations | ☐ |
| H2 | Packer `plan()` in Rust over `spinagram_core::text` measurement | same | H1 | parity `--plan`: identical plan JSON over examples + seeded random labs | ☐ |
| H3 | Blocks, flow panels and `draw` → model JSON; PyO3 `homelab_expand`; `expand.py` uses the core when active | same + `spinagram-core-py` | H2 | parity `--model` 100 %; `render_all.sh` byte-identical in both modes | ☐ |
| H4 | HTML page in `spinagram-core::html`; `backends/html.py` delegates | `spinagram-core` | – | byte-identical page per example | ✅ (42 edge cases + 12 example pages identical; services keep key order) |
| H5 | wasm `expandHomelab` (feature `homelab`) | `spinagram-wasm` | H3 | bun golden test; size reported | ☐ |
| H6 | One colour module (`rgb`, `hex`, `luminance`, `gamma_luminance`, `contrast`, `mix`, `darken_to`, colorsys HLS) for blocks and the HTML page | `spinagram-core::color` | – | 600 seeded colours bit-identical to Python; the page uses it; the homelab crate uses it in H3. Slides keep their f32 helpers (QA on simulated linear colours, Rec. 601 luma for chart labels): moving them changes slide output, a separate decision | ✅ |
