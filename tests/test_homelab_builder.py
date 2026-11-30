"""The Homelab builder: verbs, YAML entry and the preferred theme (HLB-17, HLB-18, HLB-20)."""
from __future__ import annotations

import pytest
import yaml

from spinagram import Diagram, Homelab, Theme, scenes
from spinagram.homelab import load
from spinagram.layout import build_scene
from spinagram.yaml_io import from_dict
from spinagram.yaml_io import load as load_path

YAML = """
type: homelab
id: HL
title: Lab
meta: {title: Lab, domain: example.com, date: November 2026}
vlans:
  - {key: "10", name: LAN, subnet: 10.0.10.0/24, color: "#58a6ff"}
  - {key: "20", name: DMZ, color: "#f0883e"}
internet:
  speed: {down: 600 Mbit/s, up: 50 Mbit/s}
  cloud_services: [{name: Cloudflare, icon: cloudflare, note: DNS}]
remote: {name: Remote access, note: WireGuard, icon: wireguard}
isp:
  name: Modem
  ports: [{name: cable, label: Cable, kind: coax}, {name: lan1, label: 1G}]
  firewall_port: lan1
firewall:
  name: OPNsense
  hw: [{label: CPU, value: i3-9100T, icon: glyph-cpu}]
  services: [{name: AdGuard Home, icon: adguard}]
switches:
  - id: core
    name: MikroTik
    ports:
      - {name: ether1, to: firewall, speed: 2.5G, tagged: ["10", "20"]}
      - {name: ether2, to: PC, speed: 1G, untagged: "10"}
      - {name: sfpp1, to: terra, speed: 10G, tagged: ["10", "20"]}
devices: [{id: pc, name: PC, vlan: "10"}]
ssids: [{name: Home, vlan: "10"}]
port_forwards: [{port: "443", to: Traefik, proto: TCP/UDP, what: sites}]
servers:
  - id: terra
    name: terra
    hw: [{label: CPU, value: Ryzen}]
    guests:
      - id: "133"
        name: TrueNAS
        kind: VM
        vlan: "10"
        pools: [{name: Vault, pct: 48, groups: [{kind: hdd, count: 7, label: RAIDZ1}]}]
    zones:
      - vlan: "20"
        note: one LXC per service
        groups:
          - name: Edge
            guests:
              - {id: "149", name: Edge stack, docker: true, apps: [{name: Traefik, host: traefik}]}
flows:
  - title: Media
    nodes: [{id: seerr, name: Seerr}]
    stacks: [{id: arrs, ct: "154", nodes: [{id: sonarr, name: Sonarr}]}]
    shares: [{id: media, name: Media share}]
    edges: ["seerr -> arrs: request"]
"""


def built() -> Homelab:
    h = Homelab("HL", "Lab", domain="example.com", date="November 2026")
    h.vlan(10, "LAN", subnet="10.0.10.0/24", color="#58a6ff")
    h.vlan("20", "DMZ", color="#f0883e")
    h.internet(down="600 Mbit/s", up="50 Mbit/s")
    h.cloud("Cloudflare", icon="cloudflare", note="DNS")
    h.remote(note="WireGuard")
    h.isp("Modem").port("cable", label="Cable", kind="coax").port("lan1", label="1G", firewall=True)
    fw = h.firewall("OPNsense").hw("CPU", "i3-9100T", icon="glyph-cpu")
    fw.service("AdGuard Home", icon="adguard")
    sw = h.switch("core", "MikroTik")
    sw.port("ether1", to="firewall", speed="2.5G", tagged=[10, 20]).port("ether2", to="PC", speed="1G", untagged=10)
    sw.port("sfpp1", to="terra", speed="10G", tagged=["10", "20"])
    h.device("pc", "PC", vlan=10)
    h.ssid("Home", vlan="10")
    h.forward(443, "Traefik", proto="TCP/UDP", what="sites")
    srv = h.server("terra", "terra").hw("CPU", "Ryzen")
    srv.guest(133, "TrueNAS", kind="VM", vlan="10").pool("Vault", pct=48).disks("hdd", 7, label="RAIDZ1")
    srv.zone(20, note="one LXC per service").group("Edge").guest(149, "Edge stack", docker=True).app(
        "Traefik", host="traefik")
    f = h.flow("Media")
    f.node("seerr", "Seerr")
    f.stack("arrs", ct=154).node("sonarr", "Sonarr")
    f.share("media", "Media share").edge("seerr -> arrs: request")
    return h


def test_verbs_build_the_same_lab_as_yaml():
    from_yaml = from_dict(yaml.safe_load(YAML))
    assert isinstance(from_yaml, Homelab)
    assert built().lab == from_yaml.lab


def test_yaml_file_loads_through_the_normal_loader(tmp_path):
    p = tmp_path / "lab.yaml"
    p.write_text(YAML)
    [d] = load_path(p)
    assert isinstance(d, Homelab) and d.id == "HL" and d.title == "Lab" and d.base_dir == tmp_path


def test_inventory_round_trip():
    h = built()
    data = h.inventory()
    assert data["type"] == "homelab" and data["id"] == "HL"
    again = Homelab.from_inventory(data)
    assert again.lab == h.lab and again.id == h.id and again.title == h.title
    assert yaml.safe_load(yaml.safe_dump(data)) == data


def test_load_path_classmethod(tmp_path):
    p = tmp_path / "lab.yaml"
    p.write_text(YAML)
    assert Homelab.load(p).lab == load(yaml.safe_load(YAML))


def test_yaml_needs_an_id():
    with pytest.raises(ValueError, match="missing required key 'id'"):
        from_dict({"type": "homelab", "meta": {"title": "x"}})


def test_verbs_validate_at_inventory_time():
    h = built()
    h.device("tv", "TV", vlan="99")
    with pytest.raises(ValueError, match="'tv' uses unknown VLAN '99'"):
        h.inventory()


def test_title_defaults_to_meta_title():
    h = Homelab.from_inventory({"id": "x", "meta": {"title": "Home"}})
    assert h.title == "Home" and h.lab.meta.title == "Home"


def test_preferred_theme_follows_the_mode():
    assert built().preferred_theme() == "homelab"
    assert Homelab("x", "X", mode="light").preferred_theme() == "homelab-light"
    assert Diagram("d", "D").preferred_theme() is None


def test_implicit_theme_is_replaced_by_the_preferred_one(monkeypatch):
    monkeypatch.delenv("SPINAGRAM_THEME", raising=False)
    implicit = Theme.load()
    assert implicit.implicit
    assert implicit.for_diagram(built()).data.get("name") == "homelab"
    assert implicit.for_diagram(Homelab("x", "X", mode="light")).data.get("name") == "homelab-light"
    assert implicit.for_diagram(Diagram("d", "D")) is implicit


def test_a_chosen_theme_wins(monkeypatch):
    monkeypatch.delenv("SPINAGRAM_THEME", raising=False)
    chosen = Theme.load("default")
    assert not chosen.implicit and chosen.for_diagram(built()) is chosen
    monkeypatch.setenv("SPINAGRAM_THEME", "default")
    env = Theme.load()
    assert not env.implicit and env.for_diagram(built()) is env


def test_scenes_render_with_the_preferred_theme(monkeypatch):
    monkeypatch.delenv("SPINAGRAM_THEME", raising=False)
    sc = scenes([built()])[0]
    assert sc.background.lower() == "#0b0f15"
    sc = build_scene(built(), Theme.load())
    assert sc.background.lower() == "#0b0f15"
    sc = scenes([built()], theme="default")[0]
    assert sc.background.lower() != "#0b0f15"
