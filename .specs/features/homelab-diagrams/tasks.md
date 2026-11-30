# Homelab Diagrams Tasks

**Design**: `.specs/features/homelab-diagrams/design.md`
**Spec**: `.specs/features/homelab-diagrams/spec.md`
**Status**: Done (2026-11-28)
**Branch**: `feat/slides`
**Reference lab**: clone https://github.com/Goblinmine/homelab-diagram (MIT) into a fresh temp dir; read
`inventory.yaml`, `build.py`, `docs/example.png`. Never run its scripts.

## Execution Protocol (MANDATORY)

Implement with the `tlc-spec-driven` Execute flow: one task per cycle, tests in the same task, gate before commit,
one commit per task (Conventional Commits, scope `homelab` or the engine area).

## Test Coverage Matrix

| Code Layer | Required Test Type | Location | Run Command |
| ---------- | ------------------ | -------- | ----------- |
| Python library (model, homelab, css, qa, theme, text) | unit | `tests/test_homelab*.py`, existing `tests/test_*.py` | `uv run --all-extras pytest -q` |
| Python backends (svg, pptx, figma, excalidraw, html) | unit (assert output XML/JS/JSON) | `tests/test_*.py` | same |
| Rust core (scene.rs, svg.rs, font.rs) | unit + parity | `rust/spinagram-core/tests`, `tests/test_engine_parity.py`, `tests/test_rust_svg.py` | `cd rust && cargo test` and `uv sync --all-extras` (rebuild `_core`) then both pytest modes |
| Themes, fonts, icons, examples, docs | none | build gate (render + ruff) | build gate |

## Gate Check Commands

| Gate | Command | When |
| ---- | ---- | ------- |
| Quick | `uv run --all-extras pytest -q --deselect tests/test_slides_tailwind_baseline.py::test_the_tailwind_deck_matches_react_in_chromium` | Python-only tasks |
| Rust | `uv sync --all-extras && (cd rust && cargo test && cargo clippy --workspace --all-targets -- -D warnings) && uv run --all-extras pytest -q --deselect tests/test_slides_tailwind_baseline.py::test_the_tailwind_deck_matches_react_in_chromium && SPINAGRAM_RUST=0 uv run --no-sync pytest -q --deselect tests/test_slides_tailwind_baseline.py::test_the_tailwind_deck_matches_react_in_chromium` | Tasks touching `rust/` |
| Build | `uv run --all-extras ruff check src tests examples && uv run --all-extras pytest -q --deselect tests/test_slides_tailwind_baseline.py::test_the_tailwind_deck_matches_react_in_chromium && SPINAGRAM_RUST=0 uv run --no-sync pytest -q --deselect tests/test_slides_tailwind_baseline.py::test_the_tailwind_deck_matches_react_in_chromium` | End of each phase |

## Execution Plan

```
Phase 0  T1 → T2
Phase 1  T2 → T3 → T4 → T5 → T6 → T7          (engine; sequential: shared files svg.py/svg.rs/scene*.py)
Phase 2  T7 → T8                                (themes)
Phase 3  T8 → T9 → T10 → T11 → T12 → T13 → T14 → T15 → T16 → T17
Phase 4  T17 → T18 → T19 → T20 → T21 → T22 → T23
```

---

## Task Breakdown

### T1: Golden renders before the change

**What**: Capture SVG output of every existing example (`examples/**/*.py|yaml`, default theme) as a hash manifest and add a test asserting the renders still match (HLB-41, lesson L-003).
**Where**: `tests/fixtures/homelab/pre_golden.json`, `tests/test_homelab_golden.py`
**Depends on**: None
**Reuses**: `tests/example_scenes.py`, `yaml_io.load`
**Requirement**: HLB-41
**Done when**:
- [x] Manifest maps example file + diagram id → sha256 of SVG, captured on the current HEAD before any engine change
- [x] Test re-renders and compares; passes now in both `SPINAGRAM_RUST` modes (separate manifests if outputs differ by mode)
- [x] Quick gate passes
**Tests**: unit
**Gate**: quick
**Status**: ✅ Complete

