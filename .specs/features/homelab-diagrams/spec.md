# Homelab Diagrams Specification

**Status**: Done (2026-11-28)
**Branch**: `feat/slides` (user decision: reuse it)
**Reference**: https://github.com/Goblinmine/homelab-diagram (MIT): `inventory.yaml` + `build.py` (977 lines of
hand-placed SVG), `docs/example.png`. Open PRs folded in: #4 light display mode, #6 interactive web page.

## Problem Statement

The r/homelab style network diagram (dark canvas, folder-tab device cards, switch port jacks with VLAN ticks,
cables whose width is the link speed, hardware tiles, service chips per container, storage pools) is popular, but
the reference implementation is a one-lab script: every box, port and cable is a hand-placed coordinate, so another
lab means rewriting the layout. spinagram already sizes text, routes edges and renders to SVG, PNG, PowerPoint,
Figma and Excalidraw. A homelab diagram type built from spinagram building blocks lets anyone describe their lab as
an inventory (YAML or Python) and get that design, laid out automatically, editable in every backend, in dark or
light mode, plus a browsable HTML page.

## Goals

- [x] An inventory with the reference schema's content renders a diagram with the same sections and visual
      language as `docs/example.png`, with no coordinates in the inventory.
- [x] A different lab (other switch port count, two servers, no ISP router, no flow panel) renders without
      overlaps (`spinagram check` clean) and without code changes.
- [x] Same inventory renders dark (default) and light; both through YAML and Python, same scene.
- [x] Every primitive renders in SVG, PNG, PPTX, Figma and Excalidraw; existing diagrams render byte-identical.

## Out of Scope

