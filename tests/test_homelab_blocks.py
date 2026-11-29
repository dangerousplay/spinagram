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


def test_a_bridging_trunk_gets_a_knockout_underneath(ctx):
    ctx.cable("tb", [(0, 100), (0, 400)], "10G", trunk=True, bridge=True)
    knock, trunk = ctx.d.edges
    assert knock.color == ctx.c("bg") and knock.width == pytest.approx(9.5 + 3.4 + 8) and knock.via == trunk.via
    assert trunk.casing == ctx.trunk_cable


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


# guests, chips, pools (T12) ------------------------------------------------------------------------------------------
def _guest(**kw):
    from spinagram.homelab.inventory import Guest, _build

    return _build(Guest, {"id": "152", "name": "Jellyfin", **kw}, "g")


def test_chip_single_public_local_internal(ctx):
    g = _guest(icons=["jellyfin"], note="streaming", host="jellyfin", exposure="local")
    assert B.chip(ctx, "a", 100, 100, 300, g, "20") == B.CHIP_H
    ns = nodes(ctx, "hl-chip-a")
    assert ns["hl-chip-a-host"].title == "jellyfin.example.com" and ns["hl-chip-a-host"].color == ctx.c("link")
    assert ns["hl-chip-a-host"].extra["href"] == "https://jellyfin.example.com"
    assert ns["hl-chip-a-lan-pill-t"].title == "LAN"
    assert ns["hl-chip-a-id"].title == "CT 152" and ns["hl-chip-a-ip"].title == ".152"
    assert "hl-chip-a-vlan" not in ns and "hl-chip-a-docker" not in ns
    g = _guest(icons=["loki"], internal="loki", kind="VM", node="pve2", ip=".16", vlan="10")
    B.chip(ctx, "b", 100, 200, 300, g, "20")
    ns = nodes(ctx, "hl-chip-b")
    assert ns["hl-chip-b-host"].title == "loki.internal" and "href" not in ns["hl-chip-b-host"].extra
    assert "hl-chip-b-lan-pill" not in ns
    assert ns["hl-chip-b-id"].title == "VM 152 · pve2" and ns["hl-chip-b-ip"].title == ".16"
    assert "#58a6ff" in ns["hl-chip-b-vlan"].css  # guest VLAN differs from the zone: a bar in its colour


def test_chip_icon_layouts(ctx):
    B.chip(ctx, "four", 0, 0, 300, _guest(icons=["a", "b", "c", "d"]))
    B.chip(ctx, "two", 0, 100, 300, _guest(icons=["a", "b"]))
    four = sorted((n.x, n.y, n.w) for n in nodes(ctx, "hl-chip-four-icon").values())
    two = sorted((n.x, n.w) for n in nodes(ctx, "hl-chip-two-icon").values())
    assert four == [(12, 13, 19), (12, 34, 19), (35, 13, 19), (35, 34, 19)]
    assert two == [(10, 26), (40, 26)]
    assert nodes(ctx, "hl-chip-four-name")["hl-chip-four-name"].x == 68


def test_chip_with_apps_and_docker(ctx):
    g = _guest(name="Edge stack", docker=True, apps=[{"name": "Traefik", "icon": "traefik", "host": "traefik"},
                                                      {"name": "CrowdSec", "note": "agent"}])
    h = B.chip(ctx, "e", 0, 0, 320, g)
    assert h == B.chip_height(g) == 46 + 2 * 21 + 8
    ns = nodes(ctx, "hl-chip-e")
    assert ns["hl-chip-e-app0-host"].title == "traefik.example.com" and ns["hl-chip-e-app1-note"].title == "agent"
    assert "hl-chip-e-docker" in ns
    g.apps = []
    B.chip(ctx, "nd", 0, 200, 320, g)  # docker without apps: no badge
    assert "hl-chip-nd-docker" not in nodes(ctx, "hl-chip-nd")


