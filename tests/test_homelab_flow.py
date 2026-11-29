"""Flow explainer panels (HLB-24, HLB-25)."""
from __future__ import annotations

import pytest

from spinagram import Diagram, Theme
from spinagram.api import scenes
from spinagram.homelab import blocks as B
from spinagram.homelab import flow as F
from spinagram.homelab.inventory import _build, Flow, load
from spinagram.qa import check

LAB = load({"vlans": [{"key": "10", "name": "LAN", "color": "#58a6ff"}], "meta": {"domain": "example.com"}})
PIPE = {
    "title": "Media pipeline", "note": "how a request ends up in Jellyfin",
    "nodes": [{"id": "seerr", "name": "Seerr", "icon": "seerr", "ct": "153", "ip": ".153", "sub": "requests", "host": "seerr"},
              {"id": "prowlarr", "name": "Prowlarr", "ct": "154", "sub": "indexers"},
              {"id": "jellyfin", "name": "Jellyfin", "ct": "152", "host": "jellyfin"},
              {"id": "qbit", "name": "qBittorrent", "ct": "140", "host": "torrent"}],
    "stacks": [{"id": "arrs", "ct": "154", "nodes": [{"id": "sonarr", "name": "Sonarr", "ip": ".54", "host": "sonarr"},
                                                     {"id": "radarr", "name": "Radarr", "ip": ".54", "host": "radarr"}]}],
    "shares": [{"id": "media", "name": "Media share", "pool": "Vault", "badge": "TrueNAS SMB"},
               {"id": "torrents", "name": "Torrents share", "pool": "FasterBoy", "badge": "TrueNAS SMB"}],
    "edges": ["seerr -> arrs: request", "prowlarr -> arrs: indexers", "arrs -> qbit: torrent",
              "qbit -> torrents: download", "torrents -> arrs: pick up when done", "arrs -> media: copy + rename",
              "media -> jellyfin: library", "jellyfin -> seerr: available"],
    "rows": [["seerr", "arrs", "prowlarr"], ["jellyfin", None, "qbit"], ["media", None, "torrents"]],
}


def flow(**kw) -> Flow:
    return _build(Flow, {**PIPE, **kw}, "flow")


@pytest.fixture
def ctx():
    return B.Ctx.make(Diagram("FL", "Flow"), Theme.load("homelab"), LAB)


def test_rows_place_cells_on_a_three_column_grid(ctx):
    cells, h = F._layout(ctx, flow(), 1790, 600, 570)
    by = {c.id: c for c in cells}
    cw = (570 - 28 - 2 * F.GAP_X) / 3
    assert [by[i].col for i in ("seerr", "arrs", "prowlarr")] == [0, 1, 2]
    assert by["seerr"].x == pytest.approx(1790 + 14) and by["prowlarr"].x == pytest.approx(1790 + 14 + 2 * (cw + F.GAP_X))
    assert by["jellyfin"].y > by["arrs"].y + by["arrs"].h  # row 1 below the tall stack
    assert by["media"].w == pytest.approx(2 * cw + F.GAP_X)  # a share spans the empty cell to its right
    assert by["torrents"].w == pytest.approx(cw)
    assert by["arrs"].h == 2 * F.MEMBER_H + 6 + 22
    assert h == pytest.approx(F.flow_height(ctx, flow(), 570))


def test_without_rows_cells_are_ranked_along_the_arrows(ctx):
    f = flow(rows=[], edges=["seerr -> arrs", "arrs -> qbit", "qbit -> torrents", "prowlarr -> arrs"],
             shares=[{"id": "torrents", "name": "T"}], nodes=PIPE["nodes"][:2] + [PIPE["nodes"][3]])
    grid = F._grid(f)
    assert grid[0] == ["seerr", "prowlarr"] and grid[1] == ["arrs"] and grid[2] == ["qbit"] and grid[3] == ["torrents"]


def test_bad_rows_and_edges_fail_with_the_flow_name(ctx):
    with pytest.raises(ValueError, match="flow 'Media pipeline': rows name 'nope'"):
        F._layout(ctx, flow(rows=[["nope"]]), 0, 0, 570)
    with pytest.raises(ValueError, match="flow 'Media pipeline': edge 'a => b'"):
        F._edges(flow(edges=["a => b"]))


def test_panel_draws_inside_its_bounds_with_labelled_arrows(ctx):
    h = F.flow_panel(ctx, "0", 1790, 600, 570, flow())
    z = ctx.d.zones[0]
    assert (z.x, z.y, z.w, z.h) == (1790, 600, 570, round(h, 2)) and z.header == "none"
    for n in ctx.d.nodes:
        assert 1790 <= n.x and n.x + n.w <= 1790 + 570 and 600 <= n.y <= 600 + h, n.id
    arrows = [e for e in ctx.d.edges if "hl-flow-arrow" in (e.cls or "")]
    assert len(arrows) == 8 and all(e.arrow == "end" for e in arrows)
    assert all(isinstance(e.src, str) and isinstance(e.dst, str) for e in arrows)  # bound to the cells
    labels = {n.title for n in ctx.d.nodes if n.id.endswith("-label")}
    assert {"request", "torrent", "pick up when done", "library"} <= labels
    bridges = [e for e in arrows if e.casing]
    assert len(bridges) == 1 and bridges[0].casing == ctx.c("panel")  # the one crossing is a bridge
    hosts = [n for n in ctx.d.nodes if n.id.endswith("-host")]
    assert all(n.extra["href"].startswith("https://") for n in hosts)


def test_member_chips_put_the_address_on_the_name_line(ctx):
    F.flow_panel(ctx, "0", 0, 0, 570, flow())
    ns = {n.id: n for n in ctx.d.nodes}
    sonarr = [n for k, n in ns.items() if k.endswith("arrs-sonarr-ip")][0]
    name = [n for k, n in ns.items() if k.endswith("arrs-sonarr-name")][0]
    assert sonarr.y == pytest.approx(name.y - 2) and not any(k.endswith("arrs-sonarr-ct") for k in ns)


def test_a_badge_that_does_not_fit_gets_its_own_line(ctx):
    cells, _ = F._layout(ctx, flow(), 0, 0, 570)
    t = next(c for c in cells if c.id == "torrents")
    assert t.h == F.SHARE_H + 15 and next(c for c in cells if c.id == "media").h == F.SHARE_H


def test_flow_panel_is_check_clean(ctx):
    F.flow_panel(ctx, "0", 100, 100, 570, flow())
    ctx.d.canvas = (800, 900)
    issues = [(i.item, i.kind, i.detail) for i in check(scenes([ctx.d], Theme.load("homelab"))[0])
              if i.kind not in ("icon-missing", "low-contrast")]
    assert issues == []
