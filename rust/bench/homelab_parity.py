"""Homelab parity: the inventory loader and the packer in Rust against the Python reference.

``--schema``  ``inventory.load`` (Python) against ``_core.homelab_validate`` (Rust) for every example, seeded random
              inventories and seeded mutations of them (a wrong type, an unknown key, a dangling reference ...): the
              normalised inventory, or the exact error message, must be identical.
``--plan``    ``place.plan_json(place.plan(...))`` against ``_core.homelab_plan`` for every example (at several canvas
              widths, redacted and not) and seeded random inventories: identical plan JSON.
``--model``   ``yaml_io.dump(h, exact=True)`` of the Python-expanded ``Homelab`` against ``_core.homelab_expand``: the
              ``zones``, ``nodes``, ``edges``, ``canvas`` and ``meta.homelab.services`` of the spec, on the same
              examples and seeded labs as ``--plan`` (an expansion error must match too).
``--write-fixtures``  rewrites ``rust/spinagram-homelab/tests/data`` (the example inventories as JSON and the theme
              JSON with ``$SPINAGRAM`` for the package directory) that the crate's own golden test reads.

JSON values are compared parsed (``1627`` equals ``1627.0``), never as bytes. Prints ``N of N identical`` and exits 1
on any difference, showing the first one. Run after installing the wheel:
    uv run python rust/bench/homelab_parity.py --schema
    uv run python rust/bench/homelab_parity.py --plan
    uv run python rust/bench/homelab_parity.py --model
"""
from __future__ import annotations

import argparse
import copy
import dataclasses
import json
import random
import sys
import time
from pathlib import Path
from typing import Any

import yaml

from spinagram import _core as core
from spinagram import rust
from spinagram.homelab import blocks as B
from spinagram.homelab import inventory as inv
from spinagram.homelab import place
from spinagram.theme import Theme

ROOT = Path(__file__).resolve().parents[2]
EXAMPLES = sorted((ROOT / "examples" / "homelab").glob("*.yaml"))
FIXTURES = ROOT / "rust" / "spinagram-homelab" / "tests" / "data"
SEED = 20261130
SPEEDS = list(inv.SPEEDS)


# ------------------------------------------------------------------------------------------------ comparing
def diff(a: Any, b: Any, path: str = "$") -> str | None:
    """The path of the first difference between two parsed JSON values (numbers compare by value)."""
    if isinstance(a, bool) or isinstance(b, bool):
        return None if (isinstance(a, bool) and isinstance(b, bool) and a == b) else f"{path}: {a!r} != {b!r}"
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return None if a == b else f"{path}: {a!r} != {b!r}"
    if isinstance(a, dict) and isinstance(b, dict):
        for k in sorted(set(a) | set(b)):
            if k not in a or k not in b:
                return f"{path}.{k}: missing in {'python' if k not in a else 'rust'}"
            d = diff(a[k], b[k], f"{path}.{k}")
            if d:
                return d
        return None
    if isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            return f"{path}: length {len(a)} != {len(b)}"
        for i, (x, y) in enumerate(zip(a, b)):
            d = diff(x, y, f"{path}[{i}]")
            if d:
                return d
        return None
    return None if (type(a) is type(b) and a == b) else f"{path}: {a!r} != {b!r}"


# ------------------------------------------------------------------------------------------------ random labs
WORDS = ["Core", "Edge", "Lab", "Rack", "Nova", "Atlas", "Orion", "Pixel", "Delta", "Cobalt", "Ember", "Quartz",
         "Home Assistant", "Nextcloud", "Vaultwarden", "Jellyfin", "A rather long name that keeps going on", "Café",
         "ünïcode · name", "→ arrow", "日本語", "WWWWWWWWWWWW", "iiiiiiiiiiii", "x", "TrueNAS Scale", "Pi-hole"]
TYPES = ["router/firewall", "storage", "workstation", "printer", "camera", "tv", "access point", "ISP box", "server"]
MODELS = ["MikroTik CRS326-24S+2Q+", "Dell R730xd", "UniFi U7 Pro", "Raspberry Pi 5", "Brother HL-L2350DW", "custom"]
ICONS = ["opnsense", "mikrotik", "proxmox", "unifi", "linux", "truenas-scale", "home-assistant", "docker", "nextcloud"]
COLORS = ["#58a6ff", "#f0883e", "#e3b341", "#f85149", "#3fb950", "#a371f7", "#79c0ff"]
OS = ["Proxmox VE 9.0", "RouterOS 7.20", "OPNsense 26.7", "Debian 13", "TrueNAS 25.04"]
HOSTS = ["cloud", "vault", "jelly", "a-very-long-public-hostname-for-a-chip", "ha"]


def txt(rng: random.Random) -> str:
    return rng.choice(WORDS)


def maybe(rng: random.Random, p: float, value: Any) -> Any:
    return value if rng.random() < p else None


def put(d: dict, key: str, value: Any) -> None:
    if value is not None:
        d[key] = value


