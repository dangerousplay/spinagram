"""Homelab inventory: the typed model behind ``type: homelab`` diagrams.

The schema generalises the inventory of Goblinmine/homelab-diagram (MIT): several switches and servers, link speeds
on the switch ports, guests grouped in VLAN zones and explainer flows. :func:`load` builds a :class:`Lab` from plain
data (YAML), rejecting unknown keys and dangling references; :func:`dump` writes it back without default values;
:func:`from_reference` converts an inventory written for the reference script.
"""
from __future__ import annotations

import dataclasses
import types
import typing
from dataclasses import dataclass, field
from typing import Any, Union

SPEEDS = ("10G", "2.5G", "1G", "100M")


@dataclass
class Meta:
    title: str = "My Homelab"
    date: str | None = None
    watermark: str | None = None
    domain: str | None = None
    mode: str = "dark"  # dark | light


@dataclass
class Redact:
    domain: bool = False
    domain_placeholder: str = "redacted.com"
    ssid_names: bool = False


@dataclass
class Vlan:
    key: str
    name: str
    tag: str | None = None  # shown in the Networks table; default "VLAN <key>"
    subnet: str | None = None
    color: str = "#79c0ff"
    note: str | None = None


@dataclass
class Item:
    """A small named entry with an icon: a cloud service, a firewall service, the remote access card."""
    name: str
    icon: str | None = None
    note: str | None = None


@dataclass
class Speed:
    down: str | None = None
    up: str | None = None


@dataclass
class Internet:
    note: str | None = None
    speed: Speed = field(default_factory=Speed)
    cloud_services: list[Item] = field(default_factory=list)


@dataclass
class Hw:
    label: str
    value: str
    icon: str | None = None
    sub: str | None = None


@dataclass
class IspPort:
    name: str                 # unique port name ("cable", "lan1")
    label: str | None = None  # text above the jack ("Cable", "2.5G"); default: the name
    kind: str = "rj45"        # rj45 | coax | sfp
    note: str | None = None   # text under the jack ("internet", "exposed host")


@dataclass
class Isp:
    name: str
    type: str | None = None
    model: str | None = None
    ip: str | None = None
    os: str | None = None
    icons: list[str] = field(default_factory=list)
    stub: bool = False                 # an ISP box you don't manage: small card, no port row
    ports: list[IspPort] = field(default_factory=list)
    firewall_port: str | None = None   # name of the port the firewall is plugged into
    vlan: str | None = None            # network the WAN cable belongs to (colour); default: a vlan keyed "wan"


@dataclass
class Firewall:
    name: str
    id: str = "firewall"
    type: str | None = None
    model: str | None = None
    ip: str | None = None
    internal: str | None = None
    os: str | None = None
    icons: list[str] = field(default_factory=list)
    wan_ip: str | None = None
    wan_speed: str = "1G"
    hw: list[Hw] = field(default_factory=list)
    services: list[Item] = field(default_factory=list)


@dataclass
class Port:
    name: str
    to: str | None = None             # device/server/switch id or name, "firewall", "free", "rescue" or a label
    short: str | None = None          # label under the port instead of ``to``
    speed: str | None = None          # 10G | 2.5G | 1G | 100M
    untagged: str | None = None
    tagged: list[str] = field(default_factory=list)
    kind: str | None = None           # rj45 | sfp; default from the name (sfp*)

    @property
    def is_sfp(self) -> bool:
        return (self.kind or ("sfp" if self.name.lower().startswith("sfp") else "rj45")) == "sfp"

    @property
    def unused(self) -> bool:
        return (self.to or "").lower() in ("", "free", "rescue")


@dataclass
class Switch:
    name: str
    id: str = "switch"
    type: str | None = "switch"
    model: str | None = None
    ip: str | None = None
    internal: str | None = None
    os: str | None = None
    config: str | None = None
    icons: list[str] = field(default_factory=list)
    ports: list[Port] = field(default_factory=list)


