"""Mono font role and the contained-label qa rules (HLB-06, HLB-08, HLB-16)."""
from __future__ import annotations

import string

import pytest
import yaml
from test_engine_glyphs import make_font  # tests/ is on sys.path

from spinagram import Diagram, Theme
from spinagram.api import scenes
from spinagram.qa import check
from spinagram.scene import Shape, Text
from spinagram.text import measure
from spinagram.yaml_io import from_dict

ASCII = string.printable.strip() + " "


@pytest.fixture
def theme(tmp_path):
    """Theme with a ``mono`` role whose every glyph is 600 units wide (12 px at 20 px)."""
    f = make_font(tmp_path / "mono.ttf", ASCII, "Mono")
    data = {"fonts": {"mono": {"family": "Mono", "files": {"400": str(f), "700": str(f)}}}}
    (tmp_path / "theme.yaml").write_text("extends: default\n" + yaml.safe_dump(data))
    return Theme.load(tmp_path)


def _texts(sc):
    return {i.id: i for i in sc.items if isinstance(i, Text)}


def test_mono_label_is_measured_with_the_mono_file(theme):
    d = Diagram("m", "Mono")
    d.label("10.0.0.12", x=100, y=200, size=20, font="mono", id="mono")
    d.label("10.0.0.12", x=100, y=300, size=20, id="plain")
    t = _texts(scenes([d], theme)[0])
    assert t["mono"].block.font.family == "Mono" and t["plain"].block.font.family != "Mono"
    assert measure("10.0.0.12", t["mono"].block.font) == pytest.approx(9 * 12)


def test_mono_from_yaml_and_css(theme):
    d = from_dict({"id": "y", "title": "Y", "css": "#c { font-family: mono }", "nodes": [
        {"id": "a", "kind": "text", "title": "abc", "x": 100, "y": 200, "size": 20, "font": "mono"},
        {"id": "c", "kind": "text", "title": "abc", "x": 100, "y": 300, "size": 20}]})
    sc = scenes([d], theme)[0]
    t = _texts(sc)
    assert t["a"].block.font.family == "Mono" and t["c"].block.font.family == "Mono"
    assert not [w for w in sc.style_warnings if "font-family" in w]


def test_mono_card_title_and_body(theme):
    d = Diagram("c", "Card")
    d.add("box", "name", text="10.0.0.1", id="n", x=100, y=200, w=400, h=160, font="mono")
    sc = scenes([d], theme)[0]
    fams = {b.font.family for s in sc.items if isinstance(s, Shape) and s.label for b in s.label.blocks}
    assert fams == {"Mono"}


def test_unknown_role_warns_and_falls_back():
    d = Diagram("u", "U")
    d.label("abc", x=100, y=200, size=20, font="mono", id="x")  # the default theme has no mono role
    sc = scenes([d])[0]
    assert _texts(sc)["x"].block.font.family == "Arial"


def test_mono_measurement_matches_in_both_engines(theme):
    """The Rust core and the Python (Pillow) path measure the mono file alike, to the 1/64 px."""
    from spinagram import text as T
    core = pytest.importorskip("spinagram._core")
    font = theme.font("mono", 400, 20)
    fallbacks = [str(p) for _, p in T.BUNDLED if p.exists()]
    for s in ("10.0.0.12", "abc", "a long mono hostname", "x" * 31):
        assert core.measure(s, T.font_args(font), fallbacks) == pytest.approx(T._plain(s, font), abs=1 / 64)
        assert T._plain(s, font) == pytest.approx(12 * len(s), abs=1 / 64)


def test_mono_wrap_is_the_same_whichever_engine_runs(theme):
    """Fixed expectations, so the gate runs with the Rust core and with SPINAGRAM_RUST=0 each check their own engine."""
    d = Diagram("p", "Parity")
    d.label("aaaa bbbb cccc dddd", x=100, y=200, size=20, font="mono", max_width=100, id="w")  # 8 chars (96 px) per line
    d.add("box", "m" * 12, id="n", x=100, y=300, w=300, h=200, font="mono", title_size=20)
    sc = scenes([d], theme)[0]
    assert _texts(sc)["w"].block.lines == ["aaaa", "bbbb", "cccc", "dddd"]
    (box,) = [s for s in sc.items if isinstance(s, Shape) and s.id == "n"]
    assert box.label.blocks[0].font.family == "Mono" and measure("m" * 12, box.label.blocks[0].font) == pytest.approx(
        12 * 0.6 * box.label.blocks[0].font.size, abs=1 / 64)


def _card(d):
    d.add("box", None, id="card", x=100, y=100, w=300, h=100)


def test_label_inside_card_is_clean():
    d = Diagram("k", "K")
    _card(d)
    d.label("short", x=110, y=130, size=14, inside="card", id="a")
    d.label("other", x=110, y=160, size=14, inside="card", id="b")
    assert [i for i in check(scenes([d])[0]) if i.kind.startswith("label-")] == []


def test_label_spilling_out_of_its_card_is_flagged():
    d = Diagram("k", "K")
    _card(d)
    d.label("this label is far wider than the card it belongs to, so it spills", x=110, y=130, size=14,
            inside="card", id="a")
    kinds = [(i.item, i.kind) for i in check(scenes([d])[0])]
    assert ("a", "label-overflow") in kinds


def test_overlapping_labels_of_one_card_are_flagged():
    d = Diagram("k", "K")
    _card(d)
    d.label("first text", x=110, y=130, size=14, inside="card", id="a")
    d.label("second text", x=112, y=133, size=14, inside="card", id="b")
    assert ("a", "label-overlap") in [(i.item, i.kind) for i in check(scenes([d])[0])]


def test_labels_not_declared_inside_are_not_examined():
    d = Diagram("k", "K")
    _card(d)
    d.label("first text", x=110, y=130, size=14, id="a")
    d.label("second text", x=112, y=133, size=14, id="b")
    d.label("this label is far wider than the card it belongs to, so it spills", x=110, y=170, size=14, id="c")
    assert [i for i in check(scenes([d])[0]) if i.kind.startswith("label-")] == []


def test_inside_from_yaml():
    d = from_dict({"id": "y", "title": "Y", "nodes": [
        {"id": "card", "x": 100, "y": 100, "w": 300, "h": 100},
        {"id": "a", "kind": "text", "title": "x" * 80, "x": 110, "y": 130, "size": 14, "inside": "card"}]})
    assert any(i.kind == "label-overflow" for i in check(scenes([d])[0]))