def guest(rng: random.Random, gid: str, in_zone: bool, vkeys: list[str]) -> dict:
    g: dict[str, Any] = {"id": int(gid) if gid.isdigit() and rng.random() < 0.6 else gid, "name": txt(rng)}
    put(g, "kind", rng.choice([None, "CT", "VM", "ns"]))
    n = rng.choice([0, 1, 1, 2, 3, 4])
    if n:
        g["icons"] = rng.sample(ICONS, n)
    put(g, "note", maybe(rng, 0.6, txt(rng)))
    put(g, "ip", maybe(rng, 0.5, rng.choice([f"10.0.{rng.randint(0, 99)}.{rng.randint(1, 254)}", f".{rng.randint(1, 254)}"])))
    put(g, "vlan", maybe(rng, 0.3, rng.choice(vkeys) if vkeys else None))
    put(g, "node", maybe(rng, 0.15, rng.choice(["pve1", "pve2"])))
    put(g, "host", maybe(rng, 0.4, rng.choice(HOSTS)))
    put(g, "internal", maybe(rng, 0.25, rng.choice(["nas", "svc.lan", "a-long-internal-name"])))
    put(g, "exposure", maybe(rng, 0.3, rng.choice(["local", "public"])))
    put(g, "url", maybe(rng, 0.1, "https://example.com/x"))
    if rng.random() < 0.2:
        g["docker"] = True
    if rng.random() < 0.3:
        g["apps"] = [{k: v for k, v in {"name": txt(rng), "icon": maybe(rng, 0.6, rng.choice(ICONS)),
                                        "host": maybe(rng, 0.5, rng.choice(HOSTS)), "note": maybe(rng, 0.5, txt(rng))
                                        }.items() if v is not None} for _ in range(rng.randint(1, 4))]
    if not in_zone and rng.random() < 0.5:
        g["pools"] = [pool(rng) for _ in range(rng.randint(1, 2))]
        if rng.random() < 0.5:
            g["addons"] = rng.sample(ICONS, rng.randint(1, 3))
        put(g, "addons_text", maybe(rng, 0.4, txt(rng)))
        put(g, "badge", maybe(rng, 0.2, "docker"))
        put(g, "footer", maybe(rng, 0.3, txt(rng)))
    return g


def pool(rng: random.Random) -> dict:
    p: dict[str, Any] = {"name": txt(rng)}
    put(p, "layout", maybe(rng, 0.6, "RAIDZ2"))
    put(p, "used", maybe(rng, 0.6, "12 TB of 40 TB"))
    put(p, "pct", maybe(rng, 0.7, rng.choice([0, 12.5, 50, 91, "80"])))
    put(p, "warn", maybe(rng, 0.3, rng.choice([70, 85.5])))
    groups = []
    for _ in range(rng.randint(0, 5)):
        gr: dict[str, Any] = {}
        put(gr, "kind", maybe(rng, 0.8, rng.choice(["hdd", "ssd", "nvme", "tape"])))
        put(gr, "count", maybe(rng, 0.9, rng.choice([1, 2, 4, 8, 12, 24, "3"])))
        put(gr, "label", maybe(rng, 0.8, txt(rng)))
        put(gr, "sub", maybe(rng, 0.5, txt(rng)))
        put(gr, "sub2", maybe(rng, 0.3, txt(rng)))
        groups.append(gr)
    if groups:
        p["groups"] = groups
    return p


def server(rng: random.Random, sid: str, vkeys: list[str]) -> dict:
    s: dict[str, Any] = {"id": sid, "name": rng.choice([sid, txt(rng)])}
    put(s, "type", maybe(rng, 0.3, rng.choice(["server", "NAS", None])) if rng.random() < 0.5 else None)
    put(s, "model", maybe(rng, 0.8, rng.choice(MODELS)))
    put(s, "ip", maybe(rng, 0.8, f"10.0.99.{rng.randint(2, 99)}"))
    put(s, "internal", maybe(rng, 0.5, sid))
    put(s, "os", maybe(rng, 0.7, rng.choice(OS)))
    if rng.random() < 0.7:
        s["icons"] = rng.sample(ICONS, rng.randint(1, 2))
    put(s, "vlan", maybe(rng, 0.3, rng.choice(vkeys) if vkeys else None))
    if rng.random() < 0.7:
        s["hw"] = [{k: v for k, v in {"label": rng.choice(["CPU", "MEMORY", "GPU", "DISK"]), "value": txt(rng),
                                      "icon": maybe(rng, 0.5, "glyph-cpu"), "sub": maybe(rng, 0.4, txt(rng))}.items()
                    if v is not None} for _ in range(rng.randint(1, 4))]
    n = 100
    if rng.random() < 0.5:
        s["guests"] = []
        for _ in range(rng.randint(1, 3)):
            n += 1
            s["guests"].append(guest(rng, str(n), False, vkeys))
    if vkeys and rng.random() < 0.7:
        s["zones"] = []
        for _ in range(rng.randint(1, 3)):
            z: dict[str, Any] = {"vlan": rng.choice(vkeys)}
            put(z, "note", maybe(rng, 0.4, txt(rng)))
            z["groups"] = []
            for _ in range(rng.randint(0, 5)):
                gs = []
                for _ in range(rng.randint(0, 5)):
                    n += 1
                    gs.append(guest(rng, rng.choice([str(n), f"ns{n}"]), True, vkeys))
                z["groups"].append({"name": txt(rng), "guests": gs})
            s["zones"].append(z)
    return s