### T2: Spike: scale and `check` on composed cards

**What**: Throwaway script builds a manual diagram of ~900 elements (folder-like rect nodes with free labels inside, edges with `via`), measures render time (svg+png) and runs `check`; record numbers and which qa rules fire on labels inside nodes in `design.md` → "Spike results". No production code.
**Where**: `.specs/features/homelab-diagrams/design.md` (section append); throwaway script outside the repo
**Depends on**: T1
**Requirement**: Risk table (design)
**Done when**:
- [x] Timing and the list of qa findings recorded
- [x] Decision recorded: needed qa change for contained labels (feeds T6) — yes/no, which rule
**Tests**: none
**Gate**: none (docs only)
**Status**: ✅ Complete

### T3: Symbol kinds `folder`, `jack`, `sfp`, `disk`, `cloud`

**What**: Add geometry specs in `shapes.py` (folder tab width/height from `extra.tab_w`/`tab_h`, disk variants `hdd|ssd|nvme` via `extra.variant`, cloud = union outline of circles as a closed path), text boxes, PPTX freeform; make sure Excalidraw renders `parts` (add conversion if missing).
**Where**: `src/spinagram/shapes.py`, `src/spinagram/layout.py` (pass extra to parts if needed), `src/spinagram/backends/excalidraw.py`
**Depends on**: T2
**Reuses**: `_Spec`, `_poly`, `_rrect`, `_ellipse`
**Requirement**: HLB-04, HLB-06, HLB-11, HLB-35 (engine part)
**Done when**:
- [x] Each kind yields parts inside its box and a text box; folder tab geometry follows `tab_w`/`tab_h`
- [x] SVG (Python + Rust), PPTX, Figma, Excalidraw outputs asserted per kind
- [x] T1 golden test still passes
- [x] Rust gate passes
**Tests**: unit
**Gate**: rust
**Status**: ✅ Complete

### T4: Edge casing (trunk cable look)

**What**: `Edge.casing` (colour) + `casing_width`; CSS `casing: <colour> <width>`; `Connector.casing`/`casing_width` serialized only when set; drawn as a wider under-stroke on the same path in `svg.py` and `svg.rs`; PPTX/Figma/Excalidraw draw two stacked connectors (casing first).
**Where**: `model.py`, `yaml_io.py`, `css.py` (+ `rust/.../css.rs` if CSS is parsed there), `scene.py`, `scene_json.py`, `layout.py`, `rust/spinagram-core/src/scene.rs`, `svg.rs`, `backends/{svg,pptx,figma,excalidraw}.py`
**Depends on**: T3
**Reuses**: connector writers, `corner_radius` serialization pattern (absent when default)
**Requirement**: HLB-05, HLB-23
**Done when**:
- [x] YAML `casing:` and Python `casing=` both reach the connector; CSS value parsed
- [x] SVG output: casing path precedes cable path with the same `d`, wider stroke; Python/Rust parity test
- [x] PPTX/Figma/Excalidraw: two connectors asserted
- [x] T1 golden passes; Rust gate passes
**Tests**: unit
**Gate**: rust
**Status**: ✅ Complete

### T5: Links (`href`) on nodes and labels

