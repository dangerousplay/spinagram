"""Flow explainer panels: how a request moves between a few services (the reference's media pipeline, generalised).

A flow has nodes (mini chips), stacks (one container running several apps: chips stacked in a box) and shares
(dashed storage boxes), joined by labelled arrows ``"a -> b: label"``. ``rows`` places them on a three-column grid
(``None`` leaves a cell empty); without it they are ranked along the arrows. Arrows run orthogonally between cells;
the panel is a zone, so arrows inside it are not edges through a box.
"""
from __future__ import annotations

import re
from dataclasses import dataclass

from . import blocks as B
from . import inventory as inv

COLS, GAP_X, GAP_Y = 3, 42, 52
TOP = 98                       # title, note and room for the first labels
NODE_H, MEMBER_H, SHARE_H = 68, 46, 64


@dataclass
class _Cell:
    id: str
    kind: str                  # node | stack | share
    obj: object
    row: int
    col: int
    x: float = 0
    y: float = 0
    w: float = 0
    h: float = 0


def _edges(f: inv.Flow) -> list[tuple[str, str, str | None]]:
    out = []
    for e in f.edges:
        m = re.fullmatch(r"\s*([\w.-]+)\s*->\s*([\w.-]+)\s*(?::\s*(.*))?", e)
        if not m:
            raise ValueError(f"flow {f.title!r}: edge {e!r}; write 'a -> b: label'")
        out.append((m.group(1), m.group(2), (m.group(3) or "").strip() or None))
    return out


def _items(f: inv.Flow) -> dict[str, tuple[str, object]]:
    items: dict[str, tuple[str, object]] = {}
    for n in f.nodes:
        items[n.id] = ("node", n)
    for s in f.stacks:
        items[s.id] = ("stack", s)
        for n in s.nodes:  # arrows may name a stack member: they attach to the stack
            items.setdefault(n.id, ("member", s))
    for s in f.shares:
        items[s.id] = ("share", s)
    return items


def _grid(f: inv.Flow) -> list[list[str | None]]:
    """``rows`` as given, else a rank per id along the arrows (sources first), three per row."""
    if f.rows:
        return [list(r) for r in f.rows]
    items = _items(f)
    ids = [i for i, (k, _) in items.items() if k != "member"]
    owner = {i: (o.id if k == "member" else i) for i, (k, o) in items.items()}  # type: ignore[attr-defined]
    edges = [(owner[a], owner[b]) for a, b, _ in _edges(f) if a in owner and b in owner and owner[a] != owner[b]]
    rank = {i: 0 for i in ids}
    for _ in ids:  # longest path, back edges ignored (a rank only grows while it stays below len(ids))
        for a, b in edges:
            if rank[b] <= rank[a] and rank[a] + 1 < len(ids):
                rank[b] = rank[a] + 1
    rows: list[list[str | None]] = []
    for r in sorted(set(rank.values())):
        members = [i for i in ids if rank[i] == r]
        for k in range(0, len(members), COLS):
            rows.append(list(members[k:k + COLS]))
    return rows


def _cells(ctx: B.Ctx, f: inv.Flow, w: float) -> list[_Cell]:
    items = _items(f)
    cw = (w - 28 - (COLS - 1) * GAP_X) / COLS
    cells: list[_Cell] = []
    for r, row in enumerate(_grid(f)):
        for c, cid in enumerate(row[:COLS]):
            if cid is None:
                continue
            if cid not in items or items[cid][0] == "member":
                raise ValueError(f"flow {f.title!r}: rows name {cid!r}, which is not a node, stack or share")
            kind, obj = items[cid]
            h = {"node": NODE_H, "share": SHARE_H}.get(kind) or (len(obj.nodes) * MEMBER_H + (len(obj.nodes) - 1) * 6 + 22)  # type: ignore[attr-defined]
            span = 1
            if kind == "share":  # a share spans the empty cells to its right
                while c + span < COLS and (c + span >= len(row) or row[c + span] is None):
                    span += 1
            cw_ = cw * span + GAP_X * (span - 1)
            if kind == "share" and obj.badge and not _badge_inline(ctx, obj, cw_):  # type: ignore[attr-defined]
                h += 15
            cells.append(_Cell(cid, kind, obj, r, c, w=cw_, h=h))
    return cells


