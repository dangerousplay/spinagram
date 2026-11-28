"""Homelab building blocks (HLB-04..HLB-15): the elements each block emits, measured with the real fonts."""
from __future__ import annotations

import pytest

from spinagram import Diagram, Theme
from spinagram.homelab import blocks as B
from spinagram.homelab.inventory import load
from spinagram.api import scenes
from spinagram.qa import check

LAB = {
    "meta": {"domain": "example.com"},
    "vlans": [{"key": "10", "name": "LAN", "color": "#58a6ff"}, {"key": "20", "name": "DMZ", "color": "#f0883e"},
              {"key": "99", "name": "MGMT", "color": "#e3b341"}],
    "firewall": {"name": "OPNsense", "type": "router/firewall"},
    "switches": [{"id": "core", "name": "MikroTik", "type": "switch", "model": "CRS310", "ip": "10.0.99.2",
                  "internal": "mikrotik", "os": "RouterOS 7.20", "ports": [
                      {"name": "ether1", "to": "firewall", "speed": "2.5G", "tagged": ["10", "20"]},
                      {"name": "ether2", "to": "pc", "speed": "1G", "untagged": "10"},
                      {"name": "ether3", "to": "free"},
                      {"name": "ether4", "to": "tv"},
                      {"name": "sfpp1", "to": "nas", "speed": "10G", "untagged": "99", "tagged": ["10"], "short": "NAS"}]}],
    "devices": [{"id": "pc", "name": "PC", "type": "workstation", "model": "Gaming PC", "ip": "10.0.10.30",
                 "internal": "pc", "os": "Linux", "vlan": "10", "icons": ["proxmox"]}],
}


@pytest.fixture(scope="module")
def theme():
    return Theme.load("homelab")


@pytest.fixture
def ctx(theme):
    d = Diagram("BL", "Blocks")
    return B.Ctx.make(d, theme, load(LAB))


def nodes(ctx, prefix):
    return {n.id: n for n in ctx.d.nodes if n.id.startswith(prefix)}


# colours -------------------------------------------------------------------------------------------------------
def test_darken_keeps_hue_and_reaches_the_limit():
    import colorsys

    for c in ("#58a6ff", "#3fb950", "#e3b341", "#bc8cff"):
        out = B.darken_to(c, 0.14)
        assert B.luminance(out) <= 0.14 + 1e-6 and B.luminance(out) > 0.12  # as light as allowed
        h0 = colorsys.rgb_to_hls(*B._rgb(c))[0]
        h1 = colorsys.rgb_to_hls(*B._rgb(out))[0]
        assert abs(h0 - h1) < 0.02
    assert B.darken_to("#102030", 0.14) == "#102030"  # already dark enough: unchanged


def test_mix_is_opaque_alpha_blending():
    assert B.mix("#ffffff", "#000000", 0.5) == "#808080"
    assert B.mix("#58a6ff", "#0b0f15", 0) == "#0b0f15" and B.mix("#58a6ff", "#0b0f15", 1) == "#58a6ff"


def test_light_theme_accents_vlan_colours(ctx):
    light = B.Ctx.make(None, Theme.load("homelab-light"), ctx.lab)
    assert ctx.vc("10") == "#58a6ff"  # dark: unchanged
    assert B.luminance(light.vc("10")) <= 0.14 and light.vc("10") != "#58a6ff"
    assert ctx.vc("nope") == ctx.c("unknown")


def test_trunk_colours_invert_in_light_mode(ctx):
    light = B.Ctx.make(None, Theme.load("homelab-light"), ctx.lab)
    assert B.luminance(ctx.trunk_cable) > B.luminance(ctx.trunk_core)
    assert B.luminance(light.trunk_cable) < B.luminance(light.trunk_core)


# measuring -------------------------------------------------------------------------------------------------------
def test_measuring_context_emits_nothing(ctx):
    m = ctx.measuring()
    sw = ctx.lab.switches[0]
    B.folder_card(m, "x", 100, 200, 600, 112, sw, "#ffffff")
    B.port_row(m, sw, B.port_xs(sw, 400), 230, 312, None)
    m.cable("c", [(0, 0), (0, 100)], "1G", vlan="10")
    assert ctx.d.nodes == [] and ctx.d.edges == []


