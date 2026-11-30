"""Homelab building blocks: each block draws one piece of the r/homelab design (after Goblinmine/homelab-diagram,
MIT) as ordinary spinagram model elements (boxes, symbols, free labels, edges) at absolute coordinates.

A block is ``fn(ctx, x, y, ..., data) -> height`` (or a size); with ``ctx.d`` set to ``None`` it only measures, so the
packer (:mod:`.place`) sizes everything with the same code that draws it. Element ids are
``hl-<block>-<key>-<part>``; every element carries the classes ``hl hl-<block>`` so stylesheets can restyle a block.
Free labels inside a card name it in ``inside`` (the ``label-overflow`` check).
"""
from __future__ import annotations

import colorsys
import re
from dataclasses import dataclass, field
from typing import Any, Sequence

from ..model import Diagram
from ..text import measure
from . import inventory as inv

TAB = 34          # folder tab height (px)
SANS, MONO = "body", "mono"

# Icon names of the reference inventory (its fetch_icons.py) → names in the `selfhosted` pack (dashboard-icons).
ICON_ALIASES = {
    "actual": "actual-budget", "adguard": "adguard-home", "homeassistant": "home-assistant",
    "matrix-l": "matrix", "matter-l": "matter", "mikrotik-l": "mikrotik", "openwebui-l": "open-webui",
    "ollama-l": "ollama", "thread-l": "thread", "paperless": "paperless-ngx", "pelican": "pelican-panel",
    "penpot-l": "penpot", "stirling": "stirling-pdf", "tandoor": "tandoor-recipes", "truenas": "truenas-scale",
    "windows": "microsoft-windows",
}


# --------------------------------------------------------------------------------------------------- colours
def _rgb(h: str) -> tuple[float, float, float]:
    h = h.lstrip("#")
    if len(h) == 3:
        h = "".join(c * 2 for c in h)
    return tuple(int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))  # type: ignore[return-value]


def _hex(rgb: Sequence[float]) -> str:
    return "#" + "".join(f"{max(0, min(255, round(c * 255))):02x}" for c in rgb)


def luminance(h: str) -> float:
    """WCAG relative luminance of a hex colour."""
    def lin(c: float) -> float:
        return c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4
    r, g, b = (lin(c) for c in _rgb(h))
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def darken_to(h: str, max_lum: float) -> str:
    """``h`` darkened (hue and saturation kept, lightness lowered) until its luminance is at most ``max_lum``."""
    if luminance(h) <= max_lum:
        return h.lower()
    hh, ll, ss = colorsys.rgb_to_hls(*_rgb(h))
    lo, hi = 0.0, ll
    for _ in range(40):
        mid = (lo + hi) / 2
        if luminance(_hex(colorsys.hls_to_rgb(hh, mid, ss))) <= max_lum:
            lo = mid
        else:
            hi = mid
    return _hex(colorsys.hls_to_rgb(hh, lo, ss))


def mix(fg: str, bg: str, alpha: float) -> str:
    """``fg`` at ``alpha`` over ``bg``, as an opaque colour (every backend draws it the same)."""
    f, b = _rgb(fg), _rgb(bg)
    return _hex([b[i] + (f[i] - b[i]) * alpha for i in range(3)])