**What**: `Node.href` (YAML `href:`) → `Shape.href` / `Text.href` → SVG `<a href>` wrapper (Python + Rust, escaped, only `http(s)`/`mailto`/relative allowed), PPTX hyperlink click action, Figma `hyperlink`, Excalidraw `link`.
**Where**: `rust/schema/scene.schema.json`, `rust/spinagram-core/src/edit_values.rs`, `rust/spinagram-core/src/scene.rs`, `rust/spinagram-core/src/svg.rs`, `src/spinagram/backends/excalidraw.py`, `src/spinagram/backends/figma.py`, `src/spinagram/backends/pptx.py`, `src/spinagram/backends/svg.py`, `src/spinagram/css.py`, `src/spinagram/layout.py`, `src/spinagram/model.py`, `src/spinagram/scene.py`, `src/spinagram/scene_json.py`, `src/spinagram/yaml_io.py`, `tests/test_homelab_casing.py`, `tests/test_homelab_links.py`, `tests/test_homelab_symbols.py`
**Depends on**: T4
**Requirement**: HLB-31
**Done when**:
- [x] Each backend asserted; `javascript:` hrefs rejected with `ValueError`
- [x] Absent href → output unchanged (T1 golden); Rust gate passes
**Tests**: unit
**Gate**: rust
**Status**: ✅ Complete

### T6: Mono font role + contained-label qa rule

**What**: Theme `fonts.mono` role; label/node `font: mono` (YAML + Python, CSS `font-family: mono` limited to theme roles) in Python metrics (`text.py`) and Rust `font.rs`/`svg.rs`; plus the qa change decided in T2 (labels declared inside a node via `extra.inside` are not overlap findings).
**Where**: `rust/spinagram-core/src/edit_values.rs`, `src/spinagram/layout.py`, `src/spinagram/qa.py`, `src/spinagram/scene.py`, `src/spinagram/yaml_io.py`, `tests/test_homelab_mono.py`
**Depends on**: T5
**Requirement**: HLB-06, HLB-08, HLB-16
**Done when**:
- [x] Mono text measured with the mono font file in both engines (parity test)
- [x] qa: contained labels skip the overlap rule, other labels still flagged (both asserted)
- [x] T1 golden; Rust gate passes
**Tests**: unit
**Gate**: rust
**Status**: ✅ Complete

### T7: YAML `type:` dispatch hook

**What**: `yaml_io.from_dict` dispatches on top-level `type` (`homelab` → lazy import `spinagram.homelab.builder.from_yaml`; unknown → `ValueError` listing types); `Diagram._expand()` no-op hook called at the start of `build_scene` (guarded, idempotent).
**Where**: `src/spinagram/api.py`, `src/spinagram/layout.py`, `src/spinagram/model.py`, `src/spinagram/yaml_io.py`, `tests/test_homelab_dispatch.py`
**Depends on**: T6
**Requirement**: HLB-01
**Done when**:
- [x] Unknown type error asserted; plain diagrams unaffected (T1 golden)
- [x] Hook called once per scene build (test with a subclass)
- [x] Quick gate passes
**Tests**: unit
**Gate**: quick
**Status**: ✅ Complete

### T8: Themes `homelab` and `homelab-light`

**What**: Built-in themes with the reference palette (dark) and the PR #4 light palette, `homelab:` section (speed widths, sizes, accent max luminance, trunk cable/core colours), bundled Fira Sans 400/500/700 + Fira Code 400/500 subset (OFL file kept), glyph icons `glyph-{cpu,ram,ssd,hdd,nic,gpu,shield,block,dhcp,antenna}.svg` adapted from the reference with its MIT notice, `currentColor` ink.
**Where**: `src/spinagram/themes/homelab/`, `src/spinagram/themes/homelab-light/`, `pyproject.toml` (package data if needed)
**Depends on**: T7
**Reuses**: `theme.py` extends, `backends/fontsubset.py`
**Requirement**: HLB-20, HLB-21, HLB-23
**Done when**:
- [x] `Theme.load("homelab")` and `("homelab-light")` load; light extends dark and differs only in colours/accent
- [x] Fonts measured from files (metric test); glyph icons resolve by bare name
- [x] Wheel size delta noted in tasks.md notes; quick gate passes
**Tests**: unit
**Gate**: quick
**Status**: ✅ Complete
**Notes**: Fonts subset to ~145 KB (5 TTF) + OFL texts; glyphs ~3.6 KB; wheel delta ≈ 150 KB.

