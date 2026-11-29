# Homelab Diagrams Design

**Spec**: `.specs/features/homelab-diagrams/spec.md`
**Status**: Implemented (2026-11-28); see tasks.md notes for deviations

---

## Architecture Overview

A homelab diagram is a `Diagram` subclass that holds a typed inventory. Before layout, an **expansion pass**
turns the inventory into ordinary model elements (nodes, zones, labels, pills, tables, edges) at computed
coordinates, so the diagram is a manual-layout diagram to the rest of the pipeline: CSS, `check`, the inspector,
`spinagram layout` (freeze), Rust text fit/SVG/PNG and every backend work unchanged. Same pattern as the
behavior builders (thin layer over `Diagram`); the placement logic is a dedicated packer, like `annotate.py`'s
bands, because no graph engine produces this skeleton.

```mermaid
graph LR
    Y["YAML type: homelab"] --> L[homelab/inventory.py<br/>load + validate → Lab]
    P["Python Homelab(...) verbs"] --> L
    L --> X[homelab/expand.py<br/>measure → place → emit]
    X --> B[homelab/blocks.py<br/>folder card, jacks+ticks, cable,<br/>hw tile, chip, guest card, pool,<br/>vlan table, legend, forwards, cloud]
    B --> M[Diagram model: nodes, zones, labels, edges<br/>classes hl-*]
    M --> S[build_scene → Rust fit/route/SVG/PNG]
    S --> O[svg · png · pptx · figma · excalidraw · html]
    T[themes/homelab, homelab-light<br/>palette, speeds, fonts, glyphs] --> X
    T --> S
```

## Code Reuse Analysis

| Component | Location | How to use |
| --------- | -------- | ---------- |
| `Diagram.add/label/pill/zone/table/edge` | `src/spinagram/model.py:597-874` | Blocks emit through these; coordinates absolute |
| Manual layout detection | `model.py:520` `Diagram.auto` | Homelab sets explicit x/y on every element → manual |
| Symbol geometry | `src/spinagram/shapes.py` (`_Spec`, `parts`) | New kinds `folder`, `jack`, `sfp`, `disk`, `cloud-bubble`; Rust SVG draws `parts` generically (`svg.rs:523`), PPTX freeform, Figma vector |
| Rounded bends | `Connector.corner_radius` (feat/slides), edge CSS `corner-radius` (`layout.py:494`) | Cables: `corner-radius: 10` |
| Edge width/colour/dash/via | `model.Edge` | Speed width, VLAN colour, dotted logical lines, orthogonal waypoints from the cable router |
| Text metrics | `src/spinagram/text.py` `measure` (Rust `font.rs` mirror) | Card sizing in the placer |
| Theme loading/extends | `src/spinagram/theme.py:69-185` | `homelab` (dark) and `homelab-light` (`extends: homelab`) |
| Icon resolution | `theme.py:292-340`, `icons.py:467` | Bare names → `selfhosted:` then theme glyph dir |
| Behavior builder pattern | `src/spinagram/behavior.py:283` | `Homelab(Diagram)` with verbs |
| YAML loading | `yaml_io.py:80 from_dict`, `:327 load` | Dispatch `type: homelab` |
| Golden/parity tests | `tests/test_engine_parity.py`, `tests/example_scenes.py` | Add homelab scenes to parity set |

## Components

### `src/spinagram/homelab/inventory.py` — schema and validation
- Dataclasses: `Lab(meta, redact, vlans, internet, isp, firewall, switches, devices, ssids, remote, forwards,
  servers, flows)`; `Vlan(key, tag, name, subnet, color, note)`; `Switch(id, name, type, model, ip, internal, os,
  config, ports, uplink)`; `Port(name, to, short, speed, untagged, tagged, kind: rj45|sfp)`; `Device(id, …, port:
  "<switch>.<port>", trunk, vlan, icons)`; `Server(id, …, port, hw, guests, zones)`; `Zone(vlan, note, groups)`;
  `Guest(id, kind CT|VM, name, icons, note, ip, vlan, node, host, internal, exposure, docker, apps, pools, addons,
  addons_text, badge, footer)`; `Pool(name, layout, used, pct, warn, groups)`; `Flow(title, note, nodes, stacks,
  shares, edges)`.
