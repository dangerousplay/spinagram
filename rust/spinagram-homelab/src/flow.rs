//! The sizing half of `spinagram/homelab/flow.py`: how tall a flow panel is when drawn `w` wide.

use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::Regex;

use crate::blocks::{nz, Ctx};
use crate::error::{invalid, Res};
use crate::inventory::{Flow, FlowShare, FlowStack};
use crate::py::{repr_str, strip};

const COLS: usize = 3;
const GAP_X: f64 = 42.0;
const GAP_Y: f64 = 52.0;
const TOP: f64 = 98.0;
const NODE_H: f64 = 68.0;
const MEMBER_H: f64 = 46.0;
const SHARE_H: f64 = 64.0;

/// What an id names in a flow.
enum Kind<'a> {
    Node,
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
        items.insert(&n.id, Kind::Node);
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

/// (row, height) of every placed cell.
#[expect(clippy::cast_precision_loss, reason = "cell counts are tiny")]
fn cells(ctx: &Ctx, f: &Flow, w: f64) -> Res<Vec<(usize, f64)>> {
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
                Some(k) => k,
            };
            let mut h = match kind {
                Kind::Node => NODE_H,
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
            out.push((r, h));
        }
    }
    Ok(out)
}

/// Height of the flow panel when drawn `w` wide.
///
/// # Errors
///
/// [`crate::Error::Invalid`] for a malformed arrow or a grid cell that names nothing, as Python raises.
pub fn flow_height(ctx: &Ctx, f: &Flow, w: f64) -> Res<f64> {
    let cells = cells(ctx, f, w)?;
    let mut rows: Vec<usize> = cells.iter().map(|c| c.0).collect();
    rows.sort_unstable();
    rows.dedup();
    let mut ry = 0.0 + TOP;
    for r in rows {
        let rh = cells.iter().filter(|c| c.0 == r).map(|c| c.1).fold(f64::NEG_INFINITY, f64::max);
        ry += rh + GAP_Y;
    }
    Ok(ry - GAP_Y + 20.0 - 0.0)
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
