"""The homelab packer (HLB-03, HLB-05, HLB-16, HLB-36..38, HLB-40): no overlaps, no unflagged cable crossings."""
from __future__ import annotations

import copy
import os
import random
import subprocess
import sys
from pathlib import Path

import pytest
import yaml

from spinagram import Theme
from spinagram.homelab import blocks as B
from spinagram.homelab.inventory import from_reference, load
from spinagram.homelab.place import Rect, _balanced, cables_cross, plan

REF = yaml.safe_load((Path(__file__).parent / "fixtures/homelab/reference_inventory.yaml").read_text())
REF["_speeds"] = {"ether1": "2.5G", "ether2": "2.5G", "ether3": "2.5G", "ether5": "100M", "ether6": "2.5G",
                  "ether7": "100M", "sfpp1": "10G", "sfpp2": "10G"}


@pytest.fixture(scope="module")
def theme():
    return Theme.load("homelab")


def ref_lab(**drop):
    data = from_reference(copy.deepcopy(REF))
    for d in data["devices"]:
        if d["id"] == "jetkvm":
            d["console"] = "terra"
    for k in drop:
        data.pop(k, None)
    return load(data)


def _plan(lab, theme):
    return plan(lab, B.Ctx.make(None, theme, lab))


def _inside(a: Rect, b: Rect) -> bool:
    return a.x >= b.x - 0.5 and a.y >= b.y - 0.5 and a.right <= b.right + 0.5 and a.bottom <= b.bottom + 0.5


def _overlap(a: Rect, b: Rect) -> bool:
    return min(a.right, b.right) - max(a.x, b.x) > 0.5 and min(a.bottom, b.bottom) - max(a.y, b.y) > 0.5


def assert_sound(p):
    rects = p.rects()
    for i, (na, a) in enumerate(rects):
        assert a.x >= 39.5 and a.right <= p.W - 39.5 and a.bottom <= p.H - 39.5, f"{na} outside the canvas"
        for nb, b in rects[i + 1:]:
            assert not _overlap(a, b) or _inside(a, b) or _inside(b, a), f"{na} overlaps {nb}"
    for i, a in enumerate(p.cables):
        for b in p.cables[i + 1:]:
            if cables_cross(a.pts, b.pts):
                assert a.bridge or b.bridge, f"{a.id} crosses {b.id} without a bridge"
    runs = [(c.id, y0, min(x0, x1), max(x0, x1)) for c in p.cables for (x0, y0), (x1, y1) in zip(c.pts, c.pts[1:])
            if y0 == y1 and x0 != x1]
    for i, (a, ya, a0, a1) in enumerate(runs):
        for b, yb, b0, b1 in runs[i + 1:]:
            assert a == b or ya != yb or a1 <= b0 or b1 <= a0, f"{a} and {b} share lane y={ya}"
    cards = {f"device-{k}": r for k, r in p.devices.items()}
    for c in p.cables:
        for key, r in cards.items():
            if c.dst and c.dst[0] == key:
                continue
            body = Rect(r.x, r.y - B.TAB, r.w, r.h + B.TAB)
            for (x0, y0), (x1, y1) in zip(c.pts, c.pts[1:]):
                seg = Rect(min(x0, x1), min(y0, y1), abs(x1 - x0) or 0.01, abs(y1 - y0) or 0.01)
                assert not _overlap(seg, body), f"{c.id} runs through {key}"


def test_reference_lab_layout(theme):
    p = _plan(ref_lab(), theme)
    assert_sound(p)
    assert p.W == 2400 and p.cx == 1200
    assert p.networks.x == 40 and p.forwards.right == 2360
    isp_ports = dict((q.name, x) for x, q in p.isp_ports)
    assert isp_ports["cable"] == p.cx  # the internet line drops into the coax port
    assert p.wan_x == isp_ports["lan2"]
    assert [round(u) for u, _ in p.fw_uplinks] == [round(p.port_x[("switch", "ether1")]), round(p.port_x[("switch", "ether2")])]
    assert p.lacp is not None and p.lacp[2] == "LACP · dual 2.5G"
    order = sorted(p.devices, key=lambda k: p.devices[k].x)
    assert order == ["madcat", "jetkvm", "ap", "slzb"]  # port order
    assert {c.id for c in p.cables if c.bridge} == {"port-switch-sfpp1"}  # the 10G to MADCAT bridges over the rest
    terra = p.servers[0]
    assert terra.rect.x == 40 and terra.rect.right == 2360
    assert [len(run) for _, _, run in terra.zones[0].columns] == [2, 1, 2, 2]  # 7 groups, 4 balanced columns
    assert [g.name for _, _, run in terra.zones[0].columns for g in run][0] == "Edge & security"
    assert any(ln["id"] == "console-jetkvm" for ln in p.lines)


