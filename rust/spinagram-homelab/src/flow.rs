//! The sizing half of `spinagram/homelab/flow.py`: how tall a flow panel is when drawn `w` wide.

#![expect(clippy::many_single_char_names, reason = "geometry names (x, y, w, h, r, s) follow the Python blocks, so the two read side by side")]
#![expect(clippy::manual_midpoint, reason = "`(a + b) / 2` is Python's expression; `f64::midpoint` may round differently")]
#![expect(clippy::float_cmp, reason = "Python compares coordinates exactly")]

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::Regex;

use crate::blocks::{nz, Ctx};
use crate::canvas::Cv;
use crate::error::{invalid, Res};
use crate::inventory::{Flow, FlowNode, FlowShare, FlowStack};
use crate::py::{repr_str, strip};
use spinagram_core::route::round2;

const COLS: usize = 3;
const GAP_X: f64 = 42.0;
const GAP_Y: f64 = 52.0;
const TOP: f64 = 98.0;
const NODE_H: f64 = 68.0;
const MEMBER_H: f64 = 46.0;
const SHARE_H: f64 = 64.0;

/// What an id names in a flow.
#[derive(Clone, Copy)]
enum Kind<'a> {
    Node(&'a FlowNode),
    Stack(&'a FlowStack),
    Member(&'a FlowStack),
    Share(&'a FlowShare),
}

type Edge = (String, String, Option<String>);

static EDGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\A\s*([\w.-]+)\s*->\s*([\w.-]+)\s*(?::\s*(.*))?\z").expect("constant pattern")
});

fn edges(f: &Flow) -> Res<Vec<Edge>> {
    let mut out = Vec::new();
    for e in &f.edges {
        let Some(m) = EDGE.captures(e) else {
            return invalid(format!("flow {}: edge {}; write 'a -> b: label'", repr_str(&f.title), repr_str(e)));
        };
        let label = m.get(3).map_or("", |g| strip(g.as_str()));
        out.push((m[1].to_owned(), m[2].to_owned(), (!label.is_empty()).then(|| label.to_owned())));
    }
    Ok(out)
}

fn items(f: &Flow) -> IndexMap<&str, Kind<'_>> {
    let mut items: IndexMap<&str, Kind> = IndexMap::new();
    for n in &f.nodes {
        items.insert(&n.id, Kind::Node(n));
    }
    for s in &f.stacks {
        items.insert(&s.id, Kind::Stack(s));
        for n in &s.nodes {
            items.entry(&n.id).or_insert(Kind::Member(s));
        }
    }
    for s in &f.shares {
        items.insert(&s.id, Kind::Share(s));
    }
    items
}

/// `rows` as given, else a rank per id along the arrows (sources first), three per row.
fn grid(f: &Flow) -> Res<Vec<Vec<Option<String>>>> {
    if !f.rows.is_empty() {
        return Ok(f.rows.clone());
    }
    let items = items(f);
    let ids: Vec<&str> = items.iter().filter(|(_, k)| !matches!(k, Kind::Member(_))).map(|(i, _)| *i).collect();
    let owner = |i: &str| -> Option<&str> {
        let (key, kind) = items.get_key_value(i)?;
        Some(match kind {
            Kind::Member(s) => s.id.as_str(),
            _ => key,
        })
    };
    let mut pairs: Vec<(&str, &str)> = Vec::new();
    for (a, b, _) in edges(f)? {
        if let (Some(oa), Some(ob)) = (owner(&a), owner(&b)) {
            if oa != ob {
                pairs.push((oa, ob));
            }
        }
    }
    let mut rank: IndexMap<&str, usize> = ids.iter().map(|i| (*i, 0)).collect();
    for _ in &ids {
        for &(a, b) in &pairs {
            let (ra, rb) = (rank.get(a).copied().unwrap_or(0), rank.get(b).copied().unwrap_or(0));
            if rb <= ra && ra + 1 < ids.len() {
                rank.insert(b, ra + 1);
            }
        }
    }
    let mut ranks: Vec<usize> = rank.values().copied().collect();
    ranks.sort_unstable();
    ranks.dedup();
    let mut rows = Vec::new();
    for r in ranks {
        let members: Vec<&str> = ids.iter().copied().filter(|i| rank.get(i).copied() == Some(r)).collect();
        for chunk in members.chunks(COLS) {
            rows.push(chunk.iter().map(|m| Some((*m).to_owned())).collect());
        }
    }
    Ok(rows)
}

