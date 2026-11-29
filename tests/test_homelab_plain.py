"""Homelab blocks in plain diagrams (HLB-35) and a diagram's own theme preference."""
from __future__ import annotations

from pathlib import Path

from spinagram import Diagram, Theme, scenes
from spinagram.homelab import blocks as B
from spinagram.homelab.inventory import Device
from spinagram.qa import check
from spinagram.yaml_io import dump, from_dict, load

EX = Path(__file__).parent.parent / "examples" / "homelab"


def test_symbol_kinds_in_plain_yaml():
    d = from_dict({"id": "Y", "title": "Y", "theme": "homelab", "nodes": [
        {"id": "card", "kind": "folder", "x": 100, "y": 200, "w": 400, "h": 140, "tab_w": 150, "tab_h": 34},
        {"id": "port", "kind": "jack", "x": 600, "y": 200, "w": 48, "h": 36},
        {"id": "disk", "kind": "disk", "x": 700, "y": 200, "w": 30, "h": 40, "variant": "hdd"}]})
    sc = scenes([d])[0]
    shapes = {i.id: i for i in sc.items if getattr(i, "id", None) in ("card", "port", "disk")}
    assert {s.kind for s in shapes.values()} == {"folder", "jack", "disk"} and all(s.parts for s in shapes.values())
    assert shapes["card"].tab == (150, 34)
    assert sc.background.lower() == "#0b0f15"  # theme: homelab


def test_context_under_another_theme_uses_the_homelab_palette():
    d = Diagram("P", "P")
    ctx = B.context(d, theme="default", vlans=[{"key": "10", "name": "LAN", "color": "#58a6ff"}])
    assert ctx.c("panel") == Theme.load("homelab").color("panel").lower()
    dev = Device(id="x", name="X", type="pc", ip="10.0.0.1", vlan="10")
    B.folder_card(ctx, "x", 100, 200, 300, 86, dev, ctx.vc("10"))
    assert "#ff00ff" not in " ".join(n.css or "" for n in d.nodes)


def test_a_diagram_names_its_theme_and_a_chosen_one_wins(monkeypatch):
    monkeypatch.delenv("SPINAGRAM_THEME", raising=False)
    d = from_dict({"id": "T", "title": "T", "theme": "homelab", "nodes": [{"id": "a", "x": 100, "y": 200, "w": 90, "h": 40}]})
    assert dump(d)["theme"] == "homelab" and "theme" not in dump(Diagram("p", "P"))
    assert scenes([d])[0].background.lower() == "#0b0f15"
    assert scenes([d], theme="default")[0].background.lower() != "#0b0f15"
    monkeypatch.setenv("SPINAGRAM_THEME", "default")
    assert scenes([d])[0].background.lower() != "#0b0f15"


def test_blocks_example_is_check_clean():
    [d] = load(EX / "blocks.py")
    sc = scenes([d])[0]
    assert [(i.item, i.kind) for i in check(sc) if i.kind not in ("icon-missing", "low-contrast")] == []
    ids = {getattr(i, "id", "") for i in sc.items}
    assert {"hl-card-core", "hl-port-switch-sfp1", "hl-hw-hw0", "hl-chip-jellyfin"} <= ids