def test_balanced_partition_keeps_order():
    assert _balanced([5, 5, 5, 5], 2) == [0, 2]
    assert _balanced([10, 1, 1, 1, 1], 2) == [0, 1]
    assert _balanced([3], 4) == [0]
    starts = _balanced([4, 2, 2, 4, 1, 5], 3)
    runs = [sum([4, 2, 2, 4, 1, 5][s:e]) for s, e in zip(starts, starts[1:] + [6])]
    assert max(runs) == 6


@pytest.mark.parametrize("drop", [("isp",), ("firewall",), ("isp", "firewall"), ("port_forwards", "internet"),
                                  ("servers",), ("devices",), ("switches", "devices"), ("vlans_note",)])
def test_omitted_sections_repack(theme, drop):
    data = from_reference(copy.deepcopy(REF))
    for k in drop:
        data.pop(k, None)
    if "switches" in drop:
        data.pop("ssids", None)
    p = _plan(load(data), theme)
    assert_sound(p)
    if "isp" in drop:
        assert p.isp is None and p.firewall is None or p.firewall.y - B.TAB < 400
    if "port_forwards" in drop:
        assert p.forwards is None and p.cloud_services == []


def test_stub_isp(theme):
    data = from_reference(copy.deepcopy(REF))
    data["isp"] = {"name": "ONT", "type": "fiber", "stub": True}
    p = _plan(load(data), theme)
    assert_sound(p)
    assert p.isp.w == 340 and p.wan_x == p.cx


def test_big_switch_widens(theme):
    data = from_reference(copy.deepcopy(REF))
    ports = [{"name": f"ether{i}", "to": "free"} for i in range(1, 25)] + [{"name": f"sfpp{i}", "to": "free"} for i in range(1, 5)]
    ports[0] = {"name": "ether1", "to": "firewall", "speed": "1G", "tagged": ["10"]}
    data["switches"][0]["ports"] = ports
    data.pop("devices")
    data.pop("ssids")
    data["servers"][0]["port"] = "switch.sfpp1"
    p = _plan(load(data), theme)
    assert_sound(p)
    sw = p.switches["switch"]
    assert sw.w > 1500 and max(p.port_x.values()) < sw.right