| Feature | Reason |
| ------- | ------ |
| NetBox importer (reference PR #3) | User chose #4 and #6 only |
| Label i18n (reference PR #7) | User chose #4 and #6 only; labels stay in one module so it is cheap later |
| Pixel-identical port of `build.py` | User chose inventory + auto layout; the design is matched, not the coordinates |
| Live data (polling switches, Proxmox APIs) | spinagram documents, it does not monitor |
| Dragging homelab cards in the canvas editor and writing positions back | Homelab layout is derived; editor shows it read-only |
| Hand-written web dashboard of PR #6 (topology grid page, `app.js`) | Replaced by one self-contained HTML export (HLB-30..34) |

---

## Assumptions & Decisions

| Decision | Chosen | Source |
| -------- | ------ | ------ |
| Authoring | Inventory with auto layout, YAML (`type: homelab`) and Python (`Homelab` builder), same model | User (2026-11-28) |
| Rendering | Homelab blocks compose existing spinagram model elements (nodes, zones, labels, pills, tables, edges) at computed coordinates; engine additions only where composition cannot do it | User: "minimal engine adds" |
| Engine additions | (1) `folder` card and `jack`/`disk` symbol geometry in `shapes.py`; (2) edge `casing` (cable drawn over a wider under-stroke: trunk look); (3) `href` on nodes/labels (clickable SVG, PPTX/Figma hyperlinks) | Scout facts: no casing, no links in scene |
| Link speed | Per switch port `speed` (`10G`, `2.5G`, `1G`, `100M`); width table in the theme | Reference hard-coded speeds in `build.py`; inventory is the right home |
| Fonts | Homelab themes use Fira Sans / Fira Code, bundled (SIL OFL) so metrics are exact | Reference depends on installed Fira; spinagram measures from font files |
| Glyphs | Homelab glyph set (cpu, ram, ssd, hdd, nic, gpu, shield, block, dhcp, antenna) shipped as icons, adapted from the reference (MIT, notice kept) | Reference ships them; dashboard-icons are already the `selfhosted` pack |
| Service icons | `selfhosted:` pack (homarr-labs/dashboard-icons, same source as the reference); a bare icon name in a homelab inventory resolves in `selfhosted` first | Already in spinagram |

---

## User Stories

### P1: Inventory to homelab diagram ⭐ MVP

**User Story**: As a homelabber, I want to describe my lab in one YAML inventory and render the r/homelab style
diagram, so that I don't hand-place anything.

**Acceptance Criteria**:

1. HLB-01 WHEN a YAML file has `type: homelab` THEN `spinagram render` SHALL build a homelab diagram from its
   inventory keys (`meta`, `vlans`, `internet`, `isp`, `firewall`, `switches`, `devices`, `ssids`, `remote`,
   `port_forwards`, `servers`, `flows`) and write the requested formats.
2. HLB-02 WHEN the inventory lists VLANs THEN the diagram SHALL show a Networks panel with one row per VLAN (colour
   bar, tag, name, subnet, note) in inventory order.
3. HLB-03 WHEN `internet`, `isp` and `firewall` are given THEN the diagram SHALL draw the edge chain top-centre:
   internet cloud with down/up speeds, ISP box (port row, or a small box when `stub: true`), firewall card with
   hardware tiles and a services grid, connected by WAN cables in the WAN VLAN colour.
4. HLB-04 WHEN a switch lists ports THEN it SHALL draw one jack per port (RJ45 first, SFP+ after, wider), the port
   label under it (`short` or `to`), VLAN ticks above (tall = untagged, short = tagged, VLAN colour), grey jacks for
   ports with no VLANs and `free`/`rescue` ports dimmed.
5. HLB-05 WHEN a device is attached to a switch port THEN a cable SHALL run from the jack to the device card,
   with stroke width from the port speed, the VLAN colour for access ports and the trunk look (casing) for tagged
   ports, a speed tag where it meets the card, and rounded orthogonal bends; cables SHALL NOT cross each other or
   any card they do not connect.
6. HLB-06 WHEN a device, firewall, switch or server is drawn THEN it SHALL use the folder-tab card: tab =
   `name · type`, body = icon(s), model, `IP · hostname` in the VLAN colour, OS line; border = VLAN colour, or the
   neutral trunk border when `trunk: true` or it carries tagged VLANs.
7. HLB-07 WHEN a server lists `hw` THEN each item SHALL be a hardware tile (accent bar, glyph, LABEL, value, sub line).
8. HLB-08 WHEN a server lists guests in zones (`zones: [{vlan, groups: [{name, guests}]}]`) THEN each zone SHALL be
   a panel tinted by its VLAN with groups balanced into columns, and each guest a chip: icon, name, note,
   `CT|VM <id>` top-right, `.<last octet>` under it, hostname line (`app.<domain>` link colour when `host`, `name.internal`
   when `internal`), `LAN` pill when `exposure: local`, Docker badge when `docker: true` and it has apps.
9. HLB-09 WHEN a guest lists `apps` THEN its chip SHALL be one taller card with a row per app (icon, name, host or note).
10. HLB-10 WHEN a server lists guests outside zones THEN they SHALL be guest cards (VLAN tag pill, IP · hostname,
    note, optional add-on icon row) in a column next to the hardware tiles.
11. HLB-11 WHEN a guest lists `pools` THEN each pool SHALL be drawn with name, layout, usage text, a usage bar
    (warning colour at/above `warn`, default 85 %) and disk groups (disk glyphs × count, label, sub lines); groups
    that don't fit side by side wrap.
12. HLB-12 WHEN `port_forwards` are given THEN an "Open to the internet" panel SHALL list port, target, purpose and
    one protocol pill per protocol (TCP/UDP).
13. HLB-13 WHEN `cloud_services` or `remote` are given THEN they SHALL be cards joined to the internet cloud by
    dotted lines (logical, not a cable).
14. HLB-14 WHEN any homelab diagram renders THEN a legend SHALL explain trunk, access, WAN, console, logical
    lines, line width = speed, public/internal hostname, LAN-only pill and port ticks, showing only entries used.
15. HLB-15 WHEN `meta` has `title`, `date`, `watermark` THEN the header SHALL show the title left and watermark +
    date right.
16. HLB-16 WHEN the inventory is rendered THEN no coordinate SHALL be needed: the placer computes every position,
    and `spinagram check` on the reference inventory and on the fixtures SHALL report no text overflow or overlap.

**Independent Test**: `spinagram render examples/homelab/goblinmine.yaml -f svg,png` → side-by-side with
`docs/example.png`: same panels, cards, ports, cables and chips.

---

### P1: Python builder with the same model ⭐ MVP

**User Story**: As a Python author, I want a `Homelab` builder with verbs, so that I can generate the inventory
from code (loops, my own data sources) and still get the same diagram.

**Acceptance Criteria**:

1. HLB-17 WHEN a `.py` spec builds `Homelab(...)` with verbs (`vlan`, `internet`, `isp`, `firewall`, `switch` +
   `port`, `device`, `ssid`, `forward`, `server` + `hw`/`zone`/`group`/`guest`/`app`/`pool`, `flow`) THEN rendering it
   SHALL produce the same scene as the equivalent YAML.
2. HLB-18 WHEN `Homelab.from_inventory(dict)` or `Homelab.load(path)` is called THEN it SHALL return the builder
   with the inventory loaded, and `h.inventory()` SHALL dump it back (YAML round trip equal).
3. HLB-19 WHEN an inventory references an unknown VLAN key, a port name twice, a device on a missing port or two
   guests with one id on one server THEN loading SHALL raise `ValueError` naming the item.

**Independent Test**: test builds the reference lab in Python and asserts scene JSON equals the YAML render's.

---

### P1: Dark and light display modes (reference PR #4) ⭐ MVP

**User Story**: As a homelabber, I want the dark look by default and a light variant, so that the diagram fits
dark and light pages.

**Acceptance Criteria**:

1. HLB-20 WHEN a homelab diagram renders with no theme THEN it SHALL use the built-in `homelab` theme (dark
   canvas, grid, palette of the reference).
2. HLB-21 WHEN rendered with `-t homelab-light` (or `meta.mode: light`) THEN every surface (canvas, panels, chips,
   jacks, tiles, cloud, pool track) SHALL come from the light palette and positions SHALL equal the dark render.
3. HLB-22 WHEN the mode is light THEN inventory accent colours (VLAN, protocol) SHALL be darkened, hue kept, until
   relative luminance ≤ 0.14; in dark mode they SHALL be unchanged.
4. HLB-23 WHEN the mode is light THEN trunk cables SHALL invert (dark cable, light core) and light-only artwork
   SHALL use the icon's dark-tone variant.

**Independent Test**: render both modes; compare scene geometry equal, colours differ; contrast check passes.

---

### P2: Flow explainer panels

**User Story**: As a homelabber, I want a small panel that explains one flow (like the reference media pipeline),
so that readers see how requests move between services.

**Acceptance Criteria**:

1. HLB-24 WHEN `flows: [{title, note, nodes, stacks, shares, edges}]` is given THEN each flow SHALL be a panel in the
   right column with mini chips (icon, name, CT, IP, host), dashed share boxes and labelled arrows, laid out by
   the `layered` engine inside the panel.
2. HLB-25 WHEN a flow edge is labelled THEN the label SHALL sit on the edge without overlapping chips (`check` clean).

---

### P2: Redaction for public posts

**User Story**: As a poster on r/homelab, I want the real domain and SSIDs hidden by default, so that I can post
the PNG safely.

**Acceptance Criteria**:

1. HLB-26 WHEN `redact: {domain: true, domain_placeholder, ssid_names: true}` is set THEN every rendered text
   SHALL use the placeholder domain and each SSID's `redacted` name.
2. HLB-27 WHEN rendered with `SPINAGRAM_UNREDACTED=1` (or `Homelab(..., unredacted=True)`) THEN real values SHALL
   appear and the output name SHALL get the `-unredacted` suffix.
3. HLB-28 WHEN redaction is on THEN no output file (SVG, PNG metadata, PPTX, HTML) SHALL contain the real domain.

---

### P2: Multi-switch, multi-server labs

**User Story**: As a homelabber with a bigger lab, I want several switches and servers, so that the generic
claim holds.

**Acceptance Criteria**:

1. HLB-29 WHEN `switches` has more than one entry with an uplink port to another switch THEN switches SHALL stack
   under the firewall with an inter-switch cable, each with its own device row; when `servers` has several entries
   they SHALL be laid out as server cards in order, each cabled to its switch port.

---

### P2: Interactive HTML page (reference PR #6)

**User Story**: As a homelabber, I want one HTML file I can host in my lab, so that the diagram doubles as a
dashboard: clickable hostnames, search, pan and zoom.

**Acceptance Criteria**:

1. HLB-30 WHEN `-f html` is requested for a homelab diagram THEN spinagram SHALL write one self-contained
   `<slug>.html` (inline SVG, CSS, JS, icons; no external requests) that works from `file://`.
2. HLB-31 WHEN a guest/app has `host` (or `url`) THEN its hostname in the SVG SHALL be a link (`<a href>`) to
   `https://<host>.<domain>` (or `url`); internal names SHALL NOT be links. PPTX and Figma SHALL carry the same
   hyperlinks.
3. HLB-32 WHEN the page loads THEN it SHALL offer pan (drag) and zoom (wheel, buttons, fit).
4. HLB-33 WHEN the user presses `/` and types THEN a services list (name, host, guest, server, VLAN) SHALL filter
   live, and choosing a result SHALL zoom to and highlight that chip.
5. HLB-34 WHEN redaction is on THEN the HTML SHALL follow it (HLB-28).

---

### P3: Building blocks for any diagram

**User Story**: As a spinagram author, I want to use homelab blocks (folder card, port jacks with VLAN ticks,
hardware tile, service chip, pool) in a normal diagram, so that a non-homelab network diagram gets the same look.

**Acceptance Criteria**:

1. HLB-35 WHEN a plain `Diagram` uses `node kind: folder` or `d.homelab_blocks` helpers THEN the block SHALL render
   as in a homelab diagram.

---

## Edge Cases

- HLB-36 WHEN a section is absent (no ISP, no firewall, no switches, no forwards, no flows) THEN its panel and
  cables SHALL be omitted and the others re-packed without gaps.
- HLB-37 WHEN a switch has more ports than fit the centre column THEN the switch card SHALL widen (or wrap into two
  port rows past 24) instead of overflowing.
- HLB-38 WHEN text would overflow a card THEN the placer SHALL grow the card (cards size from measured text), never
  shrink text below the theme minimum.
- HLB-39 WHEN an icon name is not found THEN the card SHALL render with the theme's placeholder and `check` SHALL
  report `icon-missing`, as for other diagrams.
- HLB-40 WHEN the same inventory renders twice (any `PYTHONHASHSEED`) THEN the outputs SHALL be byte-identical.
- HLB-41 WHEN no homelab diagram is rendered THEN every existing example SHALL render byte-identical to before
  (golden captured before the change).

---

## Requirement Traceability

| Requirement ID | Story | Phase | Status |
| -------------- | ----- | ----- | ------ |
| HLB-01..16 | P1: Inventory to diagram | Done | Verified |
| HLB-17..19 | P1: Python builder | Done | Verified |
| HLB-20..23 | P1: Dark / light | Done | Verified |
| HLB-24..25 | P2: Flow panels | Done | Verified |
| HLB-26..28 | P2: Redaction | Done | Verified |
| HLB-29 | P2: Multi-switch/server | Done | Verified |
| HLB-30..34 | P2: HTML page | Done | Verified |
| HLB-35 | P3: Building blocks | Done | Verified |
| HLB-36..41 | Edge cases | Done | Verified |

**Coverage:** 41 total, 41 mapped to tasks T1-T23, verified by their tests.

## Success Criteria

- [x] Reference inventory (ported to the new schema) renders all sections of `docs/example.png`, reviewed side by side.
- [x] A second fixture lab (24+4 port switch, two servers, stub ISP, no flows) renders `check`-clean.
- [x] Dark and light renders share geometry; all five backends open the output.
- [x] Full test suite green with `SPINAGRAM_RUST=1` and `=0`; existing goldens unchanged.
