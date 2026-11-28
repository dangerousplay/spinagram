"""Homelab symbol kinds folder, jack, sfp, disk, cloud (spec: .specs/features/homelab-diagrams, HLB-04/06/11/35)."""
from __future__ import annotations

import json
import re
from unittest import mock

import pytest

from spinagram import Diagram, shapes
from spinagram.api import scenes
from spinagram.backends import svg
from spinagram.backends.excalidraw import to_excalidraw
from spinagram.backends.svg import to_svg
from spinagram.scene import Shape

NEW = ["folder", "jack", "sfp", "disk", "cloud"]


def _coords(d: str):
    nums = [float(t) for t in d.replace(",", " ").split() if t not in "MLCZ" and t.strip()]
    return list(zip(nums[0::2], nums[1::2]))


def _diagram() -> Diagram:
    d = Diagram("hs", "Homelab symbols", edge_route="straight")
    d.add("folder", "Card", id="folder", x=80, y=80, w=300, h=160, tab_w=120, tab_h=30)
    d.add("jack", id="jack", x=420, y=80, w=30, h=30)
    d.add("sfp", id="sfp", x=480, y=80, w=44, h=30)
    d.add("disk", id="hdd", x=560, y=80, w=40, h=48, variant="hdd")
    d.add("disk", id="ssd", x=620, y=80, w=40, h=48, variant="ssd")
    d.add("disk", id="nvme", x=680, y=80, w=60, h=24, variant="nvme")
    d.add("cloud", "Internet", id="cloud", x=800, y=80, w=300, h=160)
    return d


@pytest.mark.parametrize("kind", NEW)
def test_every_new_kind_has_parts_inside_its_box_and_a_text_box(kind):
    x, y, w, h = 100.0, 50.0, 200.0, 120.0
    parts = shapes.parts(kind, x, y, w, h)
    assert kind in shapes.KINDS and parts and all(p.paint in ("shape", "solid", "stroke") for p in parts)
    for p in parts:
        for px, py in _coords(p.d):
            assert x - 0.5 <= px <= x + w + 0.5 and y - 0.5 <= py <= y + h + 0.5, (kind, px, py)
    tx, ty, tw, th = shapes.text_box(kind, x, y, w, h)
    assert x - 0.5 <= tx and y - 0.5 <= ty and tx + tw <= x + w + 0.5 and ty + th <= y + h + 0.5
    assert shapes.pptx_plan(kind) == "freeforms"


@pytest.mark.parametrize("variant", ["hdd", "ssd", "nvme"])
def test_disk_variants_stay_inside_and_differ(variant):
    parts = shapes.parts("disk", 0, 0, 40, 48, {"variant": variant})
    for p in parts:
        for px, py in _coords(p.d):
            assert -0.5 <= px <= 40.5 and -0.5 <= py <= 48.5
    ds = {v: [p.d for p in shapes.parts("disk", 0, 0, 40, 48, {"variant": v})] for v in ("hdd", "ssd", "nvme")}
    assert len({tuple(v) for v in ds.values()}) == 3


def test_folder_tab_follows_tab_w_and_tab_h():
    tab = shapes.parts("folder", 10, 20, 300, 160, {"tab_w": 120, "tab_h": 30})
    pts = _coords(tab[0].d)
    # the tab's top edge runs to tab_w - 16, the shoulder lands on the body top at tab_w + 8, corners are rounded
    assert (114.0, 20.0) in pts and (138.0, 50.0) in pts and (298.0, 50.0) in pts and (310.0, 62.0) in pts
    assert min(y for _, y in pts) == 20.0 and max(y for _, y in pts) == 180.0
    assert shapes.text_box("folder", 10, 20, 300, 160, {"tab_w": 120, "tab_h": 30}) == (10, 50, 300, 130)
    wide = shapes.parts("folder", 10, 20, 300, 160, {"tab_w": 200, "tab_h": 40})
    assert (218.0, 60.0) in _coords(wide[0].d)
    assert [p.paint for p in tab] == ["shape"] and tab[0].d.endswith("Z")  # one outline, no seam under the tab


