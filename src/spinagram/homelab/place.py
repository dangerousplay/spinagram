"""The homelab packer: where every block of a :class:`~spinagram.homelab.inventory.Lab` goes.

:func:`plan` is a pure function of the inventory and a measuring :class:`~spinagram.homelab.blocks.Ctx`: it returns
a :class:`Plan` (rectangles and cable polylines, no model elements). The skeleton follows the reference design:

- header band; a left column (Networks, Legend) and a right column (cloud services, Open to the internet, flows);
- a centre chain, top-down: internet cloud (remote access card to its left), ISP box, firewall, switch;
- a device row under the switch, devices in the order of their switch ports, cabled through lanes that never cross
  (a port further right takes a deeper lane when its cable runs left, and the mirror for cables running right);
- full-width server cards: hardware column, guests column, VLAN zones with groups split into balanced columns.
"""
from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any

from . import blocks as B
from . import inventory as inv

M = 40           # canvas margin
GAP = 20         # gap between stacked panels
COL_GAP = 60     # side column ↔ centre chain
LANE0, LANE = 22, 20  # first cable lane below the switch, lane pitch
DEV_GAP = 40


@dataclass
class Rect:
    x: float
    y: float
    w: float
    h: float

    @property
    def right(self) -> float:
        return self.x + self.w

    @property
    def bottom(self) -> float:
        return self.y + self.h


@dataclass
class Cable:
    id: str
    pts: list[tuple[float, float]]
    speed: str | None
    vlan: str | None = None
    trunk: bool = False
    bridge: bool = False
    src: tuple[str, str] | None = None   # (entity key, side): the card it starts on
    dst: tuple[str, str] | None = None
    tag: tuple[float, float, str] | None = None  # speed tag (x, baseline y, anchor)


@dataclass
class ZonePlan:
    rect: Rect
    zone: inv.Zone
    columns: list[tuple[float, float, list[inv.Group]]]  # (x, width, groups)


@dataclass
class ServerPlan:
    server: inv.Server
    rect: Rect                     # body (the tab sits above)
    hw: list[Rect] = field(default_factory=list)
    guests: list[tuple[Rect, inv.Guest]] = field(default_factory=list)
    zones: list[ZonePlan] = field(default_factory=list)


@dataclass
class Plan:
    W: float
    H: float = 0
    cx: float = 0
    networks: Rect | None = None
    legend: Rect | None = None
    cloud_top: float = 0
    cloud_bottom: float = 0
    remote: Rect | None = None
    cloud_services: list[Rect] = field(default_factory=list)
    forwards: Rect | None = None
    flows: list[Rect] = field(default_factory=list)
    isp: Rect | None = None
    isp_ports: list[tuple[float, inv.IspPort]] = field(default_factory=list)
    wan_x: float | None = None
    firewall: Rect | None = None
    fw_hw: list[Rect] = field(default_factory=list)
    fw_services: list[Rect] = field(default_factory=list)
    fw_uplinks: list[tuple[float, inv.Port]] = field(default_factory=list)
    switches: dict[str, Rect] = field(default_factory=dict)
    port_x: dict[tuple[str, str], float] = field(default_factory=dict)
    devices: dict[str, Rect] = field(default_factory=dict)
    servers: list[ServerPlan] = field(default_factory=list)
    cables: list[Cable] = field(default_factory=list)
    lines: list[dict[str, Any]] = field(default_factory=list)  # logical (dotted) and console (dashed) lines
    lacp: tuple[float, float, str] | None = None               # (x, y, label) of the firewall uplink bundle

    def rects(self) -> list[tuple[str, Rect]]:
        """Every top-level rectangle (for overlap checks), cards including their folder tab."""
        out: list[tuple[str, Rect]] = []
        for name in ("networks", "legend", "remote", "forwards"):
            r = getattr(self, name)
            if r is not None:
                out.append((name, r))
        out += [(f"cloud-{i}", r) for i, r in enumerate(self.cloud_services)]
        out += [(f"flow-{i}", r) for i, r in enumerate(self.flows)]
        out.append(("cloud", Rect(self.cx - B.CLOUD_W / 2, self.cloud_top, B.CLOUD_W, B.CLOUD_H)))
        tabbed = [("isp", self.isp), ("firewall", self.firewall)] + [(f"switch-{k}", r) for k, r in self.switches.items()] + \
            [(f"device-{k}", r) for k, r in self.devices.items()] + [(f"server-{s.server.id}", s.rect) for s in self.servers]
        for name, r in tabbed:
            if r is not None:
                out.append((name, Rect(r.x, r.y - B.TAB, r.w, r.h + B.TAB)))
        return out