@dataclass
class Device:
    id: str
    name: str
    type: str | None = None
    model: str | None = None
    ip: str | None = None
    internal: str | None = None
    os: str | None = None
    icons: list[str] = field(default_factory=list)
    vlan: str | None = None
    trunk: bool = False
    port: str | None = None      # "<switch id>.<port name>"; default: the port whose ``to`` names this device
    console: str | None = None   # id of a server this device is the KVM console of (dashed line)


@dataclass
class Ssid:
    name: str
    vlan: str | None = None
    vlans: list[str] = field(default_factory=list)  # PPSK: the password picks the VLAN
    redacted: str | None = None
    ap: str | None = None  # device id of the access point; default: the first device typed "access point"


@dataclass
class Forward:
    port: str
    to: str
    proto: str = "TCP"  # TCP | UDP | TCP/UDP
    what: str | None = None


@dataclass
class App:
    name: str
    icon: str | None = None
    host: str | None = None    # public hostname part: <host>.<domain>
    note: str | None = None
    url: str | None = None


@dataclass
class DiskGroup:
    kind: str = "hdd"  # hdd | ssd | nvme
    count: int = 1
    label: str | None = None
    sub: str | None = None
    sub2: str | None = None


@dataclass
class Pool:
    name: str
    layout: str | None = None
    used: str | None = None
    pct: float = 0
    warn: float = 85
    groups: list[DiskGroup] = field(default_factory=list)


@dataclass
class Guest:
    id: str
    name: str
    kind: str = "CT"           # CT | VM | ns (a Kubernetes namespace: id is its name)
    icons: list[str] = field(default_factory=list)
    note: str | None = None
    ip: str | None = None      # full address, or ".<octet>" inside a zone
    vlan: str | None = None
    node: str | None = None    # cluster member it runs on
    host: str | None = None
    internal: str | None = None
    exposure: str = "public"   # public | local (LAN/VPN only)
    url: str | None = None
    docker: bool = False
    apps: list[App] = field(default_factory=list)
    pools: list[Pool] = field(default_factory=list)
    addons: list[str] = field(default_factory=list)
    addons_text: str | None = None
    badge: str | None = None
    footer: str | None = None


@dataclass
class Group:
    name: str
    guests: list[Guest] = field(default_factory=list)


@dataclass
class Zone:
    vlan: str
    note: str | None = None
    groups: list[Group] = field(default_factory=list)


@dataclass
class Server:
    id: str
    name: str
    type: str | None = "server"
    model: str | None = None
    ip: str | None = None
    internal: str | None = None
    os: str | None = None
    icons: list[str] = field(default_factory=list)
    port: str | None = None
    vlan: str | None = None
    hw: list[Hw] = field(default_factory=list)
    guests: list[Guest] = field(default_factory=list)
    zones: list[Zone] = field(default_factory=list)


@dataclass
class FlowNode:
    id: str
    name: str
    icon: str | None = None
    ct: str | None = None
    ip: str | None = None
    sub: str | None = None
    host: str | None = None


@dataclass
class FlowStack:
    id: str
    ct: str | None = None
    nodes: list[FlowNode] = field(default_factory=list)


@dataclass
class FlowShare:
    id: str
    name: str
    pool: str | None = None
    mounts: str | None = None
    badge: str | None = None


@dataclass
class Flow:
    title: str
    note: str | None = None
    nodes: list[FlowNode] = field(default_factory=list)
    stacks: list[FlowStack] = field(default_factory=list)
    shares: list[FlowShare] = field(default_factory=list)
    edges: list[str] = field(default_factory=list)  # "a -> b: label"
    rows: list[list[str | None]] = field(default_factory=list)  # grid of node/stack/share ids (None: empty cell)


