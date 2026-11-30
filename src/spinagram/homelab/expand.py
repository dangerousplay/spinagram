"""Expansion: a :class:`~spinagram.homelab.builder.Homelab` inventory → model elements at planned positions.

``expand(h, theme)`` measures and places the inventory (:func:`.place.plan`), draws every block (:mod:`.blocks`) and
sizes the diagram's canvas to the content. It replaces the elements of a previous expansion (another theme: the
light mode has the same geometry, other colours) and records the service list for the HTML page in
``h.meta["homelab"]``.
"""
from __future__ import annotations

import json
from typing import Any

from .. import rust
from . import blocks as B
from . import inventory as inv
from .place import Plan, plan


def _clear(h: Any) -> None:
    ids = h.__dict__.get("_derived")
    if not ids:
        return
    nodes, edges, zones = ids
    h.nodes[:] = [n for n in h.nodes if n.id not in nodes]
    h.edges[:] = [e for e in h.edges if id(e) not in edges]
    h.zones[:] = [z for z in h.zones if z.id not in zones]


def _draw_in_core(h: Any, theme: Any, core: Any, reserved: set[str], width: float) -> None:
    """The Rust expansion: model JSON (a spec of ``zones``, ``nodes`` and ``edges``) applied to ``h``."""
    from ..yaml_io import from_dict

    spec = json.loads(core.homelab_expand(json.dumps(inv.dump(h.lab)), B.theme_json(theme), width, h.is_unredacted,
                                          sorted(reserved)))
    built = from_dict({"id": h.id, "title": h.title, **{k: spec[k] for k in ("zones", "nodes", "edges") if k in spec}})
    for n in built.nodes:
        n.__dict__["_diagram"] = h
        h.nodes.append(n)
    for e in built.edges:
        e.__dict__["_diagram"] = h
        h.edges.append(e)
    for z in built.zones:
        z.__dict__["_diagram"] = h
        h.zones.append(z)
    h.canvas = (spec["canvas"][0], spec["canvas"][1])
    h.__dict__["_services"] = spec["meta"]["homelab"]["services"]


def expand(h: Any, theme: Any) -> Plan | None:
    _clear(h)
    lab: inv.Lab = h.lab
    before_nodes, before_edges = {n.id for n in h.nodes}, {id(e) for e in h.edges}
    before_zones = {z.id for z in h.zones}
    width = float(theme.get("canvas", "width", default=2400))
    core = rust.core()
    pl: Plan | None = None
    ctx: B.Ctx | None = None
    if core is not None and hasattr(core, "homelab_expand"):
        _draw_in_core(h, theme, core, before_nodes | before_zones, width)
    else:
        ctx = B.Ctx.make(h, theme, lab, unredacted=h.is_unredacted)
        ctx._ids |= before_nodes | before_zones
        pl = plan(lab, ctx, width)
        draw(ctx, pl)
        h.canvas = (pl.W, pl.H)
    if "_output" not in h.__dict__:
        h.__dict__["_output"] = h.output
    base = h.__dict__["_output"]
    redacting = lab.redact.domain or lab.redact.ssid_names
    if h.is_unredacted and redacting:  # never overwrite the shareable render with the private one
        from ..layout import slugify

        h.output = f"{base or f'{h.id}-{slugify(h.title)}'}-unredacted"
    else:
        h.output = base
    h.__dict__["_derived"] = ({n.id for n in h.nodes} - before_nodes, {id(e) for e in h.edges} - before_edges,
                              {z.id for z in h.zones} - before_zones)
    h.meta["homelab"] = {"services": services(ctx) if ctx is not None else h.__dict__.pop("_services")}
    return pl


def _card_id(ids: dict[str, str | None], key: str | None) -> str | None:
    return ids.get(key) if key else None