### T9: Inventory schema, load, dump, validation

**What**: `homelab/inventory.py` dataclasses per design, `load(dict)`, `dump(Lab)`, validation errors (HLB-19), `from_reference(dict)` converter for the reference schema.
**Where**: `src/spinagram/homelab/__init__.py`, `src/spinagram/homelab/inventory.py`, `tests/test_homelab_inventory.py`
**Depends on**: T8
**Requirement**: HLB-01, HLB-18, HLB-19
**Done when**:
- [x] Round trip `dump(load(x)) == normalized(x)` on the full example
- [x] Each validation error asserted with its message
- [x] Reference converter maps every reference section (one assertion per section)
- [x] Quick gate passes
**Tests**: unit
**Gate**: quick
**Status**: ✅ Complete

### T10: `Homelab` builder + YAML entry

**What**: `homelab/builder.py`: `Homelab(Diagram)` with verbs and handles, `from_inventory`, `load`, `inventory()`, `from_yaml(data, base_dir)`; default theme `homelab` (light when `meta.mode: light`); `spinagram.Homelab` export.
**Where**: `src/spinagram/homelab/builder.py`, `src/spinagram/__init__.py`, `tests/test_homelab_builder.py`
**Depends on**: T9
**Reuses**: `behavior.py` subclass pattern
**Requirement**: HLB-17, HLB-18, HLB-20
**Done when**:
- [x] Verbs build the same `Lab` as the YAML (equality test)
- [x] `type: homelab` YAML loads through `yaml_io.load` to a `Homelab`
- [x] Quick gate passes
**Tests**: unit
**Gate**: quick
**Status**: ✅ Complete
**Notes**: Adds Theme.implicit + Theme.for_diagram and Diagram.preferred_theme so homelab diagrams default to the homelab theme only when no theme was chosen (-t / SPINAGRAM_THEME win).

### T11: Blocks I — cards, ports, cables, tiles

**What**: `homelab/blocks.py` (+ size helpers): `folder_card`, `port_row` (jacks, labels, ticks, dimmed free/rescue, grey unknown), `cable` (width by speed, VLAN colour or casing, rounded bends, dotted/dashed variants), `speed_tag`, `hw_tile`, `service_tile`. Ids `hl-<block>-<key>-<part>`, classes `hl hl-<block>`; inner labels mark `extra.inside`.
**Where**: `src/spinagram/homelab/blocks.py`, `tests/test_homelab_blocks.py`
**Depends on**: T10
**Requirement**: HLB-04, HLB-05, HLB-06, HLB-07
**Done when**:
- [x] Each block asserted on emitted elements (count, ids, colours, widths, text) for normal + edge input
- [x] Rendered block demo is `check`-clean
- [x] Quick gate passes
**Tests**: unit
**Gate**: quick
**Status**: ✅ Complete
**Notes**: Also: glyphs ship per-tone ink variants (an <image> draws currentColor black), homelab-light cards are tone light, folder top anchors land on the body past the tab, label-overlap/overflow measure the ink box.

### T12: Blocks II — guests, chips, pools

**What**: `guest_card` (VLAN pill, IP · host, note, add-on icons, badge), `chip` (CT/VM id + node, octet, hostname link colour/internal, LAN pill, Docker badge only when docker + apps, multi-app rows, VLAN bar when guest VLAN ≠ zone VLAN), `pool` (usage bar with warn colour, disk groups, wrap).
**Where**: `src/spinagram/homelab/blocks.py`, `tests/test_homelab_blocks.py`
**Depends on**: T11
**Requirement**: HLB-08, HLB-09, HLB-10, HLB-11
**Done when**:
- [x] Each branch asserted (public/local/internal hostnames, VM vs CT, docker with/without apps, warn threshold below/at, wrap/no wrap)
- [x] Quick gate passes
**Tests**: unit
**Gate**: quick
**Status**: ✅ Complete

