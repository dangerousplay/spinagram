"""Orthogonal, crossing-aware routing for hand-placed diagrams (roadmap E4) and shared trunks (E3)."""
from __future__ import annotations

from ..autolayout.route import MARGIN, route
from ..scene import Binding, Connector, Shape

CROSSING = 120.0  # cost of crossing an edge already routed, in px of length (two bends)


def crosses(p, q, a, b) -> bool:
    """Strict crossing of segment p→q with a→b (axis-aligned with perpendicular, else general)."""
    def orient(u, v, w):
        return (v[0] - u[0]) * (w[1] - u[1]) - (v[1] - u[1]) * (w[0] - u[0])
    d1, d2, d3, d4 = orient(a, b, p), orient(a, b, q), orient(p, q, a), orient(p, q, b)
    return d1 * d2 < 0 and d3 * d4 < 0


class Crossings:
    """Route penalty as data: ``cost`` per strict crossing with the ``drawn`` segments. Callable as ``(p, q)``;
    the Rust router reads ``cost`` and ``drawn`` instead of calling back into Python."""

    def __init__(self, cost: float, drawn: list[tuple]):
        self.cost, self.drawn = cost, drawn

    def __call__(self, p, q):
        return self.cost * sum(crosses(p, q, *s) for s in self.drawn)


def segments(c: Connector) -> list[tuple]:
    from ..qa import polyline

    pts = polyline(c)
    return list(zip(pts, pts[1:]))


def crossings(connectors: list[Connector]) -> int:
    """Pairs of segments from different edges that cross."""
    segs = [(i, s) for i, c in enumerate(connectors) for s in segments(c)]
    return sum(1 for k, (i, a) in enumerate(segs) for j, b in segs[k + 1:] if i != j and crosses(*a, *b))


def _box(s: Shape) -> tuple[float, float, float, float]:
    return (s.x, s.y, s.w, s.h)


def _side(p, q) -> str:
    """The side of a box a segment leaves from (p on the box) or arrives at (q on the box, reversed)."""
    dx, dy = q[0] - p[0], q[1] - p[1]
    d = ((dx > 0) - (dx < 0), (dy > 0) - (dy < 0))
    return {(1, 0): "right", (-1, 0): "left", (0, 1): "bottom", (0, -1): "top"}.get(d, "right")


def _clearance(box, rect) -> float | None:
    """Gap between ``box`` and ``rect`` when they face each other across one side (spans overlap), else None."""
    x, y, w, h = box
    rx, ry, rw, rh = rect
    if x < rx + rw and rx < x + w:
        return y - (ry + rh) if ry + rh <= y else (ry - (y + h) if ry >= y + h else None)
    if y < ry + rh and ry < y + h:
        return x - (rx + rw) if rx + rw <= x else (rx - (x + w) if rx >= x + w else None)
    return None


def _header_obstacles(a: Shape, b: Shape, c: Connector, headers: dict) -> tuple[list, float]:
    """Header rects an edge must avoid (HDR-01): all but those of zones it is bound to, even one over an end box
    (the route then leaves by a side clear of it). Returns them with the route margin: a header closer than
    ``MARGIN`` to an end box (a card 12 px under it) halves that gap, so the port stub stays clear of the header
    instead of the side being unreachable."""
    own = {e.shape_id for e in (c.src, c.dst) if e.target == "zone"}
    out, margin = [], MARGIN
    for zid, r in headers.items():
        if zid in own:
            continue
        gaps = [_clearance(_box(s), r) for s in (a, b)]
        out.append(r)
        margin = min([margin] + [g / 2 for g in gaps if g is not None and 0 < g < MARGIN])
    return out, margin


def _hits(p, q, box, pad: float = 4.0) -> bool:
    """Whether the axis-aligned segment p-q passes through ``box`` (grown by ``pad``)."""
    x, y, w, h = box
    x0, x1 = sorted((p[0], q[0]))
    y0, y1 = sorted((p[1], q[1]))
    return x0 < x + w + pad and x1 > x - pad and y0 < y + h + pad and y1 > y - pad


