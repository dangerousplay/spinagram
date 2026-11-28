"""Geometry of the flow, activity and state symbols, defined once for the scene and every backend.

Each kind maps to drawable parts in absolute coordinates (SVG path syntax restricted to absolute
``M``, ``L``, ``C`` and ``Z`` so every backend can convert them), the box its text must stay inside,
an optional fixed size (pseudostates are not sized by text) and how PowerPoint should draw it
(a preset autoshape name, ``"group"`` for multi-part symbols, or ``"freeform"``).

Paint of a part: ``shape`` uses the node style's fill and stroke, ``solid`` is filled with the stroke
colour (start dots, fork bars), ``stroke`` is an outline only (rings, inner lines).
"""
from __future__ import annotations

import math
from dataclasses import dataclass, field
from typing import Callable

K = 0.5523  # cubic Bézier circle constant

Box = tuple[float, float, float, float]


@dataclass
class Part:
    d: str
    paint: str = "shape"  # shape | solid | stroke


@dataclass
class Subpath:
    start: tuple[float, float]
    segments: list[tuple[str, list[tuple[float, float]]]] = field(default_factory=list)  # ("L"|"C", points)
    closed: bool = False


@dataclass
class _Spec:
    parts: Callable[..., list[Part]]  # (x, y, w, h) or, with ``extra``, (x, y, w, h, extra)
    text: Callable[..., Box]
    size: tuple[float, float] | None = None
    pptx: str = "freeform"  # a preset name, "group", "freeform" (first part only) or "freeforms" (every part)
    extra: bool = False  # parts and text take the node's ``extra`` mapping (tab_w, variant, ...) as a fifth argument


def _f(v: float) -> str:
    return f"{round(v, 2):g}"


def _poly(pts, close: bool = True) -> str:
    d = "M " + " L ".join(f"{_f(x)} {_f(y)}" for x, y in pts)
    return d + (" Z" if close else "")


def _ellipse(cx: float, cy: float, rx: float, ry: float) -> str:
    kx, ky = rx * K, ry * K
    return (f"M {_f(cx - rx)} {_f(cy)} "
            f"C {_f(cx - rx)} {_f(cy - ky)} {_f(cx - kx)} {_f(cy - ry)} {_f(cx)} {_f(cy - ry)} "
            f"C {_f(cx + kx)} {_f(cy - ry)} {_f(cx + rx)} {_f(cy - ky)} {_f(cx + rx)} {_f(cy)} "
            f"C {_f(cx + rx)} {_f(cy + ky)} {_f(cx + kx)} {_f(cy + ry)} {_f(cx)} {_f(cy + ry)} "
            f"C {_f(cx - kx)} {_f(cy + ry)} {_f(cx - rx)} {_f(cy + ky)} {_f(cx - rx)} {_f(cy)} Z")


def _rrect(x: float, y: float, w: float, h: float, r: float) -> str:
    r = max(0.0, min(r, w / 2, h / 2))
    if r == 0:
        return _poly([(x, y), (x + w, y), (x + w, y + h), (x, y + h)])
    k = r * (1 - K)
    return (f"M {_f(x + r)} {_f(y)} L {_f(x + w - r)} {_f(y)} "
            f"C {_f(x + w - k)} {_f(y)} {_f(x + w)} {_f(y + k)} {_f(x + w)} {_f(y + r)} "
            f"L {_f(x + w)} {_f(y + h - r)} "
            f"C {_f(x + w)} {_f(y + h - k)} {_f(x + w - k)} {_f(y + h)} {_f(x + w - r)} {_f(y + h)} "
            f"L {_f(x + r)} {_f(y + h)} "
            f"C {_f(x + k)} {_f(y + h)} {_f(x)} {_f(y + h - k)} {_f(x)} {_f(y + h - r)} "
            f"L {_f(x)} {_f(y + r)} "
            f"C {_f(x)} {_f(y + k)} {_f(x + k)} {_f(y)} {_f(x + r)} {_f(y)} Z")


def _circle_in(x, y, w, h, scale: float = 1.0) -> str:
    r = min(w, h) / 2 * scale
    return _ellipse(x + w / 2, y + h / 2, r, r)


def _diamond(x, y, w, h) -> list[Part]:
    return [Part(_poly([(x + w / 2, y), (x + w, y + h / 2), (x + w / 2, y + h), (x, y + h / 2)]))]


