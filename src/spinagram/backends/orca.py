"""Orca chat: diagrams shown inline in an Orca agent chat.

Orca shows an HTML page from the chat's scratch folder (``ORCA_CHAT_SCRATCH_DIR``) inside the agent's reply when
the reply has a line ``::orca-visual{file="page.html" title="..."}``. This backend writes, per diagram, the
self-contained SVG into ``spinagram/`` under that folder and a small page beside it that shows the SVG through
``<img src>`` (Orca fills in local images by path). Pages follow Orca's rules: one file per visual directly in the
folder, a new name each time (a content hash), under 512 KB, no viewport-height sizing and no outer padding.

The names, the page and the reply line come from the Rust core (``spinagram-core::orca``) when it is active; the
Python writers below are the fallback and the reference the parity tests hold Rust to.
"""
from __future__ import annotations

import hashlib
import html
import os
import re
from pathlib import Path
from typing import Sequence

from .. import rust
from ..scene import Scene
from .svg import check_fonts, to_svg

ENV = "ORCA_CHAT_SCRATCH_DIR"
SUBDIR = "spinagram"
MAX_PAGE = 512 * 1024
MAX_IMAGE = 8 * 1024 * 1024
MAX_PER_REPLY = 8

_PAGE = """<!doctype html>
<html><head><meta charset="utf-8"><title>{title}</title><style>
body{{margin:0;background:var(--background,#fff);color:var(--foreground,#171717);font-family:var(--font-sans,system-ui,sans-serif)}}
.spg-frame{{background:{bg};border-radius:var(--radius,8px);padding:16px}}
.spg-frame img{{display:block;width:100%;height:auto}}
.spg-caption{{margin:6px 0 0;font-size:12px;color:var(--muted-foreground,#6b7280)}}
</style></head><body>
<div class="spg-frame"><img src="{src}" alt="{title}" width="{w}" height="{h}"></div>
<p class="spg-caption">{caption}</p>
</body></html>
"""


def scratch_dir() -> Path | None:
    """The current Orca chat's scratch folder, or None outside an Orca chat."""
    value = os.environ.get(ENV, "").strip()
    return Path(value) if value else None


_core = rust.core()


def _rust(name: str):
    return getattr(_core, name, None) if _core is not None else None


def _safe_name(text: str) -> str:
    return re.sub(r"[^A-Za-z0-9._-]+", "-", text).strip("-.") or "diagram"


def _stem(slug: str, svg: bytes) -> str:
    return f"{_safe_name(slug)}-{hashlib.sha256(svg).hexdigest()[:8]}"


def _directive(file: str, title: str) -> str:
    clean = " ".join(title.replace('"', "'").split())
    return f'::orca-visual{{file="{file}" title="{clean}"}}'


def _page(title: str, id_: str, src: str, background: str, width: float, height: float) -> str:
    esc = html.escape
    return _PAGE.format(title=esc(title or id_), src=esc(src), bg=esc(background or "#ffffff"),
                        w=round(width), h=round(height), caption=esc(f"{id_} · spinagram"))


def safe_name(text: str) -> str:
    """A file name Orca accepts: letters, digits, ``.``, ``_`` and ``-``."""
    fn = _rust("orca_safe_name")
    return fn(text) if fn else _safe_name(text)


def stem(slug: str, svg: bytes) -> str:
    """``<safe slug>-<8 hex digits of the SVG's SHA-256>``: a new name for every new drawing."""
    fn = _rust("orca_stem")
    return fn(slug, svg) if fn else _stem(slug, svg)


def directive(page: Path, title: str) -> str:
    """The line that shows ``page`` in the reply (``file`` is the bare name, never a path)."""
    fn = _rust("orca_directive")
    return fn(page.name, title) if fn else _directive(page.name, title)


def to_page(sc: Scene, src: str) -> str:
    args = (sc.title or "", sc.id, src, str(sc.background or ""), float(sc.width), float(sc.height))
    fn = _rust("orca_page")
    return fn(*args) if fn else _page(*args)


class OrcaBackend:
    name = "orca"

    def __init__(self, fonts: str = "subset"):
        self.fonts = check_fonts(fonts)

    def render(self, scenes: Sequence[Scene], out_dir: Path) -> list[Path]:
        out_dir = Path(out_dir)
        images = out_dir / SUBDIR
        images.mkdir(parents=True, exist_ok=True)
        paths: list[Path] = []
        for sc in scenes:
            svg = to_svg(sc, self.fonts).encode("utf-8")
            if len(svg) > MAX_IMAGE:
                raise ValueError(f"{sc.id}: SVG is {len(svg) // 1024} KB, over Orca's 8 MB image limit; "
                                 "render with --fonts link or split the diagram")
            name = stem(sc.slug, svg)
            image = images / f"{name}.svg"
            image.write_bytes(svg)
            page = out_dir / f"{name}.html"
            text = to_page(sc, f"{SUBDIR}/{image.name}")
            if len(text.encode("utf-8")) > MAX_PAGE:  # cannot happen with an <img> page; guards future changes
                raise ValueError(f"{sc.id}: page over Orca's 512 KB limit")
            page.write_text(text, encoding="utf-8")
            paths += [image, page]
        return paths