def test_tab_width_fits_name_and_type(ctx):
    w = B.tab_width(ctx, "MikroTik", "switch")
    assert w == pytest.approx(16 + ctx.w("MikroTik", 20, 700) + 7 + ctx.w("·", 20, 700) + 7 + ctx.w("switch", 14, 500) + 18)
    assert B.tab_width(ctx, "PC", None) == pytest.approx(16 + ctx.w("PC", 20, 700) + 18)


def test_card_size_grows_with_text_and_config(ctx):
    sw = ctx.lab.switches[0]
    w, h = B.card_size(ctx, sw)
    assert h == 86 and w >= B.tab_width(ctx, sw.name, sw.type) + 40
    sw.config = "configured as pure L2 switch, with a much longer explanation line"
    w2, h2 = B.card_size(ctx, sw)
    assert h2 == 104 and w2 > w


# folder card -------------------------------------------------------------------------------------------------------
def test_folder_card_emits_outline_tab_text_and_address(ctx):
    dev = ctx.lab.devices[0]
    cid = B.folder_card(ctx, "pc", 100, 300, 420, 86, dev, ctx.vc("10"))
    ns = nodes(ctx, "hl-card-pc")
    card = ns[cid]
    assert card.kind == "folder" and (card.x, card.y, card.w, card.h) == (100, 300 - B.TAB, 420, 86 + B.TAB)
    assert card.extra["tab_h"] == B.TAB and card.extra["tab_w"] == pytest.approx(B.tab_width(ctx, "PC", "workstation"), abs=0.01)
    texts = {n.id: n for n in ns.values() if n.kind == "text"}
    assert texts["hl-card-pc-name"].title == "PC" and texts["hl-card-pc-name"].y == 290
    assert texts["hl-card-pc-type"].title == "workstation"
    assert texts["hl-card-pc-model"].title == "Gaming PC"
    assert texts["hl-card-pc-addr-ip"].title == "10.0.10.30" and texts["hl-card-pc-addr-ip"].color == "#58a6ff"
    assert texts["hl-card-pc-addr-host"].title == "pc.internal" and texts["hl-card-pc-addr-host"].extra["font"] == "mono"
    assert "href" not in texts["hl-card-pc-addr-host"].extra  # internal names are not links
    assert texts["hl-card-pc-os"].title == "Linux"
    assert all(t.extra["inside"] == cid for t in texts.values())
    assert any(n.icon == "proxmox" for n in ns.values())


def test_public_hostname_is_a_link_in_the_link_colour(ctx):
    dev = ctx.lab.devices[0]
    dev.internal, dev.host = None, "pc"
    B.folder_card(ctx, "pc", 100, 300, 420, 86, dev, ctx.vc("10"))
    host = nodes(ctx, "hl-card-pc-addr-host")["hl-card-pc-addr-host"]
    assert host.title == "pc.example.com" and host.color == ctx.c("link")
    assert host.extra["href"] == "https://pc.example.com"


def test_no_model_says_custom_build(ctx):
    dev = ctx.lab.devices[0]
    dev.model = None
    B.folder_card(ctx, "pc", 100, 300, 420, 86, dev, ctx.vc("10"))
    m = nodes(ctx, "hl-card-pc-model")["hl-card-pc-model"]
    assert m.title == "custom build" and m.color == ctx.c("muted")


# ports -------------------------------------------------------------------------------------------------------
def test_port_positions_and_labels():
    sw = load(LAB).switches[0]
    xs = B.port_xs(sw, 400)
    assert xs[:4] == [424, 482, 540, 598] and xs[4] == 400 + 4 * 58 + 22 + 30
    assert B.ports_width(sw) == 4 * 58 + 22 + 70
    assert [B.port_label(p) for p in sw.ports] == ["1", "2", "3", "4", "SFP+1"]