### T13: Blocks III — panels

**What**: `vlan_table`, `legend` (only used entries), `forwards` (protocol pills per proto), `cloud`, `cloud_card`, `remote_card`, `ssid_list` (incl. PPSK dots), `header`.
**Where**: `src/spinagram/homelab/blocks.py`, `tests/test_homelab_blocks.py`
**Depends on**: T12
**Requirement**: HLB-02, HLB-12, HLB-13, HLB-14, HLB-15
**Done when**:
- [x] Each block asserted; legend shows exactly the used entries (each entry type toggled on/off)
- [x] Quick gate passes
**Tests**: unit
**Gate**: quick
**Status**: ✅ Complete

### T14: Packer

**What**: `homelab/place.py`: skeleton (header, left/right columns, centre chain, device rows ordered by port, server band with hardware | guests | zones and balanced group columns), cable lanes per port (crossing-free), entry spreading, speed tag positions, canvas size; omitted sections re-pack (HLB-36); switch widens/wraps (HLB-37); cards grow to text (HLB-38). Pure function → `Plan`.
**Where**: `src/spinagram/homelab/place.py`, `tests/test_homelab_place.py`
**Depends on**: T13
**Requirement**: HLB-03, HLB-05, HLB-16, HLB-36, HLB-37, HLB-38
**Done when**:
- [x] No two planned rectangles overlap (except containment) on the reference lab and on 50 random labs (seeded property test)
- [x] No cable segment crosses another cable or a non-endpoint card (same corpus)
- [x] Omitted-section cases and 28-port switch asserted
- [x] Deterministic plan across `PYTHONHASHSEED` 0-9 (subprocess, L-001)
- [x] Quick gate passes
**Tests**: unit
**Gate**: quick
**Status**: ✅ Complete
**Notes**: Centre chain on the page centre unless the columns push it; device rows that do not fit between the side columns drop below them (lanes too). 50 seeded random labs in the property test.

### T15: Expansion + light mode accents

**What**: `homelab/expand.py`: palette from theme, `accent()` darkening to luminance ≤ theme max (light only), trunk inversion, measure → plan → blocks, canvas size, `scene.meta["homelab"]["services"]`; wire into `Homelab._expand()`.
**Where**: `src/spinagram/homelab/expand.py`, `src/spinagram/homelab/builder.py`, `tests/test_homelab_expand.py`
**Depends on**: T14
**Requirement**: HLB-16, HLB-21, HLB-22, HLB-23
**Done when**:
- [x] Dark vs light: geometry identical, colours differ; every light accent luminance ≤ 0.14 with hue kept; dark accents unchanged
- [x] Render of a small lab in svg/png/pptx/figma/excalidraw succeeds
- [x] Quick gate passes
**Tests**: unit
**Gate**: quick
**Status**: ✅ Complete
**Notes**: Adds Diagram.canvas (YAML canvas: [w, h]), cloud outline anchors, bridge-aware edge-crossings, LACP ring as a header-less zone, internal cable stubs into jacks. Reference lab: check clean except two dark-only icons (low-contrast); render 1.2 s for svg+png.

### T16: Reference example, parity and budget

**What**: `examples/homelab/goblinmine.yaml` (reference content in the new schema, example domain) and `goblinmine.py` (same lab via verbs); tests: YAML vs Python scene JSON equal, `check` clean, byte-identical across seeds, render < 3 s budget (marked slow-tolerant ×3 on CI). Visual review against `docs/example.png` by the orchestrator (screenshot crops) before marking done.
**Where**: `examples/homelab/`, `tests/test_homelab_example.py`
**Depends on**: T15
**Requirement**: HLB-01..17, HLB-40
**Done when**:
- [x] All listed tests pass; build gate passes
- [x] Visual review notes recorded in tasks.md (sections present, no overlaps)
**Tests**: unit
**Gate**: build
**Status**: ✅ Complete
**Notes**: Visual review 2026-11-28 vs docs/example.png (dark and light): every section present (networks, legend, remote, cloud + services, open to the internet, ISP ports, firewall hw/services/WAN + LACP uplinks, switch ports with ticks, 4 devices in port order with lane cables, 10G bridge, SSIDs, console line, server hw/guests/pools/DMZ zone in 4 balanced columns); no overlaps; check clean bar two dark-only icons (Seerr, Cinny). The media pipeline panel arrives with T20. Golden test now guards only the pre-feature examples.