def test_chip_min_width_covers_the_text(ctx):
    g = _guest(icons=["x"], note="a very long note that needs room in the chip", host="jellyfin")
    assert B.chip_min_width(ctx, g) > ctx.w(g.note, 11.5) + 50


def _pool(**kw):
    from spinagram.homelab.inventory import Pool, _build

    return _build(Pool, {"name": "Vault", **kw}, "p")


def test_pool_bar_colour_at_the_warning_threshold(ctx):
    for pct, warn in ((84, 85), (85, 85), (60, 50)):
        ctx.d.nodes.clear()
        ctx._ids.clear()
        B.pool(ctx, "v", 0, 0, 440, _pool(pct=pct, warn=warn, used="x"))
        bar = nodes(ctx, "hl-pool-v-bar")["hl-pool-v-bar"]
        assert (ctx.c("warn") in bar.css) == (pct >= warn), (pct, warn)
        assert bar.w == pytest.approx(412 * pct / 100)


def test_pool_groups_wrap_when_they_do_not_fit(ctx):
    groups = [{"kind": "hdd", "count": 7, "label": "data · RAIDZ1", "sub": "7x Exos", "sub2": "1 may fail"},
              {"kind": "ssd", "count": 2, "label": "special vdev", "sub": "mirror"}]
    wide, narrow = _pool(groups=groups), _pool(groups=groups)
    assert len(B._pool_rows(ctx, wide, 440)) == 1 and len(B._pool_rows(ctx, narrow, 300)) == 2
    assert B.pool_height(ctx, 300, narrow) > B.pool_height(ctx, 440, wide)
    B.pool(ctx, "n", 0, 0, 300, narrow)
    disks = [n for n in ctx.d.nodes if n.kind == "disk"]
    assert len(disks) == 9 and {n.extra["variant"] for n in disks} == {"hdd", "ssd"}
    hdd_y = {n.y for n in disks if n.extra["variant"] == "hdd"}
    ssd_y = {n.y for n in disks if n.extra["variant"] == "ssd"}
    assert hdd_y == {54} and len(ssd_y) == 1 and min(ssd_y) > 54 + 40  # the ssd group wrapped below the hdd row


def test_nvme_labels_sit_right_of_the_stick(ctx):
    p = _pool(groups=[{"kind": "nvme", "count": 1, "label": "data", "sub": "970 EVO"}])
    B.pool(ctx, "f", 0, 0, 440, p)
    stick = next(n for n in ctx.d.nodes if n.kind == "disk")
    label = nodes(ctx, "hl-pool-f-g0-0-t0")["hl-pool-f-g0-0-t0"]
    assert stick.extra["variant"] == "nvme" and label.x == pytest.approx(stick.x + 96 + 8)
    assert "hl-pool-f-g0-0-bracket" not in nodes(ctx, "hl-pool-f")


def test_guest_card_with_pools_addons_badge_footer(ctx):
    g = _guest(name="TrueNAS", kind="VM", vlan="10", ip="10.0.10.10", internal="truenas", icons=["truenas"],
               note="VM 133", badge="whatsapp", addons=["esphome"], addons_text="ESPHome", footer="snapshots",
               pools=[{"name": "Vault", "pct": 48, "groups": [{"kind": "hdd", "count": 2, "label": "mirror"}]}])
    h = B.guest_card(ctx, "t", 100, 100, 480, g)
    assert h == pytest.approx(B.guest_height(ctx, 480, g)) and h == pytest.approx(84 + B.pool_height(ctx, 452, g.pools[0]) + 8 + 36 + 22)
    ns = nodes(ctx, "hl-guest-t")
    assert ns["hl-guest-t-vlan-pill-t"].title == "VLAN 10 · LAN"
    assert ns["hl-guest-t-addr-host"].title == "truenas.internal" and ns["hl-guest-t-footer"].title == "snapshots"
    assert ns["hl-guest-t-badge"].icon == "whatsapp" and ns["hl-guest-t-addon0"].icon == "esphome"
    assert "#58a6ff" in B.mix("#58a6ff", "#000000", 1) and ctx.tint("#58a6ff", 0.6, ctx.c("panel")) in ns["hl-guest-t"].css
    assert any(n.id.startswith("hl-pool-t-0") for n in ctx.d.nodes)
    assert B.guest_card_min_width(ctx, g) >= 360


