"""Slides: React/TSX decks rendered natively by the Rust core (``spinagram._core``), see ``.specs/features/slides/``.

A deck folder holds ``deck.tsx`` (order, theme, data sources), ``slides/*.tsx`` and the data files it declares. This module
reads the folder, loads the declared sources (facts, CSV, JSON), calls the core and returns the slide IR as plain dicts that
the writers (SVG in the core, PowerPoint in ``backends.slides_pptx``) and ``deck check`` consume.
"""
from __future__ import annotations

import csv
import json
import os
import re
from importlib import resources
from pathlib import Path
from typing import Any

from . import rust
from .facts import FactRegistry

SKIP_DIRS = {"node_modules", ".spinagram", ".git", "__pycache__", "dist", "build"}
SOURCE_SUFFIXES = {".tsx", ".ts", ".jsx", ".js", ".css"}
ENTRY = "deck.tsx"

def _dark_dir() -> str:
    """The bundled dark variant (a theme directory kept out of the built-in theme list of the diagram UI)."""
    return str(Path(__file__).parent / "slide_themes_dark")


def _theme_tokens(theme, key: str = "tokens") -> dict[str, str]:
    return {str(k): str(v) for k, v in (theme.get("slides", key, default={}) or {}).items()}


def _modes() -> dict[str, dict[str, str]]:
    """Token overrides per colour mode: light is the neutral default, dark comes from the bundled dark theme directory."""
    from .theme import Theme
    return {"light": {}, "dark": _theme_tokens(Theme.load(_dark_dir()))}


MODES: dict[str, dict[str, str]] = _modes()

class SlidesError(ValueError):
    """A deck cannot be read or rendered (the message names the file, row or slide)."""


def _core() -> Any:
    c = rust.core()
    if c is None or not hasattr(c, "slides_render"):
        raise SlidesError("slides need the Rust core (spinagram._core with the `slides` feature); SPINAGRAM_RUST=0 turns it off")
    return c


def load_files(folder: str | Path) -> dict[str, str]:
    """Every TSX/TS/JS/CSS file of the deck folder as ``relative/posix/path -> text``."""
    root = Path(folder)
    if not (root / ENTRY).is_file():
        raise SlidesError(f"{root}: no {ENTRY} (a deck folder holds deck.tsx and slides/*.tsx)")
    out: dict[str, str] = {}
    for p in sorted(root.rglob("*")):
        rel = p.relative_to(root)
        if p.is_file() and p.suffix in SOURCE_SUFFIXES and not (set(rel.parts) & SKIP_DIRS):
            out[rel.as_posix()] = p.read_text(encoding="utf-8")
    return out


def _inside(root: Path, rel: str) -> Path:
    p = (root / rel).resolve()
    if root.resolve() not in p.parents and p != root.resolve():
        raise SlidesError(f"data path `{rel}` leaves the deck folder")
    return p


def _load_csv(path: Path, label: str) -> list[dict[str, Any]]:
    with path.open(newline="", encoding="utf-8") as f:
        rows = list(csv.DictReader(f))
    numeric: set[str] = set()
    if rows:
        for col, first in rows[0].items():
            try:
                float(first)
            except (TypeError, ValueError):
                continue
            numeric.add(col)
    out: list[dict[str, Any]] = []
    for i, row in enumerate(rows, start=2):  # row 1 is the header
        item: dict[str, Any] = {}
        for col, val in row.items():
            if col in numeric:
                try:
                    item[col] = float(val) if "." in val or "e" in val.lower() else int(val)
                except (TypeError, ValueError):
                    raise SlidesError(f"{label}: row {i}, column '{col}': '{val}' is not a number") from None
            else:
                item[col] = val
        out.append(item)
    return out