### T17: Second fixture lab

**What**: `examples/homelab/small.yaml`: stub ISP, 24+4 port switch, no flows, no forwards, one zone; tests `check` clean and HLB-36/37 visually sane.
**Where**: `examples/homelab/small.yaml`, `tests/test_homelab_example.py`
**Depends on**: T16
**Requirement**: HLB-36, HLB-37, Goal 2
**Done when**:
- [x] Renders `check`-clean in dark and light; quick gate passes
**Tests**: unit
**Gate**: quick
**Status**: ✅ Complete
**Notes**: Found and fixed: a left-going and a right-going cable could share a lane over overlapping spans (now lanes are never shared by overlapping runs; property test asserts it), and the legend text column now starts after the longest public hostname.

### T18: Redaction

**What**: `redact:` handling in expansion (domain placeholder in every text incl. `{domain}` templates, SSID `redacted` names), `SPINAGRAM_UNREDACTED=1` / `unredacted=True`, `-unredacted` output suffix.
**Where**: `src/spinagram/homelab/expand.py`, `builder.py`, `tests/test_homelab_redact.py`
**Depends on**: T17
**Requirement**: HLB-26, HLB-27, HLB-28
**Done when**:
- [x] Real domain absent from svg, png (metadata), pptx (all XML parts), figma, excalidraw outputs when redacted; present when unredacted; suffix asserted
- [x] Quick gate passes
**Tests**: unit
**Gate**: quick
**Status**: ✅ Complete

### T19: Multi-switch and multi-server

**What**: Packer + blocks support switch chains (uplink port → downstream switch) and several servers, each cabled to its port.
**Where**: `src/spinagram/homelab/place.py`, `tests/test_homelab_place.py`, `examples/homelab/multi.yaml`
**Depends on**: T18
**Requirement**: HLB-29
**Done when**:
- [x] Two switches + two servers fixture: no overlaps/crossings (T14 properties), `check` clean
- [x] Quick gate passes
**Tests**: unit
**Gate**: quick
**Status**: ✅ Complete
**Notes**: Child switches sit in their parent's device row with their own row under them; with several servers or a second row, server cables run down a right gutter (top server innermost) into each server's right side. Bridges are decided on the final routes; a bridging trunk gets a background knock-out, which edge-crossings recognises.

### T20: Flow panels

**What**: `flow_panel` block: mini chips, stacks, dashed share boxes, labelled edges; inner layout with the `layered` engine on a sub-graph, offset into the panel; reference media pipeline expressed as a flow in `goblinmine.yaml`.
**Where**: `src/spinagram/homelab/blocks.py`, `place.py`, `examples/homelab/goblinmine.yaml`, tests
**Depends on**: T19
**Reuses**: `autolayout` layered engine
**Requirement**: HLB-24, HLB-25
**Done when**:
- [x] Panel elements inside panel bounds; edge labels do not overlap chips (`check`); quick gate passes
**Tests**: unit
**Gate**: quick
**Status**: ✅ Complete
**Notes**: Arrows leaving one side are ordered by where they go; labels sit beside the longest segment on the side clear of the cells; the one crossing the media pipeline cannot avoid is a bridge (knock-out in the panel colour, which edge-crossings recognises as a zone-fill knock-out). Decorative zones (no label, header or declared children) are not checked for underuse.

### T21: HTML backend