def test_port_row_colours_ticks_and_labels(ctx):
    sw = ctx.lab.switches[0]
    xs = B.port_xs(sw, 400)
    B.port_row(ctx, sw, xs, 230, 312, "card")
    ns = {n.id: n for n in ctx.d.nodes}
    css = {k: n.css for k, n in ns.items() if n.kind in ("jack", "sfp")}
    assert ns["hl-port-core-sfpp1"].kind == "sfp" and ns["hl-port-core-ether1"].kind == "jack"
    assert f"stroke: {ctx.trunk_cable}" in css["hl-port-core-ether1"]  # trunk
    assert "stroke: #58a6ff" in css["hl-port-core-ether2"] and f"fill: {ctx.tint('#58a6ff', 0.33)}" in css["hl-port-core-ether2"]
    assert f"fill: {ctx.c('jack-free')}" in css["hl-port-core-ether3"]  # free
    assert f"stroke: {ctx.c('unknown')}" in css["hl-port-core-ether4"]  # in use, VLANs unknown
    ticks = sorted(k for k in ns if k.startswith("hl-port-core-ether1-tick"))
    assert len(ticks) == 2 and all(ns[t].h == 5 for t in ticks)  # tagged: short bars
    assert ns["hl-port-core-ether2-tick0"].h == 8  # untagged: tall bar
    sfp_ticks = [ns[f"hl-port-core-sfpp1-tick{i}"] for i in range(2)]
    assert [t.h for t in sfp_ticks] == [8, 5] and "#e3b341" in sfp_ticks[0].css
    assert ns["hl-port-core-ether1-to"].title == "OPNsense"  # the peer's name, not its id
    assert ns["hl-port-core-sfpp1-to"].title == "NAS"  # short wins
    assert ns["hl-port-core-ether3-to"].color == ctx.c("faint")
    assert ns["hl-port-core-ether1-num"].title == "1" and ns["hl-port-core-sfpp1-num"].title == "SFP+1"


def test_ticks_grow_up_when_asked(ctx):
    B.ticks(ctx, "t", 100, 50, tagged=["10", "20"], up=True)
    ns = nodes(ctx, "hl-t-tick")
    assert {n.y for n in ns.values()} == {45} and [n.x for n in ns.values()] == [93, 100]


# cables -------------------------------------------------------------------------------------------------------
def test_access_cable_width_colour_and_rounding(ctx):
    ctx.cable("c", [(0, 100), (0, 200), (300, 200), (300, 400)], "2.5G", vlan="10")
    e = ctx.d.edges[0]
    assert e.width == 3.8 and e.color == "#58a6ff" and e.arrow == "none" and e.casing is None
    assert e.via == [(0, 200), (300, 200)] and "corner-radius: 10" in e.css


def test_trunk_cable_is_a_light_cable_with_a_dark_core(ctx):
    ctx.cable("t", [(0, 100), (0, 400)], "10G", trunk=True)
    e = ctx.d.edges[0]
    assert e.casing == ctx.trunk_cable and e.casing_width == pytest.approx(9.5 + 3.4)
    assert e.color == ctx.trunk_core and e.width == pytest.approx(9.5 + 3.4 - 4.4)


def test_bridge_knocks_out_what_it_crosses(ctx):
    ctx.cable("b", [(0, 100), (0, 400)], "10G", vlan="10", bridge=True)
    e = ctx.d.edges[0]
    assert e.casing == ctx.c("bg") and e.casing_width == pytest.approx(9.5 + 8) and e.color == "#58a6ff"


def test_unknown_speed_defaults_to_1g(ctx):
    assert ctx.speed_w(None) == 2.4 and ctx.speed_w("1G") == 2.4 and ctx.speed_w("100M") == 1.4


def test_dotted_logical_line(ctx):
    ctx.line("l", [(0, 0), (100, 0)], "#888888", 1.8, dash="2 5", radius=0)
    e = ctx.d.edges[0]
    assert e.css == "stroke-dasharray: 2 5" and e.via is None


def test_speed_tag_has_a_knockout(ctx):
    w = ctx.tag("s", 100, 200, "10G", "#58a6ff")
    ns = nodes(ctx, "hl-s")
    bg, t = ns["hl-s-bg"], ns["hl-s"]
    assert bg.w == pytest.approx(w) and f"fill: {ctx.c('bg')}" in bg.css and t.title == "10G" and t.align == "center"