def _skew(w, h) -> float:
    return min(0.2 * w, 0.4 * h)


def _wave(h) -> float:
    return h * 0.1


def _cap(h) -> float:
    return min(h * 0.12, 14.0)


def _inset(fx: float, fy: float):
    return lambda x, y, w, h: (x + w * fx, y + h * fy, w * (1 - 2 * fx), h * (1 - 2 * fy))


def _document(x, y, w, h) -> list[Part]:
    a = _wave(h)
    b = y + h - a
    d = (f"M {_f(x)} {_f(y)} L {_f(x + w)} {_f(y)} L {_f(x + w)} {_f(b)} "
         f"C {_f(x + 0.8 * w)} {_f(b - a)} {_f(x + 0.65 * w)} {_f(b - a)} {_f(x + 0.5 * w)} {_f(b)} "
         f"C {_f(x + 0.35 * w)} {_f(b + a)} {_f(x + 0.2 * w)} {_f(b + a)} {_f(x)} {_f(b)} Z")
    return [Part(d)]


def _cylinder(x, y, w, h) -> list[Part]:
    ry = _cap(h)
    cx, rx = x + w / 2, w / 2
    kx, ky = rx * K, ry * K
    top, bot = y + ry, y + h - ry
    body = (f"M {_f(x)} {_f(top)} L {_f(x)} {_f(bot)} "
            f"C {_f(x)} {_f(bot + ky)} {_f(cx - kx)} {_f(bot + ry)} {_f(cx)} {_f(bot + ry)} "
            f"C {_f(cx + kx)} {_f(bot + ry)} {_f(x + w)} {_f(bot + ky)} {_f(x + w)} {_f(bot)} "
            f"L {_f(x + w)} {_f(top)} "
            f"C {_f(x + w)} {_f(top - ky)} {_f(cx + kx)} {_f(top - ry)} {_f(cx)} {_f(top - ry)} "
            f"C {_f(cx - kx)} {_f(top - ry)} {_f(x)} {_f(top - ky)} {_f(x)} {_f(top)} Z")
    rim = (f"M {_f(x)} {_f(top)} "
           f"C {_f(x)} {_f(top + ky)} {_f(cx - kx)} {_f(top + ry)} {_f(cx)} {_f(top + ry)} "
           f"C {_f(cx + kx)} {_f(top + ry)} {_f(x + w)} {_f(top + ky)} {_f(x + w)} {_f(top)}")
    return [Part(body), Part(rim, "stroke")]


def _flow_final(x, y, w, h) -> list[Part]:
    r = min(w, h) / 2
    cx, cy = x + w / 2, y + h / 2
    q = r * 0.7071
    cross = (f"M {_f(cx - q)} {_f(cy - q)} L {_f(cx + q)} {_f(cy + q)} "
             f"M {_f(cx + q)} {_f(cy - q)} L {_f(cx - q)} {_f(cy + q)}")
    return [Part(_circle_in(x, y, w, h)), Part(cross, "stroke")]


def _predefined(x, y, w, h) -> list[Part]:
    i = min(0.1 * w, 18.0)
    lines = f"M {_f(x + i)} {_f(y)} L {_f(x + i)} {_f(y + h)} M {_f(x + w - i)} {_f(y)} L {_f(x + w - i)} {_f(y + h)}"
    return [Part(_poly([(x, y), (x + w, y), (x + w, y + h), (x, y + h)])), Part(lines, "stroke")]


def _send(x, y, w, h) -> list[Part]:
    s = min(h / 2, w * 0.25)
    return [Part(_poly([(x, y), (x + w - s, y), (x + w, y + h / 2), (x + w - s, y + h), (x, y + h)]))]


def _receive(x, y, w, h) -> list[Part]:
    s = min(h / 2, w * 0.25)
    return [Part(_poly([(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x + s, y + h / 2)]))]


def _round_text(x, y, w, h) -> Box:
    r = min(w, h) / 2
    s = r * 1.414
    return (x + w / 2 - s / 2, y + h / 2 - s / 2, s, s)


# homelab symbols ----------------------------------------------------------------------------------------------
def _folder_tab(w: float, h: float, ex: dict) -> tuple[float, float]:
    """(tab width, tab height) of a folder card: ``tab_w``/``tab_h`` from the node, clamped to the box."""
    th = min(float(ex.get("tab_h", 34)), h / 2)
    tw = min(float(ex.get("tab_w", min(0.4 * w, 160))), w * 0.9)
    return max(tw, 1.0), max(th, 1.0)


