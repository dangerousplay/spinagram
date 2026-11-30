"""Self-contained SVG: fonts and images embedded as data URIs.

Fonts (``fonts=``): ``subset`` (default) embeds each face cut down to the characters drawn in it, ``embed`` the
whole font files (0.4 output), ``link`` no font data but one Google Fonts CSS2 ``@import`` per family."""
from __future__ import annotations

import base64
import hashlib
import re
import html
import sys
from functools import lru_cache
from pathlib import Path
from typing import Sequence
from urllib.parse import quote_plus

from .. import scene_json
from ..rust import core
from ..scene import Cell, Connector, Icon, Image, Label, Line, Run, Scene, Shape, TableGrid, Text, TextBlock, rounded_segments
from . import fontsubset

# Python 3.12+ sums floats with compensation; the Rust writer must add the same way for block and table totals
COMPENSATED_SUM = sys.version_info >= (3, 12)
_CORE = core()  # the Rust drawing step unless SPINAGRAM_RUST=0

DASH = ' stroke-dasharray="10 7"'
FONT_MODES = ("subset", "embed", "link")


def check_fonts(fonts: str) -> str:
    if fonts not in FONT_MODES:
        raise ValueError(f"fonts must be subset, embed or link, not {fonts!r}")
    return fonts


def _dash(dashed: bool, pattern: list[float] | None) -> str:
    if pattern:
        return f' stroke-dasharray="{" ".join(f"{v:g}" for v in pattern)}"'
    return DASH if dashed else ""


_MARKERS = {  # kind → marker body (viewBox 0 0 10 10); {c} = colour
    "open-arrow": '<path d="M1,1 L9,5 L1,9" fill="none" stroke="{c}" stroke-width="1.5"/>',
    "diamond": '<path d="M0,5 L5,0 L10,5 L5,10 z" fill="{c}"/>',
    "open-diamond": '<path d="M0,5 L5,0 L10,5 L5,10 z" fill="#FFFFFF" stroke="{c}" stroke-width="1.2"/>',
    "circle": '<circle cx="5" cy="5" r="4" fill="{c}"/>',
    "bar": '<path d="M8,0 L8,10" stroke="{c}" stroke-width="2"/>',
}


@lru_cache(maxsize=None)
def _b64(path: Path) -> str:
    return base64.b64encode(path.read_bytes()).decode()


def _esc(s) -> str:
    return html.escape(str(s), quote=False)


def _attr(s) -> str:
    return html.escape(str(s), quote=True)


def _mime(path: Path) -> str:
    return {".svg": "image/svg+xml", ".png": "image/png", ".jpg": "image/jpeg", ".jpeg": "image/jpeg",
            ".otf": "font/otf", ".ttf": "font/ttf", ".woff2": "font/woff2", ".woff": "font/woff"}.get(
        path.suffix.lower(), "application/octet-stream")


_ID_SAFE = re.compile(r"[A-Za-z0-9_-]*\Z")


