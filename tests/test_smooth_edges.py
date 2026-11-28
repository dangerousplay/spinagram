"""QD2: rounded bends, round joins, centred middle segments, U routes away from the boxes, labels centred on the longest straight run."""
from __future__ import annotations

import pytest

from spinagram import Diagram, Theme, build_scene
from spinagram.engine.route import center_middle, deepen_u
from spinagram.scene import Connector, rounded_segments

THEME = Theme.load("default")


def test_rounded_segments_clamp_the_radius_to_half_the_shorter_segment():
    cmds = rounded_segments([(0, 0), (100, 0), (100, 12)], 40)
    kinds = [c[0] for c in cmds]
    assert kinds == ["M", "L", "Q", "L"]
    assert cmds[1][1] == pytest.approx((94, 0))      # 12 px segment: radius 6
    assert cmds[3][1] == (100, 12)
    assert rounded_segments([(0, 0), (50, 0), (100, 0)], 10)[1][0] == "L"  # collinear: no curve


def _d(radius):
    d = Diagram("S", "Smooth", edge_route="ortho")
    a = d.box("A", x=100, y=100, w=200, h=100, id="a")
    b = d.box("B", x=600, y=420, w=200, h=100, id="b")
    d.edge("a.right -> b.top: go")
    if radius:
        d.css = f"edge {{ corner-radius: {radius}; }}"
    return d


def test_svg_default_is_unchanged_and_radius_adds_curves_and_round_joins():
    from spinagram.backends.svg import to_svg

    plain = to_svg(build_scene(_d(0), THEME))
    assert " Q" not in plain and "stroke-linejoin" not in plain
    smooth = to_svg(build_scene(_d(14), THEME))
    assert " Q" in smooth and 'stroke-linejoin="round"' in smooth and 'stroke-linecap="round"' in smooth


def test_dashed_smooth_edges_keep_butt_caps():
    from spinagram.backends.svg import to_svg

    d = _d(14)
    d.edges[0].dashed = True
    assert 'stroke-linecap="round"' not in to_svg(build_scene(d, THEME))


def test_excalidraw_rounds_polyline_arrows_with_a_radius():

    from spinagram.backends.excalidraw import to_excalidraw

    doc = to_excalidraw(build_scene(_d(14), THEME))
    arrow = next(e for e in doc["elements"] if e["type"] == "arrow")
    assert arrow["roundness"] == {"type": 2}


def test_middle_segment_is_centred_between_the_boxes_when_clear():
    z = [(300, 150), (320, 150), (320, 470), (600, 470)]
    assert center_middle(z, [])[1][0] == 450
    blocker = [(380, 100, 40, 500)]  # a box across x = 450: keep the router's route
    assert center_middle(z, blocker) == z


def test_u_routes_are_pushed_away_from_the_boxes():
    u = [(100, 200), (100, 214), (700, 214), (700, 200)]
    assert deepen_u(u, [])[1] == (100, 236.0)


def test_label_is_centred_on_the_longest_run():
    sc = build_scene(_d(14), THEME)
    c = next(i for i in sc.items if isinstance(i, Connector))
    runs = list(zip(c.points, c.points[1:]))
    a, b = max(runs, key=lambda s: abs(s[1][0] - s[0][0]) + abs(s[1][1] - s[0][1]))
    cx, cy = c.label.x + c.label.w / 2, c.label.y + c.label.h / 2
    assert cx == pytest.approx((a[0] + b[0]) / 2, abs=40) and cy == pytest.approx((a[1] + b[1]) / 2, abs=40)
