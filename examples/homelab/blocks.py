"""Homelab building blocks in a plain diagram: a folder-tab device card, a switch with VLAN-ticked ports, a trunk
and an access cable, hardware tiles and a service chip, placed by hand. Use them to give any network diagram the
homelab look; `spinagram.homelab.blocks` lists them all."""
from spinagram import Diagram
from spinagram.homelab import blocks as B
from spinagram.homelab.inventory import Device, Guest, Hw, Port, Switch

d = Diagram("BLOCKS01", "Homelab blocks in a plain diagram", canvas=(1500, 560), theme="homelab")
ctx = B.context(d, domain="example.com", vlans=[
    {"key": "10", "name": "LAN", "color": "#58a6ff"},
    {"key": "20", "name": "DMZ", "color": "#f0883e"},
])

sw = Switch(name="Core", type="switch", model="MikroTik CRS305", ip="10.0.10.2", internal="core", icons=["mikrotik"],
            ports=[Port(name="sfp1", to="NAS", speed="10G", untagged="10"),
                   Port(name="sfp2", to="Hypervisor", speed="10G", tagged=["10", "20"]),
                   Port(name="sfp3", to="free"), Port(name="sfp4", to="free")])
sw_w = 320 + B.ports_width(sw) + 40
core = B.folder_card(ctx, "core", 80, 120, sw_w, 112, sw, ctx.vc("10"), stroke=ctx.c("trunk-border"))
xs = B.port_xs(sw, 80 + 320)
B.port_row(ctx, sw, xs, 150, 232, core)

nas = Device(id="nas", name="NAS", type="storage", model="Synology DS923+", ip="10.0.10.5", internal="nas",
             icons=["synology"], vlan="10")
nas_w, nas_h = B.card_size(ctx, nas)
nas_card = B.folder_card(ctx, "nas", 80, 420, nas_w, nas_h, nas, ctx.vc("10"))
entry = 80 + B.tab_width(ctx, nas.name, nas.type) + 34
ctx.cable("nas", [(xs[0], 232), (xs[0], 300), (entry, 300), (entry, 420)], "10G", vlan="10",
          src=ctx.anchor(core, "bottom", xs[0]), dst=ctx.anchor(nas_card, "top", entry))
ctx.tag("nas-speed", entry + 6, 411, "10G", ctx.vc("10"))

hv = Device(id="pve", name="pve", type="server", model="Minisforum MS-01", ip="10.0.10.20", internal="pve",
            icons=["proxmox"], trunk=True)
hv_w, hv_h = B.card_size(ctx, hv)
hv_card = B.folder_card(ctx, "pve", 640, 420, hv_w, hv_h, hv, ctx.vc("10"), stroke=ctx.c("trunk-border"))
entry = 640 + B.tab_width(ctx, hv.name, hv.type) + 34
ctx.cable("pve", [(xs[1], 232), (xs[1], 320), (entry, 320), (entry, 420)], "10G", trunk=True,
          src=ctx.anchor(core, "bottom", xs[1]), dst=ctx.anchor(hv_card, "top", entry))

for i, hw in enumerate([Hw(label="CPU", value="i9-12900H", icon="glyph-cpu", sub="14 cores"),
                        Hw(label="Memory", value="64 GB DDR5", icon="glyph-ram")]):
    B.hw_tile(ctx, f"hw{i}", 1160, 120 + i * 64, 250, hw)
B.chip(ctx, "jellyfin", 1160, 300, 300, Guest(id="201", name="Jellyfin", icons=["jellyfin"], note="streaming",
                                                host="tv"))
