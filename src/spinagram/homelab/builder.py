"""``Homelab``: a diagram built from a homelab inventory, in Python (verbs) or YAML (``type: homelab``).

Both front-ends fill the same :class:`~spinagram.homelab.inventory.Lab`; the elements are derived from it before
layout (``Diagram.expand``), so a homelab diagram is a hand-placed diagram to the rest of spinagram::

    h = Homelab("HL01", "My Homelab", domain="example.com")
    h.vlan("10", "LAN", subnet="10.0.10.0/24", color="#58a6ff")
    sw = h.switch("core", "MikroTik", model="CRS310-8G+2S+")
    sw.port("ether1", to="firewall", speed="2.5G", tagged=["10"])
    srv = h.server("terra", "terra", os="Proxmox VE 9.2")
    srv.zone("20").group("Media").guest(152, "Jellyfin", icons=["jellyfin"], host="jellyfin")
"""
from __future__ import annotations

import os
from pathlib import Path
from typing import Any

from ..model import Diagram
from . import inventory as inv
from .inventory import Lab


def _make(cls: type, kw: dict[str, Any], what: str) -> Any:
    return inv._build(cls, {k: v for k, v in kw.items() if v is not None}, what)


class _Handle:
    """A verb scope over one inventory object (``obj``): the verbs append to its lists."""

    def __init__(self, obj: Any) -> None:
        self.obj = obj

    def __getattr__(self, name: str) -> Any:  # read fields through the handle: ``sw.id``
        return getattr(self.__dict__["obj"], name)


class _HwVerbs(_Handle):
    def hw(self, label: str, value: str, *, icon: str | None = None, sub: str | None = None) -> "_HwVerbs":
        self.obj.hw.append(_make(inv.Hw, {"label": label, "value": value, "icon": icon, "sub": sub}, "hw"))
        return self


class FirewallHandle(_HwVerbs):
    def service(self, name: str, *, icon: str | None = None, note: str | None = None) -> "FirewallHandle":
        self.obj.services.append(_make(inv.Item, {"name": name, "icon": icon, "note": note}, "service"))
        return self


class IspHandle(_Handle):
    def port(self, name: str, *, label: str | None = None, kind: str = "rj45", note: str | None = None,
             firewall: bool = False) -> "IspHandle":
        self.obj.ports.append(_make(inv.IspPort, {"name": name, "label": label, "kind": kind, "note": note}, "port"))
        if firewall:
            self.obj.firewall_port = name
        return self


class SwitchHandle(_Handle):
    def port(self, name: str, *, to: str | None = None, speed: str | None = None, untagged: Any = None,
             tagged: list[Any] | None = None, short: str | None = None, kind: str | None = None) -> "SwitchHandle":
        self.obj.ports.append(_make(inv.Port, {"name": name, "to": to, "speed": speed, "untagged": untagged,
                                               "tagged": tagged, "short": short, "kind": kind}, "port"))
        self.obj.ports[-1].tagged = inv._strs(self.obj.ports[-1].tagged)
        return self


class PoolHandle(_Handle):
    def disks(self, kind: str, count: int = 1, *, label: str | None = None, sub: str | None = None,
              sub2: str | None = None) -> "PoolHandle":
        self.obj.groups.append(_make(inv.DiskGroup, {"kind": kind, "count": count, "label": label, "sub": sub,
                                                     "sub2": sub2}, "disks"))
        return self


class GuestHandle(_Handle):
    def app(self, name: str, *, icon: str | None = None, host: str | None = None, note: str | None = None,
            url: str | None = None) -> "GuestHandle":
        self.obj.apps.append(_make(inv.App, {"name": name, "icon": icon, "host": host, "note": note, "url": url},
                                   "app"))
        return self

    def pool(self, name: str, **kw: Any) -> PoolHandle:
        self.obj.pools.append(_make(inv.Pool, {"name": name, **kw}, "pool"))
        return PoolHandle(self.obj.pools[-1])


def _guest(gid: Any, name: str, kw: dict[str, Any]) -> inv.Guest:
    return _make(inv.Guest, {"id": gid, "name": name, **kw}, "guest")


class GroupHandle(_Handle):
    def guest(self, id: Any, name: str, **kw: Any) -> GuestHandle:
        self.obj.guests.append(_guest(id, name, kw))
        return GuestHandle(self.obj.guests[-1])


class ZoneHandle(_Handle):
    def group(self, name: str) -> GroupHandle:
        self.obj.groups.append(inv.Group(name=name))
        return GroupHandle(self.obj.groups[-1])