- `load(dict) -> Lab`; `dump(Lab) -> dict`. Schema = reference `inventory.yaml` generalised: `fritzbox`→`isp`,
  `opnsense`→`firewall`, `switch`→`switches[]`, `terra`→`servers[]`, `dmz_groups`→`zones[].groups`,
  `other_guests`→`guests`, `media_pipeline`→`flows[]`; per-port `speed`; devices name their port. A
  `reference` converter test pins the mapping.
- Validation raises `ValueError` (HLB-19).

### `src/spinagram/homelab/builder.py` — `Homelab(Diagram)`
- `__init__(id, title, inventory=None, *, mode=None, unredacted=None, **kw)`; verbs append to the `Lab`; return
  handles (`switch(...)` → `SwitchHandle.port(...)`, `server(...)` → `ServerHandle.hw/zone/guest/pool`, `zone(...)`
  → `group(...)`, `guest(...)` → `.app(...)`).
- `from_inventory(dict)`, `load(path)`, `inventory()`. Expansion runs once, lazily, from `build_scene`
  (hook: `Diagram._expand()`; a no-op for plain diagrams). Idempotent (guarded flag).

### `src/spinagram/homelab/place.py` — the packer (pure geometry, no model writes)
Input: `Lab` + `Metrics` (font measure, theme sizes). Output: `Plan` = rectangles per block id + cable polylines.

Skeleton (width `W` from the theme, default 2400; height = lowest panel + margin):
1. **Header** band: title left, watermark/date right.
2. **Left column** (`side_w` ≈ 410): Networks table, Legend.
3. **Right column** (`side_w` ≈ 470): cloud service cards, remote access? (no: remote sits left of the cloud),
   Open-to-internet, flow panels.
4. **Centre column** stacked top-down: cloud (+ remote card left, dotted to cloud) → ISP → firewall → switch
   chain → device row(s). Each block centred on `CX`; widths from content.
5. **Device row** under each switch: devices ordered by their port's x so cables never cross; packed left→right in
   the full width between columns' bottoms (below the side columns when they end higher), wrapping to a new row
   when full. A device under a port keeps its x when possible (minimises bends).
6. **Server band**: full width below everything; one server card per server, stacked. Inside: header (folder
   tab, icon, model/IP/OS), then columns: hardware tiles | guest cards + pools | zones. Zones: groups distributed
   into `ncol` columns by greedy balancing of measured heights (largest-first, into the shortest column, ties by
   inventory order); `ncol` = max that keeps chip width ≥ theme `chip_min_w`.
7. **Cables**: orthogonal routes from jack bottom → horizontal lane → card top entry right of the folder tab.
   Lanes are assigned per port in port order with a fixed pitch so lines never overlap; a cable whose target is
   in the server band runs down a reserved vertical channel at the right edge of the device row. Entry points on a
   card are spread when several cables enter it. Speed tag placed 6 px left of the entry, above the card.
8. Every rectangle placement is followed by an overlap assertion (debug) and the `check` gate in tests.

Determinism: no dict/set iteration over unsorted keys; ties by inventory order (HLB-40).

### `src/spinagram/homelab/blocks.py` — building blocks (emit model elements)
Each block is `fn(d: Diagram, rect, data, pal) -> BlockIds`, adds elements with ids `hl-<block>-<key>-<part>`
and classes `hl hl-<block>`, so CSS can restyle (e.g. `.hl-chip { … }`). Blocks:
`folder_card`, `port_row` (jacks + labels + ticks), `cable`, `speed_tag`, `hw_tile`, `service_tile`,
`guest_card`, `chip` (single + multi-app rows, CT/VM id, octet, hostname, LAN pill, Docker badge), `pool`
(usage bar, disk groups, wrap), `vlan_table`, `legend`, `forwards` (table + protocol pills), `cloud`,
`cloud_card`, `ssid_list`, `flow_panel`. Public as `spinagram.homelab.blocks` (HLB-35).

Measured sizing helpers live next to each block (`chip_size(guest, metrics)`), used by the packer.

### `src/spinagram/homelab/expand.py`
`expand(d: Homelab, theme)`: redact → measure → `place.plan` → call blocks → set `d.canvas` size → done.
Records `scene.meta["homelab"] = {services: [...]}` for the HTML page.