def test_guest_blocks_render_check_clean(ctx, theme):
    import yaml as _yaml
    from pathlib import Path

    from spinagram.homelab.inventory import from_reference

    ref = load(from_reference(_yaml.safe_load((Path(__file__).parent / "fixtures/homelab/reference_inventory.yaml").read_text())))
    c = B.Ctx.make(Diagram("G", "G"), theme, ref)
    y = 100
    for i, g in enumerate(ref.servers[0].guests):
        y += B.guest_card(c, f"g{i}", 60, y, 480, g) + 14
    x = 600
    zone = ref.servers[0].zones[0]
    for gi, grp in enumerate(zone.groups):
        yy = 100
        for j, g in enumerate(grp.guests):
            yy += B.chip(c, f"c{gi}-{j}", x, yy, max(B.chip_min_width(c, gg) for gg in grp.guests), g, zone.vlan) + 7
        x += 340
    c.d.meta["canvas"] = {"width": x + 100}
    issues = [(i.item, i.kind, i.detail) for i in check(scenes([c.d], theme)[0])
              if i.kind not in ("outside-safe-area", "icon-missing")]
    assert issues == []


# panels (T13) -----------------------------------------------------------------------------------------------------
def test_header(ctx):
    B.header(ctx, 40, 2360, "My Homelab", "u/me", "November 2026")
    ns = nodes(ctx, "hl-")
    assert ns["hl-title"].title == "My Homelab" and ns["hl-title"].extra["size"] == 46
    assert ns["hl-watermark"].align == "right" and ns["hl-watermark"].color == ctx.c("watermark")
    ctx.d.nodes.clear()
    ctx._ids.clear()
    B.header(ctx, 40, 2360, "Lab", None, None)
    assert [n.id for n in ctx.d.nodes] == ["hl-title"]


def test_vlan_table_rows(ctx):
    h = B.vlan_table(ctx, 40, 150, 500)
    assert h == 70 + 3 * B.VLAN_ROW
    ns = nodes(ctx, "hl-vlan-")
    assert ns["hl-vlan-10-tag"].title == "VLAN 10" and ns["hl-vlan-10-tag"].color == "#58a6ff"
    assert ns["hl-vlan-20-name"].title == "DMZ" and ns["hl-vlan-10-bar"].w == 6
    assert ns["hl-vlan-10-tag"].y < ns["hl-vlan-20-tag"].y  # inventory order
    assert "hl-vlan-10-subnet" not in ns  # no subnet: no text


def _legend_lab(**extra):
    data = dict(LAB)
    data.update(extra)
    return load(data)


@pytest.mark.parametrize("entry, extra, present", [
    ("trunk", {}, True),
    ("access", {}, True),
    ("wan", {}, True),
    ("wan", {"firewall": None}, False),
    ("kvm", {"servers": [{"id": "s", "name": "s"}],
             "devices": [{"id": "pc", "name": "PC", "vlan": "10", "console": "s"}]}, True),
    ("kvm", {}, False),
    ("net", {"remote": {"name": "VPN"}}, True),
    ("net", {}, False),
    ("speed", {}, True),
    ("public", {"servers": [{"id": "s", "name": "s", "guests": [{"id": "1", "name": "a", "host": "a"}]}]}, True),
    ("public", {}, False),
    ("internal", {}, True),
    ("lan", {"servers": [{"id": "s", "name": "s", "guests": [{"id": "1", "name": "a", "host": "a", "exposure": "local"}]}]}, True),
    ("lan", {"servers": [{"id": "s", "name": "s", "guests": [{"id": "1", "name": "a", "host": "a"}]}]}, False),
    ("ticks", {}, True),
    ("share", {"flows": [{"title": "f", "shares": [{"id": "m", "name": "Media"}]}]}, True),
    ("share", {}, False),
])
def test_legend_shows_only_used_entries(entry, extra, present):
    assert (entry in B.legend_rows(_legend_lab(**extra))) == present