# tiles -------------------------------------------------------------------------------------------------------
def test_hw_tile(ctx):
    from spinagram.homelab.inventory import Hw

    B.hw_tile(ctx, "cpu", 100, 200, 250, Hw(label="cpu", value="Ryzen 9 9900X", icon="glyph-cpu", sub="12 cores"))
    ns = nodes(ctx, "hl-hw-cpu")
    assert ns["hl-hw-cpu"].h == B.HW_H and ns["hl-hw-cpu-bar"].w == 4
    assert ns["hl-hw-cpu-label"].title == "CPU" and ns["hl-hw-cpu-label"].extra["tracking"] == 0.13
    assert ns["hl-hw-cpu-value"].extra["size"] == 15.5 and ns["hl-hw-cpu-sub"].title == "12 cores"
    assert ns["hl-hw-cpu-icon"].icon == "glyph-cpu"


def test_hw_tile_shrinks_long_values(ctx):
    from spinagram.homelab.inventory import Hw

    B.hw_tile(ctx, "x", 100, 200, 250, Hw(label="SSD", value="Samsung 970 EVO Plus 1 TB with a very long name"))
    v = nodes(ctx, "hl-hw-x-value")["hl-hw-x-value"]
    assert v.extra["size"] < 15.5 and ctx.w(v.title, v.extra["size"], 700) <= 250 - 62 + 0.5
    assert "hl-hw-x-sub" not in {n.id for n in ctx.d.nodes}


def test_service_tile_and_width(ctx):
    from spinagram.homelab.inventory import Item

    s = Item(name="AdGuard Home", icon="adguard", note="DNS for all VLANs")
    assert B.service_width(ctx, s) == B.SVC_W
    B.service_tile(ctx, "ag", 100, 200, 190, s)
    ns = nodes(ctx, "hl-svc-ag")
    assert ns["hl-svc-ag-name"].title == "AdGuard Home" and ns["hl-svc-ag-icon"].icon == "adguard-home"  # alias
    long = Item(name="A service with a very long name indeed", note="x")
    assert B.service_width(ctx, long) > B.SVC_W


def test_ids_are_unique(ctx):
    a, b = ctx.uid("x", "y"), ctx.uid("x", "y")
    assert a == "hl-x-y" and b == "hl-x-y-2"


def test_rendered_blocks_are_check_clean(ctx, theme):
    sw = ctx.lab.switches[0]
    bw = 320 + B.ports_width(sw) + 40
    cid = B.folder_card(ctx, "sw", 80, 160, bw, 112, sw, ctx.vc("99"))
    B.port_row(ctx, sw, B.port_xs(sw, 400), 190, 272, cid)
    dev = ctx.lab.devices[0]
    w, h = B.card_size(ctx, dev)
    pc = B.folder_card(ctx, "pc", 80, 500, w, h, dev, ctx.vc("10"))
    ctx.cable("c", [(540, 272), (540, 340), (300, 340), (300, 500)], "1G", vlan="10",
              src=ctx.anchor(cid, "bottom", 540), dst=ctx.anchor(pc, "top", 300))
    from spinagram.homelab.inventory import Hw

    B.hw_tile(ctx, "cpu", 900, 500, 250, Hw(label="CPU", value="Ryzen", sub="12 cores"))
    issues = check(scenes([ctx.d], theme)[0])
    assert [(i.item, i.kind, i.detail) for i in issues] == []


def test_bound_cable_ends_on_the_folder_body_past_the_tab(ctx, theme):
    from spinagram.scene import Connector

    dev = ctx.lab.devices[0]
    w, h = B.card_size(ctx, dev)
    pc = B.folder_card(ctx, "pc", 100, 500, w, h, dev, ctx.vc("10"))
    tw = B.tab_width(ctx, dev.name, dev.type)
    past, on_tab = 100 + tw + 30, 100 + tw / 2
    ctx.cable("a", [(past, 300), (past, 500)], "1G", vlan="10", dst=ctx.anchor(pc, "top", past))
    ctx.cable("b", [(on_tab, 300), (on_tab, 466)], "1G", vlan="10", dst=ctx.anchor(pc, "top", on_tab))
    conns = [i for i in scenes([ctx.d], theme)[0].items if isinstance(i, Connector)]
    assert conns[0].points[-1] == pytest.approx((past, 500), abs=0.01)  # body top, below the tab row
    assert conns[1].points[-1] == pytest.approx((on_tab, 500 - B.TAB), abs=0.01)  # on the tab itself: its top
    assert conns[0].dst.shape_id == pc
