<p align="center">
  <img src="https://dangerousplay.github.io/spinagram/assets/logo.svg" width="96" alt="spinagram logo">
</p>

<h1 align="center">spinagram</h1>

<p align="center">
  <b>Diagrams as code, delivered editable everywhere.</b><br>
  Write a few lines of Python. Get SVG, PNG, PowerPoint with native shapes, and Figma, FigJam or Excalidraw scenes you can keep editing.
</p>

<p align="center">
  <a href="https://dangerousplay.github.io/spinagram/docs/"><b>Documentation</b></a> ·
  <a href="https://dangerousplay.github.io/spinagram/docs/getting-started/">Getting started</a> ·
  <a href="https://dangerousplay.github.io/spinagram/docs/write/python/">Python guide</a> ·
  <a href="examples/">Examples</a>
</p>

<p align="center">
  <a href="https://github.com/dangerousplay/spinagram/actions/workflows/ci.yml"><img src="https://github.com/dangerousplay/spinagram/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://dangerousplay.github.io/spinagram/"><img src="https://github.com/dangerousplay/spinagram/actions/workflows/docs.yml/badge.svg" alt="Docs"></a>
  <a href="https://pypi.org/project/spinagram/"><img src="https://img.shields.io/pypi/v/spinagram" alt="PyPI"></a>
</p>