def _layout(ctx: B.Ctx, f: inv.Flow, x: float, y: float, w: float) -> tuple[list[_Cell], float]:
    cells = _cells(ctx, f, w)
    cw = (w - 28 - (COLS - 1) * GAP_X) / COLS
    rows = sorted({c.row for c in cells})
    ry = y + TOP
    for r in rows:
        rh = max(c.h for c in cells if c.row == r)
        for c in cells:
            if c.row == r:
                c.x = x + 14 + c.col * (cw + GAP_X)
                c.y = ry + (rh - c.h) / 2
        ry += rh + GAP_Y
    return cells, ry - GAP_Y + 20 - y


def _badge_inline(ctx: B.Ctx, sh: inv.FlowShare, w: float) -> bool:
    return 10 + ctx.w(sh.name, 13, 700) + 16 + ctx.w(sh.badge, 10, 700) + 10 <= w


def flow_height(ctx: B.Ctx, f: inv.Flow, w: float) -> float:
    return _layout(ctx, f, 0, 0, w)[1]


def _mini(ctx: B.Ctx, key: str, x: float, y: float, w: float, h: float, n: inv.FlowNode) -> str | None:
    """A mini chip: icon, name, CT and address on the right, sub line, public hostname."""
    rid = ctx.rect(f"flow-{key}", x, y, w, h, ctx.c("chip"), ctx.c("border"), 1, r=8, cls="hl-flow-node")
    ctx.icon(f"flow-{key}-icon", n.icon, x + 8, y + 8, 20)
    ctx.text(f"flow-{key}-name", x + 34, y + 22, n.name, 13, ctx.c("text"), 700, inside=rid)
    short = h < 50  # a stack member: the address on the name line, no CT (the stack shows it)
    if n.ct and not short:
        ctx.text(f"flow-{key}-ct", x + w - 8, y + 20, f"CT {n.ct}", 10.5, ctx.c("faint"), 500, mono=True, anchor="end",
                 inside=rid)
    if n.ip:
        ctx.text(f"flow-{key}-ip", x + w - 8, y + 20 if short else y + 36, n.ip, 10.5, ctx.c("faint"), 500, mono=True,
                 anchor="end", inside=rid)
    if n.sub:
        ctx.text(f"flow-{key}-sub", x + 10, y + 40, n.sub, 11, ctx.c("muted"), inside=rid)
    if n.host:
        name = ctx.fqdn(n.host)
        nw = ctx.w(name, 10.5, 500, True)
        size = round(min(10.5, 10.5 * (w - 16) / nw), 2) if nw else 10.5  # long hostnames shrink to fit
        ctx.text(f"flow-{key}-host", x + 10, y + h - 9, name, size, ctx.c("link"), 500, mono=True,
                 href=f"https://{name}", inside=rid)
    return rid