def _q(p0: tuple[float, float], c: tuple[float, float], p2: tuple[float, float]) -> str:
    """A quadratic Bézier from ``p0`` as the equivalent cubic ``C`` segment (backends take M, L, C and Z only)."""
    c1 = (p0[0] + 2 / 3 * (c[0] - p0[0]), p0[1] + 2 / 3 * (c[1] - p0[1]))
    c2 = (p2[0] + 2 / 3 * (c[0] - p2[0]), p2[1] + 2 / 3 * (c[1] - p2[1]))
    return f" C {_f(c1[0])} {_f(c1[1])} {_f(c2[0])} {_f(c2[1])} {_f(p2[0])} {_f(p2[1])}"


def folder_tab(w: float, h: float, extra: dict | None) -> tuple[float, float]:
    """(tab width, tab height) of a folder card of size (w, h)."""
    return _folder_tab(w, h, extra or {})


def _folder(x, y, w, h, ex) -> list[Part]:
    """One outline: a tab of ``tab_w`` x ``tab_h`` on the top-left edge with a curved shoulder down to the body
    (top at ``y + tab_h``); rounded corners, as the folder cards of the reference homelab diagram."""
    tw, th = _folder_tab(w, h, ex)
    yb, r, rt = y + th, min(12.0, (h - th) / 2, w / 4), min(9.0, th / 2, tw / 3)
    sl = min(16.0, tw / 3)
    d = f"M {_f(x)} {_f(y + h - r)} L {_f(x)} {_f(y + rt)}" + _q((x, y + rt), (x, y), (x + rt, y))
    d += f" L {_f(x + tw - sl)} {_f(y)}"
    d += (f" C {_f(x + tw - sl / 3)} {_f(y)} {_f(x + tw - sl / 3)} {_f(yb)} {_f(x + tw + sl / 2)} {_f(yb)}"
          f" L {_f(x + w - r)} {_f(yb)}") + _q((x + w - r, yb), (x + w, yb), (x + w, yb + r))
    d += f" L {_f(x + w)} {_f(y + h - r)}" + _q((x + w, y + h - r), (x + w, y + h), (x + w - r, y + h))
    d += f" L {_f(x + r)} {_f(y + h)}" + _q((x + r, y + h), (x, y + h), (x, y + h - r)) + " Z"
    return [Part(d)]


def _folder_text(x, y, w, h, ex) -> Box:
    _, th = _folder_tab(w, h, ex)
    return (x, y + th, w, h - th)


def _jack(x, y, w, h) -> list[Part]:
    """RJ45 jack: an outline, the plug opening and a row of contacts."""
    i = min(w, h) * 0.18
    opening = _rrect(x + i, y + i, w - 2 * i, h - 2 * i - h * 0.12, 1.5)
    n, top, bot = 5, y + h * 0.5, y + h - i * 1.2
    contacts = " ".join(f"M {_f(x + w * (k + 1) / (n + 1))} {_f(top)} L {_f(x + w * (k + 1) / (n + 1))} {_f(bot)}"
                        for k in range(n))
    return [Part(_rrect(x, y, w, h, 2)), Part(opening, "stroke"), Part(contacts, "stroke")]


def _sfp(x, y, w, h) -> list[Part]:
    """SFP+ cage: an outline, the transceiver slot and the latch notch."""
    i = min(w, h) * 0.2
    slot = _rrect(x + i, y + i, w - 2 * i, h - 2 * i, 1.5)
    latch = f"M {_f(x + w * 0.4)} {_f(y)} L {_f(x + w * 0.4)} {_f(y + i)} M {_f(x + w * 0.6)} {_f(y)} L {_f(x + w * 0.6)} {_f(y + i)}"
    return [Part(_rrect(x, y, w, h, 2)), Part(slot, "stroke"), Part(latch, "stroke")]