class ServerHandle(_HwVerbs):
    def guest(self, id: Any, name: str, **kw: Any) -> GuestHandle:
        """A guest outside the zones (a card next to the hardware column)."""
        self.obj.guests.append(_guest(id, name, kw))
        return GuestHandle(self.obj.guests[-1])

    def zone(self, vlan: Any, *, note: str | None = None) -> ZoneHandle:
        self.obj.zones.append(_make(inv.Zone, {"vlan": vlan, "note": note}, "zone"))
        return ZoneHandle(self.obj.zones[-1])


class StackHandle(_Handle):
    def node(self, id: str, name: str, **kw: Any) -> "StackHandle":
        self.obj.nodes.append(_make(inv.FlowNode, {"id": id, "name": name, **kw}, "node"))
        return self


class FlowHandle(_Handle):
    def node(self, id: str, name: str, **kw: Any) -> "FlowHandle":
        self.obj.nodes.append(_make(inv.FlowNode, {"id": id, "name": name, **kw}, "node"))
        return self

    def stack(self, id: str, *, ct: Any = None) -> StackHandle:
        self.obj.stacks.append(_make(inv.FlowStack, {"id": id, "ct": ct}, "stack"))
        return StackHandle(self.obj.stacks[-1])

    def share(self, id: str, name: str, **kw: Any) -> "FlowHandle":
        self.obj.shares.append(_make(inv.FlowShare, {"id": id, "name": name, **kw}, "share"))
        return self

    def edge(self, spec: str) -> "FlowHandle":
        """``"a -> b: label"``."""
        self.obj.edges.append(spec)
        return self


