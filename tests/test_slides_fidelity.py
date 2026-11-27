"""Q7: dashed borders and shadow spread reach PowerPoint natively; font-missing and inset shadows are findings."""
from __future__ import annotations

import pytest

from spinagram import rust, slides

pytest.importorskip("pptx")
from pptx import Presentation  # noqa: E402

from spinagram.backends.slides_pptx import SlideExportError, export_pptx  # noqa: E402

pytestmark = pytest.mark.skipif(rust.core() is None, reason="slides need the Rust core")

DECK = 'import { defineDeck } from "@spinagram/slides";\nimport "./x.css";\nimport A from "./a";\nexport default defineDeck({ slides: [{ id: "a", component: A }] });\n'


def _deck(tmp_path, css, body):
    (tmp_path / "deck.tsx").write_text(DECK)
    (tmp_path / "x.css").write_text("html,body{width:1920px;height:1080px;font-family:'Noto Sans'} *{margin:0} " + css)
    (tmp_path / "a.tsx").write_text(f'export default () => <div id="r" className="c">{body}</div>;')
    return slides.build_ir(tmp_path)


def _xml(ir, tmp_path):
    prs = Presentation(str(export_pptx(ir, tmp_path / "o.pptx")))
    return "".join(sh._element.xml for sh in prs.slides[0].shapes)  # noqa: SLF001


def test_dashed_and_dotted_borders_use_native_preset_dashes(tmp_path):
    ir = _deck(tmp_path, ".c{width:300px;height:100px;border:4px dashed #123456;border-radius:12px}", "x")
    assert 'prstDash val="dash"' in _xml(ir, tmp_path)
    d2 = tmp_path / "dot"
    d2.mkdir()
    ir = _deck(d2, ".c{width:300px;height:100px;border:4px dotted #123456}", "x")
    assert 'prstDash val="sysDot"' in _xml(ir, d2)


def test_shadow_spread_becomes_the_shadow_scale(tmp_path):
    ir = _deck(tmp_path, ".c{width:300px;height:100px;background:#fff;box-shadow:0 4px 8px 6px rgba(0,0,0,0.3)}", "x")
    xml = _xml(ir, tmp_path)
    assert "<a:outerShdw" in xml and 'sx="104000"' in xml and 'sy="112000"' in xml, xml[xml.find("<a:outerShdw"):][:200]


def test_inset_shadows_and_missing_fonts_are_findings(tmp_path):
    ir = _deck(tmp_path, ".c{width:300px;height:100px;background:#fff;box-shadow:inset 0 2px 4px #000;font-family:'Inter','Noto Sans'}", "x")
    rules = {f["rule"] for f in ir["findings"]}
    assert {"unsupported-css", "font-missing"} <= rules, ir["findings"]
    with pytest.raises(SlideExportError):
        export_pptx(ir, tmp_path / "bad.pptx")
