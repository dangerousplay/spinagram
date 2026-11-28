"""QD3: orthogonal edges are PowerPoint elbow connectors with glue and a consistent adjustment, so they stay orthogonal when a shape moves."""
from __future__ import annotations


import pytest

from spinagram import Diagram, Theme, build_scene

pptx = pytest.importorskip("pptx")
from pptx.oxml.ns import qn  # noqa: E402

from spinagram.backends.pptx_connectors import elbow, rotated_polyline  # noqa: E402


def _cases():
    # every orientation of an L and of a Z (and an overshooting U), as the router would emit them
    ls = [[(0, 0), (100, 0), (100, 80)], [(0, 0), (0, 80), (100, 80)], [(100, 80), (100, 0), (0, 0)], [(100, 80), (0, 80), (0, 0)],
          [(0, 80), (100, 80), (100, 0)], [(0, 80), (0, 0), (100, 0)], [(100, 0), (0, 0), (0, 80)], [(100, 0), (100, 80), (0, 80)]]
    zs = [[(0, 0), (40, 0), (40, 80), (100, 80)], [(0, 0), (0, 30), (100, 30), (100, 80)], [(100, 80), (60, 80), (60, 0), (0, 0)],
          [(100, 80), (100, 50), (0, 50), (0, 0)], [(0, 80), (70, 80), (70, 0), (100, 0)], [(100, 0), (100, 60), (0, 60), (0, 80)],
          [(0, 0), (150, 0), (150, 80), (100, 80)], [(0, 0), (-30, 0), (-30, 80), (100, 80)]]
    return ls + zs


@pytest.mark.parametrize("pts", _cases())
def test_every_orthogonal_route_round_trips_through_the_preset_geometry(pts):
    el = elbow(pts)
    assert el is not None, pts
    back = rotated_polyline(el)
    assert len(back) == len(pts)
    for (x, y), (px, py) in zip(back, pts):
        assert (x, y) == pytest.approx((px, py), abs=0.8)
    assert el.prst == ("bentConnector2" if len(pts) == 3 else "bentConnector3")


def test_more_than_two_bends_and_degenerate_boxes_fall_back():
    assert elbow([(0, 0), (10, 0), (10, 10), (20, 10), (20, 20)]) is None
    assert elbow([(0, 0), (30, 0), (30, 50), (0, 50)]) is None  # a U whose ends are vertically aligned: zero width, no adj


def test_slide_flow_exports_elbows_with_glue(tmp_path):
    from spinagram import rust, slides
    from spinagram.backends.slides_pptx import export_pptx
    from pathlib import Path

    if rust.core() is None:
        pytest.skip("needs the Rust core")
    ir = slides.build_ir(Path(__file__).resolve().parent.parent / "slide-decks" / "basic")
    prs = pptx.Presentation(export_pptx(ir, tmp_path / "d.pptx"))
    slide = prs.slides[6]
    group = next(s for s in slide.shapes if s.shape_type == 6)
    xml = group._element.xml  # noqa: SLF001
    prsts = [g.get("prst") for g in group._element.iter(qn("a:prstGeom"))]  # noqa: SLF001
    assert prsts.count("bentConnector3") >= 3, prsts  # aligned ortho edges are flat elbows: they stay orthogonal when a shape moves
    assert xml.count("stCxn") >= 3 and xml.count("endCxn") >= 3


def test_a_staggered_edge_is_an_elbow_with_matching_glue(tmp_path):
    from spinagram import api

    d = Diagram("E", "Elbow", edge_route="ortho")
    a = d.box("A", x=100, y=100, w=200, h=100, id="a")
    b = d.box("B", x=600, y=420, w=200, h=100, id="b")
    d.edge(a.right, b.top) if hasattr(a, "right") else d.edge("a.right -> b.top")
    out = api.render([d], tmp_path, formats=("pptx",))
    prs = pptx.Presentation(str(next(p for p in out if str(p).endswith(".pptx"))))
    cx = [e for e in prs.slides[0].shapes._spTree.iter(qn("p:cxnSp")) if e.find(f".//{qn('p:cNvPr')}").get("name") == "e0"]  # noqa: SLF001
    assert len(cx) == 1
    prst = cx[0].find(f".//{qn('a:prstGeom')}").get("prst")
    assert prst == "bentConnector2"
    st, en = cx[0].find(f".//{qn('a:stCxn')}"), cx[0].find(f".//{qn('a:endCxn')}")
    assert st is not None and en is not None and st.get("idx") == "3" and en.get("idx") == "0"


def test_aligned_ends_become_a_flat_elbow_in_every_direction():
    for pts in ([(0, 0), (100, 0)], [(100, 0), (0, 0)], [(0, 0), (0, 100)], [(0, 100), (0, 0)]):
        el = elbow(pts)
        assert el is not None and el.prst == "bentConnector3" and el.ext[1] == 0, pts
        back = rotated_polyline(el)
        assert back[0] == pytest.approx(pts[0], abs=0.8) and back[-1] == pytest.approx(pts[-1], abs=0.8)