def load_sources(folder: str | Path, decls: dict[str, dict[str, Any]]) -> dict[str, Any]:
    """The data the slides read: ``{name: {kind, example, facts | rows | value}}`` for every declared source."""
    root = Path(folder)
    data: dict[str, Any] = {}
    for name, d in decls.items():
        path = _inside(root, d["path"])
        label = d["path"]
        if not path.is_file():
            raise SlidesError(f"data source `{name}`: {label} not found")
        kind = d["kind"]
        entry: dict[str, Any] = {"kind": kind, "example": bool(d.get("example"))}
        if kind == "facts":
            reg = FactRegistry.load(path)
            entry["facts"] = {fid: {"value": reg.value(fid), "text": reg.display(fid)} for fid in reg.facts}
        elif kind == "csv":
            entry["rows"] = _load_csv(path, label)
        elif kind == "json":
            entry["value"] = json.loads(path.read_text(encoding="utf-8"))
        else:
            raise SlidesError(f"data source `{name}`: unknown kind `{kind}` (facts, csv or json)")
        data[name] = entry
    return data


def default_fonts() -> list[bytes]:
    """The bundled neutral faces (Noto Sans Regular and Bold)."""
    base = resources.files("spinagram") / "fonts"
    return [(base / n).read_bytes() for n in ("NotoSans-Regular.ttf", "NotoSans-Bold.ttf")]


def deck_config(folder: str | Path) -> dict[str, Any]:
    """The declaration of ``deck.tsx``: title, theme, data sources and slide ids."""
    try:
        return json.loads(_core().slides_deck_config(load_files(folder), ENTRY))
    except ValueError as exc:
        raise SlidesError(str(exc)) from exc


def _slide_diagram_theme(theme: Any) -> Any:
    """The theme for diagrams inside slides: more padding and breathing room, smooth edges (the diagram's own spec still wins)."""
    import copy

    t = copy.deepcopy(theme)
    d = t.data.setdefault("defaults", {})
    node = d.setdefault("node", {})
    node["padding"] = max(node.get("padding", 22), SLIDE_NODE_PADDING)
    node["title_body_gap"] = max(node.get("title_body_gap", 10), SLIDE_TITLE_BODY_GAP)
    d.setdefault("edge", {}).setdefault("corner_radius", SLIDE_CORNER_RADIUS)
    return t


SLIDE_NODE_PADDING = 32      # px inside a node at 1920 width (theme default 22)
SLIDE_TITLE_BODY_GAP = 14    # px between a node's title and its text (theme default 10)
SLIDE_CORNER_RADIUS = 14     # px: rounded bends on slide diagrams
_LABEL_KINDS = {"label", "label-collision", "edge-through-box"}


def _diagram_finding(issue: Any, slide: str, element: str) -> dict[str, Any] | None:
    """A diagram QA issue as a deck finding: label collisions with edges/boxes are errors (SLD-40), other P0 issues errors, P1 warnings."""
    if issue.kind in {"outside-safe-area", "text-scale-mismatch"} or issue.item.startswith("chrome-") or issue.severity == "P2":
        return None
    label = issue.kind in _LABEL_KINDS
    rule = "diagram-label-collision" if label else "diagram-issue"
    severity = "error" if label or issue.severity == "P0" else "warning"
    return {"rule": rule, "severity": severity, "slide": slide, "element": element, "rect": None,
            "message": f"diagram `{issue.scene}` {issue.item}: {issue.kind} - {issue.detail}"}