def flow(rng: random.Random, i: int) -> dict:
    ids = [f"n{j}" for j in range(rng.randint(1, 6))]
    f: dict[str, Any] = {"title": rng.choice(["Media pipeline", "Requests", f"Flow {i}"])}
    put(f, "note", maybe(rng, 0.5, txt(rng)))
    f["nodes"] = [{k: v for k, v in {"id": x, "name": txt(rng), "icon": maybe(rng, 0.5, rng.choice(ICONS)),
                                     "ct": maybe(rng, 0.5, str(rng.randint(100, 199))), "ip": maybe(rng, 0.4, "10.0.0.5"),
                                     "sub": maybe(rng, 0.4, txt(rng)), "host": maybe(rng, 0.4, rng.choice(HOSTS))
                                     }.items() if v is not None} for x in ids]
    stacks, shares = [], []
    for j in range(rng.randint(0, 2)):
        mem = [f"m{j}{k}" for k in range(rng.randint(0, 4))]
        stacks.append({"id": f"s{j}", "ct": str(150 + j), "nodes": [{"id": m, "name": txt(rng), "ip": "10.0.0.9"} for m in mem]})
        ids.append(f"s{j}")
        ids += mem
    for j in range(rng.randint(0, 3)):
        shares.append({k: v for k, v in {"id": f"sh{j}", "name": txt(rng), "pool": maybe(rng, 0.5, "tank"),
                                         "mounts": maybe(rng, 0.5, "/mnt/media"), "badge": maybe(rng, 0.6, txt(rng))
                                         }.items() if v is not None})
        ids.append(f"sh{j}")
    if stacks:
        f["stacks"] = stacks
    if shares:
        f["shares"] = shares
    edges = []
    for _ in range(rng.randint(0, 8)):
        a, b = rng.choice(ids), rng.choice(ids)
        edges.append(f"{a} -> {b}" + (f": {txt(rng)}" if rng.random() < 0.6 else ""))
    if rng.random() < 0.03:
        edges.append("no arrow here")
    if edges:
        f["edges"] = edges
    if rng.random() < 0.4:
        top = [i for i in ids if not i.startswith("m")]
        cells = [rng.choice(top + [None]) for _ in range(rng.randint(1, 9))]
        rows = [cells[k:k + rng.choice([2, 3, 3, 4])] for k in range(0, len(cells), 3)]
        if rng.random() < 0.05:
            rows[0][0] = "ghost"
        f["rows"] = rows
    return f