**What**: `backends/html.py` + format `html` in `api.save`/CLI: self-contained page (inline SVG with links, CSS, ~150 lines JS: drag pan, wheel/button zoom, fit; `/` search over `scene.meta["homelab"]["services"]`, zoom-to and highlight chip); no external URLs.
**Where**: `src/spinagram/backends/html.py`, `src/spinagram/api.py`, `src/spinagram/cli.py`, `tests/test_html_backend.py`
**Depends on**: T20
**Requirement**: HLB-30, HLB-32, HLB-33, HLB-34
**Done when**:
- [x] Output has no `http(s)://` resource references except link hrefs; search data present for homelab, absent otherwise
- [x] JS smoke test with playwright when available (pan/zoom/search), skipped otherwise
- [x] Quick gate passes
**Tests**: unit (+ e2e when playwright available)
**Gate**: quick
**Status**: ✅ Complete
**Notes**: Help lists html automatically (registry). Browser test drives fit, zoom button, drag pan, / search, Enter zoom+highlight in headless Chromium (skipped without playwright).

### T22: Blocks in plain diagrams

**What**: Public `spinagram.homelab.blocks` usable with a plain `Diagram` (Python), and `kind: folder|jack|disk` nodes in plain YAML; example `examples/homelab/blocks.py`.
**Where**: `src/spinagram/homelab/blocks.py`, `yaml_io.py` (if kinds need allow-listing), `examples/homelab/blocks.py`, tests
**Depends on**: T21
**Requirement**: HLB-35
**Done when**:
- [x] Example renders `check`-clean; quick gate passes
**Tests**: unit
**Gate**: quick
**Status**: ✅ Complete
**Notes**: Adds blocks.context(d, vlans=...) (homelab palette under any theme) and a general Diagram.theme / YAML theme: preference (-t and SPINAGRAM_THEME still win). YAML nodes accept tab_w, tab_h, tracking and disk variants; the Rust edit allow-list mirrors them.

### T23: Docs and state

**What**: Docs page `docs/content/.../homelab` (schema reference, Python verbs, modes, HTML, redaction, credits to Goblinmine/homelab-diagram MIT), README "Homelab diagrams" section, showcase gallery entry, CHANGELOG unreleased entry, STATE.md decision line.
**Where**: `docs/content/`, `README.md`, `CHANGELOG.md`, `.specs/project/STATE.md`
**Depends on**: T22
**Requirement**: all (documentation)
**Done when**:
- [x] Docs build (`cd docs && bun run build` if available) and build gate pass
**Tests**: none
**Gate**: build
**Status**: ✅ Complete
**Notes**: Docs: write/homelab page, networks examples (5 showcase views), render_assets.sh renders examples/homelab (unrelated re-rendered assets not committed). docs build passes (2 CSS warnings pre-exist). CHANGELOG is generated by git-cliff from these Conventional Commits at release, so not edited by hand.

---

## Validation

### Diagram-Definition Cross-Check

| Task | Depends on (definition) | Diagram | ✓ |
| ---- | ----------------------- | ------- | - |
| T1 | None | start | ✅ |
| T2..T23 | previous task | linear chain | ✅ |

### Test Co-location

| Task | Layer | Matrix requires | Task Tests | ✓ |
| ---- | ----- | --------------- | ---------- | - |
| T1, T7, T9-T15, T17-T20, T22 | Python library | unit | unit | ✅ |
| T3-T6 | Rust + backends | unit + parity | unit, rust gate | ✅ |
| T16 | examples + library | unit + build | unit, build gate | ✅ |
| T21 | backend | unit | unit (+ e2e optional) | ✅ |
| T2, T8 (assets), T23 | docs/themes | none | none / unit for loader | ✅ |

## Notes

(executor fills: spike results pointer, wheel size delta, visual review)
Pre-existing failure (clean HEAD, unrelated): test_the_tailwind_deck_matches_react_in_chromium — deselected in every gate.