# --------------------------------------------------------------------------------------------------- context
@dataclass
class Ctx:
    """Everything a block needs: the target diagram (None = measure only), theme, inventory, palette, sizes."""
    d: Diagram | None
    theme: Any
    lab: inv.Lab
    domain: str | None = None            # shown domain (after redaction)
    unredacted: bool = False
    pal: dict[str, str] = field(default_factory=dict)
    light: bool = False
    max_lum: float | None = None
    speeds: dict[str, float] = field(default_factory=dict)
    trunk_cable: str = "#d5dde6"
    trunk_core: str = "#0b0f15"
    _ids: set[str] = field(default_factory=set)
    last: str | None = None  # id of the last shape drawn

    @classmethod
    def make(cls, d: Diagram | None, theme: Any, lab: inv.Lab, *, unredacted: bool = False) -> "Ctx":
        if not theme.get("homelab"):  # another theme: the homelab palette and sizes, its fonts for measuring
            from ..theme import Theme

            hl_theme = Theme.load("homelab")
            merged = {**hl_theme.data, "fonts": theme.get("fonts") or hl_theme.get("fonts")}
            theme = Theme(merged, hl_theme.root)
        hl = theme.get("homelab") or {}
        pal = {k: theme.color(k) for k in (theme.get("colors") or {})}
        pal = {k: (v.lower() if isinstance(v, str) else v) for k, v in pal.items()}
        max_lum = (hl.get("accent") or {}).get("max_luminance")
        tr = hl.get("trunk") or {}
        bg = pal.get("bg") or theme.color(theme.get("canvas", "background", default="#0b0f15"))
        pal.setdefault("bg", bg)
        dom = lab.meta.domain
        if dom and lab.redact.domain and not unredacted:
            dom = lab.redact.domain_placeholder
        return cls(d=d, theme=theme, lab=lab, domain=dom, unredacted=unredacted, pal=pal,
                   light=max_lum is not None, max_lum=max_lum,
                   speeds={str(k): float(v) for k, v in (hl.get("speeds") or {}).items()} or
                   {"10G": 9.5, "2.5G": 3.8, "1G": 2.4, "100M": 1.4},
                   trunk_cable=pal.get(tr.get("cable", "trunk"), "#d5dde6"),
                   trunk_core=pal.get(tr.get("core", "bg"), bg))

    def measuring(self) -> "Ctx":
        """A copy that measures only (no diagram)."""
        c = Ctx(**{**self.__dict__, "d": None, "_ids": set()})
        return c

    # colours ---------------------------------------------------------------------------------------------------
    def c(self, name: str) -> str:
        return self.pal.get(name, "#ff00ff")

    def accent(self, color: str) -> str:
        return darken_to(color, self.max_lum) if self.max_lum is not None else color.lower()

    def vc(self, key: str | None) -> str:
        """Colour of a VLAN (accented for the mode); unknown → the "unknown" colour."""
        v = self.lab.vlan(key)
        return self.accent(v.color) if v else self.c("unknown")

    def tint(self, color: str, alpha: float, over: str | None = None) -> str:
        return mix(color, over or self.c("bg"), alpha)

    def vlan_tag(self, key: str) -> str:
        v = self.lab.vlan(key)
        if v is None:
            return key
        return f"{v.tag} · {v.name}" if (v.tag or "").startswith("VLAN") else v.name

    # text ------------------------------------------------------------------------------------------------------
    def font(self, size: float, weight: int = 400, mono: bool = False) -> Any:
        return self.theme.font(MONO if mono and self.theme.get("fonts", "mono") else SANS, weight, size)

    def w(self, s: str | None, size: float, weight: int = 400, mono: bool = False) -> float:
        return measure(str(s or ""), self.font(size, weight, mono))

    def sub(self, s: str | None) -> str | None:
        """Fill ``{domain}`` and apply domain redaction."""
        if s is None:
            return None
        s = str(s).replace("{domain}", self.domain or "example.com")
        real = self.lab.meta.domain
        if real and self.domain and real != self.domain:
            s = s.replace(real, self.domain)
        return s

    def fqdn(self, host: str) -> str:
        return f"{host}.{self.domain}" if self.domain else host

    def hostname(self, g: Any, color: str | None = None) -> tuple[str | None, str | None, str | None]:
        """(text, colour, href) of an address's host part: public host (link colour, linked), ``name.internal``."""
        url = getattr(g, "url", None)
        if getattr(g, "host", None):
            name = self.fqdn(g.host)
            return name, self.c("link"), url or f"https://{name}"
        if getattr(g, "internal", None):  # a bare name gets ".internal"; a full name (with a dot) is shown as is
            return (g.internal if "." in g.internal else f"{g.internal}.internal"), color, None
        return None, None, None

    def peer_name(self, to: str | None) -> str | None:
        """Display name of a port's peer: the name of the device, server, switch or firewall it names by id."""
        if not to:
            return to
        lab = self.lab
        for e in ([lab.firewall] if lab.firewall else []) + lab.switches + lab.devices + lab.servers:
            if e.id == to:
                return e.name
        return to

    # ids -------------------------------------------------------------------------------------------------------
    def uid(self, *parts: Any) -> str:
        base = "hl-" + "-".join(re.sub(r"[^a-z0-9]+", "-", str(p).lower()).strip("-") for p in parts if p != "")
        out, n = base, 2
        while out in self._ids:
            out, n = f"{base}-{n}", n + 1
        self._ids.add(out)
        return out

    # primitives ------------------------------------------------------------------------------------------------
    def rect(self, id: str, x: float, y: float, w: float, h: float, fill: str | None, stroke: str | None = None,
             sw: float = 0, r: float = 0, dash: str | None = None, cls: str = "") -> str | None:
        if self.d is None:
            return None
        css = f"fill: {fill or 'none'}; stroke: {stroke or 'none'}; stroke-width: {sw if stroke else 0}"
        if dash:
            css += f"; stroke-dasharray: {dash}"
        nid = self.uid(id)
        self.last = nid
        self.d.add("box", None, id=nid, x=round(x, 2), y=round(y, 2), w=round(w, 2), h=round(h, 2), radius=r,
                   css=css, class_=f"hl {cls}".strip())
        return nid

    def shape(self, kind: str, id: str, x: float, y: float, w: float, h: float, fill: str, stroke: str | None,
              sw: float = 1.4, cls: str = "", **extra: Any) -> str | None:
        if self.d is None:
            return None
        nid = self.uid(id)
        self.last = nid
        self.d.add(kind, None, id=nid, x=round(x, 2), y=round(y, 2), w=round(w, 2), h=round(h, 2),
                   css=f"fill: {fill}; stroke: {stroke or 'none'}; stroke-width: {sw if stroke else 0}",
                   class_=f"hl {cls}".strip(), **extra)
        return nid

    def ring(self, id: str, x: float, y: float, w: float, h: float, color: str) -> None:
        """A dashed rounded outline (an annotation such as a link bundle): a zone, so edges may cross it."""
        if self.d is None:
            return
        self.d.zone(None, x=round(x, 2), y=round(y, 2), w=round(w, 2), h=round(h, 2), id=self.uid(id), fill="none",
                    stroke=color, stroke_width=1.4, dash=[3, 3], header="none", class_="hl hl-ring")

    def text(self, id: str, x: float, y: float, s: str | None, size: float, color: str, weight: int = 400, *,
             mono: bool = False, anchor: str = "start", tracking: float = 0, href: str | None = None,
             inside: str | None = None, cls: str = "") -> float:
        """A free label; (x, y) is the baseline at the anchor. Returns its width."""
        s = self.sub(s) or ""
        width = self.w(s, size, weight, mono) + tracking * size * len(s)
        if self.d is None or not s:
            return width
        kw: dict[str, Any] = {"size": size, "color": color, "weight": weight,
                              "align": {"middle": "center", "end": "right"}.get(anchor, "left")}
        if mono:
            kw["font"] = "mono"
        if tracking:
            kw["tracking"] = tracking
        if href:
            kw["href"] = href
        if inside:
            kw["inside"] = inside
        self.d.label(s, x=round(x, 2), y=round(y, 2), id=self.uid(id), class_=f"hl {cls}".strip(), **kw)
        return width

    def icon(self, id: str, name: str | None, x: float, y: float, size: float, cls: str = "") -> None:
        if self.d is None or not name:
            return
        ref = ICON_ALIASES.get(name, name)
        self.d.add("box", None, id=self.uid(id), x=round(x, 2), y=round(y, 2), w=size, h=size, icon=ref,
                   icon_size=size, align="center", css="fill: none; stroke: none", class_=f"hl hl-icon {cls}".strip())

    def pill(self, id: str, x: float, y: float, s: str, color: str, size: float = 10.5, *, mono: bool = True,
             h: float = 19, pad: float = 6, anchor: str = "start", weight: int = 500, inside: str | None = None) -> float:
        """A rounded tag with its top at ``y``; ``anchor`` end puts its right edge at ``x``. Returns its width."""
        w = self.w(s, size, weight, mono) + 2 * pad
        x0 = x - w if anchor == "end" else x
        self.rect(f"{id}-pill", x0, y, w, h, self.tint(color, 0.14, self.c("panel")), color, 1, r=h / 2)
        self.text(f"{id}-pill-t", x0 + w / 2, y + h / 2 + size * 0.36, s, size, color, weight, mono=mono,
                  anchor="middle", inside=inside)
        return w

    def anchor(self, node_id: str | None, side: str, pos: float) -> str | None:
        """Edge endpoint on a side of a node at the absolute x (top/bottom) or y (left/right) ``pos``: the edge stays
        bound to the node (PowerPoint connectors glue, ``check`` knows where it ends)."""
        if self.d is None or node_id is None:
            return None
        n = self.d.node(node_id)
        frac = (pos - n.x) / n.w if side in ("top", "bottom") else (pos - n.y) / n.h
        return f"{node_id}.{side}@{round(min(max(frac, 0.0), 1.0), 5):g}"

    def line(self, id: str, pts: Sequence[tuple[float, float]], color: str, width: float, *, dash: str | None = None,
             casing: str | None = None, casing_w: float | None = None, radius: float = 10, cls: str = "",
             src: str | None = None, dst: str | None = None, arrow: str = "none") -> None:
        """A polyline (an edge without arrowheads): cables, dotted logical links, dashed console lines. ``src`` /
        ``dst`` (see :meth:`anchor`) bind the ends to nodes; ``pts`` still give the geometry."""
        if self.d is None or len(pts) < 2:
            return
        pts = [(round(px, 2), round(py, 2)) for px, py in pts]
        css = f"corner-radius: {radius}" if radius else ""
        if dash:
            css += ("; " if css else "") + f"stroke-dasharray: {dash}"
        kw: dict[str, Any] = {"width": round(width, 2), "color": color, "arrow": arrow, "css": css or None}
        if casing:
            kw["casing"], kw["casing_width"] = casing, round(casing_w or width + 4, 2)
        if len(pts) > 2:
            kw["via"] = pts[1:-1]
        self.d.edge(src or pts[0], dst or pts[-1], cls=f"hl {cls}".strip(), **kw)

    def tag(self, id: str, x: float, y: float, s: str, color: str, size: float = 11, anchor: str = "start",
            bg: str | None = None) -> float:
        """Text on a line with a background knock-out (speed tags, line labels)."""
        w = self.w(s, size, 500, True) + 12
        x0 = x - w / 2 if anchor == "middle" else (x if anchor == "start" else x - w)
        self.rect(f"{id}-bg", x0, y - size - 2, w, size + 9, bg or self.c("bg"), None, r=5)
        self.text(id, x0 + w / 2, y + 1, s, size, color, 500, mono=True, anchor="middle")
        return w

    # cables ----------------------------------------------------------------------------------------------------
    def speed_w(self, speed: str | None) -> float:
        return self.speeds.get(speed or "1G", self.speeds.get("1G", 2.4))

    def cable(self, id: str, pts: Sequence[tuple[float, float]], speed: str | None, *, vlan: str | None = None,
              trunk: bool = False, bridge: bool = False, color: str | None = None, src: str | None = None,
              dst: str | None = None) -> None:
        """A cable: width = link speed; access ports in the VLAN colour, trunks a light cable with a dark core
        (inverted in light mode); ``bridge`` knocks out what it crosses (background casing)."""
        w = self.speed_w(speed)
        if trunk:
            tw = w + 3.4
            if bridge:  # a knock-out under the trunk (its casing is the light cable): it crosses the others cleanly
                self.line(f"{id}-knockout", pts, self.c("bg"), tw + 8, radius=12, cls="hl-cable hl-knockout",
                          src=src, dst=dst)
            self.line(id, pts, self.trunk_core, max(tw - 4.4, 1.0), casing=self.trunk_cable, casing_w=tw, radius=12,
                      cls="hl-cable hl-trunk", src=src, dst=dst)
        else:
            self.line(id, pts, color or self.vc(vlan), w, radius=10, cls="hl-cable",
                      casing=self.c("bg") if bridge else None, casing_w=w + 8 if bridge else None, src=src, dst=dst)