def center_middle(pts: list, obstacles: list) -> list:
    """A Z-shaped route (two bends) with its middle segment at the midpoint between the two ends, when that stays clear of every box and
    between the ends: the router puts it a margin away from the source, which looks lopsided between boxes far apart."""
    if len(pts) != 4:
        return pts
    p0, p1, p2, p3 = pts
    if p0[1] == p1[1] and p2[1] == p3[1] and p1[0] == p2[0]:  # horizontal, vertical, horizontal
        m = (p0[0] + p3[0]) / 2
        if not (min(p0[0], p3[0]) < m < max(p0[0], p3[0])):
            return pts
        new = [p0, (m, p0[1]), (m, p3[1]), p3]
    elif p0[0] == p1[0] and p2[0] == p3[0] and p1[1] == p2[1]:  # vertical, horizontal, vertical
        m = (p0[1] + p3[1]) / 2
        if not (min(p0[1], p3[1]) < m < max(p0[1], p3[1])):
            return pts
        new = [p0, (p0[0], m), (p3[0], m), p3]
    else:
        return pts
    ends = {tuple(p0), tuple(p3)}
    for a, b in zip(new, new[1:]):
        for box in obstacles:
            inside_end = any(box[0] - 0.5 <= e[0] <= box[0] + box[2] + 0.5 and box[1] - 0.5 <= e[1] <= box[1] + box[3] + 0.5 for e in ends)
            if not inside_end and _hits(a, b, box):
                return pts
    return new


U_DEPTH = 36.0  # how far a route that leaves and re-enters on the same side runs from the boxes


def deepen_u(pts: list, obstacles: list) -> list:
    """A U-shaped route (a run with both ends on the same side of the boxes) pushed ``U_DEPTH`` px away from the ends, when clear:
    the router keeps it a stub margin from the boxes, which reads as hugging them."""
    if len(pts) != 4:
        return pts
    p0, p1, p2, p3 = pts
    if p0[0] == p1[0] and p2[0] == p3[0] and p1[1] == p2[1] and (p1[1] - p0[1]) * (p2[1] - p3[1]) > 0:
        sign = 1 if p1[1] > p0[1] else -1
        base = p0[1] if (p1[1] - p0[1]) * sign < (p2[1] - p3[1]) * sign else p3[1]
        m = base + sign * U_DEPTH
        if (m - p1[1]) * sign <= 0:
            return pts
        new = [p0, (p0[0], m), (p3[0], m), p3]
    elif p0[1] == p1[1] and p2[1] == p3[1] and p1[0] == p2[0] and (p1[0] - p0[0]) * (p2[0] - p3[0]) > 0:
        sign = 1 if p1[0] > p0[0] else -1
        base = p0[0] if (p1[0] - p0[0]) * sign < (p2[0] - p3[0]) * sign else p3[0]
        m = base + sign * U_DEPTH
        if (m - p1[0]) * sign <= 0:
            return pts
        new = [p0, (m, p0[1]), (m, p3[1]), p3]
    else:
        return pts
    ends = {tuple(p0), tuple(p3)}
    for a, b in zip(new, new[1:]):
        for box in obstacles:
            inside_end = any(box[0] - 0.5 <= e[0] <= box[0] + box[2] + 0.5 and box[1] - 0.5 <= e[1] <= box[1] + box[3] + 0.5 for e in ends)
            if not inside_end and _hits(a, b, box):
                return pts
    return new