def draw(ctx: B.Ctx, p: Plan) -> None:
    lab = ctx.lab
    ids: dict[str, str | None] = {}
    title = lab.meta.title
    B.header(ctx, B_M, p.W - B_M, title, lab.meta.watermark, lab.meta.date)
    if p.networks:
        B.vlan_table(ctx, p.networks.x, p.networks.y, p.networks.w)
    if p.legend:
        B.legend(ctx, p.legend.x, p.legend.y, p.legend.w)
    cs = lab.internet.cloud_services if lab.internet else []
    for i, (r, s) in enumerate(zip(p.cloud_services, cs)):
        ids[f"cloud-{i}"] = B.cloud_card(ctx, str(i), r.x, r.y, r.w, s)
    if p.forwards:
        B.forwards(ctx, p.forwards.x, p.forwards.y, p.forwards.w)
    if p.flows:
        from .flow import flow_panel

        for i, (r, f) in enumerate(zip(p.flows, lab.flows)):
            flow_panel(ctx, str(i), r.x, r.y, r.w, f)

    # internet ------------------------------------------------------------------------------------------------
    B.cloud(ctx, p.cx, p.cloud_top, lab.internet.note if lab.internet else None)
    ids["internet"] = "hl-internet"
    if p.remote and lab.remote:
        vpn = ctx.vc("vpn") if lab.vlan("vpn") else ctx.c("link")
        ids["remote"] = B.remote_card(ctx, p.remote.x, p.remote.y, p.remote.w, lab.remote, vpn)
    for ln in p.lines:  # logical lines: bound to the cloud and the cards
        if not ln["id"].startswith("console-"):
            _logical(ctx, ln, ids)
    if lab.internet and (lab.internet.speed.down or lab.internet.speed.up):
        top = p.isp.y - B.TAB if p.isp else (p.firewall.y - B.TAB if p.firewall else p.cloud_bottom + 60)
        my = (p.cloud_bottom + top) / 2 + 5
        if lab.internet.speed.down:
            ctx.tag("speed-down", p.cx - 10, my, "↓ " + lab.internet.speed.down, ctx.c("soft"), 12, anchor="end")
        if lab.internet.speed.up:
            ctx.tag("speed-up", p.cx + 10, my, "↑ " + lab.internet.speed.up, ctx.c("soft"), 12, anchor="start")

    # ISP ---------------------------------------------------------------------------------------------------
    wan = lab.isp.vlan if lab.isp and lab.isp.vlan else ("wan" if lab.vlan("wan") else None)
    wan_col = ctx.vc(wan) if wan else ctx.c("unknown")
    if lab.isp and p.isp:
        isp, r = lab.isp, p.isp
        if isp.stub:
            ids["isp"] = ctx.rect("isp", r.x, r.y, r.w, r.h, ctx.c("panel"), ctx.tint(wan_col, 0.67), 1.6, r=12,
                                  cls="hl-isp")
            ctx.text("isp-name", r.x + r.w / 2, r.y + 26, f"{isp.name} · {isp.type}" if isp.type else isp.name, 16,
                     ctx.c("text"), 700, anchor="middle", inside=ids["isp"])
            if isp.model:
                ctx.text("isp-model", r.x + r.w / 2, r.y + 46, isp.model, 12.5, ctx.c("muted"), anchor="middle",
                         inside=ids["isp"])
            ctx.cable("internet-line", [(p.cx, p.cloud_bottom), (p.cx, r.y)], "1G", color=wan_col,
                      src=ctx.anchor("hl-internet", "bottom", p.cx), dst=ctx.anchor(ids["isp"], "top", p.cx))
        else:
            ids["isp"] = B.folder_card(ctx, "isp", r.x, r.y, r.w, r.h, isp, wan_col)
            for cx, q in p.isp_ports:
                key = f"isp-{q.name}"
                label = q.label or q.name
                if q.kind == "coax":
                    jack_id = ctx.rect(key, cx - 22, r.y + 28, 44, JH, ctx.c("jack"), ctx.trunk_cable, 1.4, r=5,
                                       cls="hl-jack")
                    ctx.rect(f"{key}-ring", cx - 11, r.y + 35, 22, 22, ctx.c("bg"), ctx.c("disk-edge"), 2, r=11)
                    ctx.rect(f"{key}-pin", cx - 2.5, r.y + 43.5, 5, 5, ctx.trunk_cable, None, r=2.5)
                    ctx.text(f"{key}-label", cx + 8, r.y + 21, label, 11, ctx.c("muted"), 500, mono=True,
                             inside=ids["isp"])
                    ctx.line("internet-line", [(p.cx, p.cloud_bottom), (cx, r.y)], ctx.c("unknown"), 3, radius=0,
                             src=ctx.anchor("hl-internet", "bottom", p.cx), dst=ctx.anchor(ids["isp"], "top", cx))
                    ctx.line("internet-line-in", [(cx, r.y), (cx, r.y + 28)], ctx.c("unknown"), 3, radius=0,
                             src=ctx.anchor(ids["isp"], "top", cx), dst=ctx.anchor(jack_id, "top", cx))
                else:
                    used = q.name == isp.firewall_port
                    B.jack(ctx, key, cx - 22, r.y + 28, 44, ctx.tint(wan_col, 0.33) if used else ctx.c("jack-free"),
                           wan_col if used else ctx.c("trunk-border"))
                    ctx.text(f"{key}-label", cx, r.y + 21, label, 11, ctx.c("muted"), 500, mono=True, anchor="middle",
                             inside=ids["isp"])
                    if used:
                        B.ticks(ctx, key, cx, r.y + 69, untagged=wan)
                if q.note:
                    ctx.text(f"{key}-note", cx, r.bottom - 9, q.note, 10.5,
                             wan_col if q.name == isp.firewall_port else ctx.c("muted"), 700 if q.name == isp.firewall_port else 500,
                             anchor="middle", inside=ids["isp"])

    # firewall ------------------------------------------------------------------------------------------------
    if lab.firewall and p.firewall:
        fw, r = lab.firewall, p.firewall
        ids["firewall"] = B.folder_card(ctx, "firewall", r.x, r.y, r.w, r.h, fw, ctx.vc(_mgmt(lab, fw)),
                                        stroke=ctx.c("trunk-border"))
        cid = ids["firewall"]
        if fw.hw:
            B.section_label(ctx, "firewall-hw", r.x + 20, r.y + 96, "Hardware", inside=cid)
        for i, (hr, hw) in enumerate(zip(p.fw_hw, fw.hw)):
            B.hw_tile(ctx, f"fw{i}", hr.x, hr.y, hr.w, hw)
        if fw.services:
            B.section_label(ctx, "firewall-svc", p.fw_services[0].x + 2, r.y + 96, "Services", inside=cid)
        for i, (sr, s) in enumerate(zip(p.fw_services, fw.services)):
            B.service_tile(ctx, f"fw{i}", sr.x, sr.y, sr.w, s)

    # switches ------------------------------------------------------------------------------------------------
    for sw in lab.switches:
        r = p.switches.get(sw.id)
        if r is None:
            continue
        cid = B.folder_card(ctx, f"switch-{sw.id}", r.x, r.y, r.w, r.h, sw, ctx.vc(_mgmt(lab, sw)),
                            fill=ctx.c("switch-bg"), stroke=ctx.c("trunk-border"))
        ids[f"switch-{sw.id}"] = cid
        B.port_row(ctx, sw, [p.port_x[(sw.id, q.name)] for q in sw.ports], r.y + 30, r.bottom, cid)

    # devices -------------------------------------------------------------------------------------------------
    for d in lab.devices:
        r = p.devices.get(d.id)
        if r is None:
            continue
        col = ctx.vc(d.vlan or _mgmt(lab, d))
        cid = B.folder_card(ctx, f"device-{d.id}", r.x, r.y, r.w, r.h, d, col,
                            stroke=ctx.c("trunk-border") if d.trunk else None)
        ids[f"device-{d.id}"] = cid
        ss = B.ssids_for(lab, d.id)
        if ss:
            B.ssid_list(ctx, d.id, r.x, r.y + 96, ss, cid)

    # servers -------------------------------------------------------------------------------------------------
    for sp in p.servers:
        srv, r = sp.server, sp.rect
        cid = B.folder_card(ctx, f"server-{srv.id}", r.x, r.y, r.w, r.h, srv, ctx.vc(srv.vlan or _mgmt(lab, srv)),
                            fill=ctx.c("server-bg"),
                            stroke=ctx.c("trunk-border"), sw=2)
        ids[f"server-{srv.id}"] = cid
        if sp.hw:
            B.section_label(ctx, f"server-{srv.id}-hw", sp.hw[0].x + 2, r.y + 104, "Hardware", inside=cid)
        for i, (hr, hw) in enumerate(zip(sp.hw, srv.hw)):
            B.hw_tile(ctx, f"{srv.id}-{i}", hr.x, hr.y, hr.w, hw)
        for i, (gr, g) in enumerate(sp.guests):
            B.guest_card(ctx, f"{srv.id}-{g.id}", gr.x, gr.y, gr.w, g)
        for zi, zp in enumerate(sp.zones):
            B.zone_panel(ctx, f"{srv.id}-{zi}", zp.rect.x, zp.rect.y, zp.rect.w, zp.rect.h, zp.zone)
            for cx_, cw, groups in zp.columns:
                y = zp.rect.y + 56
                for group in groups:
                    B.section_label(ctx, f"group-{srv.id}-{group.name}", cx_ + 2, y + 12, group.name)
                    y += 22
                    for g in group.guests:
                        y += B.chip(ctx, f"{srv.id}-{g.id}", cx_, y, cw, g, zp.zone.vlan) + 7
                    y += 14

    # cables, jacks on the firewall, console lines -----------------------------------------------------------------
    if lab.firewall and p.firewall and p.wan_x is not None and lab.isp:
        r = p.firewall
        B.jack(ctx, "firewall-wan", p.wan_x - 24, r.y + 14, 48, ctx.tint(wan_col, 0.33), wan_col)
        ids["firewall-wan"] = ctx.last
    for c in p.cables:  # drawn once every card exists: their ends are bound to the cards
        src = ctx.anchor(_card_id(ids, c.src[0]), c.src[1], c.pts[0][0]) if c.src else None
        end = c.pts[-1][0] if c.dst and c.dst[1] in ("top", "bottom") else c.pts[-1][1]
        dst = ctx.anchor(_card_id(ids, c.dst[0]), c.dst[1], end) if c.dst else None
        ctx.cable(f"cable-{c.id}", c.pts, c.speed, vlan=c.vlan, trunk=c.trunk, bridge=c.bridge,
                  color=wan_col if c.id == "wan" else None, src=src, dst=dst)
        if c.id == "wan" and ids.get("firewall-wan"):  # the last bit, inside the card, into the WAN jack
            fx = c.pts[-1][0]
            ctx.cable("cable-wan-in", [(fx, p.firewall.y), (fx, p.firewall.y + 14)], c.speed, color=wan_col,
                      src=ctx.anchor(ids.get("firewall"), "top", fx), dst=ctx.anchor(ids["firewall-wan"], "top", fx))
        if c.tag and c.speed:
            col = ctx.trunk_cable if c.trunk else (wan_col if c.id == "wan" else ctx.vc(c.vlan))
            ctx.tag(f"tag-{c.id}", c.tag[0], c.tag[1], c.speed, col, 11, anchor=c.tag[2])
    if lab.firewall and p.firewall:
        r = p.firewall
        if p.wan_x is not None and lab.isp:
            B.ticks(ctx, "firewall-wan", p.wan_x, r.y + 55, untagged=wan)
            if lab.firewall.wan_ip:
                ctx.text("firewall-wan-ip", p.wan_x + 32, r.y + 38, lab.firewall.wan_ip, 14, wan_col, 700, mono=True,
                         inside=ids.get("firewall"))
        for i, (ux, q) in enumerate(p.fw_uplinks):
            B.jack(ctx, f"firewall-up{i}", ux - 24, r.bottom - 46, 48, ctx.c("jack"), ctx.trunk_cable)
            B.ticks(ctx, f"firewall-up{i}", ux, r.bottom - 51, q.untagged, q.tagged, up=True)
        if p.fw_uplinks and lab.firewall.ip:
            last = p.fw_uplinks[-1][0]
            octet = "." + lab.firewall.ip.rsplit(".", 1)[-1]
            ctx.text("firewall-octet", last + 32, r.bottom - 22, octet, 14, ctx.trunk_cable, 700, mono=True,
                     inside=ids.get("firewall"))
        if p.lacp:
            lx, ly, label = p.lacp
            xs = [u for u, _ in p.fw_uplinks]
            ctx.ring("lacp", lx - (max(xs) - min(xs)) / 2 - 22, ly - 12, max(xs) - min(xs) + 44, 24, ctx.trunk_cable)
            ctx.tag("lacp-label", lx + (max(xs) - min(xs)) / 2 + 30, ly + 4, label, ctx.trunk_cable, 11)
    for ln in p.lines:
        if ln["id"].startswith("console-"):
            _logical(ctx, ln, ids)
            if ln.get("label"):
                (x0, y0), (_, y1) = ln["pts"][0], ln["pts"][-1]
                ctx.tag(f"{ln['id']}-label", x0 + 10, (y0 + y1) / 2 + 5, ln["label"], ctx.c("muted"), 12)