# ------------------------------------------------------------------------------------------------ folder cards
def tab_width(ctx: Ctx, name: str, type_: str | None) -> float:
    """Folder tab fitting ``name · type`` (name 20 px bold, type 14 px)."""
    w = 16 + ctx.w(name, 20, 700)
    if type_:
        w += 7 + ctx.w("·", 20, 700) + 7 + ctx.w(type_, 14, 500)
    return w + 18


def _addr_width(ctx: Ctx, ip: str | None, g: Any) -> float:
    name, _, _ = ctx.hostname(g)
    w = ctx.w(ip, 12, 500, True)
    if name:
        w += (2.2 * ctx.w("0", 12, 400, True) if ip else 0) + ctx.w(name, 12, 400, True)
    return w


def addr(ctx: Ctx, id: str, x: float, y: float, ip: str | None, g: Any, color: str, size: float = 12,
         inside: str | None = None) -> float:
    """``IP · hostname``: IP in ``color``, a public hostname in the link colour (linked), ``name.internal`` dimmed."""
    w = ctx.text(f"{id}-ip", x, y, ip, size, color, 500, mono=True, inside=inside) if ip else 0
    name, ncol, href = ctx.hostname(g, ctx.tint(color, 0.85, ctx.c("panel")))
    if name:
        if ip:  # the dot sits 0.6 characters after the IP, the name 1.6 characters after the dot
            cw = ctx.w("0", size, 400, True)
            ctx.text(f"{id}-dot", x + w + 0.6 * cw, y, "·", size, ctx.c("muted"), mono=True, inside=inside)
            w += 2.2 * cw
        w += ctx.text(f"{id}-host", x + w, y, name, size, ncol or color, mono=True, href=href, inside=inside)
    return w


def card_size(ctx: Ctx, e: Any, *, extra_lines: int = 0) -> tuple[float, float]:
    """Natural (w, body h) of a physical-device card (tab excluded from h)."""
    tw = tab_width(ctx, e.name, getattr(e, "type", None))
    icons = list(getattr(e, "icons", None) or [])
    tx = 14 + len(icons) * 58 + 8 if icons else 18
    lines = [ctx.w(getattr(e, "model", None) or "custom build", 14, 500), _addr_width(ctx, getattr(e, "ip", None), e),
             ctx.w(getattr(e, "os", None), 12), ctx.w(getattr(e, "config", None), 12)]
    w = max(tw + 40, tx + max(lines) + 24)
    h = 86 + (18 if getattr(e, "config", None) else 0) + extra_lines
    return w, h


def folder_card(ctx: Ctx, key: str, x: float, y: float, w: float, h: float, e: Any, color: str, *,
                fill: str | None = None, stroke: str | None = None, sw: float = 1.6) -> str | None:
    """A physical device: folder tab ``name · type`` above (x, y); body = icon(s), model, IP · hostname, OS,
    config. Returns the card's node id (labels name it as ``inside``)."""
    tw = tab_width(ctx, e.name, getattr(e, "type", None))
    cid = ctx.shape("folder", f"card-{key}", x, y - TAB, w, h + TAB, fill or ctx.c("panel"),
                    stroke or ctx.tint(color, 0.67, ctx.c("bg")), sw, cls="hl-card", tab_w=round(tw, 2), tab_h=TAB)
    tx = x + 16
    tx += ctx.text(f"card-{key}-name", tx, y - 10, e.name, 20, ctx.c("text"), 700, inside=cid)
    if getattr(e, "type", None):
        tx += 7 + ctx.text(f"card-{key}-dot", tx + 7, y - 10, "·", 20, ctx.tint(ctx.c("text"), 0.6, ctx.c("panel")),
                           700, inside=cid)
        ctx.text(f"card-{key}-type", tx + 7, y - 10, e.type, 14, ctx.c("text"), 500, inside=cid)
    icons = list(getattr(e, "icons", None) or [])
    ix = x + 14
    for i, ic in enumerate(icons):
        ctx.icon(f"card-{key}-icon{i}", ic, ix, y + 15, 54)
        ix += 58
    lx = ix + 8 if icons else x + 18
    dy = 0 if getattr(e, "os", None) else 8
    model = getattr(e, "model", None)
    ctx.text(f"card-{key}-model", lx, y + 28 + dy, model or "custom build", 14,
             ctx.c("text") if model else ctx.c("muted"), 500, inside=cid)
    addr(ctx, f"card-{key}-addr", lx, y + 48 + dy, getattr(e, "ip", None), e, color, inside=cid)
    if getattr(e, "os", None):
        ctx.text(f"card-{key}-os", lx, y + 66, e.os, 12, ctx.c("muted"), inside=cid)
    if getattr(e, "config", None):
        ctx.text(f"card-{key}-config", lx, y + 84, e.config, 12, ctx.c("faint"), inside=cid)
    return cid


# ------------------------------------------------------------------------------------------------ ports
JACK_H = 36


def jack(ctx: Ctx, id: str, x: float, y: float, w: float, fill: str, stroke: str, sfp: bool = False) -> None:
    ctx.shape("sfp" if sfp else "jack", id, x, y, w, JACK_H, fill, stroke, 1.4, cls="hl-jack")


def ticks(ctx: Ctx, id: str, cx: float, y: float, untagged: str | None = None, tagged: Sequence[str] = (),
          up: bool = False) -> None:
    """VLAN bars for a port: tall = untagged, short = tagged; ``up`` grows them upwards from ``y``."""
    keys = ([untagged] if untagged else []) + list(tagged)
    x0 = cx - len(keys) * 7 / 2
    for j, k in enumerate(keys):
        hh = 8 if k == untagged else 5
        ctx.rect(f"{id}-tick{j}", x0 + j * 7, y - hh if up else y, 5, hh, ctx.vc(k), None, r=1, cls="hl-tick")


def port_xs(sw: inv.Switch, x0: float) -> list[float]:
    """Centre x of each switch port: RJ45 ports first (pitch 58), then SFP ports (pitch 70) after a gap."""
    n_rj = sum(1 for p in sw.ports if not p.is_sfp)
    out, j = [], 0
    rj = 0
    for p in sw.ports:
        if p.is_sfp:
            out.append(x0 + n_rj * 58 + 22 + j * 70 + 30)
            j += 1
        else:
            out.append(x0 + rj * 58 + 24)
            rj += 1
    return out


def ports_width(sw: inv.Switch) -> float:
    n_rj = sum(1 for p in sw.ports if not p.is_sfp)
    n_sfp = len(sw.ports) - n_rj
    return n_rj * 58 + (22 + n_sfp * 70 if n_sfp else 0)