def gen_lab(rng: random.Random) -> dict:
    d: dict[str, Any] = {}
    meta: dict[str, Any] = {}
    put(meta, "title", maybe(rng, 0.7, txt(rng)))
    put(meta, "date", maybe(rng, 0.5, "December 2026"))
    put(meta, "watermark", maybe(rng, 0.3, "u/someone"))
    put(meta, "domain", maybe(rng, 0.7, rng.choice(["example.com", "lab.example.org"])))
    put(meta, "mode", maybe(rng, 0.2, rng.choice(["dark", "light"])))
    if meta:
        d["meta"] = meta
    if rng.random() < 0.4:
        d["redact"] = {"domain": rng.random() < 0.7, "domain_placeholder": rng.choice(["redacted.com", "x.invalid"]),
                       "ssid_names": rng.random() < 0.5}
    keys = rng.sample(["10", "20", "30", "99", "wan", "40", "iot", "1"], rng.choice([0, 1, 2, 3, 4, 5]))
    if rng.random() < 0.5 and "wan" not in keys and keys:
        keys.append("wan")
    vkeys = list(keys)
    d["vlans"] = [{k: v for k, v in {"key": int(k) if k.isdigit() and rng.random() < 0.5 else k, "name": txt(rng),
                                     "tag": maybe(rng, 0.3, rng.choice(["ISP", "VLAN 5", "lab"])),
                                     "subnet": maybe(rng, 0.7, f"10.0.{rng.randint(0, 99)}.0/24"),
                                     "color": maybe(rng, 0.9, rng.choice(COLORS)), "note": maybe(rng, 0.5, txt(rng))
                                     }.items() if v is not None} for k in keys]
    if not d["vlans"]:
        del d["vlans"]
    if rng.random() < 0.6:
        d["internet"] = {k: v for k, v in {
            "note": maybe(rng, 0.5, "Gigabit cable"), "speed": maybe(rng, 0.5, {"down": "1G", "up": "50M"}),
            "cloud_services": [{k: v for k, v in {"name": txt(rng), "icon": maybe(rng, 0.7, rng.choice(ICONS)),
                                                  "note": maybe(rng, 0.6, txt(rng))}.items() if v is not None}
                               for _ in range(rng.choice([0, 1, 2, 3, 5]))]}.items() if v is not None}
    if rng.random() < 0.4:
        d["remote"] = {k: v for k, v in {"name": txt(rng), "icon": "wireguard", "note": maybe(rng, 0.7, txt(rng))}.items()
                       if v is not None}
    fw_name = None
    if rng.random() < 0.8:
        fw: dict[str, Any] = {"name": txt(rng)}
        fw_name = fw["name"]
        put(fw, "type", maybe(rng, 0.7, rng.choice(TYPES)))
        put(fw, "model", maybe(rng, 0.7, rng.choice(MODELS)))
        put(fw, "ip", maybe(rng, 0.7, "10.0.99.1"))
        put(fw, "internal", maybe(rng, 0.3, "fw"))
        put(fw, "os", maybe(rng, 0.6, rng.choice(OS)))
        if rng.random() < 0.6:
            fw["icons"] = rng.sample(ICONS, rng.randint(1, 3))
        put(fw, "wan_ip", maybe(rng, 0.3, "203.0.113.5"))
        if rng.random() < 0.5:
            fw["hw"] = [{"label": "CPU", "value": txt(rng)} for _ in range(rng.randint(1, 3))]
        if rng.random() < 0.7:
            fw["services"] = [{k: v for k, v in {"name": txt(rng), "icon": maybe(rng, 0.7, rng.choice(ICONS)),
                                                 "note": maybe(rng, 0.6, txt(rng))}.items() if v is not None}
                              for _ in range(rng.randint(1, 8))]
        d["firewall"] = fw
    if rng.random() < 0.7:
        isp: dict[str, Any] = {"name": txt(rng)}
        put(isp, "type", maybe(rng, 0.5, "ISP box"))
        put(isp, "model", maybe(rng, 0.6, rng.choice(MODELS)))
        put(isp, "ip", maybe(rng, 0.5, "192.168.178.1"))
        put(isp, "os", maybe(rng, 0.3, rng.choice(OS)))
        if rng.random() < 0.4:
            isp["icons"] = rng.sample(ICONS, 1)
        if rng.random() < 0.4:
            isp["stub"] = True
        else:
            ports = [{"name": "cable", "label": "Cable", "kind": "coax", "note": "internet"}]
            for i in range(rng.randint(0, 5)):
                ports.append({k: v for k, v in {"name": f"lan{i + 1}", "label": maybe(rng, 0.7, "2.5G"),
                                                "kind": maybe(rng, 0.2, rng.choice(["sfp", "rj45"])),
                                                "note": maybe(rng, 0.3, "exposed host")}.items() if v is not None})
            if rng.random() < 0.15:
                ports.reverse()  # no coax first
            if rng.random() < 0.1:
                ports = ports[1:]
            isp["ports"] = ports
            if ports and rng.random() < 0.7:
                isp["firewall_port"] = rng.choice(ports)["name"]
        put(isp, "vlan", maybe(rng, 0.3, rng.choice(vkeys) if vkeys else None))
        d["isp"] = isp
    # switches, devices, servers -------------------------------------------------------------------------------
    nsw = rng.choices([0, 1, 2, 3], [0.08, 0.5, 0.3, 0.12])[0]
    sw_ids = [f"sw{i}" for i in range(nsw)]
    ndev = rng.choice([0, 1, 2, 3, 4, 6, 8])
    dev_ids = [f"dev{i}" for i in range(ndev)]
    nsrv = rng.choices([0, 1, 2, 3], [0.15, 0.5, 0.25, 0.1])[0]
    srv_ids = [f"srv{i}" for i in range(nsrv)]
    dev_names = {i: rng.choice([txt(rng), i]) for i in dev_ids}
    devices = []
    for i in dev_ids:
        dv: dict[str, Any] = {"id": i, "name": dev_names[i]}
        put(dv, "type", maybe(rng, 0.8, rng.choice(TYPES)))
        put(dv, "model", maybe(rng, 0.7, rng.choice(MODELS)))
        put(dv, "ip", maybe(rng, 0.7, f"10.0.{rng.randint(0, 99)}.{rng.randint(2, 99)}"))
        put(dv, "internal", maybe(rng, 0.3, rng.choice(["nas", "cam.lan"])))
        put(dv, "os", maybe(rng, 0.3, rng.choice(OS)))
        if rng.random() < 0.4:
            dv["icons"] = rng.sample(ICONS, rng.randint(1, 2))
        put(dv, "vlan", maybe(rng, 0.5, rng.choice(vkeys) if vkeys else None))
        if rng.random() < 0.2:
            dv["trunk"] = True
        if srv_ids and rng.random() < 0.15:
            dv["console"] = rng.choice(srv_ids)
        devices.append(dv)
    switches = []
    for si, sid in enumerate(sw_ids):
        sw: dict[str, Any] = {"id": sid, "name": rng.choice(["Core", "Access", txt(rng)])}
        put(sw, "model", maybe(rng, 0.8, rng.choice(MODELS)))
        put(sw, "ip", maybe(rng, 0.7, f"10.0.99.{si + 2}"))
        put(sw, "internal", maybe(rng, 0.2, sid))
        put(sw, "os", maybe(rng, 0.5, rng.choice(OS)))
        put(sw, "config", maybe(rng, 0.2, "VLAN-aware bridge"))
        if rng.random() < 0.5:
            sw["icons"] = rng.sample(ICONS, 1)
        if "type" not in sw and rng.random() < 0.2:
            sw["type"] = rng.choice(["switch", "L3 switch", None])
        switches.append(sw)
    specs: list[list[dict]] = [[] for _ in switches]  # port specs per switch (to / speed / vlans)

    def port(si: int, to: str | None) -> dict:
        p: dict[str, Any] = {"to": to}
        put(p, "speed", maybe(rng, 0.8, rng.choice(SPEEDS)))
        if vkeys and rng.random() < 0.6:
            p["untagged"] = rng.choice(vkeys)
        if vkeys and rng.random() < 0.35:
            p["tagged"] = [(int(k) if k.isdigit() and rng.random() < 0.3 else k) for k in rng.sample(vkeys, rng.randint(1, len(vkeys)))]
        put(p, "short", maybe(rng, 0.1, "short"))
        specs[si].append(p)
        return p

    if switches:
        if fw_name is not None:
            for _ in range(rng.choices([0, 1, 2, 3], [0.1, 0.55, 0.28, 0.07])[0]):
                port(0, rng.choice(["firewall", fw_name, fw_name.upper(), " firewall "]))
        for c in range(1, nsw):
            port(0, rng.choice([sw_ids[c], switches[c]["name"]]))
            if rng.random() < 0.6:
                port(c, sw_ids[0])
        for d_i, dv in zip(dev_ids, devices):
            for _ in range(rng.choices([0, 1, 2], [0.12, 0.78, 0.1])[0]):
                si = rng.choice(range(nsw)) if rng.random() < 0.4 else 0
                port(si, rng.choice([d_i, dv["name"]]))
        for s_i in srv_ids:
            for _ in range(rng.choices([0, 1, 2], [0.1, 0.75, 0.15])[0]):
                port(rng.choice(range(nsw)) if rng.random() < 0.4 else 0, s_i)
        for si in range(nsw):
            for _ in range(rng.randint(0, 4)):
                port(si, rng.choice([None, "free", "rescue", "Uplink", "some label"]))
            rng.shuffle(specs[si])
            n_rj = 0
            for p in specs[si]:
                if rng.random() < 0.3:
                    n_rj += 1
                    p["name"] = f"sfp{n_rj}" if rng.random() < 0.8 else f"x{n_rj}"
                    if p["name"].startswith("x"):
                        p["kind"] = "sfp"
                else:
                    n_rj += 1
                    p["name"] = rng.choice([f"ether{n_rj}", f"port{n_rj}", str(n_rj), f"ge-{n_rj}"])
                    if rng.random() < 0.05:
                        p["kind"] = "rj45"
                p["name"] = f"{p['name']}"
            # unique names: suffix the index
            seen = set()
            for k, p in enumerate(specs[si]):
                if p["name"] in seen:
                    p["name"] = f"{p['name']}-{k}"
                seen.add(p["name"])
            switches[si]["ports"] = [{k: v for k, v in p.items() if v is not None} for p in specs[si]]
        # explicit port: links onto existing ports
        for dv in devices + []:
            if rng.random() < 0.12:
                si = rng.choice(range(nsw))
                if switches[si].get("ports"):
                    dv["port"] = f"{switches[si]['id']}.{rng.choice(switches[si]['ports'])['name']}"
        d["switches"] = switches
    elif rng.random() < 0.0:
        pass
    if devices:
        d["devices"] = devices
    if devices and rng.random() < 0.6:
        d["ssids"] = []
        for _ in range(rng.randint(1, 4)):
            s: dict[str, Any] = {"name": txt(rng)}
            if vkeys and rng.random() < 0.6:
                s["vlan"] = rng.choice(vkeys)
            elif vkeys and rng.random() < 0.5:
                s["vlans"] = rng.sample(vkeys, rng.randint(1, len(vkeys)))
            put(s, "redacted", maybe(rng, 0.4, "SSID-x"))
            put(s, "ap", maybe(rng, 0.3, rng.choice(dev_ids)))
            d["ssids"].append(s)
    if rng.random() < 0.4:
        d["port_forwards"] = [{k: v for k, v in {"port": rng.choice(["443", "51820", "22"]), "to": txt(rng),
                                                 "proto": maybe(rng, 0.6, rng.choice(["TCP", "UDP", "TCP/UDP"])),
                                                 "what": maybe(rng, 0.6, txt(rng))}.items() if v is not None}
                              for _ in range(rng.randint(1, 4))]
    if srv_ids:
        d["servers"] = [server(rng, s, vkeys) for s in srv_ids]
        for s in d["servers"]:
            if switches and rng.random() < 0.1:
                si = rng.choice(range(nsw))
                if switches[si].get("ports"):
                    s["port"] = f"{switches[si]['id']}.{rng.choice(switches[si]['ports'])['name']}"
    if rng.random() < 0.45:
        d["flows"] = [flow(rng, i) for i in range(rng.randint(1, 2))]
    return d


