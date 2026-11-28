"""QD1: the default edge route at four levels (edge, CSS, diagram, theme), `straight` as an opt-out, and the `diagonal-edge` check."""
from __future__ import annotations

from spinagram import Diagram, Theme, build_scene, qa
from spinagram.scene import Connector

THEME = Theme.load("default")


def _diagram(**kw):
    d = Diagram("R", "Route", **kw)
    a = d.box("A", x=100, y=100, w=200, h=100, id="a")
    b = d.box("B", x=500, y=400, w=200, h=100, id="b")
    return d, a, b


def _edge(d):
    return next(i for i in build_scene(d, THEME).items if isinstance(i, Connector))


def _diagonal(d):
    return [i.item for i in qa.check(build_scene(d, THEME)) if i.kind == "diagonal-edge"]


def test_without_any_default_the_edge_is_one_segment_and_check_warns():
    d, a, b = _diagram()
    d.edge(a, b)
    assert _edge(d).route == "straight" and _diagonal(d) == ["e0"]


def test_aligned_boxes_are_not_diagonal():
    d = Diagram("R", "Route")
    a = d.box("A", x=100, y=100, w=200, h=100, id="a")
    b = d.box("B", x=500, y=100, w=200, h=100, id="b")
    d.edge(a, b)
    assert _diagonal(d) == []


def test_diagram_edge_route_routes_ortho():
    d, a, b = _diagram(edge_route="ortho")
    d.edge(a, b)
    e = _edge(d)
    assert e.route == "poly" and all(p[0] == q[0] or p[1] == q[1] for p, q in zip(e.points, e.points[1:])), e.points
    assert _diagonal(d) == []


def test_edge_route_beats_diagram_and_straight_opts_out_without_a_warning():
    d, a, b = _diagram(edge_route="ortho")
    d.edge(a, b, route="straight")
    assert _edge(d).route == "straight" and _diagonal(d) == []


def test_css_route_beats_the_diagram_default():
    d, a, b = _diagram(edge_route="straight")
    d.edge(a, b)
    d.css = "edge { route: ortho; }"
    assert _edge(d).route == "poly"


def test_theme_default_applies_when_nothing_else_does():
    theme = Theme.load("default")
    theme.data["defaults"]["edge"]["route"] = "ortho"
    d, a, b = _diagram()
    d.edge(a, b)
    sc = build_scene(d, theme)
    e = next(i for i in sc.items if isinstance(i, Connector))
    assert e.route == "poly"
    d2, a2, b2 = _diagram(edge_route="straight")
    d2.edge(a2, b2)
    assert next(i for i in build_scene(d2, theme).items if isinstance(i, Connector)).route == "straight"


def test_yaml_edge_route_round_trips():
    from spinagram.yaml_io import dump, from_dict

    d = from_dict({"id": "R", "title": "Route", "edge_route": "ortho", "nodes": [{"id": "a", "title": "A"}, {"id": "b", "title": "B"}]})
    assert d.edge_route == "ortho" and dump(d)["edge_route"] == "ortho" if isinstance(dump(d), dict) else "edge_route: ortho" in dump(d)


def test_slide_diagrams_default_to_ortho(tmp_path):
    from spinagram import rust, slides

    if rust.core() is None:
        return
    d = tmp_path / "deck"
    (d / "specs").mkdir(parents=True)
    (d / "deck.tsx").write_text('import { defineDeck } from "@spinagram/slides";\nimport A from "./a";\nexport default defineDeck({ slides: [{ id: "a", component: A }] });')
    (d / "a.tsx").write_text('import { Frame, Diagram } from "@spinagram/slides";\nexport default () => <Frame><Diagram src="specs/f.yaml" /></Frame>;')
    (d / "specs" / "f.yaml").write_text("id: f\ntitle: F\nnodes:\n  - {id: a, at: [80, 100, 300, 150], title: A}\n  - {id: b, at: [700, 400, 300, 150], title: B}\nedges:\n  - a -> b\n")
    ir = slides.build_ir(d)
    scene = next(iter(ir["_scenes"].values()))
    e = next(i for i in scene.items if isinstance(i, Connector))
    assert e.route == "poly" and not [f for f in ir["findings"] if "diagonal" in f["message"]]