# --------------------------------------------------------------------------------------------------- helpers
def _balanced(heights: list[float], k: int) -> list[int]:
    """Split ``heights`` (in order) into at most ``k`` contiguous runs minimising the tallest run; returns the run
    start indices. Ties prefer earlier breaks (deterministic)."""
    n = len(heights)
    k = max(1, min(k, n))
    pre = [0.0]
    for h in heights:
        pre.append(pre[-1] + h)
    inf = float("inf")
    best = [[inf] * (n + 1) for _ in range(k + 1)]
    cut = [[0] * (n + 1) for _ in range(k + 1)]
    best[0][0] = 0.0
    for j in range(1, k + 1):
        for i in range(1, n + 1):
            for s in range(j - 1, i):
                v = max(best[j - 1][s], pre[i] - pre[s])
                if v < best[j][i] - 1e-9:
                    best[j][i], cut[j][i] = v, s
    j = min(range(1, k + 1), key=lambda jj: (best[jj][n], jj))
    starts, i = [], n
    while j > 0:
        s = cut[j][i]
        starts.append(s)
        i, j = s, j - 1
    return sorted(starts)


def _group_height(g: inv.Group) -> float:
    return 22 + sum(B.chip_height(x) + 7 for x in g.guests) + 14


def _segments(pts: list[tuple[float, float]]) -> list[tuple[tuple[float, float], tuple[float, float]]]:
    return list(zip(pts, pts[1:]))


def _cross(a: tuple, b: tuple) -> bool:
    """Do two axis-aligned segments cross (a proper crossing, not a shared end point)?"""
    (ax0, ay0), (ax1, ay1) = a
    (bx0, by0), (bx1, by1) = b
    a_h, b_h = ay0 == ay1, by0 == by1
    if a_h == b_h:
        return False
    h, v = (a, b) if a_h else (b, a)
    (hx0, hy), (hx1, _) = h
    (vx, vy0), (_, vy1) = v
    return (min(hx0, hx1) < vx < max(hx0, hx1)) and (min(vy0, vy1) < hy < max(vy0, vy1))


def cables_cross(a: list[tuple[float, float]], b: list[tuple[float, float]]) -> bool:
    return any(_cross(s, t) for s in _segments(a) for t in _segments(b))


def _flow_height() -> Any:
    import importlib.util

    if importlib.util.find_spec("spinagram.homelab.flow") is None:  # flow panels land with their module
        return None
    from .flow import flow_height

    return flow_height