fn badge_inline(ctx: &Ctx, sh: &FlowShare, w: f64) -> bool {
    10.0 + ctx.w(Some(&sh.name), 13.0, 700, false) + 16.0 + ctx.w(sh.badge.as_deref(), 10.0, 700, false) + 10.0 <= w
}

/// A placed cell of a flow panel.
struct Cell<'a> {
    id: String,
    kind: Kind<'a>,
    row: usize,
    col: usize,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[expect(clippy::cast_precision_loss, reason = "cell counts are tiny")]
fn cells<'a>(ctx: &Ctx, f: &'a Flow, w: f64) -> Res<Vec<Cell<'a>>> {
    let items = items(f);
    let cw = (w - 28.0 - (COLS as f64 - 1.0) * GAP_X) / COLS as f64;
    let mut out = Vec::new();
    for (r, row) in grid(f)?.iter().enumerate() {
        for (c, cid) in row.iter().take(COLS).enumerate() {
            let Some(cid) = cid else { continue };
            let kind = match items.get(cid.as_str()) {
                Some(Kind::Member(_)) | None => {
                    return invalid(format!(
                        "flow {}: rows name {}, which is not a node, stack or share",
                        repr_str(&f.title),
                        repr_str(cid)
                    ));
                }
                Some(k) => *k,
            };
            let mut h = match kind {
                Kind::Node(_) => NODE_H,
                Kind::Share(_) => SHARE_H,
                Kind::Stack(s) | Kind::Member(s) => s.nodes.len() as f64 * MEMBER_H + (s.nodes.len() as f64 - 1.0) * 6.0 + 22.0,
            };
            let mut span = 1usize;
            if matches!(kind, Kind::Share(_)) {
                while c + span < COLS && (c + span >= row.len() || row[c + span].is_none()) {
                    span += 1;
                }
            }
            let cw_ = cw * span as f64 + GAP_X * (span as f64 - 1.0);
            if let Kind::Share(sh) = kind {
                if nz(sh.badge.as_deref()).is_some() && !badge_inline(ctx, sh, cw_) {
                    h += 15.0;
                }
            }
            out.push(Cell { id: cid.clone(), kind, row: r, col: c, x: 0.0, y: 0.0, w: cw_, h });
        }
    }
    Ok(out)
}

#[expect(clippy::cast_precision_loss, reason = "cell counts are tiny")]
fn layout<'a>(ctx: &Ctx, f: &'a Flow, x: f64, y: f64, w: f64) -> Res<(Vec<Cell<'a>>, f64)> {
    let mut cells = cells(ctx, f, w)?;
    let cw = (w - 28.0 - (COLS as f64 - 1.0) * GAP_X) / COLS as f64;
    let mut rows: Vec<usize> = cells.iter().map(|c| c.row).collect();
    rows.sort_unstable();
    rows.dedup();
    let mut ry = y + TOP;
    for r in rows {
        let rh = cells.iter().filter(|c| c.row == r).map(|c| c.h).fold(f64::NEG_INFINITY, f64::max);
        for c in cells.iter_mut().filter(|c| c.row == r) {
            c.x = x + 14.0 + c.col as f64 * (cw + GAP_X);
            c.y = ry + (rh - c.h) / 2.0;
        }
        ry += rh + GAP_Y;
    }
    Ok((cells, ry - GAP_Y + 20.0 - y))
}