# ------------------------------------------------------------------------------------------------ mutations
JUNK = [None, 0, 1, 2.5, 10.0, True, False, "", "x", "10", "bad", "1G", [], {}, [1, 2], {"a": 1}, ["x"], "dark", "VM"]


def locations(node: Any, path: tuple = ()) -> list[tuple]:
    out = []
    if isinstance(node, dict):
        for k, v in node.items():
            out.append(path + (k,))
            out += locations(v, path + (k,))
    elif isinstance(node, list):
        for i, v in enumerate(node):
            out.append(path + (i,))
            out += locations(v, path + (i,))
    return out


def get(node: Any, path: tuple) -> Any:
    for p in path:
        node = node[p]
    return node


def mutate(rng: random.Random, data: dict) -> dict:
    """One to three edits: junk value, deleted key, unknown key, duplicated entry, or a targeted semantic break."""
    data = copy.deepcopy(data)
    for _ in range(rng.choice([1, 1, 1, 2, 3])):
        locs = locations(data)
        kind = rng.random()
        if not locs:
            data["bogus"] = 1
            continue
        loc = rng.choice(locs)
        parent = get(data, loc[:-1])
        if kind < 0.35:
            parent[loc[-1]] = rng.choice(JUNK)
        elif kind < 0.5 and isinstance(parent, dict):
            del parent[loc[-1]]
        elif kind < 0.62:
            target = get(data, loc)
            if isinstance(target, dict):
                target[rng.choice(["bogus", "colour", "Name", "ports2"])] = 1
            else:
                data[rng.choice(["bogus", "zones"])] = 1
        elif kind < 0.72 and isinstance(parent, list):
            parent.append(copy.deepcopy(parent[loc[-1]]))  # duplicate ids, ports, vlans, guests
        else:
            try:
                semantic(rng, data)
            except (TypeError, AttributeError, KeyError, IndexError):
                pass  # an earlier edit already broke the shape this one wanted
    return data