![One source: Python or YAML, rendered by spinagram to SVG, PNG, PowerPoint and Figma](https://dangerousplay.github.io/spinagram/assets/overview.svg)

## Why spinagram

- **Editable output, not screenshots.** PowerPoint slides get native shapes with the text inside and
  connectors bound to the boxes, so moving a box drags its arrows along. Figma gets real frames and nodes.
- **Python that reads like the picture.** `users >> lb >> api`, groups as `with` blocks, loops and
  functions for the repetitive parts. YAML works too, for generated diagrams.
- **No coordinates needed.** spinagram sizes every box from its text and icon, nests groups such as an
  AWS Region, a VPC and its zones, and places everything with one of four layout engines.
- **Brand once, render anywhere.** A theme directory holds colours, fonts, styles, icons and page chrome.
- **Thousands of icons.** AWS, GCP, Azure, Kubernetes, CNCF, OCI, OpenStack, Terrastruct, Devicon,
  SVG Logos, self-hosted and network packs download on first use. Add your own from a folder, npm or GitHub.
- **Edit with the mouse.** `spinagram serve` has a canvas editor for YAML diagrams: drop icons and provider
  zones from a palette, drag, group and connect, and edit properties, while the YAML file stays the source of truth.
- **Built for reviews.** `spinagram check` catches text overflow, `spinagram serve` previews live, and
  numbers can come from a facts file with their provenance in every render.

## Quick start

```bash
pip install "spinagram[all]"            # or: uv add "spinagram[all]"
```

Say what is connected to what. spinagram sizes, places and styles everything:

```python
from spinagram import Diagram

d = Diagram("Q01", "Web app on AWS", subtitle="No coordinates, laid out automatically")

users = d.box("Users", icon="aws:users")
with d.group("us-east-1", style="aws-region", direction="right"):
    with d.group("VPC", style="aws-vpc", direction="right"):
        lb = d.box("Load balancer", icon="aws:alb")
        api = d.box("API", text="FastAPI on ECS", icon="terrastruct:python")
        with d.group():  # no style: a light "soft" zone
            db = d.box("Orders DB", text="PostgreSQL", icon="terrastruct:postgres")
            cache = d.box("Cache", text="Redis", icon="terrastruct:redis")
    s3 = d.box("Uploads", text="S3 bucket", icon="aws:s3")

users.to(lb, "HTTPS") >> api
api.to(db, "SQL")
api >> [cache, s3]

d.save("out/", formats=["svg", "png", "pptx"])
```

![Web app on AWS, laid out automatically](https://dangerousplay.github.io/spinagram/assets/quickstart.svg)

- `d.box(...)` adds a node; its size comes from its text and icon. No coordinates needed.
- `a >> b` draws an arrow, `a.to(b, "label")` a labelled one, `a >> [b, c]` fans out.
- `with d.group(...)` nests nodes in a zone (an AWS Region, a VPC, or any style from your theme).
- `d.save()` writes the files; in Jupyter the diagram shows inline. `spinagram serve file.py` previews it live.

<details>
<summary>The same diagram in YAML</summary>

```yaml
id: Q01
title: Web app on AWS
subtitle: No coordinates, laid out automatically
groups:
  - id: region
    label: us-east-1
    style: aws-region
    direction: right
    children:
      - id: vpc
        label: VPC
        style: aws-vpc
        direction: right
        children: [lb, api, data]
      - s3
  - {id: data, children: [db, cache]}
nodes:
  - {id: users, title: Users, icon: "aws:users"}
  - {id: lb, title: Load balancer, icon: "aws:alb"}
  - {id: api, title: API, text: FastAPI on ECS, icon: "terrastruct:python"}
  - {id: db, title: Orders DB, text: PostgreSQL, icon: "terrastruct:postgres"}
  - {id: cache, title: Cache, text: Redis, icon: "terrastruct:redis"}
  - {id: s3, title: Uploads, text: S3 bucket, icon: "aws:s3"}
edges:
  - "users -> lb: HTTPS"
  - lb -> api
  - "api -> db: SQL"
  - api -> cache
  - api -> s3
```

```bash
spinagram render examples/quickstart.yaml -f svg,png,pptx -o out/
```

</details>

Need pixel-exact slides instead? Give nodes coordinates
([manual layout](https://dangerousplay.github.io/spinagram/docs/write/manual-layout/)), or freeze an automatic layout with
`spinagram layout spec.py -o frozen.yaml` and tune it by hand.

## Flowcharts, state machines, activities and CSS

`Flowchart`, `StateMachine` and `Activity` builders add the symbols and verbs of behavior diagrams
(decisions, forks and joins, swimlanes, composite states) laid out by a built-in layered engine, and
`with d.state_machine(...)` puts one inside any diagram. A CSS subset styles everything:
`d.stylesheet("brand.css")`, `class_="critical"`, `edge.async { stroke-dasharray: 6 4 }`.
`spinagram check --styles` explains which rule set each value, `spinagram serve` has a click-to-inspect
styles panel and re-renders when a stylesheet is saved.
See [behavior diagrams](https://dangerousplay.github.io/spinagram/docs/write/behavior/),
[CSS styling](https://dangerousplay.github.io/spinagram/docs/customize/styling/) and
[CSS by backend](https://dangerousplay.github.io/spinagram/docs/customize/css-reference/) (what SVG, PowerPoint
and Figma do with each property). [`examples/showcase`](examples/showcase) has AWS, Kubernetes and Google Cloud
reference architectures styled only with CSS.

![Order fulfilment activity with swimlanes](https://dangerousplay.github.io/spinagram/assets/demo/b03.svg)

## Homelab diagrams

The r/homelab network diagram from an inventory: folder-tab device cards, switch ports with VLAN ticks, cables as
thick as their link speed, servers with their hardware, guests, storage pools and VLAN zones, and flow panels.
Describe the lab in a `type: homelab` YAML file (or with the `Homelab` verbs in Python) and spinagram places every
card, port and cable, dark by default or with `-t homelab-light`. `redact:` hides the real domain and SSIDs for a
public post, and `-f html` writes a single page with pan, zoom, clickable hostnames and a service search.

```bash
spinagram render examples/homelab/reference.yaml -f svg,png,html
```

The design follows [Goblinmine/homelab-diagram](https://github.com/Goblinmine/homelab-diagram) (MIT), whose example
lab is [`examples/homelab/reference.yaml`](examples/homelab/reference.yaml). See
[homelab diagrams](https://dangerousplay.github.io/spinagram/docs/write/homelab/).

![A homelab diagram drawn from an inventory](https://dangerousplay.github.io/spinagram/assets/examples/homelab01.svg)

## Slides (preview)

Presentations written as React + TSX, rendered natively (no browser, no Node): oxc compiles the TSX, React runs in an
embedded JS engine under a deterministic clock, and a Rust layout engine produces slides that export to a PowerPoint whose
text, shapes, tables and charts are native and editable.

```bash
spinagram deck new my-deck          # deck.tsx, slides/*.tsx, data/ (neutral example content)
spinagram deck check my-deck        # overlaps, off-slide elements, unsupported CSS, missing data ids; exit 1 on errors
spinagram deck build my-deck -f pptx   # or -f svg (one file per slide) / -f json (the slide IR)
```

Every number comes from a source declared in `deck.tsx` (`fact("id")`, `csv("name")`, `json("name")`); a missing id fails the
build and the speaker notes list where each number came from. See `slide-decks/basic` and `.specs/features/slides/`.
`spinagram deck deck.yaml` keeps building the diagram HTML deck.

## Outputs

| Format | What you get |
|---|---|
| `svg` | Self-contained SVG with fonts and images embedded |
| `png` | 2x PNG rendered from the SVG |
| `pptx` | One slide per diagram with native shapes, bound connectors and native tables |
| `figma` | Figma Plugin-API scripts that build native, editable nodes |
| `figjam` | A FigJam board with connectors bound to the boxes |
| `excalidraw` | An editable Excalidraw scene: native shapes, arrows bound to the boxes, embedded icons |
| `html` | One self-contained page: the SVG with pan, zoom and clickable links (a service search for homelab diagrams) |
| `orca` | The SVG and a page shown inline in an [Orca](https://onorca.dev) agent chat (`render --orca`) |

## Learn more

The [documentation](https://dangerousplay.github.io/spinagram/docs/) (searchable) covers:

- [Automatic layout](https://dangerousplay.github.io/spinagram/docs/write/auto-layout/): groups and the `flex`, `dot`, `elk` and `d2` engines
- [Icon packs](https://dangerousplay.github.io/spinagram/docs/customize/icons/) (AWS, Google Cloud, Azure, Kubernetes, CNCF projects, AI, about 2,000 technology logos, languages, self-hosted and network gear) and [themes](https://dangerousplay.github.io/spinagram/docs/customize/themes/)
- [Annotations](https://dangerousplay.github.io/spinagram/docs/customize/annotations/): legends, numbered steps, callouts and designed notes
- [Facts](https://dangerousplay.github.io/spinagram/docs/customize/facts/): numbers with traceable sources
- [Figma and FigJam](https://dangerousplay.github.io/spinagram/docs/share/figma/) hand-off, and [Excalidraw](https://dangerousplay.github.io/spinagram/docs/share/excalidraw/) scenes
- [CLI](https://dangerousplay.github.io/spinagram/docs/tools/cli/), the [live UI](https://dangerousplay.github.io/spinagram/docs/tools/live-ui/) and its [canvas editor](https://dangerousplay.github.io/spinagram/docs/tools/canvas-editor/)
- [Edit API](https://dangerousplay.github.io/spinagram/docs/reference/edit-api/): patch a diagram's YAML from Python with the canvas's edit operations
- [AI agent skills](https://dangerousplay.github.io/spinagram/docs/tools/ai-skills/): `spinagram skills install --agent claude|codex|cursor|gemini|copilot|…` teaches your coding agent to write and style diagrams
- [MCP server](https://dangerousplay.github.io/spinagram/docs/tools/mcp/): `spinagram mcp install -a claude|codex|cursor|gemini|copilot|opencode` lets any MCP agent render, check and preview diagrams without a shell
- [Release notes](https://dangerousplay.github.io/spinagram/docs/release-notes/): what's new in each version
- [Extending](https://dangerousplay.github.io/spinagram/docs/reference/extending/) with your own backends and layout engines

## Development

```bash
uv sync --all-extras && uv run pytest
cd docs && bun install && bun run dev  # docs at http://localhost:3000
```

`uv sync` builds the Rust engine in `rust/`, so it needs a [Rust toolchain](https://rustup.rs). See
[Development](https://dangerousplay.github.io/spinagram/docs/reference/development/) for the UI frontend, docs and releases.

## Changelog and license

See [CHANGELOG.md](CHANGELOG.md) for what changed in each release. spinagram is released under the
[MIT License](LICENSE). Icon packs are downloaded from their upstream projects on first use and keep
their own licenses (listed by `spinagram icons list`).

### Credits

The homelab diagram type is based on [Goblinmine/homelab-diagram](https://github.com/Goblinmine/homelab-diagram)
by Goblinmine (MIT). Its design, palette, example lab and glyph icons are used under that license, which ships at
[`src/spinagram/themes/homelab/icons/LICENSE`](src/spinagram/themes/homelab/icons/LICENSE). The light mode and the
HTML page follow that project's open pull requests
[#4](https://github.com/Goblinmine/homelab-diagram/pull/4) by 01Petard and
[#6](https://github.com/Goblinmine/homelab-diagram/pull/6) by trapplab.