def _disk(x, y, w, h, ex) -> list[Part]:
    variant = ex.get("variant", "hdd")
    if variant == "ssd":  # a board with a controller chip and contact pins
        cw, ch = w * 0.4, h * 0.3
        chip = _rrect(x + w * 0.3, y + h * 0.25, cw, ch, 1.5)
        pins = " ".join(f"M {_f(x + w * (0.22 + 0.14 * k))} {_f(y + h * 0.78)} L {_f(x + w * (0.22 + 0.14 * k))} {_f(y + h * 0.92)}"
                        for k in range(5))
        return [Part(_rrect(x, y, w, h, 3)), Part(chip, "stroke"), Part(pins, "stroke")]
    if variant == "nvme":  # a stick: connector end on the left, one chip, a mounting notch on the right
        nd = min(w, h) * 0.16
        notch = _circle_in(x + w - nd * 2.5, y + (h - nd) / 2, nd, nd)
        chip = _rrect(x + w * 0.3, y + h * 0.25, w * 0.4, h * 0.5, 1.5)
        pins = f"M {_f(x + w * 0.08)} {_f(y + h * 0.3)} L {_f(x + w * 0.08)} {_f(y + h * 0.7)}"
        return [Part(_rrect(x, y, w, h, 3)), Part(chip, "stroke"), Part(notch, "stroke"), Part(pins, "stroke")]
    r = min(w, h) * 0.3  # hdd: casing, platter and spindle
    cx, cy = x + w * 0.4, y + h * 0.5
    arm = f"M {_f(cx)} {_f(cy)} L {_f(x + w * 0.88)} {_f(y + h * 0.22)}"
    return [Part(_rrect(x, y, w, h, 3)), Part(_ellipse(cx, cy, r, r), "stroke"),
            Part(_ellipse(cx, cy, r * 0.25, r * 0.25), "solid"), Part(arm, "stroke")]


def _arc(cx, cy, r, a0, a1) -> str:
    """Cubic segments (without the leading M) for the circle arc a0 -> a1 (radians, y down, a1 > a0)."""
    out = []
    n = max(1, math.ceil((a1 - a0) / (math.pi / 2) - 1e-9))
    step = (a1 - a0) / n
    k = 4 / 3 * math.tan(step / 4)
    for i in range(n):
        s, e = a0 + i * step, a0 + (i + 1) * step
        p0 = (cx + r * math.cos(s), cy + r * math.sin(s))
        p3 = (cx + r * math.cos(e), cy + r * math.sin(e))
        p1 = (p0[0] - k * r * math.sin(s), p0[1] + k * r * math.cos(s))
        p2 = (p3[0] + k * r * math.sin(e), p3[1] - k * r * math.cos(e))
        out.append(f"C {_f(p1[0])} {_f(p1[1])} {_f(p2[0])} {_f(p2[1])} {_f(p3[0])} {_f(p3[1])}")
    return " ".join(out)


def _cloud_circles(x, y, w, h) -> list[tuple[float, float, float]]:
    m = 0.04 * min(w, h)  # Bézier control points of the arcs overshoot the circles a little
    x, w, h = x + m, w - 2 * m, h - m
    r2 = min(h / 2, w * 0.3)
    r1 = 0.6 * r2
    d = min(w / 2 - r1, 0.75 * (r1 + r2))
    cx = x + w / 2
    bottom = y + h
    return [(cx - d, bottom - r1, r1), (cx, bottom - r2, r2), (cx + d, bottom - r1, r1)]


def cloud_edge(x: float, y: float, w: float, h: float, side: str, pos: float) -> float | None:
    """Where the cloud's outline is: its x at height ``pos`` (``left`` / ``right``), or its y at ``pos`` (``top`` /
    ``bottom``); None when the line at ``pos`` misses the cloud."""
    hits = []
    for cx, cy, r in _cloud_circles(x, y, w, h):
        if side in ("left", "right") and abs(pos - cy) <= r:
            dx = math.sqrt(r * r - (pos - cy) ** 2)
            hits.append(cx + dx if side == "right" else cx - dx)
        elif side in ("top", "bottom") and abs(pos - cx) <= r:
            dy = math.sqrt(r * r - (pos - cx) ** 2)
            hits.append(cy - dy if side == "top" else cy + dy)
    if not hits:
        return None
    return max(hits) if side in ("right", "bottom") else min(hits)


