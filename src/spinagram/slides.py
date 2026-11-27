"""Slides: React/TSX decks rendered natively by the Rust core (``spinagram._core``), see ``.specs/features/slides/``.

A deck folder holds ``deck.tsx`` (order, theme, data sources), ``slides/*.tsx`` and the data files it declares. This module
reads the folder, loads the declared sources (facts, CSV, JSON), calls the core and returns the slide IR as plain dicts that
the writers (SVG in the core, PowerPoint in ``backends.slides_pptx``) and ``deck check`` consume.
"""
from __future__ import annotations

import csv
import json
from importlib import resources
from pathlib import Path
from typing import Any

from . import rust
from .facts import FactRegistry

SKIP_DIRS = {"node_modules", ".spinagram", ".git", "__pycache__", "dist", "build"}
SOURCE_SUFFIXES = {".tsx", ".ts", ".jsx", ".js", ".css"}
ENTRY = "deck.tsx"


class SlidesError(Exception):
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


def build_ir(folder: str | Path, *, t_ms: int = 0, tokens: dict[str, str] | None = None,
             fonts: list[bytes] | None = None) -> dict[str, Any]:
    """Render every slide and return the deck IR (``DeckIr``) as a dict; ``findings`` lists what went wrong per slide."""
    files = load_files(folder)
    core = _core()
    try:
        config = json.loads(core.slides_deck_config(files, ENTRY))
        data = load_sources(folder, config["data"])
        raw = core.slides_render(files, ENTRY, json.dumps(data), fonts if fonts is not None else default_fonts(),
                                 json.dumps(tokens or {}), t_ms)
    except ValueError as exc:
        raise SlidesError(str(exc)) from exc
    ir = json.loads(raw)
    ir["title"] = config["title"]
    return ir


def render_svg(ir: dict[str, Any], slide_id: str) -> str:
    """The SVG of one slide of an IR returned by :func:`build_ir`."""
    # the core re-reads the IR as JSON: the extra keys added by build_ir are ignored by serde
    return _core().slides_svg(json.dumps(ir), slide_id)


def errors(ir: dict[str, Any]) -> list[dict[str, Any]]:
    """The findings that fail ``deck check`` and ``deck build``."""
    return [f for f in ir.get("findings", []) if f["severity"] == "error"]