B_M = 40
JH = B.JACK_H


def _mgmt(lab: inv.Lab, e: Any) -> str | None:
    """The VLAN a managed box's address lives in (by its IP's /24), else the one named MGMT, else None."""
    ip = getattr(e, "ip", None)
    if ip:
        for v in lab.vlans:
            if v.subnet and v.subnet.endswith("/24") and ip.startswith(v.subnet.rsplit(".", 1)[0] + "."):
                return v.key
    return next((v.key for v in lab.vlans if v.name.upper() == "MGMT"), None)


def _logical(ctx: B.Ctx, ln: dict[str, Any], ids: dict[str, str | None]) -> None:
    kind, name = ln["color"]
    col = ctx.vc(name) if kind == "vlan" and ctx.lab.vlan(name) else (ctx.c("link") if kind == "vlan" else ctx.c(name))
    src = ln.get("src")
    dst = ln.get("dst")
    pts = ln["pts"]
    s = ctx.anchor(_card_id(ids, src[0]), src[1], pts[0][0] if src[1] in ("top", "bottom") else pts[0][1]) if src else None
    d = ctx.anchor(_card_id(ids, dst[0]), dst[1], pts[-1][0] if dst[1] in ("top", "bottom") else pts[-1][1]) if dst else None
    ctx.line(ln["id"], pts, col, ln["width"], dash=ln.get("dash"), radius=0 if len(pts) == 2 else 8, src=s, dst=d,
             cls="hl-logical")


def services(ctx: B.Ctx) -> list[dict[str, Any]]:
    """Every service of the lab for the HTML page: name, host (with domain), guest, server, VLAN, chip id."""
    out: list[dict[str, Any]] = []
    for srv in ctx.lab.servers:
        zoned = [(z.vlan, g) for z in srv.zones for gr in z.groups for g in gr.guests]
        for vlan, g in [(g.vlan, g) for g in srv.guests] + zoned:
            card = f"hl-chip-{srv.id}-{g.id}" if (vlan, g) in zoned else f"hl-guest-{srv.id}-{g.id}"
            entries = [(a.name, a.host, a.url) for a in g.apps] or [(g.name, g.host, g.url)]
            for name, host, url in entries:
                internal = (g.internal if "." in g.internal else f"{g.internal}.internal") if g.internal else None
                h = ctx.fqdn(host) if host else (internal if not g.apps else None)
                out.append({"name": name, "host": h, "url": url or (f"https://{ctx.fqdn(host)}" if host else None),
                            "guest": f"{g.kind} {g.id} · {g.name}" if g.kind != "ns" else f"ns {g.id}", "server": srv.name,
                            "vlan": ctx.vlan_tag(vlan) if vlan else None, "target": card.replace(" ", "-").lower()})
    return out