def route_ortho(connectors: list[Connector], todo: list[int], shapes: dict[str, Shape],
                targets: dict[str, Shape], penalty: float = CROSSING, headers: dict | None = None) -> None:
    """Route connectors ``todo`` (indices, in declaration order) orthogonally around node shapes and zone
    ``headers`` (zone shape id → rect), each paying ``penalty`` per crossing with every edge drawn so far. Edges
    without a bound shape at both ends stay."""
    obstacles = [_box(s) for s in shapes.values() if s.role == "node"]
    placed = [segments(c) for i, c in enumerate(connectors) if i not in todo]
    for i in todo:
        c = connectors[i]
        if c.src is None or c.dst is None:
            continue
        a, b = targets[c.src.shape_id], targets[c.dst.shape_id]
        drawn = [seg for segs in placed for seg in segs]
        guides = [(x + dx, y + dy) for seg in drawn for (x, y) in seg for dx, dy in ((-MARGIN, -MARGIN),
                                                                                    (MARGIN, MARGIN))]
        cost = Crossings(penalty, drawn)
        sides = (c.src.side if c.src.target == "node" and c.src.__dict__.get("explicit") else None,
                 c.dst.side if c.dst.target == "node" and c.dst.__dict__.get("explicit") else None)
        # a zone side chosen by the author (``z.at_top(0.8)``) keeps its side and fraction (ZAN-03)
        zone_end = [e.target == "zone" and e.__dict__.get("explicit") for e in (c.src, c.dst)]
        sides = tuple(e.side if z else s for e, z, s in zip((c.src, c.dst), zone_end, sides))
        fracs = tuple(e.frac if z else None for e, z in zip((c.src, c.dst), zone_end))
        hdrs, margin = _header_obstacles(a, b, c, headers or {})
        pts = route(_box(a), _box(b), obstacles + hdrs, margin=margin, sides=sides, penalty=cost, guides=guides,
                    fracs=fracs)
        pts = [tuple(p) for p in pts]
        if c.corner_radius > 0:  # smooth edges (QD2): centred middle segments, U routes away from the boxes
            pts = deepen_u(center_middle(pts, obstacles + hdrs), obstacles + hdrs)
        c.points, c.route = [tuple(p) for p in pts], "poly"
        c.src = Binding(c.src.shape_id, _side(pts[0], pts[1]), 0.5 if fracs[0] is None else fracs[0], c.src.target)
        c.dst = Binding(c.dst.shape_id, _side(pts[-1], pts[-2]), 0.5 if fracs[1] is None else fracs[1], c.dst.target)
        placed.append(segments(c))


def _trunk_side(srcs: list[Shape], tgt: Shape) -> str:
    """The side of the sources facing the target."""
    cx = sum(s.x + s.w / 2 for s in srcs) / len(srcs)
    cy = sum(s.y + s.h / 2 for s in srcs) / len(srcs)
    dx, dy = tgt.x + tgt.w / 2 - cx, tgt.y + tgt.h / 2 - cy
    return ("right" if dx > 0 else "left") if abs(dx) >= abs(dy) else ("bottom" if dy > 0 else "top")


_OPPOSITE = {"right": "left", "left": "right", "top": "bottom", "bottom": "top"}


def route_bundle(connectors: list[Connector], idx: list[int], trunk: str | None, targets: dict[str, Shape]) -> None:
    """Edges ``idx`` leave their sources on the ``trunk`` side, join one trunk line midway between the sources
    and the target, and reach the target together: only the last keeps its arrowhead; the others end at the
    junction."""
    cs = [connectors[i] for i in idx if connectors[i].src is not None and connectors[i].dst is not None]
    if not cs:
        return
    srcs = [targets[c.src.shape_id] for c in cs]
    tgt = targets[cs[0].dst.shape_id]
    side = trunk or _trunk_side(srcs, tgt)
    vertical = side in ("left", "right")  # the trunk line itself is vertical for left/right
    if side == "right":
        t = (max(s.x + s.w for s in srcs) + tgt.x) / 2
    elif side == "left":
        t = (min(s.x for s in srcs) + tgt.x + tgt.w) / 2
    elif side == "bottom":
        t = (max(s.y + s.h for s in srcs) + tgt.y) / 2
    else:
        t = (min(s.y for s in srcs) + tgt.y + tgt.h) / 2
    tside = _OPPOSITE[side]
    end = tgt.anchor(tside, 0.5)
    join = (t, end[1]) if vertical else (end[0], t)
    for k, (c, s) in enumerate(zip(cs, srcs)):
        start = s.anchor(side, 0.5)
        bend = (t, start[1]) if vertical else (start[0], t)
        last = k == len(cs) - 1
        c.points = [start, bend, join] + ([end] if last else [])
        c.route = "poly"
        c.src = Binding(c.src.shape_id, side, 0.5, c.src.target)
        if last:
            c.dst = Binding(c.dst.shape_id, tside, 0.5, c.dst.target)
        else:
            c.dst, c.arrow_end, c.marker_end = None, False, "none"
