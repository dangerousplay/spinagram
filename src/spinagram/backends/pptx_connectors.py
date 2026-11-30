"""Orthogonal routes as PowerPoint elbow connectors (``bentConnector2`` / ``bentConnector3``).

A connector's geometry is a preset path in its own box, then flipped and rotated: ``bentConnector2`` is one bend (horizontal then vertical),
``bentConnector3`` two bends with the middle segment at ``adj1`` (a fraction of the width, in 1/100000; outside 0..1 it overshoots, which is a
U route). :func:`elbow` finds the preset, flips, rotation, box and ``adj1`` that reproduce a polyline exactly, or None when PowerPoint cannot
express it (more than two bends, or a degenerate box); the caller then draws an editable freeform.
"""
from __future__ import annotations

from dataclasses import dataclass

EPS = 0.75


@dataclass(frozen=True)
class Elbow:
    prst: str
    rot: int            # degrees clockwise: 0, 90, 180, 270
    flip_h: bool
    flip_v: bool
    off: tuple[float, float]   # top-left of the unrotated box
    ext: tuple[float, float]   # its size
    adj: float | None          # adj1 as a fraction of the width (bentConnector3)


def _canon(prst: str, cw: float, ch: float, a: float) -> list[tuple[float, float]]:
    if ch == 0:
        return [(0, 0), (cw, 0)]
    if prst == "bentConnector2":
        return [(0, 0), (cw, 0), (cw, ch)]
    return [(0, 0), (a * cw, 0), (a * cw, ch), (cw, ch)]


def _place(pt: tuple[float, float], cw: float, ch: float, c: tuple[float, float], rot: int, fh: bool, fv: bool) -> tuple[float, float]:
    x, y = pt[0] - cw / 2, pt[1] - ch / 2
    if fh:
        x = -x
    if fv:
        y = -y
    x, y = {0: (x, y), 90: (-y, x), 180: (-x, -y), 270: (y, -x)}[rot]
    return (c[0] + x, c[1] + y)


def elbow(points: list[tuple[float, float]]) -> Elbow | None:
    """The elbow connector that draws ``points`` (axis-aligned, collinear points removed), or None."""
    if len(points) not in (2, 3, 4):
        return None
    p0, pe = points[0], points[-1]
    bw, bh = abs(pe[0] - p0[0]), abs(pe[1] - p0[1])
    c = ((p0[0] + pe[0]) / 2, (p0[1] + pe[1]) / 2)
    prst = "bentConnector2" if len(points) == 3 else "bentConnector3"
    flat = len(points) == 2  # aligned ends: an elbow of zero height, which PowerPoint re-routes as an elbow (a straight line would go diagonal)
    for rot in (0, 90, 180, 270):
        cw, ch = (bw, bh) if rot in (0, 180) else (bh, bw)
        if flat and (cw < 1 or ch > EPS):
            continue
        if not flat and (cw < 1 or ch < 1):
            continue
        for fh in (False, True):
            for fv in (False, True):
                def at(a: float, i: int) -> tuple[float, float]:
                    return _place(_canon(prst, cw, ch, a)[i], cw, ch, c, rot, fh, fv)

                if abs(at(0, 0)[0] - p0[0]) > EPS or abs(at(0, 0)[1] - p0[1]) > EPS or abs(at(0, -1)[0] - pe[0]) > EPS or abs(at(0, -1)[1] - pe[1]) > EPS:
                    continue
                a = None
                if flat:
                    return Elbow(prst, rot, fh, fv, (c[0] - cw / 2, c[1] - ch / 2), (cw, 0.0), 0.5)
                if prst == "bentConnector3":
                    t0, t1 = at(0, 1), at(1, 1)
                    d2 = (t1[0] - t0[0]) ** 2 + (t1[1] - t0[1]) ** 2
                    if d2 < 1e-9:
                        continue
                    a = ((points[1][0] - t0[0]) * (t1[0] - t0[0]) + (points[1][1] - t0[1]) * (t1[1] - t0[1])) / d2
                ok = all(abs(at(a or 0, i)[0] - p[0]) <= EPS and abs(at(a or 0, i)[1] - p[1]) <= EPS for i, p in enumerate(points))
                if ok:
                    return Elbow(prst, rot, fh, fv, (c[0] - cw / 2, c[1] - ch / 2), (cw, ch), a)
    return None


def rotated_polyline(e: Elbow) -> list[tuple[float, float]]:
    """The polyline an :class:`Elbow` draws (for read-back checks)."""
    cw, ch = e.ext
    c = (e.off[0] + cw / 2, e.off[1] + ch / 2)
    return [_place(p, cw, ch, c, e.rot, e.flip_h, e.flip_v) for p in _canon(e.prst, cw, ch, e.adj or 0)]