def test_cloud_is_one_closed_curved_path():
    (part,) = shapes.parts("cloud", 0, 0, 300, 160)
    subs = shapes.parse(part.d)
    assert len(subs) == 1 and subs[0].closed
    assert any(cmd == "C" for cmd, _ in subs[0].segments)


def test_scene_shapes_carry_extra_driven_parts():
    sc = scenes([_diagram()])[0]
    by_id = {s.id: s for s in sc.items if isinstance(s, Shape)}
    for k in ("folder", "jack", "sfp", "hdd", "ssd", "nvme", "cloud"):
        assert by_id[k].parts, k
    f = by_id["folder"]
    assert [p.d for p in f.parts] == [p.d for p in shapes.parts("folder", f.x, f.y, f.w, f.h, {"tab_w": 120, "tab_h": 30})]
    assert by_id["cloud"].label is not None
    lx, ly, lw, lh = by_id["cloud"].label.box
    tx, ty, tw, th = shapes.text_box("cloud", by_id["cloud"].x, by_id["cloud"].y, 300, 160)
    assert lx >= tx - 0.5 and ly >= ty - 0.5 and lx + lw <= tx + tw + 0.5 and ly + lh <= ty + th + 0.5


def test_svg_python_draws_every_part():
    sc = scenes([_diagram()])[0]
    with mock.patch.object(svg, "_CORE", None):
        out = to_svg(sc)
    paths = re.findall(r'<path d="([^"]+)"', out)
    for s in (i for i in sc.items if isinstance(i, Shape) and i.parts):
        for p in s.parts:
            assert p.d in paths


def test_svg_rust_matches_python_parts():
    core = pytest.importorskip("spinagram._core")
    sc = scenes([_diagram()])[0]
    with mock.patch.object(svg, "_CORE", core):
        out = to_svg(sc)
    paths = re.findall(r'<path d="([^"]+)"', out)
    for s in (i for i in sc.items if isinstance(i, Shape) and i.parts):
        for p in s.parts:
            assert p.d in paths, (s.id, p.d)


def test_pptx_draws_each_part_as_a_freeform(tmp_path):
    pptx = pytest.importorskip("pptx")
    from spinagram import render
    render([_diagram()], tmp_path, formats=["pptx"])
    slide = pptx.Presentation(str(tmp_path / "diagrams.pptx")).slides[0]
    groups = {sh.name: sh for sh in slide.shapes if sh.shape_type == 6}
    sc = scenes([_diagram()])[0]
    for s in (i for i in sc.items if isinstance(i, Shape) and i.parts):
        grp = groups[f"{s.id} (group)"]
        assert len(grp.shapes) == len(s.parts), s.id
        assert all(sh._element.spPr.find("{http://schemas.openxmlformats.org/drawingml/2006/main}custGeom") is not None
                   for sh in grp.shapes)
    assert groups["cloud (group)"].shapes[0].text_frame.text == "Internet"


def test_figma_draws_each_part_as_a_vector(tmp_path):
    from spinagram.backends.figma import FigmaBackend
    sc = scenes([_diagram()])[0]
    files = FigmaBackend().render([sc], tmp_path)
    js = "\n".join(p.read_text() for p in files if p.suffix == ".js")
    names = re.findall(r'await vec\("([^"]+)"', js)
    for s in (i for i in sc.items if isinstance(i, Shape) and i.parts):
        assert names.count(s.id) == len(s.parts), s.id


def test_excalidraw_draws_each_part_as_a_polyline():
    sc = scenes([_diagram()])[0]
    raw = to_excalidraw(sc)
    doc = json.loads(raw) if isinstance(raw, str) else raw
    els = doc["elements"]
    for s in (i for i in sc.items if isinstance(i, Shape) and i.parts):
        grouped = [e for e in els if f"g:{s.id}" in (e.get("groupIds") or []) and e["type"] != "text"]
        assert len(grouped) >= len(s.parts), s.id
        assert all(e["type"] in ("line", "freedraw", "arrow") for e in grouped), s.id