@dataclass
class Lab:
    meta: Meta = field(default_factory=Meta)
    redact: Redact = field(default_factory=Redact)
    vlans: list[Vlan] = field(default_factory=list)
    internet: Internet | None = None
    remote: Item | None = None
    isp: Isp | None = None
    firewall: Firewall | None = None
    switches: list[Switch] = field(default_factory=list)
    devices: list[Device] = field(default_factory=list)
    ssids: list[Ssid] = field(default_factory=list)
    port_forwards: list[Forward] = field(default_factory=list)
    servers: list[Server] = field(default_factory=list)
    flows: list[Flow] = field(default_factory=list)

    def vlan(self, key: str | None) -> Vlan | None:
        return next((v for v in self.vlans if v.key == key), None)


# ------------------------------------------------------------------------------------------- generic (de)serialising
_STR_FIELDS = {"key", "id", "vlan", "untagged", "ct", "port", "date"}  # YAML may give numbers: keep them as text


def _hints(cls: type) -> dict[str, Any]:
    return typing.get_type_hints(cls)


def _build(tp: Any, data: Any, path: str) -> Any:
    origin = typing.get_origin(tp)
    if origin in (Union, types.UnionType):
        args = [a for a in typing.get_args(tp) if a is not type(None)]
        return None if data is None else _build(args[0], data, path)
    if origin is list:
        if data is None:
            return []
        if not isinstance(data, list):
            raise ValueError(f"homelab inventory: {path} must be a list")
        return [_build(typing.get_args(tp)[0], v, f"{path}[{i}]") for i, v in enumerate(data)]
    if dataclasses.is_dataclass(tp):
        if not isinstance(data, dict):
            raise ValueError(f"homelab inventory: {path} must be a mapping")
        hints = _hints(tp)
        names = {f.name for f in dataclasses.fields(tp)}
        unknown = sorted(set(data) - names)
        if unknown:
            raise ValueError(f"homelab inventory: unknown key {unknown[0]!r} in {path or 'the inventory'}")
        kw = {}
        for k, v in data.items():
            val = _build(hints[k], v, f"{path}.{k}" if path else k)
            if k in _STR_FIELDS and isinstance(val, (int, float)):
                val = _num(val)
            kw[k] = val
        try:
            return tp(**kw)
        except TypeError as e:
            missing = [f.name for f in dataclasses.fields(tp) if f.name not in kw
                       and f.default is dataclasses.MISSING and f.default_factory is dataclasses.MISSING]
            raise ValueError(f"homelab inventory: {path or 'the inventory'} is missing {missing[0]!r}"
                             if missing else f"homelab inventory: {path}: {e}") from None
    if tp is str:
        return _num(data) if isinstance(data, (int, float)) and not isinstance(data, bool) else (
            None if data is None else str(data))
    if tp is bool:
        return bool(data)
    if tp is float:
        return float(data)
    if tp is int:
        return int(data)
    return data


def _num(v: Any) -> str:
    return str(int(v)) if isinstance(v, float) and v.is_integer() else str(v)


def _strs(xs: list[Any]) -> list[str]:
    return [_num(x) if isinstance(x, (int, float)) else str(x) for x in xs]


def load(data: dict[str, Any]) -> Lab:
    """A validated :class:`Lab` from plain data. ``type``, ``id``, ``title``, ``theme`` and other diagram keys are
    ignored here (the builder reads them)."""
    data = {k: v for k, v in (data or {}).items() if k not in DIAGRAM_KEYS}
    lab = _build(Lab, data, "")
    _normalise(lab)
    validate(lab)
    return lab


DIAGRAM_KEYS = frozenset({"type", "id", "title", "subtitle", "theme", "css", "stylesheets", "category", "tags",
                          "output", "requires"})


def _normalise(lab: Lab) -> None:
    for p in (p for s in lab.switches for p in s.ports):
        p.tagged = _strs(p.tagged)
    for s in lab.ssids:
        s.vlans = _strs(s.vlans)
    for v in lab.vlans:
        v.tag = v.tag or (f"VLAN {v.key}" if v.key.isdigit() else v.key)