/// Height of the flow panel when drawn `w` wide.
///
/// # Errors
///
/// [`crate::Error::Invalid`] for a malformed arrow or a grid cell that names nothing, as Python raises.
pub fn flow_height(ctx: &Ctx, f: &Flow, w: f64) -> Res<f64> {
    Ok(layout(ctx, f, 0.0, 0.0, w)?.1)
}


// ------------------------------------------------------------------------------------------------ drawing
#[expect(clippy::ref_option, reason = "called with the model's `Option<String>` fields")]
fn tr(s: &Option<String>) -> Option<&str> {
    nz(s.as_deref())
}

/// A mini chip: icon, name, CT and address on the right, sub line, public hostname.
fn mini(cv: &mut Cv, key: &str, x: f64, y: f64, w: f64, h: f64, n: &FlowNode) -> String {
    let st = cv.st;
    let rid = cv.rect(&format!("flow-{key}"), x, y, w, h, Some(st.c("chip")), Some(st.c("border")), 1.0, 8.0, None, "hl-flow-node");
    cv.icon(&format!("flow-{key}-icon"), n.icon.as_deref(), x + 8.0, y + 8.0, 20.0, "");
    cv.label(&format!("flow-{key}-name"), x + 34.0, y + 22.0, Some(&n.name), 13.0, st.c("text"), 700, Some(&rid));
    let short = h < 50.0; // a stack member: the address on the name line, no CT (the stack shows it)
    if let (Some(ct), false) = (tr(&n.ct), short) {
        cv.text(&format!("flow-{key}-ct"), x + w - 8.0, y + 20.0, Some(&format!("CT {ct}")), 10.5, st.c("faint"), 500, true, "end", 0.0, None, Some(&rid), "");
    }
    if let Some(ip) = tr(&n.ip) {
        cv.text(&format!("flow-{key}-ip"), x + w - 8.0, if short { y + 20.0 } else { y + 36.0 }, Some(ip), 10.5, st.c("faint"), 500, true, "end", 0.0, None, Some(&rid), "");
    }
    if let Some(sub) = tr(&n.sub) {
        cv.label(&format!("flow-{key}-sub"), x + 10.0, y + 40.0, Some(sub), 11.0, st.c("muted"), 400, Some(&rid));
    }
    if let Some(host) = tr(&n.host) {
        let name = st.fqdn(host);
        let nw = st.w(Some(&name), 10.5, 500, true);
        let size = if nw == 0.0 { 10.5 } else { round2(10.5_f64.min(10.5 * (w - 16.0) / nw)) };
        cv.text(&format!("flow-{key}-host"), x + 10.0, y + h - 9.0, Some(&name), size, st.c("link"), 500, true, "start", 0.0, Some(&format!("https://{name}")), Some(&rid), "");
    }
    rid
}

