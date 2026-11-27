"""M4 P4: `<Icon name="pack:name">` resolves through the shared icon resolver and exports as a picture (SVG + PNG fallback)."""
from __future__ import annotations

import pytest

from spinagram import icons, rust, slides
from spinagram.backends.slides_pptx import export_pptx

pytestmark = pytest.mark.skipif(rust.core() is None, reason="slides need the Rust core")
pptx = pytest.importorskip("pptx")

CALLS: list = []
LIGHT = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" fill="#3b6fd4"/></svg>'
DARK = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" fill="#a9c2f2"/></svg>'


@pytest.fixture
def deck(tmp_path, monkeypatch):
    (tmp_path / "light.svg").write_text(LIGHT)
    (tmp_path / "dark.svg").write_text(DARK)
    CALLS.clear()
    calls = CALLS

    def fake(ref, tone="light", **_):
        calls.append((ref, tone))
        if ref == "demo:dot":
            return tmp_path / ("dark.svg" if tone == "dark" else "light.svg")
        return None

    monkeypatch.setattr(icons, "resolve", fake)
    d = tmp_path / "deck"
    d.mkdir()
    (d / "deck.tsx").write_text('import { defineDeck } from "@spinagram/slides";\nimport A from "./a";\nexport default defineDeck({ slides: [{ id: "i", component: A }] });\n')
    (d / "a.tsx").write_text('import { Frame, Icon } from "@spinagram/slides";\nexport default () => <Frame><Icon name="demo:dot" size={96} /><Icon name="demo:dot" size={96} tone="dark" /></Frame>;\n')
    return d


def test_icons_go_through_the_shared_resolver_with_tones_and_nest_in_the_svg(deck):
    ir = slides.build_ir(deck)
    assert ir["findings"] == []
    assert CALLS == [("demo:dot", "light"), ("demo:dot", "dark")]
    svg = slides.render_svg(ir, "i")
    assert svg.count("<svg ") == 3 and 'viewBox="0 0 24 24"' in svg and "#3b6fd4" in svg and "#a9c2f2" in svg


def test_dark_mode_picks_the_dark_tone_for_auto_icons(deck):
    ir = slides.build_ir(deck, mode="dark")
    assert CALLS[0] == ("demo:dot", "dark")
    assert ir["findings"] == []


def test_pptx_gets_pictures_with_svg_and_png_fallback_at_the_node_boxes(deck, tmp_path):
    ir = slides.build_ir(deck)
    prs = pptx.Presentation(export_pptx(ir, tmp_path / "i.pptx"))
    pics = [s for s in prs.slides[0].shapes if s.shape_type == 13]
    assert len(pics) == 2
    node = next(n for n in ir["slides"][0]["nodes"] if n["kind"]["type"] == "icon")
    assert abs(pics[0].left - node["rect"]["x"] * 6350) <= 2 * 6350 and abs(pics[0].width - 96 * 6350) <= 2 * 6350
    assert "svgBlip" in pics[0]._element.xml  # noqa: SLF001


def test_an_unknown_icon_is_a_finding(deck):
    (deck / "a.tsx").write_text('import { Frame, Icon } from "@spinagram/slides";\nexport default () => <Frame><Icon name="demo:missing" /><Icon name="nocolon" /></Frame>;\n')
    ir = slides.build_ir(deck)
    msgs = [f["message"] for f in ir["findings"] if f["rule"] == "icon-error"]
    assert len(msgs) == 2 and "demo:missing" in msgs[0]