### Engine additions (minimal, Python + Rust parity, absent-by-default serialization)
1. **Symbol kinds** in `shapes.py`: `folder(tab_w, tab_h)` (tab width from `extra.tab_w`), `jack`, `sfp`,
   `disk` (`hdd`/`ssd`/`nvme` variants), `cloud` (outline of overlapping circles). Rust needs no change (generic
   `parts`); PPTX freeform; Figma vector; Excalidraw: check `excalidraw.py` handles `parts` (else add branch).
2. **Edge casing**: `Edge.casing: str | None` (colour) + `casing_width` → `Connector.casing`, serialized only when
   set; drawn as a wider under-stroke on the same path (SVG Python + `svg.rs`), two stacked connectors in
   PPTX/Figma/Excalidraw. CSS: `casing: <colour> <width>`.
3. **Links**: `Node.href` → `Shape.href` / `Text.href` → SVG `<a href>` (Python + Rust), PPTX `click_action`
   hyperlink, Figma `hyperlink`, Excalidraw `link`. Absent when `None` (golden unchanged).
4. **Mono font role**: theme `fonts.mono`; label `font: mono` (CSS `font-family: mono` limited to theme roles) —
   in Python text metrics and Rust `font.rs`. Needed for IPs, ports, hostnames.
5. **YAML dispatch**: `from_dict` → `type: homelab` → `homelab.builder.from_yaml`; other `type` values error.
6. **HTML backend** `backends/html.py`: template + inline SVG (fonts subset), pan/zoom JS (~150 lines, no deps),
   search over `scene.meta["homelab"]["services"]` (absent → search hidden). Registered as format `html`.

### Themes `src/spinagram/themes/homelab/` and `homelab-light/`
- `theme.yaml`: canvas `{width: 2400, background: "#0b0f15", grid: "#151c26"}`; colours from the reference
  palette (`panel`, `chip`, `border`, `text`, `muted`, `faint`, `trunk`, `trunk-border`, `link`, `disk`,
  `disk-edge`, `hw`, `unknown`, `warn`); `homelab:` section: `speeds: {10G: 9.5, 2.5G: 3.8, 1G: 2.4, 100M: 1.4}`,
  sizes (tab height 34, chip min width, column widths), `accent: {max_luminance: null}` (light: 0.14),
  `trunk: {cable, core}`.
- Fonts: Fira Sans 400/500/700 + Fira Code 400/500 under `themes/homelab/fonts/` (OFL text kept). Size check:
  ~1.1 MB total; wheel size impact noted in the PR.
- Glyphs: `themes/homelab/icons/glyph-*.svg` (MIT notice from the reference in `icons/LICENSE`), currentColor so
  light mode recolours them.
- Default theme for a homelab diagram is `homelab` unless `-t` is given; `meta.mode: light` picks `homelab-light`.

## Data Models

```yaml
type: homelab
id: HL01
meta: {title: My Homelab, date: November 2026, watermark: u/me, domain: example.com, mode: dark}
redact: {domain: true, domain_placeholder: redacted.com, ssid_names: true}
vlans: [{key: "10", tag: VLAN 10, name: LAN, subnet: 10.0.10.0/24, color: "#58a6ff", note: trusted}]
internet: {note: semi-static public IPv4, speed: {down: 600 Mbit/s, up: 50 Mbit/s}, cloud_services: [...]}
isp: {name: FRITZ!Box, type: ISP router, model: ..., ip: ..., os: ..., wan_port: Cable,
      ports: [{name: Cable, kind: coax}, {name: "2.5G"}, ...], firewall_port: 2, stub: false}
firewall: {name: OPNsense, ..., wan_ip: ".20", hw: [...], services: [...], uplinks: {lacp: true, speed: 2.5G}}
switches:
  - {id: core, name: MikroTik, ..., ports: [{name: ether1, to: firewall, speed: 2.5G, tagged: ["10","20"]}, ...]}
devices:
  - {id: madcat, name: MADCAT, type: workstation, ..., port: core.ether3, vlan: "10", icons: [cachyos, windows]}
servers:
  - id: terra
    port: core.sfpp2
    hw: [...]
    guests: [{id: 133, kind: VM, name: TrueNAS SCALE, vlan: "10", pools: [...]}]
    zones: [{vlan: "20", note: one LXC per service, groups: [{name: Edge & security, guests: [...]}]}]
flows: [{title: Media pipeline, nodes: {...}, stacks: {...}, shares: {...}, edges: ["seerr -> arr: request"]}]
```