def _cloud(x, y, w, h) -> list[Part]:
    """Union outline of three circles standing on one baseline, as one closed path."""
    c = _cloud_circles(x, y, w, h)
    joins = []  # upper intersection of each neighbouring pair
    for (x0, y0, r0), (x1, y1, r1) in zip(c, c[1:]):
        dx, dy = x1 - x0, y1 - y0
        dist = math.hypot(dx, dy)
        a = (r0 * r0 - r1 * r1 + dist * dist) / (2 * dist)
        hh = math.sqrt(max(r0 * r0 - a * a, 0.0))
        mx, my = x0 + a * dx / dist, y0 + a * dy / dist
        joins.append(min(((mx + hh * dy / dist, my - hh * dx / dist), (mx - hh * dy / dist, my + hh * dx / dist)),
                         key=lambda p: p[1]))
    start = (c[0][0], c[0][1] + c[0][2])
    d = f"M {_f(start[0])} {_f(start[1])}"
    angles = [math.pi / 2]
    for (cx, cy, r), j in zip(c, joins):
        angles.append(math.atan2(j[1] - cy, j[0] - cx))
    angles.append(math.pi / 2 + 2 * math.pi)
    for i, (cx, cy, r) in enumerate(c):
        a0 = angles[i] if i == 0 else math.atan2(joins[i - 1][1] - cy, joins[i - 1][0] - cx)
        a1 = angles[i + 1] if i < len(joins) else angles[-1]
        while a1 - 2 * math.pi > a0:
            a1 -= 2 * math.pi
        while a1 <= a0:
            a1 += 2 * math.pi
        d += " " + _arc(cx, cy, r, a0, a1)
    d += f" L {_f(start[0])} {_f(start[1])} Z"
    return [Part(d)]


def _cloud_text(x, y, w, h) -> Box:
    return (x + w * 0.2, y + h * 0.3, w * 0.6, h * 0.55)


_RECT = lambda x, y, w, h: [Part(_poly([(x, y), (x + w, y), (x + w, y + h), (x, y + h)]))]  # noqa: E731
_TEXT = _inset(0.06, 0.08)

GEOMETRY: dict[str, _Spec] = {
    "terminator": _Spec(lambda x, y, w, h: [Part(_rrect(x, y, w, h, h / 2))],
                        lambda x, y, w, h: (x + h * 0.35, y, w - h * 0.7, h), pptx="FLOWCHART_TERMINATOR"),
    "process": _Spec(_RECT, _TEXT, pptx="RECTANGLE"),
    "decision": _Spec(_diamond, _inset(0.18, 0.18), pptx="DIAMOND"),
    "io": _Spec(lambda x, y, w, h: [Part(_poly([(x + _skew(w, h), y), (x + w, y), (x + w - _skew(w, h), y + h),
                                                 (x, y + h)]))],
                lambda x, y, w, h: (x + _skew(w, h), y, w - 2 * _skew(w, h), h), pptx="FLOWCHART_DATA"),
    "document": _Spec(_document, lambda x, y, w, h: (x + w * 0.06, y, w * 0.88, h - 2 * _wave(h)),
                      pptx="FLOWCHART_DOCUMENT"),
    "predefined": _Spec(_predefined, lambda x, y, w, h: (x + min(0.1 * w, 18) + 4, y, w - 2 * min(0.1 * w, 18) - 8, h),
                        pptx="FLOWCHART_PREDEFINED_PROCESS"),
    "data": _Spec(_cylinder, lambda x, y, w, h: (x + w * 0.06, y + 2 * _cap(h), w * 0.88, h - 3 * _cap(h)),
                  pptx="CAN"),
    "connector": _Spec(lambda x, y, w, h: [Part(_circle_in(x, y, w, h))], _round_text, (40, 40), "OVAL"),
    "initial": _Spec(lambda x, y, w, h: [Part(_circle_in(x, y, w, h), "solid")], _round_text, (24, 24), "OVAL"),
    "final": _Spec(lambda x, y, w, h: [Part(_circle_in(x, y, w, h, 0.92), "stroke"),
                                       Part(_circle_in(x, y, w, h, 0.6), "solid")], _round_text, (32, 32), "group"),
    "flow_final": _Spec(_flow_final, _round_text, (28, 28), "FLOWCHART_SUMMING_JUNCTION"),
    "fork": _Spec(lambda x, y, w, h: [Part(_poly([(x, y), (x + w, y), (x + w, y + h), (x, y + h)]), "solid")],
                  lambda x, y, w, h: (x, y, w, h), (140, 8), "RECTANGLE"),
    "join": _Spec(lambda x, y, w, h: [Part(_poly([(x, y), (x + w, y), (x + w, y + h), (x, y + h)]), "solid")],
                  lambda x, y, w, h: (x, y, w, h), (140, 8), "RECTANGLE"),
    "merge": _Spec(_diamond, _inset(0.2, 0.2), (44, 44), "DIAMOND"),
    "choice": _Spec(_diamond, _inset(0.2, 0.2), (44, 44), "DIAMOND"),
    "history": _Spec(lambda x, y, w, h: [Part(_circle_in(x, y, w, h))], _round_text, (36, 36), "OVAL"),
    "deep_history": _Spec(lambda x, y, w, h: [Part(_circle_in(x, y, w, h))], _round_text, (36, 36), "OVAL"),
    "state": _Spec(lambda x, y, w, h: [Part(_rrect(x, y, w, h, 18))], _TEXT, pptx="ROUNDED_RECTANGLE"),
    "action": _Spec(lambda x, y, w, h: [Part(_rrect(x, y, w, h, 22))], _TEXT, pptx="ROUNDED_RECTANGLE"),
    "object": _Spec(_RECT, _TEXT, pptx="RECTANGLE"),
    "signal_send": _Spec(_send, lambda x, y, w, h: (x + w * 0.05, y, w * 0.95 - min(h / 2, w * 0.25), h),
                         pptx="PENTAGON"),
    "signal_receive": _Spec(_receive, lambda x, y, w, h: (x + min(h / 2, w * 0.25), y, w * 0.95 - min(h / 2, w * 0.25), h)),
    "folder": _Spec(_folder, _folder_text, pptx="freeforms", extra=True),
    "jack": _Spec(_jack, lambda x, y, w, h: (x, y, w, h), pptx="freeforms"),
    "sfp": _Spec(_sfp, lambda x, y, w, h: (x, y, w, h), pptx="freeforms"),
    "disk": _Spec(_disk, lambda x, y, w, h, ex: (x, y, w, h), pptx="freeforms", extra=True),
    "cloud": _Spec(_cloud, _cloud_text, pptx="freeforms"),
}
KINDS = frozenset(GEOMETRY)
ROUND_KINDS = frozenset({"connector", "initial", "final", "flow_final", "history", "deep_history"})
DIAMOND_KINDS = frozenset({"decision", "merge", "choice"})
# extra width a text-sized symbol needs beyond a plain box so its text fits the text box
EXTRA_W = {"io": 0.5, "signal_send": 0.35, "signal_receive": 0.35, "terminator": 0.25, "predefined": 0.2,
           "decision": 0.0}