def _marker_key(color: str) -> str:
    """The colour as the tail of a marker id: itself when it is plain (``FF00AA``, ``red``), otherwise ``x`` and a
    64-bit FNV-1a hash of it, so any colour (``rgb(1,2,3)``, ``var(--c)``, a quote) yields a valid XML id.
    ``backends/svg.rs`` computes the same."""
    bare = color.strip("#")
    if _ID_SAFE.match(bare):
        return bare
    h = 0xCBF29CE484222325
    for byte in bare.encode("utf-8"):
        h = ((h ^ byte) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"x{h:016x}"


def _family(block: TextBlock) -> str:
    return f"&apos;{_attr(block.font.family)}&apos;, {_attr(block.font.fallback)}"


class _Svg:
    def __init__(self, scene: Scene, fonts: str = "subset"):
        self.s = scene
        self.fonts = check_fonts(fonts)
        self.chars: dict[tuple, set[str]] = {}  # (family, weight, italic) → characters drawn in that face
        self.defs: list[str] = []
        self.back: list[str] = []
        self.mid: list[str] = []
        self.front: list[str] = []
        self._markers: set[str] = set()
        self._filters: dict[tuple, str] = {}

    # primitives ---------------------------------------------------------------
    def text_lines(self, out: list[str], block: TextBlock, x: float, baseline: float, anchor: str,
                   letter_spacing: float = 0) -> None:
        f = block.font

        def used(font, text: str) -> None:
            self.chars.setdefault((font.family, font.weight, font.italic), set()).update(text)

        def content(i: int, line: str) -> str:
            runs = block.runs[i] if block.runs else [Run(line, f)]
            for r in runs:
                used(r.font, r.text)
            if not "".join(r.text for r in runs):
                used(f, "\u00a0")  # an empty line draws a no-break space
            if not block.runs:
                return _esc(line) or "&#160;"
            return "".join(_esc(r.text) if r.font is f else  # fallback glyphs: their own font
                           f'<tspan font-family="&apos;{_attr(r.font.family)}&apos;, {_attr(r.font.fallback)}">'
                           f"{_esc(r.text)}</tspan>" for r in block.runs[i]) or "&#160;"

        spans = "".join(f'<tspan x="{x:.1f}" dy="{0 if i == 0 else block.leading:.1f}">{content(i, line)}</tspan>'
                        for i, line in enumerate(block.lines))
        ls = f' letter-spacing="{letter_spacing}"' if letter_spacing else ""
        style = ' font-style="italic"' if f.italic else ""
        out.append(f'<text x="{x:.1f}" y="{baseline:.1f}" font-family="{_family(block)}" font-size="{f.size:g}" '
                   f'font-weight="{f.weight}"{style} fill="{_attr(block.color)}" text-anchor="{anchor}"{ls}>{spans}</text>')

    def label(self, out: list[str], label: Label) -> None:
        anchor = "middle" if label.align == "center" else "start"
        for block, x, top in label.place():
            self.text_lines(out, block, x, top + block.baseline_offset(), anchor)

    def image(self, out: list[str], path: Path, x: float, y: float, w: float, h: float) -> None:
        out.append(f'<image x="{x:.1f}" y="{y:.1f}" width="{w:g}" height="{h:g}" '
                   f'href="data:{_mime(path)};base64,{_b64(path)}"/>')

    def icon(self, out: list[str], icon: Icon) -> None:
        self.image(out, icon.path, icon.x, icon.y, icon.width, icon.size)

    def shadow(self, sh: tuple | None) -> str:
        """`` filter="url(#…)"`` for a CSS box-shadow (one drop shadow), defined once per value."""
        if not sh:
            return ""
        if sh not in self._filters:
            fid = f"sh{len(self._filters)}"
            dx, dy, blur, color, alpha = sh
            color = _attr(color)
            self.defs.append(f'<filter id="{fid}" x="-20%" y="-20%" width="140%" height="140%"><feDropShadow '
                             f'dx="{dx:g}" dy="{dy:g}" stdDeviation="{blur / 2:g}" flood-color="{color}" '
                             f'flood-opacity="{alpha:g}"/></filter>')
            self._filters[sh] = fid
        return f' filter="url(#{self._filters[sh]})"'

    def marker(self, color: str, kind: str = "arrow") -> str:
        key, color = _marker_key(color), _attr(color)
        if kind != "arrow" and kind in _MARKERS:
            mid = f"m{kind}-{key}"
            if mid not in self._markers:
                self._markers.add(mid)
                self.defs.append(f'<marker id="{mid}" viewBox="0 0 10 10" refX="5" refY="5" markerWidth="8" '
                                 f'markerHeight="8" orient="auto-start-reverse">{_MARKERS[kind].format(c=color)}</marker>')
            return mid
        mid = "m" + key
        if mid not in self._markers:
            self._markers.add(mid)
            self.defs.append(f'<marker id="{mid}" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" '
                             f'markerHeight="7" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" '
                             f'fill="{color}"/></marker>')
        return mid

    def tip(self, item_id: str) -> str:
        """<title> tooltip with the provenance of the facts shown on an item."""
        ids = self.s.item_facts.get(item_id) or []
        if not ids:
            return ""
        text = "\n\n".join(self.s.meta_tooltips.get(i, i) for i in ids)
        return f"<title>{_esc(text)}</title>"

    @staticmethod
    def _with_tip(el: str, tag: str, tip: str) -> str:
        return el[:-2] + f">{tip}</{tag}>" if tip and el.endswith("/>") else el

    # items --------------------------------------------------------------------
    def _mark(self) -> tuple[int, int, int]:
        return len(self.back), len(self.mid), len(self.front)

    def _wrap(self, item_id: str, mark: tuple[int, int, int], href: str | None = None) -> None:
        """Group what an item drew since ``mark`` per layer as ``<g data-id>`` (CTR-01). The first layer written
        carries the item id; later layers add ``@mid`` or ``@front`` so every ``data-id`` is unique."""
        first = True
        for layer, name, start in ((self.back, "back", mark[0]), (self.mid, "mid", mark[1]),
                                   (self.front, "front", mark[2])):
            if len(layer) > start:
                key = item_id if first else f"{item_id}@{name}"
                first = False
                inner = "".join(layer[start:])
                if href:
                    inner = f'<a href="{_attr(href)}">{inner}</a>'
                layer[start:] = [f'<g data-id="{_attr(key)}">' + inner + "</g>"]

    def shape(self, s: Shape) -> None:
        mark = self._mark()
        self._shape(s)
        self._wrap(s.id, mark, s.href)

    def _shape(self, s: Shape) -> None:
        layer = self.back if s.role in ("zone", "chrome") else (self.front if s.role in ("pill", "swatch") else self.mid)
        stroke = (f' stroke="{_attr(s.stroke)}" stroke-width="{s.stroke_width:g}"' if s.stroke and s.stroke_width
                  else "")
        dash = _dash(s.dashed, s.dash) + (f' stroke-linecap="{s.cap}"' if s.cap and s.stroke else "")
        op = f' opacity="{s.opacity:g}"' if s.opacity < 1 else ""
        op += self.shadow(s.shadow)
        fill = _attr(s.fill or "none")
        fop = f' fill-opacity="{s.fill_opacity:g}"' if s.fill_opacity < 1 and s.fill else ""
        if s.parts:
            for i, part in enumerate(s.parts):
                if part.paint == "solid":
                    paint = f'fill="{_attr(s.stroke) if s.stroke else fill}"'
                elif part.paint == "stroke":
                    paint = f'fill="none" stroke="{_attr(s.stroke)}" stroke-width="{s.stroke_width:g}"'
                else:
                    paint = f'fill="{fill}"{fop}{stroke}'
                el = f'<path d="{_attr(part.d)}" {paint}{dash}{op}/>'
                layer.append(self._with_tip(el, "path", self.tip(s.id)) if i == 0 else el)
        elif s.kind == "diamond":
            cx, cy = s.x + s.w / 2, s.y + s.h / 2
            pts = f"{cx:.1f},{s.y:.1f} {s.x + s.w:.1f},{cy:.1f} {cx:.1f},{s.y + s.h:.1f} {s.x:.1f},{cy:.1f}"
            layer.append(self._with_tip(f'<polygon points="{pts}" fill="{fill}"{fop}{stroke}{dash}{op}/>', "polygon",
                                        self.tip(s.id)))
        else:
            layer.append(self._with_tip(f'<rect x="{s.x:.1f}" y="{s.y:.1f}" width="{s.w:.1f}" height="{s.h:.1f}" '
                                        f'rx="{s.radius:g}" fill="{fill}"{fop}{stroke}{dash}{op}/>', "rect", self.tip(s.id)))
        tl = self.front if s.role != "zone" else self.back
        if s.icon:
            self.icon(self.front, s.icon)
        if s.label:
            self.label(tl, s.label)

    def connector(self, c: Connector) -> None:
        pts = c.points
        if c.route == "curve":
            (x1, y1), (cx, cy), (x2, y2) = pts
            d = f"M{x1:.1f},{y1:.1f} Q{cx:.1f},{cy:.1f} {x2:.1f},{y2:.1f}"
        elif c.route == "poly" and c.corner_radius > 0:
            d = " ".join(f"{k} " + " ".join(f"{x:.1f},{y:.1f}" for x, y in rest) for k, *rest in rounded_segments(pts, c.corner_radius))
        else:
            d = "M" + " L".join(f"{x:.1f},{y:.1f}" for x, y in pts)
        smooth = ""
        if c.route == "poly" and c.corner_radius > 0:  # round joins always; round caps only on solid lines (they would blob a dash pattern)
            smooth = ' stroke-linejoin="round"' + ("" if c.dashed or c.dash else ' stroke-linecap="round"')
        ends = (f' marker-end="url(#{self.marker(c.color, c.marker_end)})"' if c.arrow_end else "") + (
            f' marker-start="url(#{self.marker(c.color, c.marker_start)})"' if c.arrow_start else "")
        op = f' opacity="{c.opacity:g}"' if c.opacity < 1 else ""
        mark = self._mark()
        if c.casing:  # the wider under-stroke of a trunk cable, on the same path
            self.mid.append(f'<path d="{d}" fill="none" stroke="{_attr(c.casing)}" stroke-width="{c.casing_width:g}"'
                            f'{smooth}{op}/>')
        self.mid.append(f'<path d="{d}" fill="none" stroke="{_attr(c.color)}" stroke-width="{c.width:g}"'
                        f'{smooth}{_dash(c.dashed, c.dash)}{op}{ends}/>')
        self._wrap(c.id, mark)
        if c.label:
            self.shape(c.label)

    def table(self, t: TableGrid) -> None:
        mark = self._mark()
        self._table(t)
        self._wrap(t.id, mark)

    def _table(self, t: TableGrid) -> None:
        x0, total = t.x, t.w
        y = t.y
        for r, (rh, row) in enumerate(zip(t.row_heights, t.cells)):
            if r == 0:
                fill = _attr(row[0].fill) if row else "none"
                self.mid.append(f'<rect x="{x0:.1f}" y="{y:.1f}" width="{total:.1f}" height="{rh:.1f}" '
                                f'rx="{t.header_radius:g}" fill="{fill}"/>')
            else:
                self.mid.append(f'<rect x="{x0:.1f}" y="{y:.1f}" width="{total:.1f}" height="{rh:.1f}" '
                                f'fill="{_attr(row[0].fill)}"/>')
                self.mid.append(f'<line x1="{x0:.1f}" y1="{y + rh:.1f}" x2="{x0 + total:.1f}" y2="{y + rh:.1f}" '
                                f'stroke="{_attr(t.border)}" stroke-width="1"/>')
            cx = x0
            for wcol, cell in zip(t.col_widths, row):
                self.cell(cell, cx, y, wcol, rh)
                cx += wcol
            y += rh
        tip = self.tip(t.id)
        if tip:
            self.front.append(f'<rect x="{t.x:.1f}" y="{t.y:.1f}" width="{t.w:.1f}" height="{t.h:.1f}" fill="none" '
                              f'pointer-events="all">{tip}</rect>')

    def cell(self, cell: Cell, x: float, y: float, w: float, h: float) -> None:
        if cell.icon:
            self.image(self.front, cell.icon.path, x + 14, y + (h - cell.icon.size) / 2, cell.icon.size,
                       cell.icon.size)
        b = cell.block
        top = y + (h - b.height) / 2
        self.text_lines(self.front, b, x + cell.pad_left, top + b.baseline_offset(), "start")

    def _draw(self) -> None:
        """Draw every item: fills ``defs``, ``back``, ``mid``, ``front`` and ``chars``."""
        for it in self.s.items:
            if isinstance(it, Shape):
                self.shape(it)
            elif isinstance(it, Connector):
                self.connector(it)
            elif isinstance(it, Text):
                mark = self._mark()
                layer = self.back if it.id.startswith("z") else self.front
                self.text_lines(layer, it.block, it.x, it.y, it.anchor, it.letter_spacing)
                tip = self.tip(it.id)
                if tip:
                    layer[-1] = layer[-1].replace("</text>", f"{tip}</text>", 1)
                self._wrap(it.id, mark, it.href)
            elif isinstance(it, Line):
                mark = self._mark()
                self.front.append(f'<line x1="{it.x1:.1f}" y1="{it.y1:.1f}" x2="{it.x2:.1f}" y2="{it.y2:.1f}" '
                                  f'stroke="{_attr(it.color)}" stroke-width="{it.width:g}"/>')
                self._wrap(it.id, mark)
            elif isinstance(it, Image):
                mark = self._mark()
                self.image(self.front, it.path, it.x, it.y, it.w, it.h)
                self._wrap(it.id, mark)
            elif isinstance(it, TableGrid):
                self.table(it)

    def _draw_rust(self) -> tuple[str, str, str, str, dict[tuple, set[str]]]:
        """The same layers from the Rust core (the scene crosses as JSON)."""
        defs, back, mid, front, chars = _CORE.svg_draw(scene_json.dumps(self.s), COMPENSATED_SUM, scene_json.file_paths(self.s))
        return defs, back, mid, front, {(fam, weight, italic): set(cs) for fam, weight, italic, cs in chars}

    def render(self) -> str:
        if _CORE is not None:
            return self._assemble(*self._draw_rust())
        self._draw()
        return self._assemble(self.defs, self.back, self.mid, self.front, self.chars)

    def _assemble(self, defs: Sequence[str], back: Sequence[str], mid: Sequence[str], front: Sequence[str],
                  chars: dict[tuple, set[str]]) -> str:
        """The document around the drawn layers: font faces, head, metadata and the content hash."""
        s = self.s
        faces = self.faces(chars)
        W, H = s.width, s.height
        vx, vy, vw, vh = s.view or (0, 0, W, H)
        origin = f' x="{vx:g}" y="{vy:g}"' if s.view else ""
        meta = ""
        if s.sources:
            import json as _json
            meta = f'<metadata id="spinagram-sources">{_esc(_json.dumps(s.sources, ensure_ascii=False))}</metadata>'
        head = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vx:g} {vy:g} {vw:g} {vh:g}" width="{vw:g}" height="{vh:g}">'
        rest = (f'<title>{_esc(s.title)}</title>{meta}<defs><style>{"".join(faces)}</style>{"".join(defs)}'
                f'</defs><rect{origin} width="{vw:g}" height="{vh:g}" fill="{_attr(s.background)}"/>'
                + "".join(back) + "".join(mid) + "".join(front) + "</svg>")
        # content hash of the SVG without this element: identical input, identical hash (CI drift checks)
        digest = hashlib.sha256((head + rest).encode("utf-8")).hexdigest()
        return f'{head}<metadata id="spinagram-hash">sha256:{digest}</metadata>{rest}'


    def faces(self, chars: dict[tuple, set[str]]) -> list[str]:
        """The style rules for the fonts with files, by ``self.fonts``; ``chars`` are the characters drawn per face."""
        fonts = [f for f in self.s.fonts() if f.file]
        if self.fonts == "link":
            # one CSS2 URL per family; the ital axis only when an italic face is used (0 = upright, 1 = italic)
            axes: dict[str, set[tuple[int, int]]] = {}
            for f in fonts:
                axes.setdefault(f.family, set()).add((int(f.italic), f.weight))
            out = []
            for fam, used in axes.items():
                spec = (f"ital,wght@{';'.join(f'{i},{w}' for i, w in sorted(used))}" if any(i for i, _ in used)
                        else f"wght@{';'.join(str(w) for w in sorted({w for _, w in used}))}")
                out.append(_esc(f"@import url('https://fonts.googleapis.com/css2?family={quote_plus(fam)}:{spec}"
                                f"&display=swap');"))
            return out
        faces = []
        for f in fonts:
            if self.fonts == "subset":
                data = base64.b64encode(fontsubset.subset(f.file, chars.get((f.family, f.weight, f.italic),
                                                                          ()))).decode()
            else:
                data = _b64(f.file)
            faces.append(f"@font-face{{font-family:'{f.family}';src:url(data:{_mime(f.file)};base64,"
                         f"{data});font-weight:{f.weight};font-style:{'italic' if f.italic else 'normal'}}}")
        return faces


def to_svg(scene: Scene, fonts: str = "subset") -> str:
    """The scene as one self-contained SVG; ``fonts``: subset (default), embed or link."""
    return _Svg(scene, fonts).render()


class SvgBackend:
    name = "svg"

    def __init__(self, fonts: str = "subset"):
        self.fonts = check_fonts(fonts)

    def render(self, scenes: Sequence[Scene], out_dir: Path) -> list[Path]:
        out_dir.mkdir(parents=True, exist_ok=True)
        paths = []
        for sc in scenes:
            p = out_dir / f"{sc.slug}.svg"
            p.write_text(to_svg(sc, self.fonts), encoding="utf-8")
            paths.append(p)
        return paths