def port_label(p: inv.Port) -> str:
    n = p.name
    if p.is_sfp:
        m = re.search(r"(\d+)$", n)
        return f"SFP+{m.group(1)}" if m else n
    m = re.fullmatch(r"(?:ether|eth|port|ge-?|lan)?(\d+)", n, re.I)
    return m.group(1) if m else n


def port_row(ctx: Ctx, sw: inv.Switch, xs: Sequence[float], y: float, bottom: float, card: str | None) -> None:
    """Jacks of a switch at ``y`` (number above, VLAN ticks below, the peer's name at ``bottom``)."""
    for p, cx in zip(sw.ports, xs):
        w = 60 if p.is_sfp else 48
        unt, tagged = p.untagged, p.tagged
        if p.unused:
            fill = ctx.c("jack-free")
            stroke = ctx.vc(unt) if unt and not tagged else ctx.trunk_cable
        elif not unt and not tagged:
            fill, stroke = ctx.tint(ctx.c("unknown"), 0.27), ctx.c("unknown")
        elif unt and not tagged:
            fill, stroke = ctx.tint(ctx.vc(unt), 0.33), ctx.vc(unt)
        else:
            fill, stroke = ctx.c("jack"), ctx.trunk_cable
        key = f"{sw.id}-{p.name}"
        jack(ctx, f"port-{key}", cx - w / 2, y, w, fill, stroke, p.is_sfp)
        ctx.text(f"port-{key}-num", cx, y - 7, port_label(p), 11, ctx.c("muted"), 500, mono=True, anchor="middle",
                 inside=card)
        ticks(ctx, f"port-{key}", cx, y + 41, unt, tagged)
        label = p.short or ctx.peer_name(p.to) or ""
        ctx.text(f"port-{key}-to", cx, bottom - 9, label, 10.5, ctx.c("faint") if p.unused else ctx.c("muted"), 500,
                 anchor="middle", inside=card)


# ------------------------------------------------------------------------------------------------ tiles
HW_W, HW_H = 250, 58


def _fit(ctx: Ctx, s: str | None, size: float, avail: float, weight: int = 400) -> float:
    w = ctx.w(s, size, weight)
    return round(min(size, size * avail / w), 2) if w > 0 else size


def hw_tile(ctx: Ctx, key: str, x: float, y: float, w: float, hw: inv.Hw) -> float:
    """Hardware part: tan bar on the left, glyph, LABEL, value (bold), sub line; long text shrinks to fit."""
    tid = ctx.rect(f"hw-{key}", x, y, w, HW_H, ctx.c("hw-bg"), ctx.c("hw-border"), 1.2, r=11, cls="hl-hw")
    ctx.rect(f"hw-{key}-bar", x + 1, y + 12, 4, HW_H - 24, ctx.c("hw"), None, r=2, cls="hl-hw-bar")
    ctx.icon(f"hw-{key}-icon", hw.icon, x + 12, y + 15, 28)
    ctx.text(f"hw-{key}-label", x + 50, y + 17, hw.label.upper(), 10, ctx.c("hw"), 700, tracking=0.13, inside=tid)
    ctx.text(f"hw-{key}-value", x + 50, y + 35, hw.value, _fit(ctx, hw.value, 15.5, w - 62, 700), ctx.c("text"), 700,
             inside=tid)
    if hw.sub:
        ctx.text(f"hw-{key}-sub", x + 50, y + 50, hw.sub, _fit(ctx, hw.sub, 10.5, w - 60), ctx.c("muted"), inside=tid)
    return HW_H


SVC_W, SVC_H = 190, 50


def service_width(ctx: Ctx, s: inv.Item) -> float:
    return max(SVC_W, 44 + max(ctx.w(s.name, 14, 700), ctx.w(s.note, 11.5)) + 12)


def service_tile(ctx: Ctx, key: str, x: float, y: float, w: float, s: inv.Item) -> float:
    """A service on a device: icon, name, note."""
    tid = ctx.rect(f"svc-{key}", x, y, w, SVC_H, ctx.c("chip"), ctx.c("border"), 1, r=9, cls="hl-service")
    ctx.icon(f"svc-{key}-icon", s.icon, x + 9, y + 12, 26)
    ctx.text(f"svc-{key}-name", x + 44, y + 22, s.name, 14, ctx.c("text"), 700, inside=tid)
    if s.note:
        ctx.text(f"svc-{key}-note", x + 44, y + 39, s.note, 11.5, ctx.c("muted"), inside=tid)
    return SVC_H


def section_label(ctx: Ctx, id: str, x: float, y: float, s: str, inside: str | None = None) -> None:
    """Small spaced capitals in the hardware colour (HARDWARE, SERVICES, group names)."""
    ctx.text(id, x, y, s.upper(), 11.5, ctx.c("hw"), 700, tracking=0.12, inside=inside)


# ------------------------------------------------------------------------------------------------ guests (chips)
CHIP_H, APP_ROW = 64, 21


def chip_height(g: inv.Guest) -> float:
    """A guest chip: 64 px, or a header plus one 21 px row per app."""
    return 46 + len(g.apps) * APP_ROW + 8 if g.apps else CHIP_H


def docker_badge(ctx: Ctx, id: str, cx: float, cy: float) -> None:
    """The Docker whale on a chip corner: this container runs its apps as Docker containers."""
    ctx.rect(f"{id}-docker", cx - 12, cy - 12, 24, 24, ctx.c("panel"), ctx.c("docker"), 1.2, r=12, cls="hl-docker")
    ctx.icon(f"{id}-docker-icon", "docker", cx - 8.5, cy - 8.5, 17)


def _id_lines(g: inv.Guest) -> tuple[str, str | None]:
    """The chip's right-hand column: ``CT 152`` / ``.152``; a namespace shows ``ns`` and no address unless given."""
    node = f" · {g.node}" if g.node else ""
    if g.kind == "ns":
        return f"ns{node}", g.ip
    return f"{g.kind} {g.id}{node}", g.ip or (f".{g.id}" if str(g.id).isdigit() else None)


def _chip_ids(ctx: Ctx, key: str, x: float, y: float, w: float, h: float, g: inv.Guest, zone_vlan: str | None,
              card: str | None) -> None:
    first, second = _id_lines(g)
    ctx.text(f"chip-{key}-id", x + w - 12, y + 21, first, 12, ctx.c("faint"), 500, mono=True, anchor="end", inside=card)
    if second:
        ctx.text(f"chip-{key}-ip", x + w - 12, y + 37, second, 11, ctx.c("faint"), 500, mono=True, anchor="end",
                 inside=card)
    if g.vlan and g.vlan != zone_vlan:
        ctx.rect(f"chip-{key}-vlan", x, y + 8, 4, h - 16, ctx.vc(g.vlan), None, r=2, cls="hl-vlan-bar")


def _ids_width(ctx: Ctx, g: inv.Guest) -> float:
    first, second = _id_lines(g)
    return max(ctx.w(first, 12, 500, True), ctx.w(second, 11, 500, True))


def chip_min_width(ctx: Ctx, g: inv.Guest) -> float:
    """Narrowest chip that fits the guest's text next to its id column."""
    ids = _ids_width(ctx, g) + 24
    if g.apps:
        rows = max((38 + max(ctx.w(a.name, 12.5, 700), 90) + 12 +
                    (ctx.w(ctx.fqdn(a.host), 11, 500, True) if a.host else ctx.w(a.note, 11.5)) for a in g.apps), default=0)
        return max(rows + 12, 14 + max(ctx.w(g.name, 14.5, 700), ctx.w(g.note, 11.5)) + ids)
    n = len(g.icons)
    nx = 12 + 46 + 10 if n == 4 else 10 + n * ((32 if n == 1 else 26) + 4) + 6
    host, _, _ = ctx.hostname(g)
    host_w = ctx.w(host, 11.5, 500, True) + (8 + ctx.w("LAN", 9.5, 500, True) + 8 if g.exposure == "local" and host else 0)
    return nx + max(ctx.w(g.name, 14.5, 700), ctx.w(g.note, 11.5), host_w) + ids