def _attach_diagrams(ir: dict[str, Any], folder: Path, mode: str) -> None:
    """Resolve every ``<Diagram src>`` of the IR through the diagram pipeline: the SVG goes into the node (the SVG writer nests it),
    the scene stays in ``ir["_scenes"]`` for the PowerPoint writer (keys starting with ``_`` never reach the core)."""
    from . import api, qa, yaml_io
    from .backends.svg import to_svg
    from .scene import embed
    from .theme import Theme

    theme = _slide_diagram_theme(ir.get("_theme") or Theme.load(_dark_dir() if mode == "dark" else None))
    scenes: dict[str, Any] = {}
    for slide in ir["slides"]:
        for node in slide["nodes"]:
            if node["kind"]["type"] != "diagram":
                continue
            src = (node.get("data") or {}).get("data-src", "")
            spec, _, pick = src.partition("#")
            try:
                path = _inside(folder, spec)
                if not path.is_file():
                    raise SlidesError(f"{spec} not found")
                diagrams = yaml_io.load(path)
                chosen = next((d for d in diagrams if not pick or d.id == pick), None)
                if chosen is None:
                    raise SlidesError(f"no diagram `{pick}` in {spec}")
                if chosen.edge_route is None:
                    chosen.edge_route = "ortho"  # slide diagrams: right-angle edges unless the spec says otherwise
                scene = api.scenes([chosen], theme)[0]
                for issue in qa.check(scene):
                    f = _diagram_finding(issue, slide["id"], node["id"])
                    if f:
                        ir["findings"].append(f)
                scene = embed(scene)
            except (SlidesError, ValueError, KeyError, OSError) as exc:
                ir["findings"].append({"rule": "diagram-error", "severity": "error", "slide": slide["id"], "element": node["id"],
                                       "rect": None, "message": f"<Diagram src=\"{src}\">: {exc}"})
                continue
            node["data"]["svg"] = to_svg(scene)
            scenes[node["id"]] = scene
    ir["_scenes"] = scenes


def _attach_icons(ir: dict[str, Any], mode: str) -> None:
    """Resolve every ``<Icon name="pack:name">`` through the shared icon resolver (aliases, tones, the pack cache)."""
    from . import icons

    found: dict[str, Path] = {}
    for slide in ir["slides"]:
        for node in slide["nodes"]:
            if node["kind"]["type"] != "icon":
                continue
            d = node.get("data") or {}
            ref, tone = d.get("data-icon", ""), d.get("data-tone", "auto")
            tone = mode if tone == "auto" else tone
            path = icons.resolve(ref, "dark" if tone == "dark" else "light") if ":" in ref else None
            if path is None or not Path(path).is_file():
                ir["findings"].append({"rule": "icon-error", "severity": "error", "slide": slide["id"], "element": node["id"], "rect": None,
                                       "message": f"<Icon name=\"{ref}\">: not found (use pack:name from `spinagram icons list`; fetch the pack first)"})
                continue
            found[node["id"]] = Path(path)
            if Path(path).suffix.lower() == ".svg":
                node["data"]["svg"] = Path(path).read_text(encoding="utf-8")
    ir["_icons"] = found


def deck_theme(folder: str | Path, name: str | None, mode: str = "light"):
    """The theme a deck declares (``theme:`` in ``deck.tsx``): a built-in name or a theme directory inside the deck folder.
    Returns ``(Theme | None, tokens, font files)``; slide tokens and fonts come from the theme's ``slides:`` section."""
    from .theme import Theme
    if not name or name == "default":
        return None, {}, []
    root = Path(folder)
    cand = root / name
    ref = str(_inside(root, name)) if cand.is_dir() else name
    theme = Theme.load(ref)
    tokens = {**_theme_tokens(theme), **(_theme_tokens(theme, "dark_tokens") if mode == "dark" else {})}
    base = Path(theme.data["_root"])
    fonts = [(base / f).read_bytes() for f in (theme.get("slides", "fonts", default=[]) or [])]
    return theme, tokens, fonts


def build_ir(folder: str | Path, *, t_ms: int = 0, tokens: dict[str, str] | None = None,
             fonts: list[bytes] | None = None, mode: str = "light") -> dict[str, Any]:
    """Render every slide and return the deck IR (``DeckIr``) as a dict; ``findings`` lists what went wrong per slide."""
    files = load_files(folder)
    core = _core()
    try:
        config = json.loads(core.slides_deck_config(files, ENTRY))
        data = load_sources(folder, config["data"])
        theme, theme_tokens, theme_fonts = deck_theme(folder, config.get("theme"), mode)
        merged = {**theme_tokens, **(tokens or {})} if not theme_tokens else {**(tokens or {}), **theme_tokens}
        raw = core.slides_render(files, ENTRY, json.dumps(data), fonts if fonts is not None else (theme_fonts or default_fonts()),
                                 json.dumps(merged), t_ms)
    except ValueError as exc:
        raise SlidesError(str(exc)) from exc
    ir = json.loads(raw)
    ir["title"] = config["title"]
    ir["_theme"] = theme
    _attach_diagrams(ir, Path(folder), mode)
    _attach_icons(ir, mode)
    return ir


