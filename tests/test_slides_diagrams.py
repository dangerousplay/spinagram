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
    assert "preserveAspectRatio=\"xMidYMid meet\"" in svg and ">Commit<" in svg
    # V-08: the slide owns title and source: no bar, diagram title, id kicker or footer rule inside the diagram
    import re as _re
    assert not _re.search(r"<text[^>]*>(Release flow|release-flow)<", svg) and "chrome-" not in svg
    node = next(n for n in _flow(ir)["nodes"] if n["kind"]["type"] == "diagram")
    assert node["rect"]["w"] == 1680 and node["rect"]["h"] > 400, "the diagram fills the space left in the frame"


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
    # fitted into the element box with the scene's cropped view: one side touches the box, the other stays inside, centred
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


def test_svg_and_pptx_use_the_same_fit_and_the_diagram_fills_its_box(tmp_path):
    """V-09: one fit rule (aspect, centred) for both outputs, on the content box, not the 1920x1080 canvas."""
    import re
    ir = slides.build_ir(EXAMPLE)
    node = next(n for n in _flow(ir)["nodes"] if n["kind"]["type"] == "diagram")
    scene = ir["_scenes"][node["id"]]
    vx, vy, vw, vh = scene.view
    assert vw < scene.width and vh < scene.height, "cropped to the content"
    r = node["rect"]
    k = min(r["w"] / vw, r["h"] / vh)
    assert k > 0.9, "the content fills the box width instead of a third of it"
    svg = slides.render_svg(ir, "flow")
    m = re.search(r'<svg x="([\d.]+)" y="([\d.]+)" width="([\d.]+)" height="([\d.]+)" viewBox="([-\d. ]+)"', svg)
    assert [float(v) for v in m.group(5).split()] == pytest.approx([vx, vy, vw, vh], abs=0.01)
    prs = pptx.Presentation(export_pptx(ir, tmp_path / "d.pptx"))
    g = next(s for s in prs.slides[6].shapes if s.shape_type == 6)
    w, h = g.width / 6350, g.height / 6350
    assert w == pytest.approx(vw * k, abs=1.5) and h == pytest.approx(vh * k, abs=1.5)
    # the rendered SVG viewBox aspect equals the PPTX group aspect: same scale in both outputs
    assert (w / h) == pytest.approx(vw / vh, rel=0.01)


def test_a_label_that_cannot_clear_its_arrow_is_a_finding(tmp_path):
    """SLD-40: `deck check` reports a diagram label colliding with an edge or box."""
    d = tmp_path / "deck"
    (d / "specs").mkdir(parents=True)
    (d / "deck.tsx").write_text('import { defineDeck } from "@spinagram/slides";\nimport A from "./a";\nexport default defineDeck({ slides: [{ id: "a", component: A }] });')
    (d / "a.tsx").write_text('import { Frame, Title, Diagram } from "@spinagram/slides";\nexport default () => <Frame><Title>T</Title><Diagram src="specs/f.yaml" /></Frame>;')
    (d / "specs" / "f.yaml").write_text("""id: f
title: F
nodes:
  - {id: a, at: [80, 200, 340, 140], title: A}
  - {id: b, at: [460, 200, 340, 140], title: B}
edges:
  - "a -> b: a long label"
""")
    ir = slides.build_ir(d)
    found = [f for f in ir["findings"] if f["rule"] == "diagram-label-collision"]
    assert found and found[0]["severity"] == "error" and "label" in found[0]["message"], ir["findings"]


def test_slide_diagrams_get_more_padding_smooth_ortho_edges_and_room_under_the_text():
    """QD1/QD2/QD4: embedded diagrams use ortho routes with rounded bends and nodes with a 32 px inner padding."""
    from spinagram.scene import Connector, Shape

    ir = slides.build_ir(EXAMPLE)
    scene = next(iter(ir["_scenes"].values()))
    nodes = [s for s in scene.items if isinstance(s, Shape) and s.role == "node" and s.label]
    assert nodes and all(s.label.box[0] - s.x >= 32 - 0.5 for s in nodes), [(s.id, s.label.box[0] - s.x) for s in nodes]
    edges = [c for c in scene.items if isinstance(c, Connector)]
    assert edges and all(c.corner_radius == 14 for c in edges)
    assert any(c.route == "poly" and len(c.points) >= 3 for c in edges), "the fan-out and the return edge have bends"
    assert not any(c.route == "straight" and abs(c.points[0][0] - c.points[-1][0]) > 1 and abs(c.points[0][1] - c.points[-1][1]) > 1 for c in edges), "no diagonal edge"
    node = next(n for n in _flow(ir)["nodes"] if n["kind"]["type"] == "diagram")
    title = next(n for n in _flow(ir)["nodes"] if n["text"] and n["text"][0]["text"].startswith("Two approvers"))
    assert node["rect"]["y"] - (title["rect"]["y"] + title["rect"]["h"]) >= 32 + 24 - 1, "frame gap plus the diagram margin"