/// The panel: title, note, the cells and the arrows. Returns its height.
///
/// # Errors
///
/// [`crate::Error::Invalid`] for a malformed arrow or a grid cell that names nothing.
pub fn flow_panel(cv: &mut Cv, key: &str, x: f64, y: f64, w: f64, f: &Flow) -> Res<f64> {
    let st = cv.st;
    let (cells, h) = layout(st.ctx, f, x, y, w)?;
    cv.zone_panel(&format!("flow-{key}"), x, y, w, round2(h), st.c("panel"), st.c("border"));
    cv.label(&format!("flow-{key}-title"), x + 20.0, y + 36.0, Some(&f.title), 19.0, st.c("text"), 700, None);
    if let Some(n) = tr(&f.note) {
        cv.label(&format!("flow-{key}-note"), x + 20.0, y + 56.0, Some(n), 12.5, st.c("muted"), 400, None);
    }
    let share_col = match st.lab().vlans.first() {
        Some(v) => st.vc(Some(&v.key)),
        None => st.c("link").to_owned(),
    };
    let mut ids: HashMap<String, Option<String>> = HashMap::new();
    for c in &cells {
        let ck = format!("{key}-{}", c.id);
        match c.kind {
            Kind::Node(n) => {
                let id = mini(cv, &ck, c.x, c.y, c.w, c.h, n);
                ids.insert(c.id.clone(), Some(id));
            }
            Kind::Stack(stack) | Kind::Member(stack) => {
                let id = cv.rect(&format!("flow-{ck}"), c.x - 4.0, c.y, c.w + 8.0, c.h, None, Some(st.c("border")), 1.2, 10.0, Some("4 3"), "hl-flow-stack");
                ids.insert(c.id.clone(), Some(id));
                if let Some(ct) = tr(&stack.ct) {
                    cv.text(&format!("flow-{ck}-ct"), c.x + 4.0, c.y - 6.0, Some(&format!("CT {ct}")), 10.5, st.c("muted"), 500, true, "start", 0.0, None, None, "");
                }
                for (i, n) in stack.nodes.iter().enumerate() {
                    #[expect(clippy::cast_precision_loss, reason = "tiny counts")]
                    let my = c.y + 11.0 + i as f64 * (MEMBER_H + 6.0);
                    let mid = mini(cv, &format!("{ck}-{}", n.id), c.x + 4.0, my, c.w - 8.0, MEMBER_H, n);
                    ids.insert(n.id.clone(), Some(mid));
                }
            }
            Kind::Share(sh) => {
                let fill = st.tint(&share_col, 0.09, Some(st.c("panel")));
                let edge = st.tint(&share_col, 0.8, Some(st.c("panel")));
                let rid = cv.rect(&format!("flow-{ck}"), c.x, c.y, c.w, c.h, Some(&fill), Some(&edge), 1.2, 6.0, Some("4 3"), "hl-flow-share");
                ids.insert(c.id.clone(), Some(rid.clone()));
                cv.label(&format!("flow-{ck}-name"), c.x + 10.0, c.y + 22.0, Some(&sh.name), 13.0, st.c("text"), 700, Some(&rid));
                let mut ly = c.y + 39.0;
                if let Some(b) = tr(&sh.badge) {
                    if badge_inline(st.ctx, sh, c.w) {
                        cv.text(&format!("flow-{ck}-badge"), c.x + c.w - 10.0, c.y + 22.0, Some(b), 10.0, &share_col, 700, false, "end", 0.0, None, Some(&rid), "");
                    } else {
                        // no room next to the name: its own line
                        cv.label(&format!("flow-{ck}-badge"), c.x + 10.0, ly - 1.0, Some(b), 10.0, &share_col, 700, Some(&rid));
                        ly += 15.0;
                    }
                }
                let lines = [("pool", tr(&sh.pool), st.c("muted").to_owned(), false), ("mounts", tr(&sh.mounts), share_col.clone(), true)];
                for (name, t, col, mono) in lines {
                    if let Some(t) = t {
                        cv.text(&format!("flow-{ck}-{name}"), c.x + 10.0, ly, Some(t), 10.5, &col, if mono { 500 } else { 400 }, mono, "start", 0.0, None, Some(&rid), "");
                        ly += 15.0;
                    }
                }
            }
        }
    }
    arrows(cv, key, f, &cells, &ids)?;
    Ok(h)
}