def test_legend_draws_its_rows(ctx):
    h = B.legend(ctx, 40, 600, 500)
    rows = B.legend_rows(ctx.lab)
    assert h == 52 + len(rows) * B.LEGEND_ROW + 8
    texts = [n.title for n in ctx.d.nodes if n.id.endswith("-text")]
    assert "802.1Q trunk (tagged VLANs)" in texts and "port VLANs (tall = untagged)" in texts
    assert ctx.d.edges == []  # samples are shapes inside the panel, not edges
    trunk = nodes(ctx, "hl-legend-trunk")
    assert ctx.trunk_cable in trunk["hl-legend-trunk"].css and ctx.trunk_core in trunk["hl-legend-trunk-core"].css
    assert len([n for n in nodes(ctx, "hl-legend-access").values() if n.kind == "box"]) == 3
    speeds = [n for n in ctx.d.nodes if n.id.startswith("hl-legend-speed-") and n.kind == "box"]
    assert [round(n.h, 1) for n in speeds] == [9.5, 3.8, 2.4, 1.4]


def test_forwards_rows_and_protocol_pills(ctx):
    from spinagram.homelab.inventory import Forward

    ctx.lab.port_forwards = [Forward(port="80, 443", to="Traefik", proto="TCP/UDP", what="sites"),
                             Forward(port="22", to="Forgejo", proto="TCP")]
    h = B.forwards(ctx, 1790, 262, 570)
    assert h == 84 + 2 * B.FWD_ROW
    ns = nodes(ctx, "hl-")
    assert ns["hl-panel-forwards-sub"].title == "port forwards on OPNsense"
    pills = sorted(k for k in ns if k.endswith("-pill-t"))
    assert pills == ["hl-fwd-0-tcp-pill-t", "hl-fwd-0-udp-pill-t", "hl-fwd-1-tcp-pill-t"]
    assert ns["hl-fwd-0-tcp-pill"].x < ns["hl-fwd-0-udp-pill"].x  # TCP left of UDP, right-aligned
    assert ns["hl-fwd-0-udp-pill"].x + ns["hl-fwd-0-udp-pill"].w == pytest.approx(1790 + 570 - 24)


def test_cloud_remote_and_cloud_cards(ctx):
    from spinagram.homelab.inventory import Item

    bottom, ty = B.cloud(ctx, 1200, 100, "public IPv4")
    assert bottom == 100 + B.CLOUD_H
    ns = nodes(ctx, "hl-internet")
    assert ns["hl-internet"].kind == "cloud" and ns["hl-internet-title"].title == "Internet"
    B.remote_card(ctx, 700, 150, 300, Item(name="Remote access", icon="wireguard", note="VPN"), "#39c5cf")
    B.cloud_card(ctx, "cf", 1790, 146, 570, Item(name="Cloudflare", icon="cloudflare", note="DNS"))
    assert nodes(ctx, "hl-remote-name")["hl-remote-name"].title == "Remote access"
    assert nodes(ctx, "hl-cloud-cf-icon")["hl-cloud-cf-icon"].icon == "cloudflare"