def flow_panel(ctx: B.Ctx, key: str, x: float, y: float, w: float, f: inv.Flow) -> float:
    """The panel: title, note, the cells and the arrows. Returns its height."""
    cells, h = _layout(ctx, f, x, y, w)
    if ctx.d is not None:
        ctx.d.zone(None, x=x, y=y, w=w, h=round(h, 2), id=ctx.uid(f"flow-{key}"), fill=ctx.c("panel"),
                   stroke=ctx.c("border"), stroke_width=1.4, header="none", class_="hl hl-flow")
    ctx.text(f"flow-{key}-title", x + 20, y + 36, f.title, 19, ctx.c("text"), 700)
    if f.note:
        ctx.text(f"flow-{key}-note", x + 20, y + 56, f.note, 12.5, ctx.c("muted"))
    share_col = ctx.vc(ctx.lab.vlans[0].key) if ctx.lab.vlans else ctx.c("link")
    ids: dict[str, str | None] = {}
    for c in cells:
        ck = f"{key}-{c.id}"
        if c.kind == "node":
            ids[c.id] = _mini(ctx, ck, c.x, c.y, c.w, c.h, c.obj)  # type: ignore[arg-type]
        elif c.kind == "stack":
            st: inv.FlowStack = c.obj  # type: ignore[assignment]
            ids[c.id] = ctx.rect(f"flow-{ck}", c.x - 4, c.y, c.w + 8, c.h, None, ctx.c("border"), 1.2, r=10,
                                 dash="4 3", cls="hl-flow-stack")
            if st.ct:
                ctx.text(f"flow-{ck}-ct", c.x + 4, c.y - 6, f"CT {st.ct}", 10.5, ctx.c("muted"), 500, mono=True)
            for i, n in enumerate(st.nodes):
                mid = _mini(ctx, f"{ck}-{n.id}", c.x + 4, c.y + 11 + i * (MEMBER_H + 6), c.w - 8, MEMBER_H, n)
                ids[n.id] = mid
        else:
            sh: inv.FlowShare = c.obj  # type: ignore[assignment]
            rid = ctx.rect(f"flow-{ck}", c.x, c.y, c.w, c.h, ctx.tint(share_col, 0.09, ctx.c("panel")),
                           ctx.tint(share_col, 0.8, ctx.c("panel")), 1.2, r=6, dash="4 3", cls="hl-flow-share")
            ids[c.id] = rid
            ctx.text(f"flow-{ck}-name", c.x + 10, c.y + 22, sh.name, 13, ctx.c("text"), 700, inside=rid)
            ly = c.y + 39
            if sh.badge and _badge_inline(ctx, sh, c.w):
                ctx.text(f"flow-{ck}-badge", c.x + c.w - 10, c.y + 22, sh.badge, 10, share_col, 700, anchor="end",
                         inside=rid)
            elif sh.badge:  # no room next to the name: its own line
                ctx.text(f"flow-{ck}-badge", c.x + 10, ly - 1, sh.badge, 10, share_col, 700, inside=rid)
                ly += 15
            for i, (t, col, mono) in enumerate(((sh.pool, ctx.c("muted"), False), (sh.mounts, share_col, True))):
                if t:
                    ctx.text(f"flow-{ck}-{('pool', 'mounts')[i]}", c.x + 10, ly, t, 10.5, col, 500 if mono else 400,
                             mono=mono, inside=rid)
                    ly += 15
    _arrows(ctx, key, f, cells, ids)
    return h