def dump(lab: Lab) -> dict[str, Any]:
    """Plain data without default values; ``load(dump(lab))`` equals ``lab``."""
    return _dump(lab) or {}


def _dump(obj: Any) -> Any:
    if dataclasses.is_dataclass(obj):
        out = {}
        for f in dataclasses.fields(obj):
            v = getattr(obj, f.name)
            default = f.default if f.default is not dataclasses.MISSING else (
                f.default_factory() if f.default_factory is not dataclasses.MISSING else dataclasses.MISSING)
            if isinstance(obj, Vlan) and f.name == "tag" and v == (f"VLAN {obj.key}" if obj.key.isdigit() else obj.key):
                continue
            if v == default and default is not dataclasses.MISSING:
                continue
            out[f.name] = _dump(v)
        return out
    if isinstance(obj, list):
        return [_dump(v) for v in obj]
    return obj


# --------------------------------------------------------------------------------------------------- validation
def _ref(name: str) -> str:
    return name.strip().lower()


def entity_ids(lab: Lab) -> dict[str, str]:
    """Every cable endpoint: id and lower-case name → id (firewall, switches, devices, servers)."""
    out: dict[str, str] = {}
    ents: list[Any] = ([lab.firewall] if lab.firewall else []) + lab.switches + lab.devices + lab.servers
    for e in ents:
        out.setdefault(_ref(e.name), e.id)
        out[_ref(e.id)] = e.id
    return out


def port_links(lab: Lab) -> dict[str, tuple[str, str]]:
    """Entity id → (switch id, port name) of the switch port it is cabled to. An explicit ``port:`` on a device or
    server wins; otherwise the first port whose ``to`` names the entity. The firewall maps to its first port only
    (further ports to it form the uplink bundle)."""
    ents = entity_ids(lab)
    out: dict[str, tuple[str, str]] = {}
    for e in lab.devices + lab.servers:
        if e.port:
            sw, _, pn = e.port.partition(".")
            out[e.id] = (sw, pn)
    for s in lab.switches:
        for p in s.ports:
            eid = ents.get(_ref(p.to or ""))
            if eid and eid != s.id and eid not in out:
                out[eid] = (s.id, p.name)
    return out