EXTRA_H = {"document": 0.3, "data": 0.45}


def parts(kind: str, x: float, y: float, w: float, h: float, extra: dict | None = None) -> list[Part]:
    spec = GEOMETRY[kind]
    return spec.parts(x, y, w, h, extra or {}) if spec.extra else spec.parts(x, y, w, h)


def text_box(kind: str, x: float, y: float, w: float, h: float, extra: dict | None = None) -> Box:
    spec = GEOMETRY[kind]
    return spec.text(x, y, w, h, extra or {}) if spec.extra else spec.text(x, y, w, h)


def fixed_size(kind: str, vertical: bool = False) -> tuple[float, float] | None:
    size = GEOMETRY[kind].size if kind in GEOMETRY else None
    if size and vertical and kind in ("fork", "join"):
        return (size[1], size[0])
    return size


def pptx_plan(kind: str) -> str:
    return GEOMETRY[kind].pptx


def parse(d: str) -> list[Subpath]:
    """Absolute M/L/C/Z path → subpaths (the only commands this module writes)."""
    toks = d.replace(",", " ").split()
    subs: list[Subpath] = []
    i, cmd = 0, None
    while i < len(toks):
        t = toks[i]
        if t in ("M", "L", "C", "Z"):
            cmd = t
            i += 1
            if t == "Z":
                subs[-1].closed = True
            continue
        if cmd == "M":
            subs.append(Subpath((float(toks[i]), float(toks[i + 1]))))
            i += 2
            cmd = "L"
        elif cmd == "L":
            subs[-1].segments.append(("L", [(float(toks[i]), float(toks[i + 1]))]))
            i += 2
        elif cmd == "C":
            pts = [(float(toks[i + k]), float(toks[i + k + 1])) for k in (0, 2, 4)]
            subs[-1].segments.append(("C", pts))
            i += 6
        else:
            raise ValueError(f"unsupported path data near {t!r}")
    return subs
