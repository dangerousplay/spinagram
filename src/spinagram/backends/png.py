"""PNG from the SVG backend: resvg in the Rust core (no browser), or headless Chromium (Playwright).

With the Rust core active (the default; ``SPINAGRAM_RUST=0`` turns it off) PNG uses resvg unless ``SPINAGRAM_PNG=chromium``. Without
the core, or with ``SPINAGRAM_PNG=chromium``, it uses Playwright."""
from __future__ import annotations

import base64
import os
import re
import tempfile
from pathlib import Path
from typing import Sequence

from ..rust import core
from ..scene import Scene
from ..text import BUNDLED
from .svg import check_fonts, to_svg

_CORE = core()


# resvg draws every nested SVG <image> through a scratch canvas of the whole page, so the cost grows with
# page pixels x SVG icons; past this many pixel-icons the icons are rasterised at their final size first.
RASTER_ICONS_ABOVE = 4e8
_SVG_IMAGE = re.compile(r'<image ([^>]*?)href="data:image/svg\+xml;base64,([^"]+)"([^>]*)/>')


def _nested_cost(svg: str, width: float, height: float, scale: float) -> float:
    return svg.count('href="data:image/svg+xml;base64,') * width * height * scale * scale


def raster_icons(svg: str, scale: float, font_files: list[str]) -> str:
    """``svg`` with each nested SVG icon replaced by a PNG of it rendered at its drawn size x ``scale`` (one render
    per distinct icon and size)."""
    cache: dict[tuple[str, str, str], str] = {}

    def size(attrs: str, name: str) -> str | None:
        m = re.search(rf'\b{name}="([0-9.]+)"', attrs)
        return m.group(1) if m else None

    def sub(m: re.Match) -> str:
        attrs = m.group(1) + m.group(3)
        w, h = size(attrs, "width"), size(attrs, "height")
        if w is None or h is None:
            return m.group(0)
        key = (m.group(2), w, h)
        if key not in cache:
            # the icon drawn by the same <image> on a page of its own size: aspect ratio rules stay resvg's
            page = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><image width="{w}" height="{h}" '
                    f'href="data:image/svg+xml;base64,{m.group(2)}"/></svg>')
            try:
                png = _CORE.render_png(page, float(w), float(h), scale, font_files)
            except Exception:  # noqa: BLE001 - an icon resvg cannot parse stays vector
                return m.group(0)
            cache[key] = base64.b64encode(png).decode("ascii")
        return f'<image {m.group(1)}href="data:image/png;base64,{cache[key]}"{m.group(3)}/>'

    return _SVG_IMAGE.sub(sub, svg)


class PngBackend:
    name = "png"

    def __init__(self, scale: float = 2.0, fonts: str = "subset"):
        self.scale = scale
        self.fonts = check_fonts(fonts)  # the SVG it renders embeds fonts the same way (FNT-07)

    def render(self, scenes: Sequence[Scene], out_dir: Path) -> list[Path]:
        if _CORE is not None and os.environ.get("SPINAGRAM_PNG", "").lower() != "chromium":
            return self._render_resvg(scenes, out_dir)
        return self._render_chromium(scenes, out_dir)

    def _render_resvg(self, scenes: Sequence[Scene], out_dir: Path) -> list[Path]:
        out_dir.mkdir(parents=True, exist_ok=True)
        bundled = [str(p) for _, p in BUNDLED if p.exists()]
        paths = []
        for sc in scenes:
            files = list(dict.fromkeys([str(f.file) for f in sc.fonts() if f.file] + bundled))
            # resvg reads the font files itself and ignores the SVG's @font-face data; the SVG is still the one of
            # this font mode (FNT-07)
            svg = to_svg(sc, fonts=self.fonts)
            if sc.view is None and _nested_cost(svg, sc.width, sc.height, self.scale) > RASTER_ICONS_ABOVE:
                svg = raster_icons(svg, self.scale, files)
            png = _CORE.render_png(svg, sc.width, sc.height, self.scale, files)
            dst = out_dir / f"{sc.slug}.png"
            dst.write_bytes(png)
            paths.append(dst)
        return paths

    def _render_chromium(self, scenes: Sequence[Scene], out_dir: Path) -> list[Path]:
        try:
            from playwright.sync_api import sync_playwright
        except ImportError as exc:  # pragma: no cover
            raise RuntimeError("PNG needs the 'png' extra: uv add 'spinagram[png]' && "
                               "uv run playwright install chromium") from exc
        out_dir.mkdir(parents=True, exist_ok=True)
        paths = []
        with tempfile.TemporaryDirectory() as tmp, sync_playwright() as pw:
            browser = pw.chromium.launch()
            for sc in scenes:
                src = Path(tmp) / f"{sc.slug}.svg"
                src.write_text(to_svg(sc, fonts=self.fonts), encoding="utf-8")
                page = browser.new_page(viewport={"width": int(sc.width), "height": int(sc.height)},
                                        device_scale_factor=self.scale)
                page.goto(src.as_uri())
                page.evaluate("document.fonts.ready")
                dst = out_dir / f"{sc.slug}.png"
                page.screenshot(path=str(dst), clip={"x": 0, "y": 0, "width": sc.width, "height": sc.height})
                page.close()
                paths.append(dst)
            browser.close()
        return paths