def semantic(rng: random.Random, data: dict) -> None:
    choices = []
    for s in data.get("switches") or []:
        for p in s.get("ports") or []:
            choices += [(p, "speed", rng.choice(["5G", "1g", "10G"])), (p, "untagged", "nope"),
                        (p, "tagged", ["nope"]), (p, "name", s["ports"][0]["name"])]
    for dv in data.get("devices") or []:
        choices += [(dv, "port", "sw0.nothing"), (dv, "console", "ghost"), (dv, "vlan", "nope"), (dv, "id", "dev0")]
    for sv in data.get("servers") or []:
        choices += [(sv, "port", "ghost.p1"), (sv, "id", "dev0"), (sv, "vlan", "nope")]
        for z in sv.get("zones") or []:
            choices.append((z, "vlan", "nope"))
            for gr in z.get("groups") or []:
                for g in gr.get("guests") or []:
                    choices += [(g, "kind", "LXC"), (g, "exposure", "wan"), (g, "vlan", "nope")]
        for g in sv.get("guests") or []:
            choices += [(g, "kind", "ct"), (g, "id", "101")]
    for s in data.get("ssids") or []:
        choices += [(s, "ap", "ghost"), (s, "vlan", "nope"), (s, "vlans", ["10", "nope"])]
    if data.get("isp"):
        choices += [(data["isp"], "firewall_port", "ghost"), (data["isp"], "vlan", "nope")]
    if data.get("firewall"):
        choices += [(data["firewall"], "id", "sw0")]
    choices += [(data.setdefault("meta", {}), "mode", rng.choice(["blue", "Dark"]))]
    if data.get("vlans"):
        choices += [(data["vlans"][0], "key", data["vlans"][-1]["key"])]
    obj, key, val = rng.choice(choices)
    obj[key] = val


# ------------------------------------------------------------------------------------------------ references
def py_load(data: dict) -> tuple[str, Any]:
    try:
        return "ok", dataclasses.asdict(inv.load(copy.deepcopy(data)))
    except ValueError as exc:
        return "error", str(exc)
    except Exception as exc:  # noqa: BLE001 - a crash in the reference is outside the contract
        return "crash", f"{type(exc).__name__}: {exc}"


