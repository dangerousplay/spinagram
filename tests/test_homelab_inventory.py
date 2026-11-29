"""Homelab inventory schema: load, dump, validation and the reference converter (HLB-01, HLB-18, HLB-19)."""
from __future__ import annotations

import copy
import re

import pytest

from spinagram.homelab.inventory import dump, from_reference, load, port_links

LAB = {
    "type": "homelab", "id": "HL", "title": "Lab",
    "meta": {"title": "My Homelab", "date": "November 2026", "domain": "example.com"},
    "vlans": [{"key": 10, "name": "LAN", "subnet": "10.0.10.0/24", "color": "#58a6ff"},
              {"key": "20", "name": "DMZ", "color": "#f0883e"},
              {"key": "wan", "tag": "ISP", "name": "WAN", "color": "#f85149"}],
    "internet": {"speed": {"down": "600 Mbit/s", "up": "50 Mbit/s"},
                 "cloud_services": [{"name": "Cloudflare", "icon": "cloudflare"}]},
    "isp": {"name": "Modem", "ports": [{"name": "cable", "label": "Cable", "kind": "coax"}, {"name": "lan1"}],
            "firewall_port": "lan1"},
    "firewall": {"name": "OPNsense", "hw": [{"label": "CPU", "value": "i3"}]},
    "switches": [{"id": "core", "name": "MikroTik", "ports": [
        {"name": "ether1", "to": "firewall", "speed": "2.5G", "tagged": [10, 20]},
        {"name": "ether2", "to": "PC", "speed": "1G", "untagged": 10},
        {"name": "sfpp1", "to": "terra", "speed": "10G", "tagged": ["10", "20"]}]}],
    "devices": [{"id": "pc", "name": "PC", "vlan": 10}],
    "servers": [{"id": "terra", "name": "terra",
                 "guests": [{"id": 133, "kind": "VM", "name": "TrueNAS", "vlan": 10,
                             "pools": [{"name": "Vault", "pct": 48, "groups": [{"kind": "hdd", "count": 7}]}]}],
                 "zones": [{"vlan": 20, "groups": [{"name": "Edge", "guests": [
                     {"id": 149, "name": "Edge stack", "docker": True,
                      "apps": [{"name": "Traefik", "host": "traefik"}]}]}]}]}],
}


def lab(**changes):
    data = copy.deepcopy(LAB)
    for path, value in changes.items():
        cur = data
        keys = path.split("__")
        for k in keys[:-1]:
            cur = cur[int(k)] if k.isdigit() else cur[k]
        last = keys[-1]
        cur[int(last) if last.isdigit() else last] = value
    return data


def test_load_types_and_numbers_become_text():
    lb = load(LAB)
    assert [v.key for v in lb.vlans] == ["10", "20", "wan"]
    assert [v.tag for v in lb.vlans] == ["VLAN 10", "VLAN 20", "ISP"]
    port = lb.switches[0].ports[0]
    assert port.tagged == ["10", "20"] and port.speed == "2.5G"
    assert lb.switches[0].ports[1].untagged == "10"
    g = lb.servers[0].guests[0]
    assert g.id == "133" and g.kind == "VM" and g.pools[0].groups[0].count == 7
    assert lb.servers[0].zones[0].vlan == "20" and lb.servers[0].zones[0].groups[0].guests[0].apps[0].host == "traefik"


def test_dump_round_trip_drops_defaults():
    lb = load(LAB)
    out = dump(lb)
    assert load(out) == lb
    assert "tag" not in out["vlans"][0] and out["vlans"][2]["tag"] == "ISP"
    assert "redact" not in out and "kind" not in out["servers"][0]["zones"][0]["groups"][0]["guests"][0]


def test_port_flags():
    ports = load(LAB).switches[0].ports
    assert [p.is_sfp for p in ports] == [False, False, True]
    assert not ports[0].unused and load(lab(switches__0__ports__1__to="free")).switches[0].ports[1].unused


def test_port_links_by_name_and_explicit_port():
    links = port_links(load(LAB))
    assert links == {"firewall": ("core", "ether1"), "pc": ("core", "ether2"), "terra": ("core", "sfpp1")}
    links = port_links(load(lab(devices__0__port="core.sfpp1")))
    assert links["pc"] == ("core", "sfpp1")


@pytest.mark.parametrize("changes, message", [
    ({"devices__0__vlan": "99"}, "'pc' uses unknown VLAN '99'"),
    ({"switches__0__ports__1__untagged": "77"}, "port core.ether2 uses unknown VLAN '77'"),
    ({"switches__0__ports__1__tagged": ["10", "88"]}, "port core.ether2 uses unknown VLAN '88'"),
    ({"switches__0__ports__1__name": "ether1"}, "switch 'core' lists port 'ether1' twice"),
    ({"switches__0__ports__1__speed": "40G"}, "speed '40G'"),
    ({"devices__0__port": "core.ether9"}, "'pc' is on port 'core.ether9', which does not exist"),
    ({"devices__0__port": "edge.ether1"}, "'pc' is on port 'edge.ether1', which does not exist"),
    ({"servers__0__guests__0__id": 149}, "server 'terra' has two guests with id '149'"),
    ({"servers__0__guests__0__kind": "LXC"}, "kind 'LXC'; use CT, VM or ns"),
    ({"servers__0__zones__0__vlan": "5"}, "zone of 'terra' uses unknown VLAN '5'"),
    ({"devices__0__id": "terra"}, "id 'terra' is used twice"),
    ({"vlans__1__key": "10"}, "VLAN '10' is listed twice"),
    ({"isp__firewall_port": "lan7"}, "firewall_port 'lan7'"),
    ({"devices__0__console": "nas"}, "console of unknown server 'nas'"),
    ({"meta__mode": "sepia"}, "meta.mode 'sepia'"),
    ({"switches__0__ports__0__colour": "red"}, "unknown key 'colour' in switches[0].ports[0]"),
    ({"devices__0__name": None}, None),
])
def test_validation_errors_name_the_item(changes, message):
    data = lab(**changes)
    if message is None:  # a required key missing
        del data["devices"][0]["name"]
        message = "devices[0] is missing 'name'"
    with pytest.raises(ValueError, match=re.escape(message)):
        load(data)


