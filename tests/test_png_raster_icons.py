"""Big PNGs rasterise nested SVG icons first (resvg draws each nested SVG through a page-sized canvas)."""
from __future__ import annotations

import base64

import pytest

from spinagram.backends import png
from spinagram.rust import core

pytestmark = pytest.mark.skipif(core() is None, reason="needs the Rust core (resvg)")

ICON = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#ff0000"/></svg>'


def _page(n: int, w: float = 40, h: float = 20) -> str:
    data = base64.b64encode(ICON.encode()).decode()
    imgs = "".join(f'<image x="{10 + i * 50}" y="10" width="{w}" height="{h}" href="data:image/svg+xml;base64,{data}"/>'
                   for i in range(n))
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="400" height="100">{imgs}</svg>'


def test_icons_become_pngs_at_their_drawn_size():
    out = png.raster_icons(_page(3), 2.0, [])
    assert "image/svg+xml" not in out and out.count('href="data:image/png;base64,') == 3
    data = out.split('href="data:image/png;base64,', 1)[1].split('"', 1)[0]
    raw = base64.b64decode(data)
    assert raw[:8] == b"\x89PNG\r\n\x1a\n"
    w, h = int.from_bytes(raw[16:20], "big"), int.from_bytes(raw[20:24], "big")
    assert (w, h) == (80, 40)  # drawn size x scale
    assert 'x="10" y="10" width="40" height="20"' in out  # placement unchanged


def test_the_rendered_page_is_the_same():
    from io import BytesIO

    from PIL import Image, ImageChops

    svg = _page(4)
    a = Image.open(BytesIO(core().render_png(svg, 400, 100, 2.0, []))).convert("RGBA")
    b = Image.open(BytesIO(core().render_png(png.raster_icons(svg, 2.0, []), 400, 100, 2.0, []))).convert("RGBA")
    diff = ImageChops.difference(a, b).getbbox()
    assert diff is None or max(ImageChops.difference(a, b).getextrema()[0]) <= 2


def test_cost_threshold():
    svg = _page(2)
    assert png._nested_cost(svg, 400, 100, 2.0) == 2 * 400 * 100 * 4
    assert png._nested_cost(_page(77), 2400, 2490, 2.0) > png.RASTER_ICONS_ABOVE  # a full homelab diagram
    assert png._nested_cost(_page(10), 1920, 1080, 2.0) < png.RASTER_ICONS_ABOVE  # a usual diagram: untouched


def test_a_broken_icon_draws_nothing_either_way():
    bad = base64.b64encode(b"<not svg").decode()
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><image width="4" height="4" '
           f'href="data:image/svg+xml;base64,{bad}"/></svg>')
    assert core().render_png(png.raster_icons(svg, 2.0, []), 8, 8, 2.0, []) == core().render_png(svg, 8, 8, 2.0, [])