def rs_load(data: dict) -> tuple[str, Any]:
    try:
        return "ok", json.loads(core.homelab_validate(json.dumps(data)))
    except ValueError as exc:
        return "error", str(exc)


def theme_of(name: str) -> tuple[Theme, str, float]:
    th = Theme.load(name)
    return th, B.theme_json(th), float(th.get("canvas", "width", default=2400))


def py_plan(data: dict, theme: Theme, width: float, unredacted: bool) -> tuple[str, Any]:
    try:
        lab = inv.load(copy.deepcopy(data))
        ctx = B.Ctx.make(None, theme, lab, unredacted=unredacted)
        return "ok", json.loads(json.dumps(place.plan_json(place.plan(lab, ctx, width))))
    except ValueError as exc:
        return "error", str(exc)
    except Exception as exc:  # noqa: BLE001
        return "crash", f"{type(exc).__name__}: {exc}"


def rs_plan(data: dict, theme_json: str, width: float, unredacted: bool) -> tuple[str, Any]:
    try:
        return "ok", json.loads(core.homelab_plan(json.dumps(data), theme_json, width, unredacted))
    except ValueError as exc:
        return "error", str(exc)


# ------------------------------------------------------------------------------------------------ drivers
def example_data(path: Path) -> dict:
    return json.loads(json.dumps(yaml.safe_load(path.read_text(encoding="utf-8")), default=str))


class Tally:
    def __init__(self, name: str) -> None:
        self.name, self.total, self.same, self.skipped, self.first = name, 0, 0, {}, None
        self.kinds = {"ok": 0, "error": 0}

    def add(self, label: str, py: tuple[str, Any], rs: tuple[str, Any]) -> None:
        if py[0] == "crash":
            self.skipped["python raised outside ValueError"] = self.skipped.get("python raised outside ValueError", 0) + 1
            return
        if rs[0] == "error" and rs[1].endswith("must not be null") and py[0] != "error":
            self.skipped["null in a field that is not optional"] = self.skipped.get("null in a field that is not optional", 0) + 1
            return
        self.total += 1
        self.kinds[py[0]] += 1
        d = None
        if py[0] != rs[0]:
            d = f"python {py[0]}: {str(py[1])[:200]!r}; rust {rs[0]}: {str(rs[1])[:200]!r}"
        elif py[0] == "error":
            d = None if py[1] == rs[1] else f"error text: python {py[1]!r} != rust {rs[1]!r}"
        else:
            d = diff(py[1], rs[1])
        if d is None:
            self.same += 1
        elif self.first is None:
            self.first = f"{label}: {d}"

    def report(self) -> bool:
        extra = ", ".join(f"{k}: {v}" for k, v in self.skipped.items())
        print(f"{self.name}: {self.same} of {self.total} identical ({self.kinds['ok']} valid, {self.kinds['error']} errors)"
              + (f"; not compared ({extra})" if extra else ""))
        if self.first:
            print(f"first difference: {self.first}")
        return self.same == self.total


def run_schema(n: int, seed: int) -> bool:
    rng = random.Random(seed)
    tally = Tally("schema")
    t0 = time.perf_counter()
    for p in EXAMPLES:
        d = example_data(p)
        tally.add(p.name, py_load(d), rs_load(d))
        for k in range(20):
            m = mutate(random.Random(f"{seed}-{p.name}-{k}"), d)
            tally.add(f"{p.name} mutation {k}", py_load(m), rs_load(m))
    i = 0
    while tally.total < n:
        lab = json.loads(json.dumps(gen_lab(rng)))
        tally.add(f"random {i}", py_load(lab), rs_load(lab))
        for k in range(2):
            m = mutate(rng, lab)
            tally.add(f"random {i} mutation {k}", py_load(m), rs_load(m))
        i += 1
    print(f"{time.perf_counter() - t0:.1f}s")
    return tally.report()


def run_plan(n: int, seed: int) -> bool:
    rng = random.Random(seed + 1)
    tally = Tally("plan")
    themes = [theme_of("homelab"), theme_of("homelab-light")]
    t0 = time.perf_counter()
    for p in EXAMPLES:
        d = example_data(p)
        for th, tj, w in themes:
            for width in (w, 1400.0, 3200.0):
                for un in (False, True):
                    tally.add(f"{p.name} {width:g} {un}", py_plan(d, th, width, un), rs_plan(d, tj, width, un))
    i = 0
    while tally.total < n:
        lab = json.loads(json.dumps(gen_lab(rng)))
        th, tj, w = themes[rng.random() < 0.15]
        width = rng.choice([w, w, w, 1400.0, 3200.0])
        un = rng.random() < 0.3
        py = py_plan(lab, th, width, un)
        if py[0] == "error" and py[1].startswith("homelab inventory:"):
            tally.skipped["generator made an invalid lab"] = tally.skipped.get("generator made an invalid lab", 0) + 1
            i += 1
            continue
        tally.add(f"random {i} (seed {seed}, width {width:g}, unredacted {un})", py, rs_plan(lab, tj, width, un))
        i += 1
    print(f"{time.perf_counter() - t0:.1f}s")
    return tally.report()