/// (edge number, from cell, to cell, start side, end side, label)
type Planned = (usize, usize, usize, &'static str, &'static str, Option<String>);
/// (other end, edge number, "s" or "d") per (cell id, side)
type Sides<'a> = IndexMap<(String, &'a str), Vec<(f64, usize, &'a str)>>;

struct Route {
    n: usize,
    ca: usize,
    cb: usize,
    s_side: &'static str,
    d_side: &'static str,
    label: Option<String>,
    pts: Vec<(f64, f64)>,
}

fn arrows(cv: &mut Cv, key: &str, f: &Flow, cells: &[Cell], ids: &HashMap<String, Option<String>>) -> Res<()> {
    let st = cv.st;
    let mut by_id: HashMap<&str, usize> = HashMap::new();
    for (i, c) in cells.iter().enumerate() {
        by_id.insert(c.id.as_str(), i);
    }
    let items = items(f);
    let owner = |i: &str| -> String {
        match items.get(i) {
            Some(Kind::Member(s)) => s.id.clone(),
            _ => i.to_owned(),
        }
    };
    let mut plan: Vec<Planned> = Vec::new();
    for (n, (a, b, label)) in edges(f)?.into_iter().enumerate() {
        let (Some(&ca), Some(&cb)) = (by_id.get(owner(&a).as_str()), by_id.get(owner(&b).as_str())) else { continue };
        if ca == cb {
            continue;
        }
        let (row_a, row_b) = (cells[ca].row, cells[cb].row);
        let (s_side, d_side) = match row_a.cmp(&row_b) {
            std::cmp::Ordering::Equal if cells[ca].col < cells[cb].col => ("right", "left"),
            std::cmp::Ordering::Equal => ("left", "right"),
            std::cmp::Ordering::Less => ("bottom", "top"),
            std::cmp::Ordering::Greater => ("top", "bottom"),
        };
        plan.push((n, ca, cb, s_side, d_side, label));
    }
    // several arrows on one side spread out, ordered by where their other end lies (fewer crossings)
    let mut sides: Sides = IndexMap::new();
    for (n, ca, cb, s_side, d_side, _) in &plan {
        for (here, there, side, end) in [(*ca, *cb, *s_side, "s"), (*cb, *ca, *d_side, "d")] {
            let t = &cells[there];
            let other = if side == "top" || side == "bottom" { t.x + t.w / 2.0 } else { t.y + t.h / 2.0 };
            sides.entry((cells[here].id.clone(), side)).or_default().push((other, *n, end));
        }
    }
    let mut port: HashMap<(usize, &str), (f64, f64)> = HashMap::new();
    for ((cid, side), lst) in &mut sides {
        let Some(&ci) = by_id.get(cid.as_str()) else { continue };
        let c = &cells[ci];
        lst.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)).then(a.2.cmp(b.2)));
        for (i, (_, n, end)) in lst.iter().enumerate() {
            #[expect(clippy::cast_precision_loss, reason = "tiny counts")]
            let off = (i as f64 - (lst.len() as f64 - 1.0) / 2.0) * 18.0;
            let p = if *side == "top" || *side == "bottom" {
                (c.x + c.w / 2.0 + off, if *side == "top" { c.y } else { c.y + c.h })
            } else {
                (if *side == "left" { c.x } else { c.x + c.w }, c.y + c.h / 2.0 + off)
            };
            port.insert((*n, end), p);
        }
    }
    let rects: Vec<(f64, f64, f64, f64)> = cells.iter().map(|c| (c.x, c.y, c.w, c.h)).collect();
    let mut routes: Vec<Route> = Vec::new();
    for (n, ca, cb, s_side, d_side, label) in plan {
        let (sp, dp) = (port[&(n, "s")], port[&(n, "d")]);
        let (a, b) = (&cells[ca], &cells[cb]);
        let pts = if s_side == "left" || s_side == "right" {
            let mx = (sp.0 + dp.0) / 2.0;
            if (sp.1 - dp.1).abs() > 1.0 { vec![sp, (mx, sp.1), (mx, dp.1), dp] } else { vec![sp, dp] }
        } else if a.row.abs_diff(b.row) == 1 {
            // neighbouring rows: across the gap between them
            if (sp.0 - dp.0).abs() <= 1.0 {
                vec![sp, dp]
            } else {
                let my = (sp.1 + dp.1) / 2.0;
                vec![sp, (sp.0, my), (dp.0, my), dp]
            }
        } else {
            // rows apart: out into the row gap, along the column gap, back into the row gap next to the target
            let step = if s_side == "bottom" { 14.0 } else { -14.0 };
            let gx = if b.col < a.col { a.x - GAP_X / 2.0 } else { a.x + a.w + GAP_X / 2.0 };
            vec![sp, (sp.0, sp.1 + step), (gx, sp.1 + step), (gx, dp.1 - step), (dp.0, dp.1 - step), dp]
        };
        routes.push(Route { n, ca, cb, s_side, d_side, label, pts });
    }
    let mut bridge: HashSet<usize> = HashSet::new();
    for (i, a) in routes.iter().enumerate() {
        for b in &routes[i + 1..] {
            if crate::place::cables_cross(&a.pts, &b.pts) {
                bridge.insert(b.n);
            }
        }
    }
    routes.sort_by_key(|r| bridge.contains(&r.n)); // bridges on top
    for r in &routes {
        let (sp, dp) = (r.pts[0], r.pts[r.pts.len() - 1]);
        let pos = if r.s_side == "top" || r.s_side == "bottom" { sp.0 } else { sp.1 };
        let dpos = if r.d_side == "top" || r.d_side == "bottom" { dp.0 } else { dp.1 };
        let sid = ids.get(&cells[r.ca].id).and_then(Option::as_deref);
        let did = ids.get(&cells[r.cb].id).and_then(Option::as_deref);
        let src = sid.and_then(|s| cv.anchor(Some(s), r.s_side, pos));
        let dst = did.and_then(|d| cv.anchor(Some(d), r.d_side, dpos));
        let bridged = bridge.contains(&r.n);
        cv.line(&r.pts, st.c("muted"), 1.6, None, if bridged { Some(st.c("panel")) } else { None }, if bridged { Some(7.0) } else { None }, 6.0, "hl-flow-arrow", src, dst, "end");
        if let Some(label) = &r.label {
            label_for(cv, &format!("flow-{key}-e{}-label", r.n), &r.pts, label, &rects);
        }
    }
    Ok(())
}

