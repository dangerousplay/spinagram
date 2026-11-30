"""Expansion: the inventory becomes model elements; dark and light share the geometry (HLB-16, HLB-21..23)."""
from __future__ import annotations

import copy
from pathlib import Path

import yaml

from spinagram import Diagram, Homelab, Theme, rust, scenes
from spinagram.api import render
from spinagram.homelab import blocks as B
from spinagram.homelab.inventory import from_reference
from spinagram.yaml_io import dump, from_dict

REF = yaml.safe_load((Path(__file__).parent / "fixtures/homelab/reference_inventory.yaml").read_text())
REF["_speeds"] = {"ether1": "2.5G", "ether2": "2.5G", "ether3": "2.5G", "ether5": "100M", "ether6": "2.5G",
                  "ether7": "100M", "sfpp1": "10G", "sfpp2": "10G"}


def lab(**meta) -> Homelab:
    data = from_reference(copy.deepcopy(REF))
    data["meta"].update(meta)
    for d in data["devices"]:
        if d["id"] == "jetkvm":
            d["console"] = "terra"
    return Homelab.from_inventory({**data, "id": "HL", "title": "My Homelab"})


def geometry(h):
    nodes = sorted((n.id, n.kind, n.x, n.y, n.w, n.h, str(n.title)) for n in h.nodes)
    edges = sorted((str(e.src), str(e.dst), tuple(e.via or ()), e.width or 0) for e in h.edges)
    return nodes, edges


def test_expansion_emits_every_section():
    h = lab()
    h.expand(Theme.load("homelab"))
    ids = {n.id for n in h.nodes}
    for key in ("hl-title", "hl-panel-networks", "hl-panel-legend", "hl-internet", "hl-remote", "hl-card-isp",
                "hl-card-firewall", "hl-card-switch-switch", "hl-card-device-madcat", "hl-card-server-terra",
                "hl-panel-forwards", "hl-zone-terra-0", "hl-guest-terra-133", "hl-chip-terra-149"):
        assert key in ids, key
    assert h.canvas[0] == 2400 and h.canvas[1] > 2000
    assert len([e for e in h.edges if "hl-cable" in (e.cls or "")]) == 10  # 9 cables + the WAN stub into its jack
    assert h.title == "My Homelab"


def test_dark_and_light_share_geometry_and_differ_in_colour():
    dark, light = lab(), lab()
    dark.expand(Theme.load("homelab"))
    light.expand(Theme.load("homelab-light"))
    assert geometry(dark) == geometry(light)
    assert dark.canvas == light.canvas
    css_d = {n.id: n.css for n in dark.nodes}
    css_l = {n.id: n.css for n in light.nodes}
    assert css_d["hl-card-switch-switch"] != css_l["hl-card-switch-switch"]


def test_light_mode_darkens_accents_and_inverts_trunks():
    light = lab()
    light.expand(Theme.load("homelab-light"))
    tags = [n for n in light.nodes if n.id.startswith("hl-vlan-") and n.id.endswith("-tag")]
    assert tags and all(B.luminance(n.color) <= 0.14 + 1e-6 for n in tags)
    dark = lab()
    dark.expand(Theme.load("homelab"))
    assert {n.color for n in dark.nodes if n.id == "hl-vlan-10-tag"} == {"#58a6ff"}
    t_dark = next(e for e in dark.edges if "hl-trunk" in (e.cls or ""))
    t_light = next(e for e in light.edges if "hl-trunk" in (e.cls or ""))
    assert B.luminance(t_dark.casing) > B.luminance(t_dark.color)
    assert B.luminance(t_light.casing) < B.luminance(t_light.color)


def test_meta_mode_light_picks_the_light_theme(monkeypatch):
    monkeypatch.delenv("SPINAGRAM_THEME", raising=False)
    sc = scenes([lab(mode="light")])[0]
    assert sc.background.lower() == "#f5f7fa"


def test_re_expansion_replaces_derived_elements_and_keeps_the_authors():
    h = lab()
    h.add("box", "Mine", id="mine", x=100, y=3000, w=200, h=80)
    h.expand(Theme.load("homelab"))
    n1, e1, z1 = len(h.nodes), len(h.edges), len(h.zones)
    h.expand(Theme.load("homelab-light"))  # another theme object: expands again
    assert (len(h.nodes), len(h.edges), len(h.zones)) == (n1, e1, z1)
    assert "mine" in {n.id for n in h.nodes}
    assert len({n.id for n in h.nodes}) == len(h.nodes)


def test_services_for_the_html_page():
    h = lab()
    h.expand(Theme.load("homelab"))
    svc = h.meta["homelab"]["services"]
    sonarr = next(s for s in svc if s["name"] == "Sonarr")
    assert sonarr["host"] == "sonarr.redacted.com" and sonarr["url"] == "https://sonarr.redacted.com"
    assert sonarr["guest"] == "CT 154 · *arr stack" and sonarr["server"] == "terra"
    assert sonarr["target"] == "hl-chip-terra-154"
    loki = next(s for s in svc if s["name"] == "Loki")
    assert loki["host"] == "loki.internal" and loki["url"] is None
    ids = {n.id for n in h.nodes}
    assert all(s["target"] in ids for s in svc)


def test_render_check_clean_and_every_backend(tmp_path):
    from spinagram.qa import check

    h = lab()
    sc = scenes([h])[0]
    issues = [(i.item, i.kind, i.detail) for i in check(sc) if i.kind not in ("icon-missing", "low-contrast")]
    assert issues == []
    png = ["png"] if rust.core() is not None else []  # without the core PNG needs Chromium (not in every CI job)
    out = render([lab()], tmp_path, formats=["svg", *png, "pptx", "figma", "excalidraw"])
    want = {".svg", ".pptx", ".js", ".excalidraw"} | ({".png"} if png else set())
    assert {p.suffix for p in out} >= want or len(out) >= len(want)
    svg = next(p for p in out if p.suffix == ".svg").read_text()
    assert "href=\"https://sonarr.redacted.com\"" in svg


def test_canvas_field_yaml_round_trip():
    d = from_dict({"id": "c", "title": "C", "canvas": [3000, 1500],
                   "nodes": [{"id": "a", "x": 100, "y": 200, "w": 100, "h": 50}]})
    assert d.canvas == (3000.0, 1500.0) and dump(d)["canvas"] == [3000.0, 1500.0]
    sc = scenes([d])[0]
    assert (sc.width, sc.height) == (3000, 1500)
    assert "canvas" not in dump(Diagram("p", "P"))