def py_model(data: dict, theme_name: str, unredacted: bool) -> tuple[str, Any]:
    """The reference: the Python expansion (blocks, flow, draw) dumped exactly."""
    import os

    from spinagram.homelab.builder import Homelab
    from spinagram.yaml_io import dump

    old = os.environ.get("SPINAGRAM_RUST")
    os.environ["SPINAGRAM_RUST"] = "0"  # expand() draws in Python; text is still measured by the core
    try:
        h = Homelab.from_inventory(copy.deepcopy(data), id="HL01", unredacted=unredacted)
        h.expand(Theme.load(theme_name))
        d = dump(h, exact=True)
        return "ok", json.loads(json.dumps({k: d[k] for k in ("zones", "nodes", "edges", "canvas") if k in d}
                                           | {"homelab": d["meta"]["homelab"]}))
    except ValueError as exc:
        return "error", str(exc)
    except Exception as exc:  # noqa: BLE001
        return "crash", f"{type(exc).__name__}: {exc}"
    finally:
        if old is None:
            os.environ.pop("SPINAGRAM_RUST", None)
        else:
            os.environ["SPINAGRAM_RUST"] = old


def rs_model(data: dict, theme_json: str, width: float, unredacted: bool) -> tuple[str, Any]:
    try:
        spec = json.loads(core.homelab_expand(json.dumps(data), theme_json, width, unredacted))
        return "ok", {k: spec[k] for k in ("zones", "nodes", "edges", "canvas") if k in spec} | {"homelab": spec["meta"]["homelab"]}
    except ValueError as exc:
        return "error", str(exc)


def run_model(n: int, seed: int) -> bool:
    rng = random.Random(seed + 1)
    tally = Tally("model")
    themes = [("homelab",) + theme_of("homelab")[1:], ("homelab-light",) + theme_of("homelab-light")[1:]]
    t0 = time.perf_counter()
    for p in EXAMPLES:
        d = example_data(p)
        for name, tj, w in themes:
            for un in (False, True):
                tally.add(f"{p.name} {name} {un}", py_model(d, name, un), rs_model(d, tj, w, un))
    i = 0
    while tally.total < n:
        lab = json.loads(json.dumps(gen_lab(rng)))
        name, tj, w = themes[rng.random() < 0.15]
        rng.choice([w, w, w, 1400.0, 3200.0])  # the same draws as --plan, so both use the same labs
        un = rng.random() < 0.3
        py = py_model(lab, name, un)
        if py[0] == "error" and py[1].startswith("homelab inventory:"):
            tally.skipped["generator made an invalid lab"] = tally.skipped.get("generator made an invalid lab", 0) + 1
            i += 1
            continue
        tally.add(f"random {i} (seed {seed}, {name}, unredacted {un})", py, rs_model(lab, tj, w, un))
        i += 1
    print(f"{time.perf_counter() - t0:.1f}s")
    return tally.report()


def write_fixtures() -> None:
    FIXTURES.mkdir(parents=True, exist_ok=True)
    for p in EXAMPLES:
        (FIXTURES / f"{p.stem}.json").write_text(json.dumps(example_data(p), indent=1, ensure_ascii=False) + "\n",
                                                 encoding="utf-8")
    pkg = str(ROOT / "src" / "spinagram")
    _, tj, _ = theme_of("homelab")
    (FIXTURES / "theme.json").write_text(
        json.dumps(json.loads(tj.replace(pkg, "$SPINAGRAM")), indent=1, sort_keys=True) + "\n", encoding="utf-8")
    print(f"wrote {len(EXAMPLES)} inventories and the theme to {FIXTURES.relative_to(ROOT)}")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--schema", action="store_true", help="inventory load/validate parity")
    ap.add_argument("--plan", action="store_true", help="packer plan parity")
    ap.add_argument("--model", action="store_true", help="expanded model JSON parity")
    ap.add_argument("--write-fixtures", action="store_true", help="rewrite the crate's test data")
    ap.add_argument("-n", type=int, help="cases (default 1200 for --schema, 2000 for --plan)")
    ap.add_argument("--seed", type=int, default=SEED)
    a = ap.parse_args()
    if rust.core() is None:
        print("run with the Rust core active (not SPINAGRAM_RUST=0): the Python reference then measures text with the"
              " same core, so widths are identical by construction; Pillow differs from it by up to 0.3 px")
        return 2
    if a.write_fixtures:
        write_fixtures()
        return 0
    if not (a.schema or a.plan or a.model):
        ap.error("pick --schema, --plan, --model or --write-fixtures")
    ok = True
    if a.schema:
        ok &= run_schema(a.n or 1200, a.seed)
    if a.plan:
        ok &= run_plan(a.n or 2000, a.seed)
    if a.model:
        ok &= run_model(a.n or 2000, a.seed)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