/// A label beside the longest segment, on the side clear of every cell (right / above first).
fn label_for(cv: &mut Cv, id: &str, pts: &[(f64, f64)], label: &str, rects: &[(f64, f64, f64, f64)]) {
    let st = cv.st;
    let mut best = (pts[0], pts[1]);
    let mut best_len = f64::NEG_INFINITY;
    for s in pts.windows(2) {
        let len = (s[1].0 - s[0].0).abs() + (s[1].1 - s[0].1).abs();
        if len > best_len {
            best_len = len;
            best = (s[0], s[1]);
        }
    }
    let ((x0, y0), (x1, y1)) = best;
    let (w, size) = (st.w(Some(label), 10.5, 400, false), 10.5);
    let clear = |bx: f64, by: f64| !rects.iter().any(|&(x, y, cw, ch)| bx < x + cw && x < bx + w && by - size < y + ch && y < by + 3.0);
    if x0 == x1 {
        let my = (y0 + y1) / 2.0 + 4.0;
        let options = [(x0 + 6.0, "start", x0 + 6.0), (x0 - 6.0 - w, "end", x0 - 6.0)];
        let mut pick = options[1];
        for o in options {
            pick = o;
            if clear(o.0, my) {
                break;
            }
        }
        cv.text(id, pick.2, my, Some(label), size, st.c("muted"), 400, false, pick.1, 0.0, None, None, "");
    } else {
        let mx = (x0 + x1) / 2.0;
        let mut by = y0 + 15.0;
        for b in [y0 - 6.0, y0 + 15.0] {
            by = b;
            if clear(mx - w / 2.0, b) {
                break;
            }
        }
        cv.text(id, mx, by, Some(label), size, st.c("muted"), 400, false, "middle", 0.0, None, None, "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_parse_like_python() {
        let flow = |edges: &[&str]| Flow { title: "t".into(), edges: edges.iter().map(|e| (*e).to_owned()).collect(), ..Flow::default() };
        let got = edges(&flow(&["a -> b", " a.b-c->d : why not ", "x -> y:"])).unwrap();
        assert_eq!(got[0], ("a".into(), "b".into(), None));
        assert_eq!(got[1], ("a.b-c".into(), "d".into(), Some("why not".into())));
        assert_eq!(got[2], ("x".into(), "y".into(), None));
        let err = edges(&flow(&["a - b"])).unwrap_err();
        assert_eq!(err.to_string(), "flow 't': edge 'a - b'; write 'a -> b: label'");
    }
}