def random_lab(seed: int) -> dict:
    r = random.Random(seed)
    keys = [str(k) for k in r.sample([10, 20, 30, 40, 50, 99], r.randint(2, 5))]
    vlans = [{"key": k, "name": f"V{k}", "color": r.choice(["#58a6ff", "#f0883e", "#bc8cff", "#3fb950"]),
              "subnet": f"10.0.{k}.0/24"} for k in keys] + [{"key": "wan", "name": "WAN", "color": "#f85149"}]
    n_rj, n_sfp = r.randint(4, 16), r.randint(0, 3)
    ports = [{"name": f"ether{i + 1}", "to": "free"} for i in range(n_rj)] + [{"name": f"sfpp{i + 1}", "to": "free"} for i in range(n_sfp)]
    free = list(range(len(ports)))
    r.shuffle(free)
    has_fw = r.random() < 0.8
    if has_fw:
        for i in sorted(free[: r.randint(1, 2)]):
            ports[i] = {"name": ports[i]["name"], "to": "firewall", "speed": "1G", "tagged": keys[:2]}
        free = free[2:]
    devices = []
    for k in range(r.randint(0, min(6, len(free)))):
        did = f"dev{k}"
        devices.append({"id": did, "name": f"Device {k}", "type": r.choice(["pc", "nas", "access point", "tv"]),
                        "vlan": r.choice(keys), "ip": f"10.0.{keys[0]}.{k + 10}", "model": "Box " * r.randint(1, 4)})
        for i in free[: r.randint(1, 2)]:
            ports[i] = {"name": ports[i]["name"], "to": did, "speed": r.choice(["10G", "2.5G", "1G", "100M"]),
                        "untagged": r.choice(keys)}
            free.remove(i)
    servers = []
    if free and r.random() < 0.7:
        i = free.pop()
        ports[i] = {"name": ports[i]["name"], "to": "srv", "speed": "10G", "tagged": keys}
        groups = [{"name": f"G{g}", "guests": [{"id": str(100 + g * 10 + j), "name": f"App {g}-{j}", "host": f"a{g}{j}"}
                                             for j in range(r.randint(1, 5))]} for g in range(r.randint(1, 6))]
        servers.append({"id": "srv", "name": "srv", "hw": [{"label": "CPU", "value": "x"}] * r.randint(0, 6),
                        "guests": [{"id": "1", "name": "NAS", "vlan": keys[0]}] if r.random() < 0.5 else [],
                        "zones": [{"vlan": keys[-1], "groups": groups}]})
    lab = {"vlans": vlans, "switches": [{"id": "sw", "name": "Switch", "ports": ports}], "devices": devices,
           "servers": servers, "ssids": [{"name": "Home", "vlan": keys[0]}] if r.random() < 0.5 else []}
    if has_fw:
        lab["firewall"] = {"name": "FW", "type": "router", "services": [{"name": f"S{i}"} for i in range(r.randint(0, 7))],
                           "hw": [{"label": "CPU", "value": "x"}] * r.randint(0, 4)}
        if r.random() < 0.6:
            lab["isp"] = {"name": "ISP", "stub": r.random() < 0.4, "ports": [{"name": "cable", "kind": "coax"}, {"name": "lan1"}],
                          "firewall_port": "lan1"}
    if free and r.random() < 0.5:  # an access switch on the core, with its own devices and maybe a second server
        i = free.pop()
        ports[i] = {"name": ports[i]["name"], "to": "acc", "speed": "10G", "tagged": keys}
        acc_ports = [{"name": "up", "to": "sw", "speed": "10G", "tagged": keys}]
        for k in range(r.randint(1, 4)):
            did = f"leaf{k}"
            devices.append({"id": did, "name": f"Leaf {k}", "type": "pc", "vlan": keys[0]})
            acc_ports.append({"name": f"p{k + 1}", "to": did, "speed": r.choice(["1G", "100M"]), "untagged": keys[0]})
        if r.random() < 0.5:
            acc_ports.append({"name": "p9", "to": "srv2", "speed": "1G", "tagged": keys})
            servers.append({"id": "srv2", "name": "srv2", "hw": [{"label": "CPU", "value": "y"}]})
        lab["switches"].append({"id": "acc", "name": "Access", "ports": acc_ports})
    if not any(d["type"] == "access point" for d in devices):
        lab["ssids"] = []
    return lab


def test_switch_chain_and_two_servers(theme):
    from spinagram.yaml_io import load as load_path

    [d] = load_path(Path(__file__).parent.parent / "examples/homelab/multi.yaml")
    p = _plan(d.lab, theme)
    assert_sound(p)
    core, acc = p.switches["core"], p.switches["access"]
    assert acc.y > core.bottom  # the access switch sits in the core's device row
    for dev in ("desk", "printer", "ap"):
        assert p.devices[dev].y > acc.bottom  # its devices: a second row under it
    assert p.devices["nas"].y == acc.y  # the NAS shares the first row with the access switch
    assert p.gutter > 0 and [s.server.id for s in p.servers] == ["pve1", "pve2"]
    for s in p.servers:
        assert s.rect.right <= p.W - 40 - p.gutter + 0.5
    ends = {c.dst[0]: c for c in p.cables if c.gutter}
    assert set(ends) == {"server-pve1", "server-pve2"}
    for sid, c in ends.items():
        r = next(s.rect for s in p.servers if f"server-{s.server.id}" == sid)
        assert c.dst[1] == "right" and c.pts[-1] == (r.right, c.pts[-1][1]) and r.y < c.pts[-1][1] < r.bottom
    gx = {sid: c.pts[-2][0] for sid, c in ends.items()}
    assert gx["server-pve1"] < gx["server-pve2"]  # the top server takes the inner gutter lane
    assert any(c.bridge for c in p.cables)  # the one crossing this lab cannot avoid is a bridge


@pytest.mark.parametrize("seed", range(50))
def test_random_labs_are_sound(theme, seed):
    assert_sound(_plan(load(random_lab(seed)), theme))


def test_plan_is_deterministic_across_hash_seeds():
    code = ("import copy,json,hashlib,sys; sys.path.insert(0,'tests'); import test_homelab_place as T; "
            "from spinagram import Theme; p=T._plan(T.ref_lab(), Theme.load('homelab')); "
            "print(hashlib.sha256(json.dumps([(n,r.x,r.y,r.w,r.h) for n,r in p.rects()]+[c.pts for c in p.cables]).encode()).hexdigest())")
    outs = {subprocess.run([sys.executable, "-c", code], env={**os.environ, "PYTHONHASHSEED": str(s)}, capture_output=True,
                           text=True, check=True).stdout.strip() for s in range(10)}
    assert len(outs) == 1
