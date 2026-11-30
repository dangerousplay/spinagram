"""Edge casing: the trunk cable look (HLB-05, HLB-23)."""
from __future__ import annotations

import json
import re
from unittest import mock

import pytest

from spinagram import Diagram, scene_json
from spinagram.api import scenes
from spinagram.backends import svg
from spinagram.backends.excalidraw import to_excalidraw
from spinagram.backends.svg import to_svg
from spinagram.backends.pptx import _e
from spinagram.scene import Connector
from spinagram.yaml_io import from_dict


def _diagram(**edge) -> Diagram:
    d = Diagram("cs", "Casing", edge_route="straight")
    a = d.add("box", "A", id="a", x=100, y=200, w=200, h=100)
    b = d.add("box", "B", id="b", x=700, y=200, w=200, h=100)
    d.edge(a, b, via=[(500, 250)], width=3, color="#445566", **edge)
    d.edge(a.bottom, b.bottom, via=[(200, 420), (800, 420)], width=3, color="#778899")
    return d


def _conn(d: Diagram, theme=None) -> list[Connector]:
    return [c for c in scenes([d], theme)[0].items if isinstance(c, Connector)]


def test_python_and_yaml_casing_reach_the_connector():
    c = _conn(_diagram(casing="#112233", casing_width=9))[0]
    assert (c.casing, c.casing_width) == ("#112233", 9)
    y = from_dict({"id": "y", "title": "Y", "nodes": [{"id": "a", "x": 100, "y": 200, "w": 200, "h": 100},
                                                      {"id": "b", "x": 700, "y": 200, "w": 200, "h": 100}],
                   "edges": [{"from": "a", "to": "b", "casing": "#112233", "casing_width": 9, "via": [[500, 250]]}]})
    assert _conn(y)[0].casing == "#112233"


def test_default_casing_width_is_edge_width_plus_four():
    c = _conn(_diagram(casing="#112233"))[0]
    assert c.casing_width == 7


def test_css_casing_colour_and_width():
    d = _diagram()
    d.edges[0].css = "casing: #abcdef 11"
    c = _conn(d)[0]
    assert (c.casing, c.casing_width) == ("#ABCDEF", 11)
    d.edges[0].css = "casing: #abcdef"
    assert _conn(d)[0].casing_width == 7


def test_scene_json_only_when_set():
    sc = scenes([_diagram(casing="#112233", casing_width=9)])[0]
    cs = [i for i in json.loads(scene_json.dumps(sc) if hasattr(scene_json, "dumps") else json.dumps(scene_json.to_dict(sc)))["items"]
          if i["type"] == "connector"]
    assert cs[0]["casing"] == "#112233" and cs[0]["casing_width"] == 9
    assert "casing" not in cs[1] and "casing_width" not in cs[1]


def _paths(out: str) -> list[str]:
    return re.findall(r"<path [^>]*/>", out)


def _check_svg(out: str) -> None:
    under, over = [p for p in _paths(out) if 'fill="none"' in p][:2]
    d = lambda p: re.search(r' d="([^"]+)"', p).group(1)  # noqa: E731
    assert d(under) == d(over)
    assert 'stroke="#112233"' in under and 'stroke-width="9"' in under and "marker" not in under
    assert 'stroke="#445566"' in over and 'stroke-width="3"' in over
    assert out.count('stroke="#112233"') == 1  # the second edge has no casing


def test_svg_python_draws_casing_before_the_cable():
    sc = scenes([_diagram(casing="#112233", casing_width=9)])[0]
    with mock.patch.object(svg, "_CORE", None):
        _check_svg(to_svg(sc))


def test_svg_rust_draws_casing_before_the_cable():
    core = pytest.importorskip("spinagram._core")
    sc = scenes([_diagram(casing="#112233", casing_width=9)])[0]
    with mock.patch.object(svg, "_CORE", core):
        _check_svg(to_svg(sc))


def test_svg_python_and_rust_agree():
    core = pytest.importorskip("spinagram._core")
    sc = scenes([_diagram(casing="#112233", casing_width=9)])[0]
    with mock.patch.object(svg, "_CORE", None):
        a = to_svg(sc)
    with mock.patch.object(svg, "_CORE", core):
        b = to_svg(sc)
    assert _paths(a) == _paths(b)


def test_pptx_draws_two_connectors(tmp_path):
    pptx = pytest.importorskip("pptx")
    from spinagram import render
    render([_diagram(casing="#112233", casing_width=9)], tmp_path, formats=["pptx"])
    slide = pptx.Presentation(str(tmp_path / "diagrams.pptx")).slides[0]
    names = [sh.name for sh in slide.shapes]
    assert any("casing" in n for n in names)
    xml = [sh._element.xml for sh in slide.shapes if "casing" in sh.name][0]
    assert "112233" in xml and f'w="{_e(9)}"' in xml


def test_figma_draws_casing_first(tmp_path):
    from spinagram.backends.figma import FigmaBackend
    sc = scenes([_diagram(casing="#112233", casing_width=9)])[0]
    js = "\n".join(p.read_text() for p in FigmaBackend().render([sc], tmp_path) if p.suffix == ".js")
    names = re.findall(r'await vec\("(e\d+(?:-casing)?)"', js)
    assert names[:2] == ["e0-casing", "e0"]
    assert '"stroke":"#112233"' in js and '"sw":9' in js


def test_excalidraw_draws_two_arrows():
    sc = scenes([_diagram(casing="#112233", casing_width=9)])[0]
    raw = to_excalidraw(sc)
    doc = json.loads(raw) if isinstance(raw, str) else raw
    lines = [e for e in doc["elements"] if e["id"].startswith("e0")]
    assert [e["strokeColor"] for e in lines] == ["#112233", "#445566"]
    assert lines[0]["strokeWidth"] == 9 and lines[0].get("endArrowhead") is None