def browser_bundle(folder: str | Path, tokens: dict[str, str] | None = None) -> dict[str, Any]:
    """What the browser needs to render the deck itself: linked ``script``, ``css`` list, loaded ``data`` and the ``config``."""
    files = load_files(folder)
    core = _core()
    try:
        config = json.loads(core.slides_deck_config(files, ENTRY))
        data = load_sources(folder, config["data"])
        b = json.loads(core.slides_bundle(files, ENTRY, json.dumps(tokens or {})))
    except ValueError as exc:
        raise SlidesError(str(exc)) from exc
    return {**b, "entry": ENTRY, "data": data, "config": config}


def runtime_js() -> str:
    """The React runtime script shared by the native host and the browser."""
    return _core().slides_runtime()


def tailwind_js() -> str:
    """The Tailwind v4 generator script the browser evaluates for decks that import ``tailwindcss``."""
    return _core().slides_tailwind()


def render_svg(ir: dict[str, Any], slide_id: str) -> str:
    """The SVG of one slide of an IR returned by :func:`build_ir`."""
    # the core re-reads the IR as JSON: the extra keys added by build_ir are ignored by serde
    return _core().slides_svg(json.dumps({k: v for k, v in ir.items() if not k.startswith("_")}), slide_id)


def errors(ir: dict[str, Any]) -> list[dict[str, Any]]:
    """The findings that fail ``deck check`` and ``deck build``."""
    return [f for f in ir.get("findings", []) if f["severity"] == "error"]


# --- command line: `spinagram deck new|check|build <folder>` -------------------------------------------------------

SLIDE_COMMANDS = ("new", "check", "build", "serve")

TEMPLATE = {
    "deck.tsx": """import { defineDeck } from "@spinagram/slides";
import Title from "./slides/01-title";
import Kpis from "./slides/02-kpis";

// Order, theme and data sources of the deck. Every number on a slide comes from a source declared here.
export default defineDeck({
  title: "Example Co quarterly review",
  data: {
    facts: { kind: "facts", path: "data/facts.json", example: true },
    lead: { kind: "csv", path: "data/lead-time.csv", example: true },
  },
  slides: [
    { id: "title", component: Title, notes: "Welcome everyone." },
    { id: "kpis", component: Kpis, notes: "Lead time fell for the fourth quarter in a row." },
  ],
});
""",
    "slides/01-title.tsx": """import { Frame, Title, Text } from "@spinagram/slides";

export default () => (
  <Frame>
    <Title>Quarterly review</Title>
    <Text>Example Co engineering. Synthetic numbers for illustration.</Text>
  </Frame>
);
""",
    "slides/02-kpis.tsx": """import { Frame, Title, Row, Stat, Table, fact, csv } from "@spinagram/slides";

export default () => {
  const rows = csv("lead");
  return (
    <Frame>
      <Title>Delivery speed improved</Title>
      <Row>
        <Stat label="Lead time (days)" value={fact("lead_time")} delta="-18% vs last quarter" />
        <Stat label="Deploys per week" value={fact("deploys")} />
      </Row>
      <Table columns={["Quarter", "Lead time (days)"]} rows={rows.map((r) => [String(r.quarter), String(r.days)])} numeric={[1]} />
    </Frame>
  );
};
""",
    "data/facts.json": """{"facts": [
  {"id": "lead_time", "label": "Median lead time", "format": "float", "decimals": 1, "value": 4.2},
  {"id": "deploys", "label": "Deploys per week", "format": "int", "value": 312}
]}
""",
    "data/lead-time.csv": "quarter,days\nQ1,4.9\nQ2,4.6\nQ3,4.4\nQ4,4.2\n",
}