# --------------------------------------------------------------------------------------------------- plan
def plan(lab: inv.Lab, ctx: B.Ctx, width: float = 2400) -> Plan:
    """Place every block of ``lab``; ``ctx`` measures (its diagram is ignored)."""
    m = ctx.measuring()
    p = Plan(W=width)
    links = inv.port_links(lab)
    sw0 = lab.switches[0] if lab.switches else None

    # side columns -------------------------------------------------------------------------------------------
    has_left = bool(lab.vlans) or bool(B.legend_rows(lab))
    lw = max(500.0, B.vlan_table_min_width(m)) if has_left else 0.0
    cs = lab.internet.cloud_services if lab.internet else []
    has_right = bool(cs or lab.port_forwards or (lab.flows and _flow_height()))
    rw = 570.0 if has_right else 0.0

    # centre chain widths (they decide the canvas width) --------------------------------------------------
    sw_info = max(B.card_size(m, sw0)[0], 300.0) if sw0 else 0
    sw_w = (sw_info + 20 + B.ports_width(sw0) + 40) if sw0 else 0
    fw = lab.firewall
    svc_w = max([B.service_width(m, s) for s in fw.services] or [B.SVC_W]) if fw else 0
    n_svc_cols = min(3, len(fw.services)) if fw else 0
    fw_w = 0.0
    if fw:
        fw_w = max(B.card_size(m, fw)[0], 16 + 200 + 30 + (n_svc_cols * svc_w + (n_svc_cols - 1) * 9 if n_svc_cols else 0) + 16)
    isp = lab.isp
    isp_info = B.card_size(m, isp)[0] - 20 if isp and not isp.stub else 0
    n_lan = max(len(isp.ports) - 1, 0) if isp and not isp.stub else 0
    isp_w = (isp_info + 22 + 22 + 64 + max(n_lan - 1, 0) * 52 + 22 + 30) if isp and not isp.stub else 340
    half = max(sw_w, fw_w, isp_w, B.CLOUD_W) / 2
    left_half = max(half, B.CLOUD_W / 2 + 50 + B.remote_width(m, lab.remote)) if lab.remote else half
    left_edge = M + lw + COL_GAP if has_left else M
    right_room = rw + COL_GAP if has_right else 0
    need = left_edge + left_half + half + right_room + M
    W = max(width, need)
    p.W = W
    cl, cr = left_edge, W - M - right_room
    cx = round(min(max(W / 2, cl + left_half), cr - half))  # the page centre, unless the columns push it
    p.cx = cx

    # left column ---------------------------------------------------------------------------------------------
    left_bottom = 0.0
    if has_left:
        y = 150.0
        if lab.vlans:
            p.networks = Rect(M, y, lw, B.vlan_table_height(lab))
            y = p.networks.bottom + GAP
        if B.legend_rows(lab):
            p.legend = Rect(M, y, lw, B.legend_height(lab))
            y = p.legend.bottom + GAP
        left_bottom = y - GAP

    # right column --------------------------------------------------------------------------------------------
    right_bottom = 0.0
    if has_right:
        rx, y = W - M - rw, 120.0
        for _ in cs:
            p.cloud_services.append(Rect(rx, y, rw, B.CS_H))
            y += B.CS_H + 10
        if cs:
            y += GAP - 10
        if lab.port_forwards:
            p.forwards = Rect(rx, y, rw, B.forwards_height(lab))
            y = p.forwards.bottom + GAP
        flow_height = _flow_height()
        for f in lab.flows if flow_height else []:
            p.flows.append(Rect(rx, y, rw, flow_height(m, f, rw)))
            y = p.flows[-1].bottom + GAP
        right_bottom = y - GAP

    # internet, remote access --------------------------------------------------------------------------------
    p.cloud_top = 92.0
    p.cloud_bottom = p.cloud_top + B.CLOUD_H
    if lab.remote:
        rwid = B.remote_width(m, lab.remote)
        p.remote = Rect(cx - B.CLOUD_W / 2 - 50 - rwid, p.cloud_bottom - 30 - B.REMOTE_H / 2, rwid, B.REMOTE_H)
        p.lines.append({"id": "remote", "pts": [(p.remote.right, p.remote.y + 42), (cx - B.CLOUD_W / 2 + 18, p.remote.y + 42)],
                        "color": ("vlan", "vpn"), "width": 1.8, "dash": "2 5", "src": ("remote", "right"),
                        "dst": ("internet", "left")})
    for i, r in enumerate(p.cloud_services):
        y = r.y + r.h / 2
        right = cx + B.CLOUD_W / 2
        if p.cloud_top + 0.45 * B.CLOUD_H < y < p.cloud_bottom - 12:  # straight across from the cloud's side
            pts, src = [(right, y), (r.x, y)], ("internet", "right")
        else:  # from the cloud's top or bottom, then across
            bx = right - 60
            edge = p.cloud_top + 0.45 * B.CLOUD_H if y < p.cloud_top + 0.45 * B.CLOUD_H else p.cloud_bottom
            side = "top" if edge < p.cloud_bottom else "bottom"
            pts, src = [(bx, edge), (bx, y), (r.x, y)], ("internet", side)
        p.lines.append({"id": f"cloud-{i}", "pts": pts, "color": ("c", "faint"), "width": 1.6, "dash": "2 5",
                        "src": src, "dst": (f"cloud-{i}", "left")})

    y = p.cloud_bottom + 70  # speed labels sit between the cloud and the ISP
    # ISP ---------------------------------------------------------------------------------------------------
    if isp:
        if isp.stub:
            p.isp = Rect(cx - 170, y + B.TAB, 340, 62)
            p.wan_x = cx
        else:
            body_y = y + B.TAB
            p.isp = Rect(cx - isp_info - 22, body_y, isp_w, 104)
            uplink = next((q for q in isp.ports if q.kind == "coax"), isp.ports[0] if isp.ports else None)
            k = 0
            for q in isp.ports:
                if q is uplink:
                    p.isp_ports.append((cx, q))
                else:
                    p.isp_ports.append((cx + 64 + k * 52, q))
                    k += 1
            fwp = next((x for x, q in p.isp_ports if q.name == isp.firewall_port), None)
            p.wan_x = fwp if fwp is not None else (p.isp_ports[1][0] if len(p.isp_ports) > 1 else cx)
        y = p.isp.bottom + 46
    else:
        p.wan_x = cx if fw else None

    # switch first (horizontal), so the firewall's uplink jacks sit above their switch ports ------------------
    sw_rect = None
    if sw0:
        sw_rect = Rect(cx - sw_w / 2, 0, sw_w, 112)
        for xx, q in zip(B.port_xs(sw0, sw_rect.x + sw_info + 20), sw0.ports):
            p.port_x[(sw0.id, q.name)] = xx
    if fw:
        ups = [q for q in (sw0.ports if sw0 else []) if fw and inv.entity_ids(lab).get(inv._ref(q.to or "")) == fw.id]
        p.fw_uplinks = [(p.port_x[(sw0.id, q.name)], q) for q in ups] if sw0 else []
        rows = -(-len(fw.services) // 3) if fw.services else 0
        content = max(106 + len(fw.hw) * 64, 106 + rows * 58)
        h = content + (70 if p.fw_uplinks else 10)
        w = fw_w
        x = cx - w / 2
        tab = B.tab_width(m, fw.name, fw.type)
        xs = [u for u, _ in p.fw_uplinks]
        lo = min([x] + [u - 60 for u in xs] + ([p.wan_x - tab - 50] if p.wan_x is not None else []))
        hi = max([x + w] + [u + 60 for u in xs] + ([p.wan_x + 120] if p.wan_x is not None else []))
        p.firewall = Rect(lo, y + B.TAB, hi - lo, h)
        hx, hy = p.firewall.x + 16, p.firewall.y + 106
        p.fw_hw = [Rect(hx, hy + i * 64, 200, B.HW_H) for i in range(len(fw.hw))]
        sx = p.firewall.x + 246
        p.fw_services = [Rect(sx + (i % 3) * (svc_w + 9), hy + (i // 3) * 58, svc_w, B.SVC_H) for i in range(len(fw.services))]
        if isp and p.wan_x is not None:
            p.cables.append(Cable("wan", [(p.wan_x, p.isp.bottom), (p.wan_x, p.firewall.y)], "1G",
                                  vlan=isp.vlan or ("wan" if lab.vlan("wan") else None),
                                  src=("isp", "bottom"), dst=("firewall", "top"), tag=(p.wan_x + 6, (p.isp.bottom + p.firewall.y) / 2 + 4, "start")))
        y = p.firewall.bottom + (92 if len(p.fw_uplinks) > 1 else 60)

    # switch (vertical) and its device row ---------------------------------------------------------------------
    servers_top = max(left_bottom, right_bottom, y) + 60
    if sw0 and sw_rect is not None:
        sw_rect.y = y + B.TAB
        p.switches[sw0.id] = sw_rect
        for i, (ux, q) in enumerate(p.fw_uplinks):
            p.cables.append(Cable(f"uplink-{i}", [(ux, p.firewall.bottom), (ux, sw_rect.y)], q.speed, trunk=bool(q.tagged),
                                  vlan=q.untagged, src=("firewall", "bottom"), dst=(f"switch-{sw0.id}", "top")))
        if len(p.fw_uplinks) > 1:
            xs = [u for u, _ in p.fw_uplinks]
            sp = p.fw_uplinks[0][1].speed or ""
            p.lacp = ((min(xs) + max(xs)) / 2, (p.firewall.bottom + sw_rect.y) / 2,
                      f"LACP · {'dual' if len(xs) == 2 else len(xs)} {sp}".strip())
        servers_top = _device_row(p, lab, m, sw0, sw_rect, links, left_bottom, right_bottom)
    # servers ----------------------------------------------------------------------------------------------
    ys = servers_top
    for srv in lab.servers:
        sp = _server(m, lab, srv, Rect(M, ys + B.TAB, W - 2 * M, 0))
        p.servers.append(sp)
        ys = sp.rect.bottom + 60
    _server_cables(p, lab, links)
    bottoms = [r.bottom for _, r in p.rects()]
    p.H = max(bottoms + [left_bottom, right_bottom]) + M
    return p


def _device_row(p: Plan, lab: inv.Lab, m: B.Ctx, sw: inv.Switch, sw_rect: Rect, links: dict[str, tuple[str, str]],
                left_bottom: float, right_bottom: float) -> float:
    """Place the devices cabled to ``sw`` in one row, route their cables; returns the top of the server band."""
    order = {q.name: i for i, q in enumerate(sw.ports)}
    ports_of: dict[str, list[inv.Port]] = {}
    for q in sw.ports:
        eid = inv.entity_ids(lab).get(inv._ref(q.to or ""))
        if eid and eid not in (lab.firewall.id if lab.firewall else None, sw.id):
            ports_of.setdefault(eid, []).append(q)
    for eid, (sid, pn) in links.items():  # explicit ``port:`` links
        if sid == sw.id and all(q.name != pn for q in ports_of.get(eid, [])):
            ports_of.setdefault(eid, []).append(next(q for q in sw.ports if q.name == pn))
    devices = {d.id: d for d in lab.devices}
    servers = {s.id for s in lab.servers}
    targets = sorted((eid for eid in ports_of if eid in devices or eid in servers),
                     key=lambda e: min(order[q.name] for q in ports_of[e]))
    # sizes
    sizes: dict[str, tuple[float, float]] = {}
    for eid in targets:
        if eid in devices:
            d = devices[eid]
            ss = B.ssids_for(lab, eid)
            w, h = B.card_size(m, d, extra_lines=B.ssid_height(ss) + (16 if ss else 0))
            n = len(ports_of[eid])
            w = max(w, B.tab_width(m, d.name, d.type) + 34 + (n - 1) * 54 + 40, 280.0 if ss else 0)
            sizes[eid] = (w, h)
        else:
            sizes[eid] = (0.0, 0.0)  # a channel down to the server band
    total = sum(w for w, _ in sizes.values()) + DEV_GAP * max(len(targets) - 1, 0)
    sb = sw_rect.bottom
    # cables: first pass with provisional x to count lanes
    xs: dict[str, float] = {}
    W = p.W
    lane_base = sb
    dy_min = sb + LANE0 + LANE + B.TAB + 6  # the highest the row can sit
    lo = M if left_bottom < dy_min - B.TAB - 30 else p.networks.right + COL_GAP if p.networks or p.legend else M
    if p.legend and lo > M:
        lo = p.legend.right + COL_GAP
    rcol = min([r.x for r in p.cloud_services] + ([p.forwards.x] if p.forwards else []) + [r.x for r in p.flows] + [W])
    hi = W - M if right_bottom < dy_min - B.TAB - 30 else rcol - COL_GAP
    if total > hi - lo:  # not between the side columns: lanes and the row go below them, full width
        lane_base = max(sb, left_bottom, right_bottom) + 10
        lo, hi = M, W - M
        if total > hi - lo:
            hi = lo + total  # the canvas grows on the right
            p.W = max(p.W, hi + M)
    x = max(lo, min(p.cx - total / 2, hi - total))
    for eid in targets:
        xs[eid] = x
        x += sizes[eid][0] + DEV_GAP
    # entries and lanes
    cab: list[tuple[str, inv.Port, float, float]] = []  # (target, port, port x, entry x)
    for eid in targets:
        qs = sorted(ports_of[eid], key=lambda q: order[q.name])
        if eid in devices:
            d = devices[eid]
            e0 = xs[eid] + B.tab_width(m, d.name, d.type) + 34
            for k, q in enumerate(qs):
                cab.append((eid, q, p.port_x[(sw.id, q.name)], e0 + k * 54))
        else:
            for k, q in enumerate(qs):
                cab.append((eid, q, p.port_x[(sw.id, q.name)], xs[eid] + k * 30))
    left = sorted([c for c in cab if c[3] < c[2] - 0.5], key=lambda c: c[2])
    right = sorted([c for c in cab if c[3] > c[2] + 0.5], key=lambda c: -c[2])
    # lanes: within a direction a later cable (further from its entry) goes deeper; a lane is never shared by two
    # cables whose horizontal spans overlap
    lane: dict[tuple[str, str], int] = {}
    used: dict[int, list[tuple[float, float]]] = {}
    for group in (left, right):
        prev = -1
        for c in group:
            lo_x, hi_x = min(c[2], c[3]), max(c[2], c[3])
            k = prev + 1
            while any(a < hi_x + 8 and lo_x - 8 < b for a, b in used.get(k, [])):
                k += 1
            lane[(c[0], c[1].name)] = k
            used.setdefault(k, []).append((lo_x, hi_x))
            prev = k
    nl = max(list(lane.values()) + [0]) + 1
    dy = lane_base + LANE0 + nl * LANE + B.TAB + 6
    for eid in targets:
        if eid in devices:
            p.devices[eid] = Rect(xs[eid], dy, *sizes[eid])
    row_bottom = max([r.bottom for r in p.devices.values()] + [dy])
    servers_top = max(row_bottom, left_bottom, right_bottom) + 70
    routes: list[Cable] = []
    for eid, q, px, ex in cab:
        to_server = eid not in devices
        end_y = servers_top + B.TAB if to_server else dy
        if abs(ex - px) < 0.5:
            pts = [(px, sb), (px, end_y)]
        else:
            ly = lane_base + LANE0 + lane[(eid, q.name)] * LANE
            pts = [(px, sb), (px, ly), (ex, ly), (ex, end_y)]
        tag_x = ex + 6
        routes.append(Cable(f"port-{sw.id}-{q.name}", pts, q.speed, vlan=q.untagged, trunk=bool(q.tagged),
                            src=(f"switch-{sw.id}", "bottom"), dst=((f"server-{eid}" if to_server else f"device-{eid}"), "top"),
                            tag=(tag_x, end_y - 9, "start") if q.speed else None))
    # unavoidable crossings: the faster (then later) cable bridges over the other
    rank = {s: i for i, s in enumerate(("100M", "1G", "2.5G", "10G"))}
    for i, a in enumerate(routes):
        for b in routes[i + 1:]:
            if cables_cross(a.pts, b.pts):
                top = max((a, b), key=lambda c: (rank.get(c.speed or "1G", 1), routes.index(c)))
                top.bridge = True
    routes.sort(key=lambda c: c.bridge)  # bridges drawn last
    p.cables += routes
    for d in lab.devices:  # KVM console lines
        if d.console and d.id in p.devices:
            r = p.devices[d.id]
            p.lines.append({"id": f"console-{d.id}", "pts": [(r.x + r.w / 2, r.bottom), (r.x + r.w / 2, servers_top + B.TAB)],
                            "color": ("c", "muted"), "width": 2, "dash": "5 5", "label": "HDMI + USB console",
                            "src": (f"device-{d.id}", "bottom"), "dst": (f"server-{d.console}", "top")})
    return servers_top


def _server(m: B.Ctx, lab: inv.Lab, srv: inv.Server, r: Rect) -> ServerPlan:
    sp = ServerPlan(srv, r)
    top = r.y + 92
    x = r.x + 20
    col_h = 0.0
    if srv.hw:
        sp.hw = [Rect(x, top + 22 + i * (B.HW_H + 6), B.HW_W, B.HW_H) for i in range(len(srv.hw))]
        col_h = max(col_h, 22 + len(srv.hw) * (B.HW_H + 6))
        x += B.HW_W + 20
    if srv.guests:
        gw = max([480.0] + [B.guest_card_min_width(m, g) for g in srv.guests])
        y = top
        for g in srv.guests:
            h = B.guest_height(m, gw, g)
            sp.guests.append((Rect(x, y, gw, h), g))
            y += h + 14
        col_h = max(col_h, y - 14 - top)
        x += gw + 20
    zy = top
    zw = r.right - 20 - x
    for i, z in enumerate(srv.zones):
        guests = [g for gr in z.groups for g in gr.guests]
        cmin = max([280.0] + [B.chip_min_width(m, g) for g in guests])
        ncol = max(1, int((zw - 32 + 14) // (cmin + 14)))
        ncol = min(ncol, len(z.groups)) or 1
        cw = (zw - 32 - 14 * (ncol - 1)) / ncol
        heights = [_group_height(g) for g in z.groups]
        starts = _balanced(heights, ncol) if z.groups else [0]
        runs = [z.groups[s:e] for s, e in zip(starts, starts[1:] + [len(z.groups)])]
        cols = [(x + 16 + j * (cw + 14), cw, run) for j, run in enumerate(runs)]
        zh = 56 + max([sum(_group_height(g) for g in run) for run in runs] + [0]) + 4
        sp.zones.append(ZonePlan(Rect(x, zy, zw, zh), z, cols))
        zy += zh + 20
    if srv.zones:
        col_h = max(col_h, zy - 20 - top)
    elif not srv.hw and not srv.guests:
        col_h = 0
    r.h = 92 + col_h + 22
    return sp


def _server_cables(p: Plan, lab: inv.Lab, links: dict[str, tuple[str, str]]) -> None:
    """Server cables were routed to the top of the server band; end them on their own server card."""
    tops = {s.server.id: s.rect.y for s in p.servers}
    for c in p.cables:
        if c.dst and c.dst[0].startswith("server-"):
            sid = c.dst[0][len("server-"):]
            if sid in tops:
                x, _ = c.pts[-1]
                c.pts[-1] = (x, tops[sid])
                if c.tag:
                    c.tag = (c.tag[0], tops[sid] - 9, c.tag[2])