def validate(lab: Lab) -> None:
    keys = [v.key for v in lab.vlans]
    dup = next((k for k in keys if keys.count(k) > 1), None)
    if dup:
        raise ValueError(f"homelab inventory: VLAN {dup!r} is listed twice")
    known = set(keys)

    def vlan_ok(key: str | None, where: str) -> None:
        if key is not None and key not in known:
            raise ValueError(f"homelab inventory: {where} uses unknown VLAN {key!r}")

    ids: list[str] = ([lab.firewall.id] if lab.firewall else []) + [s.id for s in lab.switches] + \
        [d.id for d in lab.devices] + [s.id for s in lab.servers]
    dup = next((i for i in ids if ids.count(i) > 1), None)
    if dup:
        raise ValueError(f"homelab inventory: id {dup!r} is used twice")
    switches = {s.id: s for s in lab.switches}
    for s in lab.switches:
        names = [p.name for p in s.ports]
        dup = next((n for n in names if names.count(n) > 1), None)
        if dup:
            raise ValueError(f"homelab inventory: switch {s.id!r} lists port {dup!r} twice")
        for p in s.ports:
            vlan_ok(p.untagged, f"port {s.id}.{p.name}")
            for t in p.tagged:
                vlan_ok(t, f"port {s.id}.{p.name}")
            if p.speed is not None and p.speed not in SPEEDS:
                raise ValueError(f"homelab inventory: port {s.id}.{p.name} speed {p.speed!r}; use {', '.join(SPEEDS)}")
    for e in lab.devices + lab.servers:
        vlan_ok(e.vlan, f"{e.id!r}")
        if e.port:
            sw, _, pn = e.port.partition(".")
            if sw not in switches or pn not in {p.name for p in switches[sw].ports}:
                raise ValueError(f"homelab inventory: {e.id!r} is on port {e.port!r}, which does not exist")
    dev_ids = {d.id for d in lab.devices}
    for s in lab.ssids:
        vlan_ok(s.vlan, f"SSID {s.name!r}")
        for v in s.vlans:
            vlan_ok(v, f"SSID {s.name!r}")
        if s.ap and s.ap not in dev_ids:
            raise ValueError(f"homelab inventory: SSID {s.name!r} is on unknown access point {s.ap!r}")
    if lab.isp:
        vlan_ok(lab.isp.vlan, "isp")
        if lab.isp.firewall_port and lab.isp.firewall_port not in {p.name for p in lab.isp.ports}:
            raise ValueError(f"homelab inventory: isp firewall_port {lab.isp.firewall_port!r} is not one of its ports")
    server_ids = {s.id for s in lab.servers}
    for d in lab.devices:
        if d.console and d.console not in server_ids:
            raise ValueError(f"homelab inventory: {d.id!r} is the console of unknown server {d.console!r}")
    for srv in lab.servers:
        seen: set[str] = set()
        guests = list(srv.guests) + [g for z in srv.zones for gr in z.groups for g in gr.guests]
        for z in srv.zones:
            vlan_ok(z.vlan, f"zone of {srv.id!r}")
        for g in guests:
            vlan_ok(g.vlan, f"guest {g.id!r} on {srv.id!r}")
            if g.id in seen:
                raise ValueError(f"homelab inventory: server {srv.id!r} has two guests with id {g.id!r}")
            seen.add(g.id)
            if g.kind not in ("CT", "VM", "ns"):
                raise ValueError(f"homelab inventory: guest {g.id!r} kind {g.kind!r}; use CT, VM or ns")
            if g.exposure not in ("public", "local"):
                raise ValueError(f"homelab inventory: guest {g.id!r} exposure {g.exposure!r}; use public or local")
    if lab.meta.mode not in ("dark", "light"):
        raise ValueError(f"homelab inventory: meta.mode {lab.meta.mode!r}; use dark or light")