ARCHETYPES: dict[str, dict[str, str]] = {
    "title": {"slide.tsx": """import { Frame, Title, Text } from "@spinagram/slides";

export default () => (
  <Frame>
    <Title>Presentation title</Title>
    <Text>Subtitle, author and date. Synthetic content for illustration.</Text>
  </Frame>
);
"""},
    "kpis": {"slide.tsx": """import { Frame, Title, Row, Stat } from "@spinagram/slides";

// Replace the literals with fact("id") from a source declared in deck.tsx to make every number traceable.
export default () => (
  <Frame>
    <Title>Key numbers</Title>
    <Row>
      <Stat label="Metric A" value="4.2" delta="-18% vs last quarter" />
      <Stat label="Metric B" value="312" delta="+24% vs last quarter" />
      <Stat label="Metric C" value="6.1%" />
    </Row>
  </Frame>
);
"""},
    "chart": {"slide.tsx": """import { Frame, Title, Chart } from "@spinagram/slides";

export default () => (
  <Frame>
    <Title>Chart title</Title>
    <Chart width={1500} height={560} spec={{ type: "column", categories: ["Q1", "Q2", "Q3", "Q4"], series: [{ name: "Series", values: [200, 240, 280, 420] }], highlight: 3 }} />
  </Frame>
);
"""},
    "table": {"slide.tsx": """import { Frame, Title, Table } from "@spinagram/slides";

export default () => (
  <Frame>
    <Title>Table title</Title>
    <Table columns={["Name", "Value"]} rows={[["Row one", "1.0"], ["Row two", "2.0"], ["Row three", "3.0"]]} numeric={[1]} />
  </Frame>
);
"""},
    "timeline": {"slide.tsx": """import { Frame, Title, Timeline } from "@spinagram/slides";

export default () => (
  <Frame>
    <Title>Timeline</Title>
    <Timeline events={[{ date: "Jan", label: "Start" }, { date: "Apr", label: "Milestone" }, { date: "Jul", label: "Launch" }, { date: "Oct", label: "Review" }]} />
  </Frame>
);
"""},
    "diagram": {"slide.tsx": """import { Frame, Title, Diagram } from "@spinagram/slides";

export default () => (
  <Frame>
    <Title>Diagram title</Title>
    <Diagram src="specs/diagram.yaml" width={1280} height={720} />
  </Frame>
);
""", "specs/diagram.yaml": """id: diagram
title: Diagram
nodes:
  - {id: a, at: [100, 200, 340, 140], style: dark, title: Step one}
  - {id: b, at: [700, 200, 340, 140], title: Step two}
  - {id: c, at: [1300, 200, 340, 140], title: Step three}
edges:
  - a -> b
  - b -> c
"""},
}


def add_archetype(folder: str | Path, name: str) -> list[Path]:
    """Add a slide from a neutral archetype to a deck folder (creating the deck when ``deck.tsx`` is missing)."""
    if name not in ARCHETYPES:
        raise SlidesError(f"unknown archetype `{name}`; available: {', '.join(ARCHETYPES)}")
    root = Path(folder)
    written: list[Path] = []
    deck = root / ENTRY
    if not deck.exists():
        root.mkdir(parents=True, exist_ok=True)
        deck.write_text('import { defineDeck } from "@spinagram/slides";\n\nexport default defineDeck({\n  title: "Untitled deck",\n  slides: [\n  ],\n});\n', encoding="utf-8")
        written.append(deck)
    text = deck.read_text(encoding="utf-8")
    existing = sorted((root / "slides").glob("*.tsx")) if (root / "slides").is_dir() else []
    n = 1 + max((int(m.group(1)) for p in existing if (m := re.match(r"(\d+)-", p.name)) ), default=0)
    stem = f"{n:02d}-{name}"
    ids = set(re.findall(r'id:\s*"([^"]+)"', text))
    sid = name if name not in ids else f"{name}-{n}"
    ident = "".join(w.capitalize() for w in re.split(r"[^A-Za-z0-9]+", sid)) + "Slide"
    for rel, body in ARCHETYPES[name].items():
        target = root / ("slides/" + stem + ".tsx" if rel == "slide.tsx" else rel)
        if target.exists() and rel != "slide.tsx":
            continue
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(body, encoding="utf-8")
        written.append(target)
    imports = list(re.finditer(r"^import .*;$", text, re.M))
    pos = imports[-1].end() if imports else 0
    text = text[:pos] + f'\nimport {ident} from "./slides/{stem}";' + text[pos:]
    entry = f'    {{ id: "{sid}", component: {ident} }},\n'
    close = text.rindex("  ],")
    text = text[:close] + entry + text[close:]
    deck.write_text(text, encoding="utf-8")
    return written