def test_ssids_assignment_redaction_and_ppsk(theme):
    from spinagram.homelab.inventory import load as ld

    data = dict(LAB)
    data["devices"] = [{"id": "ap", "name": "U7", "type": "access point"}, {"id": "ap2", "name": "U6", "type": "access point"}]
    data["ssids"] = [{"name": "Home", "vlan": "10", "redacted": "Net A"}, {"name": "Guest", "vlan": "20"},
                     {"name": "Office", "vlans": ["10", "20"], "ap": "ap2"}]
    data["redact"] = {"ssid_names": True}
    lab = ld(data)
    assert [s.name for s in B.ssids_for(lab, "ap")] == ["Home", "Guest"]
    assert [s.name for s in B.ssids_for(lab, "ap2")] == ["Office"]
    c = B.Ctx.make(Diagram("S", "S"), theme, lab)
    B.ssid_list(c, "ap", 0, 0, B.ssids_for(lab, "ap"), None)
    B.ssid_list(c, "ap2", 0, 100, B.ssids_for(lab, "ap2"), None)
    ns = {n.id: n for n in c.d.nodes}
    assert ns["hl-ssids-ap-0-name"].title == "Net A" and ns["hl-ssids-ap-1-name"].title == "SSID 2"  # redacted
    assert ns["hl-ssids-ap-0-vlan"].title == "VLAN 10 · LAN"
    assert ns["hl-ssids-ap2-0-ppsk"].title == "PPSK" and "hl-ssids-ap2-0-v1" in ns
    c2 = B.Ctx.make(Diagram("S", "S"), theme, lab, unredacted=True)
    B.ssid_list(c2, "ap", 0, 0, B.ssids_for(lab, "ap"), None)
    assert {n.id: n for n in c2.d.nodes}["hl-ssids-ap-0-name"].title == "Home"
    assert B.ssid_height([]) == 0 and B.ssid_height(lab.ssids[:2]) == 22 + 34 + 8


def test_zone_panel(ctx):
    from spinagram.homelab.inventory import Zone

    B.zone_panel(ctx, "dmz", 700, 700, 900, 300, Zone(vlan="20", note="one LXC per service"))
    ns = nodes(ctx, "hl-zone-dmz")
    assert ns["hl-zone-dmz-vlan-pill-t"].title == "VLAN 20 · DMZ" and ns["hl-zone-dmz-note"].title == "one LXC per service"
    assert ctx.tint("#f0883e", 0.53, ctx.c("server-bg")) in ns["hl-zone-dmz"].css


@pytest.mark.parametrize("theme_name", ["homelab", "homelab-light"])
def test_panels_render_check_clean(theme_name):
    import yaml as _yaml
    from pathlib import Path

    from spinagram.homelab.inventory import from_reference

    th = Theme.load(theme_name)
    ref = load(from_reference(_yaml.safe_load((Path(__file__).parent / "fixtures/homelab/reference_inventory.yaml").read_text())))
    c = B.Ctx.make(Diagram("P", "P"), th, ref)
    B.header(c, 40, 2360, ref.meta.title, ref.meta.watermark, ref.meta.date)
    y = 150 + B.vlan_table(c, 40, 150, 500) + 20
    B.legend(c, 40, y, 500)
    B.cloud(c, 1200, 100, "semi-static public IPv4")
    B.remote_card(c, 700, 150, 300, ref.remote, c.vc("vpn"))
    for i, s in enumerate(ref.internet.cloud_services):
        B.cloud_card(c, f"c{i}", 1790, 146 + i * 54, 570, s)
    B.forwards(c, 1790, 262, 570)
    issues = [(i.item, i.kind, i.detail) for i in check(scenes([c.d], th)[0]) if i.kind not in ("icon-missing",)]
    assert issues == []


def test_namespace_guests_and_full_internal_names(ctx):
    g = _guest(id="cookiebot-uat", kind="ns", name="Cookiebot", internal="cookiebot-uat.int.aslamel.net")
    B.chip(ctx, "ns", 0, 0, 340, g)
    ns = nodes(ctx, "hl-chip-ns")
    assert ns["hl-chip-ns-id"].title == "ns" and "hl-chip-ns-ip" not in ns
    assert ns["hl-chip-ns-host"].title == "cookiebot-uat.int.aslamel.net"
    g = _guest(id="nas", kind="VM", name="NAS", internal="nas")
    B.chip(ctx, "vm", 0, 100, 340, g)
    vm = nodes(ctx, "hl-chip-vm")
    assert vm["hl-chip-vm-id"].title == "VM nas" and "hl-chip-vm-ip" not in vm  # no fake ".nas" address
    assert vm["hl-chip-vm-host"].title == "nas.internal"
