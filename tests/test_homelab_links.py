"""Links (href) on nodes and labels: SVG <a>, PPTX hyperlinks, Figma hyperlink, Excalidraw link (HLB-31)."""
from __future__ import annotations

import json
import re
from unittest import mock

import pytest

from spinagram import Diagram
from spinagram.api import scenes
from spinagram.backends import svg
from spinagram.backends.excalidraw import to_excalidraw
from spinagram.backends.svg import to_svg
from spinagram.scene import Shape, Text
from spinagram.yaml_io import from_dict

URL = "https://app.example.com/a?x=1&y=2"


def _diagram() -> Diagram:
    d = Diagram("lk", "Links")
    d.add("box", "Docs", id="docs", x=100, y=200, w=300, h=120, href=URL)
    d.add("box", "Plain", id="plain", x=500, y=200, w=300, h=120)
    d.label("app.example.com", x=100, y=400, id="host", href="mailto:me@example.com")
    d.pill("Go", x=900, y=250, id="go", href="/relative/page.html")
    return d


def test_href_reaches_shape_and_text():
    sc = scenes([_diagram()])[0]
    by = {i.id: i for i in sc.items if isinstance(i, (Shape, Text))}
    assert by["docs"].href == URL and by["host"].href == "mailto:me@example.com"
    assert by["go"].href == "/relative/page.html"
    assert by["plain"].href is None


def test_yaml_href():
    d = from_dict({"id": "y", "title": "Y", "nodes": [{"id": "a", "x": 100, "y": 200, "w": 200, "h": 100,
                                                      "title": "A", "href": "https://x.org"}]})
    sc = scenes([d])[0]
    assert [i.href for i in sc.items if isinstance(i, Shape) and i.id == "a"] == ["https://x.org"]


@pytest.mark.parametrize("bad", ["javascript:alert(1)", "data:text/html,x", "JavaScript:alert(1)", "vbscript:x", ""])
def test_unsafe_hrefs_are_rejected(bad):
    d = Diagram("b", "Bad")
    with pytest.raises(ValueError, match="href"):
        d.add("box", "A", id="a", x=0, y=0, w=100, h=50, href=bad)


def test_yaml_rejects_javascript():
    with pytest.raises(ValueError, match="href"):
        from_dict({"id": "y", "title": "Y", "nodes": [{"id": "a", "x": 0, "y": 0, "w": 9, "h": 9, "href": "javascript:1"}]})


def _check_svg(out: str) -> None:
    assert out.count("<a ") == out.count("</a>") >= 3  # a node draws on two layers: one anchor each
    assert 'href="https://app.example.com/a?x=1&amp;y=2"' in out  # escaped
    assert 'href="mailto:me@example.com"' in out and 'href="/relative/page.html"' in out
    m = re.search(r'<g data-id="docs">(.*?)</g>', out, re.S)
    assert m and m.group(1).startswith("<a ")
    assert re.search(r'<g data-id="plain"><rect', out)  # no link around an ordinary node


def test_svg_python_wraps_in_anchors():
    sc = scenes([_diagram()])[0]
    with mock.patch.object(svg, "_CORE", None):
        _check_svg(to_svg(sc))


def test_svg_rust_wraps_in_anchors():
    core = pytest.importorskip("spinagram._core")
    sc = scenes([_diagram()])[0]
    with mock.patch.object(svg, "_CORE", core):
        _check_svg(to_svg(sc))


def test_no_href_no_anchor():
    d = Diagram("n", "None")
    d.add("box", "A", id="a", x=100, y=200, w=300, h=120)
    assert "<a " not in to_svg(scenes([d])[0])


def test_pptx_hyperlinks(tmp_path):
    pptx = pytest.importorskip("pptx")
    from spinagram import render
    render([_diagram()], tmp_path, formats=["pptx"])
    slide = pptx.Presentation(str(tmp_path / "diagrams.pptx")).slides[0]
    by = {sh.name: sh for sh in slide.shapes}
    assert by["docs"].click_action.hyperlink.address == URL
    assert by["plain"].click_action.hyperlink.address is None
    assert by["host"].click_action.hyperlink.address == "mailto:me@example.com"
    assert by["host"].text_frame.paragraphs[0].runs[0].hyperlink.address == "mailto:me@example.com"


def test_figma_hyperlink(tmp_path):
    from spinagram.backends.figma import FigmaBackend
    js = "\n".join(p.read_text() for p in FigmaBackend().render(scenes([_diagram()]), tmp_path) if p.suffix == ".js")
    assert js.count('"hyperlink":') >= 3 and URL in js
    host = re.search(r'await text\("host".*', js).group(0)
    assert '"hyperlink":"mailto:me@example.com"' in host


def test_excalidraw_link():
    raw = to_excalidraw(scenes([_diagram()])[0])
    doc = json.loads(raw) if isinstance(raw, str) else raw
    links = {e["id"]: e["link"] for e in doc["elements"] if e.get("link")}
    assert any(k.startswith("docs") and v == URL for k, v in links.items())
    assert any(k.startswith("host") and v == "mailto:me@example.com" for k, v in links.items())
    assert not any(k.startswith("plain") for k in links)