def new_deck(folder: str | Path) -> list[Path]:
    """Scaffold a neutral two-slide deck; refuses a folder that already holds a deck."""
    root = Path(folder)
    if (root / ENTRY).exists():
        raise SlidesError(f"{root}: {ENTRY} already exists")
    written = []
    for rel, text in TEMPLATE.items():
        p = root / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text, encoding="utf-8")
        written.append(p)
    return written


def format_finding(f: dict[str, Any]) -> str:
    where = f["slide"] + (f" / {f['element']}" if f.get("element") else "")
    return f"{f['severity']:7} {f['rule']:22} {where}: {f['message']}"


def run_cli(action: str, folder: str, fmt: str = "pptx", out: str | None = None, *, port: int = 8765,
            open_browser: bool = True, archetype: str | None = None) -> int:
    """``deck new|check|build``: prints findings, returns the exit code (0 only without error findings)."""
    import sys
    if action == "new":
        if archetype:
            for p in add_archetype(folder, archetype):
                print(p)
            return 0
        for p in new_deck(folder):
            print(p)
        return 0
    if action == "serve":
        _core()
        load_files(folder)  # fail early on a folder without deck.tsx
        from .ui.slides_server import run
        return run(folder, port=port, open_browser=open_browser)
    ir = build_ir(folder)
    for f in ir["findings"]:
        print(format_finding(f), file=sys.stderr if f["severity"] == "error" else sys.stdout)
    failed = bool(errors(ir))
    if action == "check":
        print(f"{len(ir['slides'])} slide(s) rendered, {len(errors(ir))} error(s), {len(ir['findings'])} finding(s) in total")
        return 1 if failed else 0
    if failed:
        print("spinagram: build failed: fix the errors above (`spinagram deck check` lists them)", file=sys.stderr)
        return 1
    root = Path(folder)
    formats = [f.strip() for f in fmt.split(",") if f.strip()]
    bad = [f for f in formats if f not in ("pptx", "svg", "json")]
    if bad or not formats:
        raise SlidesError(f"unknown format `{','.join(bad) or fmt}` (pptx, svg or json; a comma list builds several)")
    many = len(formats) > 1
    out_is_dir = out is not None and (Path(out).is_dir() or out.endswith(("/", os.sep)))
    if many and out and not out_is_dir and Path(out).suffix:
        raise SlidesError("-o must be a directory when several formats are built")
    for f in formats:
        if f == "svg":
            target = Path(out) / ("svg" if many else "") if out else root / "build" / "svg"
            target.mkdir(parents=True, exist_ok=True)
            for s in ir["slides"]:
                path = target / f"{s['id']}.svg"
                path.write_text(render_svg(ir, s["id"]), encoding="utf-8")
                print(path)
        elif f == "pptx":
            from .backends.slides_pptx import SlideExportError, export_pptx
            name = f"{root.resolve().name}.pptx"
            if out is None:
                target = root / "build" / name
            else:
                target = Path(out) / name if out_is_dir else Path(out)
            try:
                print(export_pptx(ir, target))
            except SlideExportError as exc:
                print(f"spinagram: build failed: {exc}", file=sys.stderr)
                return 1
            except OSError as exc:
                print(f"spinagram: cannot write {target}: {exc}", file=sys.stderr)
                return 2
        else:
            target = (Path(out) / "deck.ir.json" if out_is_dir or many else Path(out)) if out else root / "build" / "deck.ir.json"
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(json.dumps(ir, indent=1), encoding="utf-8")
            print(target)
    return 0