def _arrows(ctx: B.Ctx, key: str, f: inv.Flow, cells: list[_Cell], ids: dict[str, str | None]) -> None:
    by_id = {c.id: c for c in cells}
    items = _items(f)
    owner = {i: (o.id if k == "member" else i) for i, (k, o) in items.items()}  # type: ignore[attr-defined]
    plan = []
    for n, (a, b, label) in enumerate(_edges(f)):
        ca, cb = by_id.get(owner.get(a, a)), by_id.get(owner.get(b, b))
        if ca is None or cb is None or ca is cb:
            continue
        if ca.row == cb.row:  # side by side
            s_side, d_side = ("right", "left") if ca.col < cb.col else ("left", "right")
        elif ca.row < cb.row:
            s_side, d_side = "bottom", "top"
        else:
            s_side, d_side = "top", "bottom"
        plan.append((n, ca, cb, s_side, d_side, label))
    # several arrows on one side spread out, ordered by where their other end lies (fewer crossings)
    sides: dict[tuple[str, str], list[tuple[float, int, str]]] = {}
    for n, ca, cb, s_side, d_side, _ in plan:
        for here, there, side, end in ((ca, cb, s_side, "s"), (cb, ca, d_side, "d")):
            other = there.x + there.w / 2 if side in ("top", "bottom") else there.y + there.h / 2
            sides.setdefault((here.id, side), []).append((other, n, end))
    port: dict[tuple[int, str], tuple[float, float]] = {}
    for (cid, side), lst in sides.items():
        c = by_id[cid]
        lst.sort()
        for i, (_, n, end) in enumerate(lst):
            off = (i - (len(lst) - 1) / 2) * 18
            port[(n, end)] = ((c.x + c.w / 2 + off, c.y if side == "top" else c.y + c.h) if side in ("top", "bottom")
                              else (c.x if side == "left" else c.x + c.w, c.y + c.h / 2 + off))
    rects = [(c.x, c.y, c.w, c.h) for c in cells]
    routes = []
    for n, ca, cb, s_side, d_side, label in plan:
        sp, dp = port[(n, "s")], port[(n, "d")]
        if s_side in ("left", "right"):
            mx = (sp[0] + dp[0]) / 2
            pts = [sp, (mx, sp[1]), (mx, dp[1]), dp] if abs(sp[1] - dp[1]) > 1 else [sp, dp]
        elif abs(ca.row - cb.row) == 1:  # neighbouring rows: across the gap between them
            if abs(sp[0] - dp[0]) <= 1:
                pts = [sp, dp]
            else:
                my = (sp[1] + dp[1]) / 2
                pts = [sp, (sp[0], my), (dp[0], my), dp]
        else:  # rows apart: out into the row gap, along the column gap, back into the row gap next to the target
            step = 14 if s_side == "bottom" else -14
            gx = ca.x - GAP_X / 2 if cb.col < ca.col else ca.x + ca.w + GAP_X / 2
            pts = [sp, (sp[0], sp[1] + step), (gx, sp[1] + step), (gx, dp[1] - step), (dp[0], dp[1] - step), dp]
        routes.append((n, ca, cb, s_side, d_side, label, pts))
    from .place import cables_cross

    bridge = {b[0] for i, a in enumerate(routes) for b in routes[i + 1:] if cables_cross(a[6], b[6])}
    for n, ca, cb, s_side, d_side, label, pts in sorted(routes, key=lambda r: r[0] in bridge):  # bridges on top
        sp, dp = pts[0], pts[-1]
        pos = sp[0] if s_side in ("top", "bottom") else sp[1]
        dpos = dp[0] if d_side in ("top", "bottom") else dp[1]
        sid, did = ids.get(ca.id), ids.get(cb.id)
        ctx.line(f"flow-{key}-e{n}", pts, ctx.c("muted"), 1.6, radius=6, arrow="end", cls="hl-flow-arrow",
                 src=ctx.anchor(sid, s_side, pos) if sid else None, dst=ctx.anchor(did, d_side, dpos) if did else None,
                 casing=ctx.c("panel") if n in bridge else None, casing_w=7 if n in bridge else None)
        if label:
            _label(ctx, f"flow-{key}-e{n}-label", pts, label, rects)


def _label(ctx: B.Ctx, id: str, pts: list[tuple[float, float]], label: str,
           rects: list[tuple[float, float, float, float]]) -> None:
    """A label beside the longest segment, on the side clear of every cell (right / above first)."""
    (x0, y0), (x1, y1) = max(zip(pts, pts[1:]), key=lambda s: abs(s[1][0] - s[0][0]) + abs(s[1][1] - s[0][1]))
    w, size = ctx.w(label, 10.5), 10.5

    def clear(bx: float, by: float) -> bool:
        return not any(bx < x + cw and x < bx + w and by - size < y + ch and y < by + 3 for x, y, cw, ch in rects)

    if x0 == x1:
        my = (y0 + y1) / 2 + 4
        for bx, anchor, tx in ((x0 + 6, "start", x0 + 6), (x0 - 6 - w, "end", x0 - 6)):
            if clear(bx, my):
                break
        ctx.text(id, tx, my, label, size, ctx.c("muted"), anchor=anchor)
    else:
        mx = (x0 + x1) / 2
        for by in (y0 - 6, y0 + 15):
            if clear(mx - w / 2, by):
                break
        ctx.text(id, mx, by, label, size, ctx.c("muted"), anchor="middle")


