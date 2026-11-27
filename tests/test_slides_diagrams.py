"""M4 P1: `<Diagram src>` goes through the shared diagram pipeline (SVG nested in the preview, native shapes and bound
connectors in PowerPoint, a dark variant when the deck is dark)."""
from __future__ import annotations

from pathlib import Path

import pytest

from spinagram import rust, slides

pytestmark = pytest.mark.skipif(rust.core() is None, reason="slides need the Rust core")
pptx = pytest.importorskip("pptx")
from pptx.oxml.ns import qn  # noqa: E402

from spinagram.backends.slides_pptx import export_pptx  # noqa: E402

EXAMPLE = Path(__file__).resolve().parent.parent / "slide-decks" / "basic"


def _flow(ir):
    return next(s for s in ir["slides"] if s["id"] == "flow")


def test_preview_nests_the_diagram_svg_in_its_box_with_the_theme_fonts():
    ir = slides.build_ir(EXAMPLE)
    assert ir["findings"] == []
    svg = slides.render_svg(ir, "flow")
    assert svg.count("<svg ") == 2, "outer slide svg + nested diagram svg"
    assert "preserveAspectRatio=\"xMidYMid meet\"" in svg and "Release flow" in svg and ">Commit<" in svg
    node = next(n for n in _flow(ir)["nodes"] if n["kind"]["type"] == "diagram")
    assert node["rect"]["w"] == 1280 and 600 < node["rect"]["h"] <= 720


def test_pptx_has_the_diagrams_native_shapes_and_bound_connectors_in_one_scaled_group(tmp_path):
    ir = slides.build_ir(EXAMPLE)
    prs = pptx.Presentation(export_pptx(ir, tmp_path / "d.pptx"))
    slide = prs.slides[6]
    groups = [s for s in slide.shapes if s.shape_type == 6]
    assert len(groups) == 1
    g = groups[0]
    names = [s.name for s in g.shapes]
    assert len(names) >= 8, names
    texts = " ".join(s.text_frame.text for s in g.shapes if s.has_text_frame)
    assert "Commit" in texts and "Review" in texts
    xml = g._element.xml  # noqa: SLF001
    assert xml.count("stCxn") >= 3 and xml.count("endCxn") >= 3, "connectors are bound to the node shapes"
    node = next(n for n in _flow(ir)["nodes"] if n["kind"]["type"] == "diagram")
    # fitted into the 1280x720 box with the scene's aspect: one side touches the box, the other stays inside, centred
    r = node["rect"]
    w, h = g.width / 6350, g.height / 6350
    assert w <= r["w"] + 2 and h <= r["h"] + 2 and (abs(w - r["w"]) <= 2 or abs(h - r["h"]) <= 2)
    assert abs(g.left / 6350 + w / 2 - (r["x"] + r["w"] / 2)) <= 2 and abs(g.top / 6350 + h / 2 - (r["y"] + r["h"] / 2)) <= 2
    pics = [s for s in slide.shapes if s.shape_type == 13]
    assert pics == [], "no pictures"


def test_dark_mode_renders_the_diagram_with_the_dark_theme_variant():
    light = slides.render_svg(slides.build_ir(EXAMPLE, mode="light"), "flow")
    dark = slides.render_svg(slides.build_ir(EXAMPLE, tokens=slides.MODES["dark"], mode="dark"), "flow")
    assert "#10151B" in dark.upper() and "#10151B" not in light.upper()
    assert dark != light


def test_a_missing_or_unknown_diagram_is_a_finding_naming_slide_and_source(tmp_path):
    (tmp_path / "deck.tsx").write_text('import { defineDeck } from "@spinagram/slides";\nimport A from "./a";\nexport default defineDeck({ slides: [{ id: "x", component: A }] });\n')
    (tmp_path / "a.tsx").write_text('import { Frame, Diagram } from "@spinagram/slides";\nexport default () => <Frame><Diagram src="specs/nope.yaml" width={400} height={300} /><Diagram src="../escape.yaml" width={400} height={300} /></Frame>;\n')
    ir = slides.build_ir(tmp_path)
    msgs = [f["message"] for f in ir["findings"] if f["rule"] == "diagram-error"]
    assert len(msgs) == 2 and "not found" in msgs[0] and "leaves the deck folder" in msgs[1]
    assert slides.errors(ir)