## Error Handling

| Scenario | Handling | User impact |
| -------- | -------- | ----------- |
| Unknown VLAN key / duplicate port / missing port / duplicate guest id | `ValueError` at load naming the item | Fails fast with location |
| Unknown `type:` in YAML | `ValueError("unknown diagram type ...; use homelab")` | Clear message |
| Missing icon | Theme placeholder + `icon-missing` check | Renders, flagged |
| Content wider than the canvas | Canvas widens; `check` reports `homelab-wide` info | Renders |
| `-f html` on a non-homelab diagram | Page without search | Works |

## Risks & Concerns

| Risk | Mitigation |
| ---- | ---------- |
| `check` flags free labels inside card nodes as overlap | Spike in T1: run `check` on a folder card + labels; if flagged, mark contained labels (`extra.inside=<card id>`) and teach qa to skip them |
| Per-element model nodes → thousands of nodes (reference ≈ 900) slow in layout/Rust fit | Measure in T1 spike; budget: reference inventory renders < 3 s |
| Fonts bloat wheel | Subset fonts to Latin + arrows/·/→ (fontsubset.py exists) |
| PPTX with ~1000 shapes | Acceptable for editability; group per card |
| Cable router fails on odd labs (crossings) | Port-ordered lanes are crossing-free by construction for one row; property test with random port maps |
| Excalidraw lacks `parts` branch | Check in T-engine task; add polygon conversion |

## Tech Decisions

| Decision | Choice | Rationale |
| -------- | ------ | --------- |
| Model-level expansion vs scene-level (annotate style) | Model-level | CSS, `check`, inspector, freeze and editor see real elements; user asked for "building blocks" on the engine |
| Placement | Dedicated packer | Skeleton is domain-specific; graph engines don't produce it |
| Light mode | Theme pair + accent darkening in expansion | Same geometry guaranteed (palette-only difference) |
| HTML | Generic backend + optional homelab search data | Any diagram benefits from pan/zoom/links |

## Spike results (T2, 2026-11-28)

Throwaway script `/tmp/spike/spike.py`: 60 `rect` cards (340x250) each with 13 free labels inside, 18 edges with `via`,
840 model nodes in total, manual layout, canvas 2400x3200 (a theme extending `default`). Measured in one process:

| Step | Rust core on | `SPINAGRAM_RUST=0` |
| ---- | ------------ | ------------------ |
| `api.scenes` (build scene, fit text, route) | 0.04 s | 0.01 s |
| `qa.check` | 0.01 s | 0.01 s |
| SVG backend (incl. scene build) | 0.02 s (195 KB) | 0.02 s |
| PNG backend (incl. scene build) | 0.71 s (822 KB) | 0.68 s |

(The Python-mode numbers come from the same process after flipping the env var, so treat them as indicative.)
Scale is not a risk: ~900 elements render far inside the 3 s budget.

`check` findings:
- With the default 1920 px canvas: 633 `outside-safe-area` (one per label/card past the margin): purely the canvas
  being too small, so the homelab theme must set the canvas width (design: 2400) and the expansion must size the
  canvas to the content (margin 80 is enforced on every element).
- With a sufficient canvas: **no finding** for free labels placed inside a card node. No rule treats a label inside
  a node as an overlap, so no `extra.inside` marker is needed to silence false positives.
- Blind spot: a free label wider than its card, spilling over the card edge, and two free labels overlapping each
  other produce **no finding** either (`node_text_overlap` / `overflow-x` only look at a node's own label).

Decision for T6 (qa for contained labels): **yes, a qa change is needed, but additive, not a suppression**: add a
rule (e.g. `label-overflow`) that reports a free label (`kind: text`) whose measured box crosses the edge of the
card that contains its anchor point, and two free labels whose measured boxes intersect. It must only run for
labels tagged as inside a card (class `hl` / `extra.inside=<card id>`), so existing diagrams stay byte-identical
and quiet. This is what makes HLB-16 (`check` reports overflow/overlap) true for composed cards.