def test_ssid_references():
    with pytest.raises(ValueError, match="SSID 'Home' is on unknown access point 'ap9'"):
        load(lab(ssids=[{"name": "Home", "vlan": "10", "ap": "ap9"}]))
    with pytest.raises(ValueError, match="SSID 'Guest' uses unknown VLAN '30'"):
        load(lab(ssids=[{"name": "Guest", "vlans": ["10", 30]}]))


REF = {
    "meta": {"title": "My Homelab", "title_redacted": "My Homelab", "domain": "example.com"},
    "redact": {"domain": True, "domain_placeholder": "redacted.com", "ssid_names": True},
    "vlans": [{"key": "10", "tag": "VLAN 10", "name": "LAN", "color": "#58a6ff"},
              {"key": "20", "tag": "VLAN 20", "name": "DMZ", "color": "#f0883e"},
              {"key": "wan", "tag": "Fritzbox", "name": "WAN", "color": "#f85149"}],
    "internet": {"speed": {"down": "600 Mbit/s", "up": "50 Mbit/s"}},
    "fritzbox": {"name": "FRITZ!Box", "type": "ISP router", "lan_ports": ["2.5G", "1G", "1G"], "opnsense_port": 1},
    "opnsense": {"name": "OPNsense", "type": "router/firewall", "wan_ip": ".20"},
    "switch": {"name": "MikroTik", "ports": [{"name": "ether1", "to": "OPNsense", "tagged": ["10", "20"]},
                                             {"name": "ether3", "to": "MADCAT", "untagged": "10"}]},
    "devices": {"madcat": {"name": "MADCAT", "type": "workstation", "vlan": "10"}},
    "ssids": [{"name": "Home", "redacted": "Home", "vlan": "10"}],
    "remote": {"name": "Remote access", "note": "WireGuard VPN"},
    "port_forwards": [{"port": "22", "proto": "TCP", "to": "Forgejo", "what": "git"}],
    "terra": {"name": "terra", "type": "server", "hw": [{"icon": "glyph-cpu", "label": "CPU", "value": "Ryzen"}],
              "dmz_groups": [{"name": "Dev", "guests": [{"id": 131, "name": "Forgejo", "host": "git"}]}],
              "other_guests": {"truenas": {"id": 133, "kind": "VM", "vlan": "10", "name": "TrueNAS"}},
              "media_pipeline": {"nodes": {"seerr": {"name": "Seerr", "ct": 153}},
                                 "shares": {"media": {"name": "Media share"}},
                                 "arrs": [{"name": "Sonarr", "icon": "sonarr"}]}},
    "_speeds": {"ether1": "2.5G", "ether3": "10G"},
}


def test_reference_converter_maps_every_section():
    out = from_reference(REF)
    lb = load(out)
    assert lb.meta.title == "My Homelab" and "title_redacted" not in out["meta"]
    assert lb.redact.domain and lb.redact.ssid_names
    assert [v.key for v in lb.vlans] == ["10", "20", "wan"]
    assert lb.internet.speed.down == "600 Mbit/s"
    assert [p.name for p in lb.isp.ports] == ["cable", "lan1", "lan2", "lan3"]
    assert [p.label for p in lb.isp.ports] == ["Cable", "2.5G", "1G", "1G"]
    assert lb.isp.firewall_port == "lan2" and lb.isp.ports[2].note == "exposed host"
    assert lb.firewall.name == "OPNsense" and lb.firewall.wan_ip == ".20"
    sw = lb.switches[0]
    assert sw.ports[0].to == "firewall" and sw.ports[0].speed == "2.5G" and sw.ports[1].speed == "10G"
    assert [d.id for d in lb.devices] == ["madcat"]
    assert lb.ssids[0].name == "Home"
    assert lb.remote.name == "Remote access" and lb.remote.icon == "wireguard"
    assert lb.port_forwards[0].to == "Forgejo"
    srv = lb.servers[0]
    assert srv.id == "terra" and srv.hw[0].value == "Ryzen"
    assert srv.guests[0].id == "133" and srv.guests[0].kind == "VM"
    assert srv.zones[0].vlan == "20" and srv.zones[0].groups[0].guests[0].host == "git"
    flow = lb.flows[0]
    assert flow.nodes[0].ct == "153" and flow.stacks[0].nodes[0].name == "Sonarr" and flow.shares[0].id == "media"
    assert port_links(lb)["madcat"] == ("switch", "ether3")


def test_reference_converter_stub_isp_has_no_ports():
    ref = copy.deepcopy(REF)
    ref["fritzbox"] = {"name": "ONT", "stub": True}
    lb = load(from_reference(ref))
    assert lb.isp.stub and lb.isp.ports == []


def test_the_full_reference_inventory_converts():
    yaml = pytest.importorskip("yaml")
    from pathlib import Path

    p = Path(__file__).parent / "fixtures" / "homelab" / "reference_inventory.yaml"
    lb = load(from_reference(yaml.safe_load(p.read_text())))
    assert len(lb.servers[0].zones[0].groups) == 7 and load(dump(lb)) == lb