# ------------------------------------------------------------------------------------- reference inventory schema
def from_reference(ref: dict[str, Any]) -> dict[str, Any]:
    """Convert an inventory written for Goblinmine/homelab-diagram's ``build.py`` to this schema (plain data).

    Mapping: ``fritzbox`` → ``isp``, ``opnsense`` → ``firewall``, ``switch`` → ``switches[0]``, ``devices`` (a
    mapping) → ``devices`` (a list, the key becomes the id), ``terra`` → ``servers[0]`` with ``other_guests`` →
    ``guests`` and ``dmz_groups`` → one zone, ``media_pipeline`` → ``flows[0]``. Link speeds were hard-coded in the
    reference script, so ports get none unless ``speeds`` (port name → speed) is passed in ``ref["_speeds"]``.
    """
    out: dict[str, Any] = {}
    meta = dict(ref.get("meta") or {})
    meta.pop("title_redacted", None)
    out["meta"] = meta
    if ref.get("redact"):
        out["redact"] = dict(ref["redact"])
    out["vlans"] = [dict(v) for v in ref.get("vlans") or []]
    if ref.get("internet"):
        out["internet"] = dict(ref["internet"])
    if ref.get("remote"):
        out["remote"] = {"name": ref["remote"].get("name", "Remote access"), "note": ref["remote"].get("note"),
                         "icon": ref["remote"].get("icon", "wireguard")}
    fb = ref.get("fritzbox")
    if fb:
        isp = {k: fb[k] for k in ("name", "type", "model", "ip", "os", "stub") if k in fb}
        if fb.get("icons"):
            isp["icons"] = fb["icons"]
        if not fb.get("stub"):
            ports = [{"name": "cable", "label": "Cable", "kind": "coax", "note": "internet"}]
            ports += [{"name": f"lan{i + 1}", "label": sp} for i, sp in enumerate(fb.get("lan_ports") or [])]
            fw_i = fb.get("opnsense_port")
            if fw_i is not None and fw_i + 1 < len(ports):
                ports[fw_i + 1]["note"] = "exposed host"
                isp["firewall_port"] = ports[fw_i + 1]["name"]
            isp["ports"] = ports
        out["isp"] = isp
    fw = ref.get("opnsense")
    if fw:
        out["firewall"] = {k: fw[k] for k in ("name", "type", "model", "ip", "internal", "os", "wan_ip", "hw",
                                               "services", "icons") if k in fw}
    speeds = ref.get("_speeds") or {}
    sw = ref.get("switch")
    if sw:
        s = {k: sw[k] for k in ("name", "type", "model", "ip", "internal", "os", "config", "icons") if k in sw}
        s["id"] = "switch"
        s["ports"] = []
        for p in sw.get("ports") or []:
            q = dict(p)
            if q.get("to") == (fw or {}).get("name"):
                q["to"] = "firewall"
            if p["name"] in speeds:
                q["speed"] = speeds[p["name"]]
            s["ports"].append(q)
        out["switches"] = [s]
    devs = []
    for key, d in (ref.get("devices") or {}).items():
        dv = {"id": key, **dict(d)}
        devs.append(dv)
    if devs:
        out["devices"] = devs
    if ref.get("ssids"):
        out["ssids"] = [dict(s) for s in ref["ssids"]]
    if ref.get("port_forwards"):
        out["port_forwards"] = [dict(p) for p in ref["port_forwards"]]
    t = ref.get("terra")
    if t:
        srv = {"id": t.get("name", "server"), **{k: t[k] for k in ("name", "type", "model", "ip", "internal", "os",
                                                                    "hw", "icons") if k in t}}
        guests = []
        for g in (t.get("other_guests") or {}).values():
            guests.append({"id": str(g["id"]), **{k: v for k, v in g.items() if k != "id"}})
        if guests:
            srv["guests"] = guests
        if t.get("dmz_groups"):
            dmz = next((v["key"] for v in ref.get("vlans") or [] if str(v.get("name", "")).upper() == "DMZ"), None)
            srv["zones"] = [{"vlan": str(dmz or "20"), "groups": [
                {"name": g["name"], "guests": [{**gg, "id": str(gg["id"])} for gg in g.get("guests") or []]}
                for g in t["dmz_groups"]]}]
        out["servers"] = [srv]
        mp = t.get("media_pipeline")
        if mp:
            out["flows"] = [_reference_flow(mp)]
    return out


def _reference_flow(mp: dict[str, Any]) -> dict[str, Any]:
    nodes = [{"id": k, "name": n["name"], **{f: (str(n[f]) if f == "ct" else n[f])
                                             for f in ("icon", "ct", "ip", "sub", "host") if f in n}}
             for k, n in (mp.get("nodes") or {}).items()]
    stack = {"id": "arrs", "nodes": [{"id": a["name"].lower().replace(" ", "-"), **{f: a[f] for f in
                                      ("name", "icon", "ip", "host") if f in a}} for a in mp.get("arrs") or []]}
    if mp.get("arrs"):
        stack["ct"] = "154"
    shares = [{"id": k, **{f: s[f] for f in ("name", "pool", "mounts") if f in s}, "badge": "TrueNAS SMB"}
              for k, s in (mp.get("shares") or {}).items()]
    edges = ["seerr -> arrs: request", "prowlarr -> arrs: indexers", "arrs -> qbit: torrent", "qbit -> torrents: download",
             "torrents -> arrs: pick up when done", "arrs -> media: copy + rename", "media -> jellyfin: library",
             "jellyfin -> seerr: available"]
    return {"title": "Media pipeline", "note": "how a request ends up in Jellyfin", "nodes": nodes,
            "stacks": [stack] if stack["nodes"] else [], "shares": shares, "edges": edges}