def chip(ctx: Ctx, key: str, x: float, y: float, w: float, g: inv.Guest, zone_vlan: str | None = None) -> float:
    """A guest in a zone: icons, name, note, hostname (+ LAN pill), ``CT|VM <id>`` and the address on the right; a
    guest with ``apps`` is one taller card with a row per app. Returns the height."""
    h = chip_height(g)
    cid = ctx.rect(f"chip-{key}", x, y, w, h, ctx.c("chip"), ctx.c("border"), 1, r=9, cls="hl-chip")
    if g.apps:
        ctx.text(f"chip-{key}-name", x + 14, y + 22, g.name, 14.5, ctx.c("text"), 700, inside=cid)
        if g.note:
            ctx.text(f"chip-{key}-note", x + 14, y + 38, g.note, 11.5, ctx.c("muted"), inside=cid)
        name_w = max((ctx.w(a.name, 12.5, 700) for a in g.apps), default=0)
        hx = x + 38 + max(90.0, name_w) + 12
        for k, a in enumerate(g.apps):
            ry = y + 50 + k * APP_ROW
            ctx.icon(f"chip-{key}-app{k}-icon", a.icon, x + 14, ry, 17)
            ctx.text(f"chip-{key}-app{k}-name", x + 38, ry + 13, a.name, 12.5, ctx.c("text"), 700, inside=cid)
            if a.host:
                name = ctx.fqdn(a.host)
                ctx.text(f"chip-{key}-app{k}-host", hx, ry + 13, name, 11, ctx.c("link"), 500, mono=True,
                         href=a.url or f"https://{name}", inside=cid)
            elif a.note:
                ctx.text(f"chip-{key}-app{k}-note", hx, ry + 13, a.note, 11.5, ctx.c("muted"), inside=cid)
    else:
        icons = list(g.icons)
        if len(icons) == 4:  # 2 x 2 grid
            for k, ic in enumerate(icons):
                ctx.icon(f"chip-{key}-icon{k}", ic, x + 12 + (k % 2) * 23, y + 13 + (k // 2) * 21, 19)
            nx = x + 12 + 46 + 10
        else:
            isz = 32 if len(icons) == 1 else 26
            ix = x + 10
            for k, ic in enumerate(icons):
                ctx.icon(f"chip-{key}-icon{k}", ic, ix, y + (CHIP_H - isz) / 2, isz)
                ix += isz + 4
            nx = ix + 6
        ctx.text(f"chip-{key}-name", nx, y + 21, g.name, 14.5, ctx.c("text"), 700, inside=cid)
        if g.note:
            ctx.text(f"chip-{key}-note", nx, y + 37, g.note, 11.5, ctx.c("muted"), inside=cid)
        name, ncol, href = ctx.hostname(g, ctx.c("muted"))
        if name:
            hw = ctx.text(f"chip-{key}-host", nx, y + 54, name, 11.5, ncol or ctx.c("muted"), 500, mono=True, href=href,
                          inside=cid)
            if g.exposure == "local":
                ctx.pill(f"chip-{key}-lan", nx + hw + 8, y + 44, "LAN", ctx.c("muted"), 9.5, pad=4, h=14, inside=cid)
    _chip_ids(ctx, key, x, y, w, h, g, zone_vlan, cid)
    if g.docker and g.apps:
        docker_badge(ctx, f"chip-{key}", x + 2, y + 2)
    return h


# ------------------------------------------------------------------------------------------------ guest cards, pools
DISK_W = {"hdd": 30, "ssd": 44, "nvme": 96}


def disk(ctx: Ctx, id: str, kind: str, x: float, y: float) -> float:
    """One disk glyph with its top at ``y`` (a 40 px row); returns its width."""
    w = DISK_W.get(kind, 96)
    oy, h = {"hdd": (0, 40), "ssd": (6, 28)}.get(kind, (10, 20))
    ctx.shape("disk", id, x, y + oy, w, h, ctx.c("disk"), ctx.c("disk-edge"), 1.2, cls="hl-disk",
              variant=kind if kind in DISK_W else "nvme")
    return w


def _group_layout(ctx: Ctx, grp: inv.DiskGroup) -> tuple[float, float, float]:
    """(disk span, total width incl. labels, height below the row top) of a disk group."""
    disks = grp.count * (DISK_W.get(grp.kind, 96) + 7) - 7
    texts = max(ctx.w(grp.label, 12.5, 500), ctx.w(grp.sub, 11.5), ctx.w(grp.sub2, 11.5))
    lines = sum(1 for t in (grp.label, grp.sub, grp.sub2) if t)
    if grp.kind == "nvme":  # labels right of the stick
        return disks, disks + 8 + texts, max(40.0, 10 + lines * 15.5)
    return disks, max(disks, texts), 52 + lines * 15.5


def _pool_rows(ctx: Ctx, p: inv.Pool, w: float) -> list[list[tuple[inv.DiskGroup, float]]]:
    rows: list[list[tuple[inv.DiskGroup, float]]] = [[]]
    gx = 0.0
    inner = w - 28
    for grp in p.groups:
        disks, total, _ = _group_layout(ctx, grp)
        if rows[-1] and (gx + disks > inner or gx + total > inner + 10):
            rows.append([])
            gx = 0.0
        rows[-1].append((grp, gx))
        gx += total + 30
    return rows


def pool_height(ctx: Ctx, w: float, p: inv.Pool) -> float:
    rows = _pool_rows(ctx, p, w)
    hs = [max((_group_layout(ctx, g)[2] for g, _ in r), default=0) for r in rows]
    return 54 + sum(hs) + 12 * (len(hs) - 1) + 6


def pool(ctx: Ctx, key: str, x: float, y: float, w: float, p: inv.Pool) -> float:
    """A storage pool: name, layout, usage text, usage bar (warning colour at ``warn`` %), disk groups (wrapping)."""
    h = pool_height(ctx, w, p)
    pid = ctx.rect(f"pool-{key}", x, y, w, h, ctx.c("chip"), ctx.c("border"), 1, r=10, cls="hl-pool")
    nw = ctx.text(f"pool-{key}-name", x + 14, y + 24, p.name, 15.5, ctx.c("text"), 700, inside=pid)
    if p.layout:
        ctx.text(f"pool-{key}-layout", x + 14 + nw + 12, y + 24, p.layout, 12.5, ctx.c("muted"), inside=pid)
    if p.used:
        ctx.text(f"pool-{key}-used", x + w - 14, y + 24, p.used, 12, ctx.c("muted"), anchor="end", inside=pid)
    bw = w - 28
    ctx.rect(f"pool-{key}-track", x + 14, y + 34, bw, 8, ctx.c("border"), None, r=4, cls="hl-pool-track")
    bar = ctx.c("warn") if p.pct >= p.warn else ctx.vc(ctx.lab.vlans[0].key if ctx.lab.vlans else None)
    ctx.rect(f"pool-{key}-bar", x + 14, y + 34, max(bw * min(p.pct, 100) / 100, 8), 8, bar, None, r=4,
             cls="hl-pool-bar")
    ry = y + 54
    for r, row in enumerate(_pool_rows(ctx, p, w)):
        rh = 0.0
        for j, (grp, gx) in enumerate(row):
            gk = f"{key}-g{r}-{j}"
            dx = x + 14 + gx
            for n in range(grp.count):
                dx += disk(ctx, f"pool-{gk}-disk{n}", grp.kind, dx, ry) + 7
            span, _, gh = _group_layout(ctx, grp)
            rh = max(rh, gh)
            lines = [(t, 12.5 if i == 0 else 11.5, ctx.c("text") if i == 0 else ctx.c("muted"), 500 if i == 0 else 400)
                     for i, t in enumerate((grp.label, grp.sub, grp.sub2)) if t]
            if grp.kind == "nvme":
                tx, ty = x + 14 + gx + span + 8, ry + 14
            else:
                x0 = x + 14 + gx
                ctx.rect(f"pool-{gk}-bracket", x0, ry + 48, span, 1.2, ctx.c("disk-edge"), None, cls="hl-bracket")
                tx, ty = x0, ry + 66
            for i, (t, size, col, wt) in enumerate(lines):
                ctx.text(f"pool-{gk}-t{i}", tx, ty + i * 15.5, t, size, col, wt, inside=pid)
        ry += rh + 12
    return h


def guest_height(ctx: Ctx, w: float, g: inv.Guest) -> float:
    h = 84.0
    if g.pools:
        h += sum(pool_height(ctx, w - 28, p) + 8 for p in g.pools)
    if g.addons or g.addons_text:
        h += 36
    if g.footer:
        h += 22
    return h


def guest_card_min_width(ctx: Ctx, g: inv.Guest) -> float:
    pill = ctx.w(ctx.vlan_tag(g.vlan), 10.5, 500, True) + 12 if g.vlan else 0
    return max(60 + max(ctx.w(g.name, 17, 700) + 14 + pill, _addr_width(ctx, g.ip, g), ctx.w(g.note, 12.5)) + 16,
               60 + len(g.addons) * 34 + ctx.w(g.addons_text, 12) + 16 if g.addons else 0, 360)


def guest_card(ctx: Ctx, key: str, x: float, y: float, w: float, g: inv.Guest) -> float:
    """A VM/CT outside the zones: icon (+ badge), name, VLAN pill, IP · hostname, note; then its pools, add-on
    icons and a footer line. Returns the height."""
    h = guest_height(ctx, w, g)
    col = ctx.vc(g.vlan) if g.vlan else ctx.c("trunk-border")
    cid = ctx.rect(f"guest-{key}", x, y, w, h, ctx.c("panel"), ctx.tint(col, 0.6, ctx.c("panel")), 1.5, r=12,
                   cls="hl-guest")
    ctx.icon(f"guest-{key}-icon", g.icons[0] if g.icons else None, x + 16, y + 14, 34)
    if g.badge:
        ctx.rect(f"guest-{key}-badge-bg", x + 34, y + 33, 22, 22, ctx.c("panel"), None, r=11)
        ctx.icon(f"guest-{key}-badge", g.badge, x + 35, y + 34, 20)
    ctx.text(f"guest-{key}-name", x + 60, y + 32, g.name, 17, ctx.c("text"), 700, inside=cid)
    if g.vlan:
        ctx.pill(f"guest-{key}-vlan", x + w - 14, y + 16, ctx.vlan_tag(g.vlan), col, 10.5, anchor="end", inside=cid)
    addr(ctx, f"guest-{key}-addr", x + 60, y + 51, g.ip, g, col, inside=cid)
    if g.note:
        ctx.text(f"guest-{key}-note", x + 60, y + 69, g.note, 12.5, ctx.c("muted"), inside=cid)
    yy = y + 84
    for i, p in enumerate(g.pools):
        yy += pool(ctx, f"{key}-{i}", x + 14, yy, w - 28, p) + 8
    if g.addons or g.addons_text:
        ax = x + 18
        for i, ic in enumerate(g.addons):
            ctx.icon(f"guest-{key}-addon{i}", ic, ax, yy - 4, 26)
            ax += 34
        if g.addons_text:
            ctx.text(f"guest-{key}-addons", ax + 8, yy + 14, g.addons_text, 12, ctx.c("muted"), inside=cid)
        yy += 36
    if g.footer:
        ctx.text(f"guest-{key}-footer", x + 18, yy + 8, g.footer, 12, ctx.c("muted"), inside=cid)
    return h


# ------------------------------------------------------------------------------------------------ panels
def panel(ctx: Ctx, key: str, x: float, y: float, w: float, h: float, title: str | None = None,
          sub: str | None = None) -> str | None:
    """A side panel (Networks, Legend, Open to the internet, flows): title 19 px, optional sub line."""
    pid = ctx.rect(f"panel-{key}", x, y, w, h, ctx.c("panel"), ctx.c("border"), 1.4, r=14, cls="hl-panel")
    if title:
        ctx.text(f"panel-{key}-title", x + 20, y + 36, title, 19, ctx.c("text"), 700, inside=pid)
    if sub:
        ctx.text(f"panel-{key}-sub", x + 20, y + 56, sub, 12.5, ctx.c("muted"), inside=pid)
    return pid


def header(ctx: Ctx, x: float, right: float, title: str, watermark: str | None, date: str | None) -> None:
    ctx.text("title", x, 86, title, 46, ctx.c("text"), 700, cls="hl-title")
    if watermark:
        ctx.text("watermark", right, 74, watermark, 21, ctx.c("watermark"), 700, anchor="end")
    if date:
        ctx.text("date", right, 100, date, 16, ctx.c("muted"), anchor="end")


VLAN_ROW = 60


def vlan_table_height(lab: inv.Lab) -> float:
    return 70 + len(lab.vlans) * VLAN_ROW


def vlan_table(ctx: Ctx, x: float, y: float, w: float) -> float:
    """The Networks panel: one row per VLAN (colour bar, tag, name, subnet, note)."""
    h = vlan_table_height(ctx.lab)
    panel(ctx, "networks", x, y, w, h, "Networks")
    for i, v in enumerate(ctx.lab.vlans):
        col = ctx.accent(v.color)
        ry = y + 56 + i * VLAN_ROW
        rid = ctx.rect(f"vlan-{v.key}", x + 14, ry, w - 28, 52, ctx.c("chip"), ctx.tint(col, 0.33, ctx.c("chip")), 1,
                       r=9, cls="hl-vlan")
        ctx.rect(f"vlan-{v.key}-bar", x + 14, ry, 6, 52, col, None, r=3)
        ctx.text(f"vlan-{v.key}-tag", x + 32, ry + 22, v.tag, 13, col, 500, mono=True, inside=rid)
        ctx.text(f"vlan-{v.key}-name", x + 128, ry + 22, v.name, 15.5, ctx.c("text"), 700, inside=rid)
        if v.subnet:
            ctx.text(f"vlan-{v.key}-subnet", x + w - 28, ry + 22, v.subnet, 13.5, ctx.c("text"), 500, mono=True,
                     anchor="end", inside=rid)
        if v.note:
            ctx.text(f"vlan-{v.key}-note", x + 32, ry + 42, v.note, 12, ctx.c("muted"), inside=rid)
    return h


def vlan_table_min_width(ctx: Ctx) -> float:
    rows = [max(128 - 32 + ctx.w(v.name, 15.5, 700) + 24 + ctx.w(v.subnet, 13.5, 500, True), ctx.w(v.note, 12))
            for v in ctx.lab.vlans]
    return max(rows, default=0) + 32 + 28 + 14


# legend ----------------------------------------------------------------------------------------------------------
LEGEND_ROW = 27


def legend_rows(lab: inv.Lab) -> list[str]:
    """Legend entries this inventory needs, in a fixed order."""
    ports = [p for s in lab.switches for p in s.ports]
    guests = [g for s in lab.servers for g in list(s.guests) + [g for z in s.zones for gr in z.groups for g in gr.guests]]
    apps = [a for g in guests for a in g.apps]
    used = {
        "trunk": any(p.tagged for p in ports),
        "access": any(p.untagged and not p.tagged and not p.unused for p in ports),
        "wan": lab.isp is not None or lab.firewall is not None,
        "kvm": any(d.console for d in lab.devices),
        "net": bool(lab.remote or (lab.internet and lab.internet.cloud_services)),
        "speed": any(p.speed for p in ports),
        "public": any(g.host for g in guests) or any(a.host for a in apps),
        "internal": any(g.internal for g in guests) or any(getattr(e, "internal", None) for e in lab.devices + lab.servers + lab.switches),
        "lan": any(g.exposure == "local" and g.host for g in guests),
        "ticks": bool(ports),
        "share": any(f.shares for f in lab.flows),
    }
    return [k for k in ("trunk", "access", "wan", "kvm", "net", "speed", "public", "internal", "lan", "ticks", "share")
            if used[k]]


def legend_height(lab: inv.Lab) -> float:
    return 52 + len(legend_rows(lab)) * LEGEND_ROW + 8


def sample(ctx: Ctx, id: str, x: float, y: float, length: float, color: str, width: float,
           dash: tuple[float, float] | None = None) -> None:
    """A horizontal line sample centred on ``y`` drawn with rects (legend rows sit inside a panel, not edges)."""
    if dash is None:
        ctx.rect(id, x, y - width / 2, length, width, color, None)
        return
    on, off = dash
    k, px = 0, x
    while px < x + length - 0.5:
        ctx.rect(f"{id}-{k}", px, y - width / 2, min(on, x + length - px), width, color, None, r=width / 2 if on <= width else 0)
        px, k = px + on + off, k + 1


def legend(ctx: Ctx, x: float, y: float, w: float) -> float:
    """The legend: only the symbols this diagram uses."""
    rows = legend_rows(ctx.lab)
    h = legend_height(ctx.lab)
    pid = panel(ctx, "legend", x, y, w, h, "Legend")
    sx = x + 22
    tx = max(x + 162, sx + ctx.w(ctx.fqdn("app"), 12, 500, True) + 20 if "public" in rows else 0)
    keys = [v.key for v in ctx.lab.vlans if v.key.isdigit()] or [v.key for v in ctx.lab.vlans]
    first = keys[0] if keys else None
    wan = next((v.key for v in ctx.lab.vlans if v.key == "wan"), None)
    for i, k in enumerate(rows):
        ry = y + 66 + i * LEGEND_ROW
        t = None
        lid = f"legend-{k}"
        if k == "trunk":
            tw = ctx.speed_w("2.5G") + 3.4
            sample(ctx, lid, sx, ry, 50, ctx.trunk_cable, tw)
            sample(ctx, f"{lid}-core", sx, ry, 50, ctx.trunk_core, tw - 4.4)
            t = "802.1Q trunk (tagged VLANs)"
        elif k == "access":
            for j, c in enumerate(keys[:4]):
                ctx.rect(f"{lid}{j}", sx + j * 13, ry - 1.8, 9, 3.6, ctx.vc(c), None)
            t = "access port, colored by VLAN"
        elif k == "wan":
            sample(ctx, lid, sx, ry, 50, ctx.vc(wan) if wan else ctx.c("unknown"), 3)
            t = "WAN (ISP network)"
        elif k == "kvm":
            sample(ctx, lid, sx, ry, 50, ctx.c("muted"), 2, (5, 5))
            t = "KVM console (HDMI + USB)"
        elif k == "net":
            sample(ctx, lid, sx, ry, 50, ctx.c("muted"), 1.8, (1.8, 5.2))
            t = "over the internet (not a cable)"
        elif k == "speed":
            ctx.text(f"{lid}-t", sx, ry + 4.5, "line width = speed", 12.5, ctx.c("muted"), inside=pid)
            x0 = tx
            for lbl in ("10G", "2.5G", "1G", "100M"):
                ctx.rect(f"{lid}-{lbl}", x0, ry - ctx.speed_w(lbl) / 2, 26, ctx.speed_w(lbl), ctx.vc(first), None)
                x0 += 32 + ctx.text(f"{lid}-{lbl}-t", x0 + 32, ry + 4.5, lbl, 12, ctx.c("text"), 500, mono=True,
                                    inside=pid) + 20
        elif k == "public":
            ctx.text(f"{lid}-t", sx, ry + 4.5, ctx.fqdn("app"), 12, ctx.c("link"), 500, mono=True, inside=pid)
            t = "public via the reverse proxy"
        elif k == "internal":
            ctx.text(f"{lid}-t", sx, ry + 4.5, "name.internal", 12, ctx.tint(ctx.vc(first), 0.78, ctx.c("panel")),
                     mono=True, inside=pid)
            t = "local DNS, not proxied"
        elif k == "lan":
            ctx.pill(lid, sx, ry - 9, "LAN", ctx.c("muted"), 10, pad=5, h=17, inside=pid)
            t = "only from LAN / VPN"
        elif k == "ticks":
            for j, c in enumerate(keys[:3]):
                hh = 8 if j == 0 else 5
                ctx.rect(f"{lid}{j}", sx + j * 7, ry - 5 if j == 0 else ry - 2, 5, hh, ctx.vc(c), None, r=1)
            t = "port VLANs (tall = untagged)"
        elif k == "share":
            col = ctx.vc(first)
            ctx.rect(lid, sx, ry - 8, 22, 15, ctx.tint(col, 0.09, ctx.c("panel")), ctx.tint(col, 0.8, ctx.c("panel")), 1.2,
                     r=3, dash="4 3")
            t = "network share, bind-mounted"
        if t:
            ctx.text(f"{lid}-text", tx, ry + 4.5, t, 13, ctx.c("muted"), inside=pid)
    return h


# open to the internet -----------------------------------------------------------------------------------------------
FWD_ROW = 44


def forwards_height(lab: inv.Lab) -> float:
    return 84 + len(lab.port_forwards) * FWD_ROW


def forwards(ctx: Ctx, x: float, y: float, w: float, sub: str | None = None) -> float:
    """"Open to the internet": port, target, purpose and one pill per protocol."""
    h = forwards_height(ctx.lab)
    fw = ctx.lab.firewall.name if ctx.lab.firewall else "the router"
    panel(ctx, "forwards", x, y, w, h, "Open to the internet", sub or f"port forwards on {fw}")
    for i, r in enumerate(ctx.lab.port_forwards):
        ry = y + 72 + i * FWD_ROW
        rid = ctx.rect(f"fwd-{i}", x + 14, ry, w - 28, 38, ctx.c("chip"), ctx.c("border"), 1, r=8, cls="hl-forward")
        ctx.text(f"fwd-{i}-port", x + 26, ry + 24, r.port, 13, ctx.c("text"), 500, mono=True, inside=rid)
        tx = x + max(236.0, w * 0.41)
        ctx.text(f"fwd-{i}-to", tx, ry + 17, r.to, 13.5, ctx.c("text"), 700, inside=rid)
        if r.what:
            ctx.text(f"fwd-{i}-what", tx, ry + 32, r.what, 11.5, ctx.c("muted"), inside=rid)
        px = x + w - 24
        for pr in reversed([p.strip().upper() for p in r.proto.split("/") if p.strip()]):
            px -= ctx.pill(f"fwd-{i}-{pr.lower()}", px, ry + 9, pr, ctx.accent(ctx.c(pr.lower())), 11, anchor="end",
                           pad=7, h=20, inside=rid) + 6
    return h


# internet --------------------------------------------------------------------------------------------------------
CLOUD_W, CLOUD_H = 330, 150


def cloud(ctx: Ctx, cx: float, top: float, note: str | None) -> tuple[float, float]:
    """The internet cloud centred on ``cx`` with its top at ``top``; returns (bottom, y of the text centre)."""
    cid = ctx.shape("cloud", "internet", cx - CLOUD_W / 2, top, CLOUD_W, CLOUD_H, ctx.c("cloud"), ctx.c("cloud-border"),
                    2.5, cls="hl-cloud")
    ty = top + CLOUD_H * 0.6
    ctx.text("internet-title", cx, ty, "Internet", 26, ctx.c("text"), 700, anchor="middle", inside=cid)
    if note:
        ctx.text("internet-note", cx, ty + 26, note, 13, ctx.c("muted"), anchor="middle", inside=cid)
    return top + CLOUD_H, ty


CS_H = 44


def cloud_card(ctx: Ctx, key: str, x: float, y: float, w: float, s: inv.Item) -> str | None:
    rid = ctx.rect(f"cloud-{key}", x, y, w, CS_H, ctx.c("panel2"), ctx.c("border"), 1, r=10, cls="hl-cloud-service")
    ctx.icon(f"cloud-{key}-icon", s.icon, x + 10, y + 9, 26)
    ctx.text(f"cloud-{key}-name", x + 46, y + 20, s.name, 14, ctx.c("text"), 700, inside=rid)
    if s.note:
        ctx.text(f"cloud-{key}-note", x + 46, y + 36, s.note, 12, ctx.c("muted"), inside=rid)
    return rid


REMOTE_W, REMOTE_H = 300, 84


def remote_width(ctx: Ctx, r: inv.Item) -> float:
    return max(REMOTE_W, 66 + max(ctx.w(r.name, 18, 700), ctx.w(r.note, 13)) + 20)


def remote_card(ctx: Ctx, x: float, y: float, w: float, r: inv.Item, color: str) -> str | None:
    rid = ctx.rect("remote", x, y, w, REMOTE_H, ctx.c("panel"), ctx.tint(color, 0.67, ctx.c("panel")), 1.6, r=12,
                   cls="hl-remote")
    ctx.icon("remote-icon", r.icon, x + 16, y + 22, 38)
    ctx.text("remote-name", x + 66, y + 38, r.name, 18, ctx.c("text"), 700, inside=rid)
    if r.note:
        ctx.text("remote-note", x + 66, y + 60, r.note, 13, ctx.c("muted"), inside=rid)
    return rid


# SSIDs on an access point -----------------------------------------------------------------------------------------
def ssids_for(lab: inv.Lab, device_id: str) -> list[inv.Ssid]:
    """SSIDs shown on a device: those naming it as ``ap``, else (unassigned ones) on the first access point."""
    first_ap = next((d.id for d in lab.devices if "access point" in (d.type or "").lower()), None)
    return [s for s in lab.ssids if (s.ap or first_ap) == device_id]


def ssid_height(ssids: Sequence[inv.Ssid]) -> float:
    return 22 + len(ssids) * 17 + 8 if ssids else 0


def ssid_list(ctx: Ctx, key: str, x: float, y: float, ssids: Sequence[inv.Ssid], card: str | None) -> None:
    """``SSIDs`` and one line per network: dot, name (redacted when asked), VLAN tag or PPSK dots."""
    ctx.text(f"ssids-{key}", x + 18, y, "SSIDs", 11, ctx.c("faint"), 700, tracking=0.11, inside=card)
    for i, s in enumerate(ssids):
        name = s.redacted if (ctx.lab.redact.ssid_names and not ctx.unredacted and s.redacted) else s.name
        if ctx.lab.redact.ssid_names and not ctx.unredacted and not s.redacted:
            name = f"SSID {i + 1}"
        col = ctx.vc(s.vlan) if s.vlan else ctx.trunk_cable
        sy = y + 10 + i * 17
        ctx.rect(f"ssids-{key}-{i}-dot", x + 20, sy + 1, 8, 8, col, None, r=4)
        ctx.text(f"ssids-{key}-{i}-name", x + 36, sy + 9, name, 13, ctx.c("text"), 500, inside=card)
        if s.vlans:
            ctx.text(f"ssids-{key}-{i}-ppsk", x + 150, sy + 9, "PPSK", 11, ctx.trunk_cable, 700, mono=True, inside=card)
            for j, k in enumerate(s.vlans):
                ctx.rect(f"ssids-{key}-{i}-v{j}", x + 190 + j * 13, sy + 0.5, 9, 9, ctx.vc(k), None, r=4.5)
        elif s.vlan:
            ctx.text(f"ssids-{key}-{i}-vlan", x + 150, sy + 9, ctx.vlan_tag(s.vlan), 12, col, 500, mono=True,
                     inside=card)


# zones -----------------------------------------------------------------------------------------------------------
def zone_panel(ctx: Ctx, key: str, x: float, y: float, w: float, h: float, z: inv.Zone) -> str | None:
    """A VLAN zone inside a server: tinted panel, VLAN pill top-right, note line."""
    col = ctx.vc(z.vlan)
    zid = ctx.rect(f"zone-{key}", x, y, w, h, ctx.tint(col, 0.05, ctx.c("server-bg")),
                   ctx.tint(col, 0.53, ctx.c("server-bg")), 1.5, r=14, cls="hl-zone")
    ctx.pill(f"zone-{key}-vlan", x + w - 14, y + 16, ctx.vlan_tag(z.vlan), col, 10.5, anchor="end", inside=zid)
    if z.note:
        ctx.text(f"zone-{key}-note", x + 18, y + 31, z.note, 12.5, ctx.c("muted"), inside=zid)
    return zid


def context(d: Diagram, *, theme: Any = None, vlans: Sequence[dict[str, Any]] = (), domain: str | None = None) -> Ctx:
    """Draw homelab blocks into a plain diagram: ``ctx = context(d, vlans=[{"key": "10", "name": "LAN", ...}])``, then
    ``folder_card(ctx, ...)``, ``port_row(ctx, ...)``, ``ctx.cable(...)``, ``hw_tile(ctx, ...)``, ``chip(ctx, ...)``.
    Colours come from ``theme`` (default: the homelab theme) or, for a theme without a homelab section, its palette."""
    from ..theme import Theme

    th = theme if isinstance(theme, Theme) else Theme.load(theme or "homelab")
    lab = inv.load({"vlans": list(vlans), "meta": {"domain": domain} if domain else {}})
    return Ctx.make(d, th, lab)


def theme_json(theme: Any) -> str:
    """The theme as the Rust packer reads it (``spinagram_core.homelab_plan``): the font file per role and weight
    (``Ctx.font`` resolved for 100..900, ``null`` when the theme has no file), the bundled glyph fallbacks, and what
    :meth:`Ctx.make` derives from the theme (palette, accent limit, cable widths, trunk colours). The crate never
    reads theme files."""
    import json

    from ..text import BUNDLED

    ctx = Ctx.make(None, theme, inv.Lab())
    th = ctx.theme

    def files(mono: bool) -> dict[str, str | None]:
        role = MONO if mono and th.get("fonts", "mono") else SANS
        return {str(w): (str(f.file) if f.file is not None else None)
                for w in range(100, 1000, 100) for f in [th.font(role, w)]}

    return json.dumps({"fonts": {"body": files(False), "mono": files(True)},
                       "fallbacks": [str(p) for _, p in BUNDLED if p.exists()], "palette": ctx.pal,
                       "max_luminance": ctx.max_lum, "speeds": ctx.speeds, "trunk_cable": ctx.trunk_cable,
                       "trunk_core": ctx.trunk_core}, sort_keys=True)