class Homelab(Diagram):
    """A homelab network diagram from an inventory (see :mod:`spinagram.homelab`)."""

    def __init__(self, id: str, title: str | None = None, inventory: dict[str, Any] | None = None, *,
                 domain: str | None = None, date: str | None = None, watermark: str | None = None,
                 mode: str | None = None, unredacted: bool | None = None, **kw: Any) -> None:
        lab = inv.load(inventory) if inventory is not None else Lab()
        for k, v in (("domain", domain), ("date", date), ("watermark", watermark), ("mode", mode)):
            if v is not None:
                setattr(lab.meta, k, v)
        if title is not None and (inventory is None or "title" not in (inventory.get("meta") or {})):
            lab.meta.title = title
        super().__init__(id, title or lab.meta.title, **kw)
        self.__dict__["lab"] = lab
        self.__dict__["unredacted"] = unredacted

    # the inventory -------------------------------------------------------------------------------------------------
    @property
    def lab(self) -> Lab:
        return self.__dict__["lab"]

    @property
    def is_unredacted(self) -> bool:
        flag = self.__dict__.get("unredacted")
        return bool(os.environ.get("SPINAGRAM_UNREDACTED")) if flag is None else bool(flag)

    @classmethod
    def from_inventory(cls, data: dict[str, Any], *, id: str | None = None, title: str | None = None,
                       base_dir: Path | None = None, **kw: Any) -> "Homelab":
        meta_title = (data.get("meta") or {}).get("title")
        h = cls(id or str(data.get("id") or "homelab"), title or data.get("title") or meta_title, inventory=data,
                base_dir=base_dir, **kw)
        for key in ("subtitle", "category", "output", "requires", "css", "theme"):
            if data.get(key) is not None:
                setattr(h, key, data[key])
        if data.get("tags") is not None:
            from ..model import normalize_tags

            h.tags = normalize_tags(data["tags"], h.id)
        if data.get("stylesheets"):
            h.stylesheets = [str(x) for x in data["stylesheets"]]
        return h

    @classmethod
    def load(cls, path: str | Path, **kw: Any) -> "Homelab":
        import yaml

        p = Path(path)
        return cls.from_inventory(yaml.safe_load(p.read_text(encoding="utf-8")) or {}, base_dir=p.parent, **kw)

    def inventory(self) -> dict[str, Any]:
        """The inventory as plain data (validated): ``Homelab.from_inventory(h.inventory())`` rebuilds it."""
        inv.validate(self.lab)
        return {"type": "homelab", "id": self.id, "title": self.title, **inv.dump(self.lab)}

    def preferred_theme(self) -> str | None:
        if self.theme:
            return self.theme
        return "homelab-light" if self.lab.meta.mode == "light" else "homelab"

    # verbs ---------------------------------------------------------------------------------------------------------
    def vlan(self, key: Any, name: str, *, subnet: str | None = None, color: str | None = None,
             note: str | None = None, tag: str | None = None) -> inv.Vlan:
        v = _make(inv.Vlan, {"key": key, "name": name, "subnet": subnet, "color": color, "note": note, "tag": tag},
                  "vlan")
        v.tag = v.tag or (f"VLAN {v.key}" if v.key.isdigit() else v.key)
        self.lab.vlans.append(v)
        return v

    def redact(self, *, domain: bool = True, placeholder: str = "redacted.com", ssid_names: bool = True) -> None:
        self.lab.redact = inv.Redact(domain=domain, domain_placeholder=placeholder, ssid_names=ssid_names)

    def internet(self, *, note: str | None = None, down: str | None = None, up: str | None = None) -> inv.Internet:
        cur = self.lab.internet or inv.Internet()
        cur.note, cur.speed = note or cur.note, inv.Speed(down=down or cur.speed.down, up=up or cur.speed.up)
        self.lab.internet = cur
        return cur

    def cloud(self, name: str, *, icon: str | None = None, note: str | None = None) -> inv.Item:
        self.lab.internet = self.lab.internet or inv.Internet()
        self.lab.internet.cloud_services.append(_make(inv.Item, {"name": name, "icon": icon, "note": note}, "cloud"))
        return self.lab.internet.cloud_services[-1]

    def remote(self, name: str = "Remote access", *, note: str | None = None, icon: str | None = "wireguard") -> inv.Item:
        self.lab.remote = _make(inv.Item, {"name": name, "note": note, "icon": icon}, "remote")
        return self.lab.remote

    def isp(self, name: str, **kw: Any) -> IspHandle:
        self.lab.isp = _make(inv.Isp, {"name": name, **kw}, "isp")
        return IspHandle(self.lab.isp)

    def firewall(self, name: str, **kw: Any) -> FirewallHandle:
        self.lab.firewall = _make(inv.Firewall, {"name": name, **kw}, "firewall")
        return FirewallHandle(self.lab.firewall)

    def switch(self, id: str, name: str, **kw: Any) -> SwitchHandle:
        self.lab.switches.append(_make(inv.Switch, {"id": id, "name": name, **kw}, "switch"))
        return SwitchHandle(self.lab.switches[-1])

    def device(self, id: str, name: str, **kw: Any) -> inv.Device:
        self.lab.devices.append(_make(inv.Device, {"id": id, "name": name, **kw}, "device"))
        return self.lab.devices[-1]

    def ssid(self, name: str, **kw: Any) -> inv.Ssid:
        s = _make(inv.Ssid, {"name": name, **kw}, "ssid")
        s.vlans = inv._strs(s.vlans)
        self.lab.ssids.append(s)
        return s

    def forward(self, port: Any, to: str, *, proto: str = "TCP", what: str | None = None) -> inv.Forward:
        self.lab.port_forwards.append(_make(inv.Forward, {"port": str(port), "to": to, "proto": proto, "what": what},
                                            "forward"))
        return self.lab.port_forwards[-1]

    def server(self, id: str, name: str, **kw: Any) -> ServerHandle:
        self.lab.servers.append(_make(inv.Server, {"id": id, "name": name, **kw}, "server"))
        return ServerHandle(self.lab.servers[-1])

    def flow(self, title: str, *, note: str | None = None, rows: list[list[str | None]] | None = None) -> FlowHandle:
        """An explainer panel; ``rows`` places its nodes, stacks and shares in a grid (``None``: an empty cell)."""
        self.lab.flows.append(inv.Flow(title=title, note=note, rows=[list(r) for r in rows or []]))
        return FlowHandle(self.lab.flows[-1])

    # expansion -----------------------------------------------------------------------------------------------------
    def _expand(self, theme: Any) -> None:
        import importlib
        import importlib.util

        inv.validate(self.lab)
        if importlib.util.find_spec("spinagram.homelab.expand") is None:  # lands with the packer (T15)
            return
        importlib.import_module("spinagram.homelab.expand").expand(self, theme)


def from_yaml(data: dict[str, Any], base_dir: Path | None = None) -> Homelab:
    """``type: homelab`` YAML (``yaml_io.from_dict`` dispatches here)."""
    if "id" not in data:
        raise ValueError("homelab diagram is missing required key 'id'")
    return Homelab.from_inventory(data, base_dir=base_dir)


__all__ = ["Homelab", "from_yaml"]
