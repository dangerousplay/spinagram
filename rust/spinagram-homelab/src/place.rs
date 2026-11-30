//! The homelab packer: where every block of a [`Lab`] goes. A port of `spinagram/homelab/place.py`: the same
//! rectangles and cable polylines, computed with the same float operations in the same order, so the plan JSON is
//! identical to `place.plan_json`.

#![expect(clippy::many_single_char_names, reason = "the packer keeps the variable names of the Python original (x, y, w, h, p, m ...), so the two read side by side")]
#![expect(clippy::float_cmp, reason = "Python compares the coordinates exactly (horizontal segments, ties); the values come from the same arithmetic")]
#![expect(clippy::manual_midpoint, reason = "`(a + b) / 2` is Python's expression; `f64::midpoint` may round differently")]

use std::collections::HashMap;

use indexmap::IndexMap;
use serde_json::{json, Value};

use crate::blocks::{
    card_size, chip_height, chip_min_width, forwards_height, guest_card_min_width, guest_height, legend_height,
    legend_rows, nz, port_xs, ports_width, remote_width, service_width, ssid_height, ssids_for, tab_width,
    vlan_table_height, vlan_table_min_width, Card, Ctx, CLOUD_H, CLOUD_W, CS_H, HW_H, HW_W, REMOTE_H, SVC_H, SVC_W, TAB,
};
use crate::error::{invalid, Res};
use crate::flow::flow_height;
use crate::inventory::{entity_ids, port_links, ref_key, Device, Group, Guest, Lab, Port, Server, Switch, Zone};
use crate::py::{floordiv, round_even};

const M: f64 = 40.0; // canvas margin
const GAP: f64 = 20.0; // gap between stacked panels
const COL_GAP: f64 = 60.0; // side column to centre chain
const LANE0: f64 = 22.0; // first cable lane below the switch
const LANE: f64 = 20.0; // lane pitch
const DEV_GAP: f64 = 40.0;

/// A rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// Left.
    pub x: f64,
    /// Top.
    pub y: f64,
    /// Width.
    pub w: f64,
    /// Height.
    pub h: f64,
}

impl Rect {
    fn new(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    /// Right edge.
    #[must_use]
    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    /// Bottom edge.
    #[must_use]
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }

    fn json(&self) -> Value {
        json!([self.x, self.y, self.w, self.h])
    }
}

type Pt = (f64, f64);
type End = (String, String);

fn end(a: &str, b: &str) -> End {
    (a.to_owned(), b.to_owned())
}

/// A cable polyline.
#[derive(Debug, Clone, PartialEq)]
pub struct Cable {
    /// Id.
    pub id: String,
    /// Corner points.
    pub pts: Vec<Pt>,
    /// Link speed.
    pub speed: Option<String>,
    /// VLAN key of its colour.
    pub vlan: Option<String>,
    /// A trunk.
    pub trunk: bool,
    /// Bridges over the cables it crosses.
    pub bridge: bool,
    /// The card it starts on (entity key, side).
    pub src: Option<End>,
    /// The card it ends on.
    pub dst: Option<End>,
    /// Speed tag (x, baseline y, anchor).
    pub tag: Option<(f64, f64, String)>,
    /// Runs down the right gutter into a server's right side.
    pub gutter: bool,
}

/// A dotted logical line or a dashed console line.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Id.
    pub id: String,
    /// Points.
    pub pts: Vec<Pt>,
    /// Colour as (palette group, name).
    pub color: End,
    /// Stroke width.
    pub width: f64,
    /// Dash pattern.
    pub dash: String,
    /// Label, when it has one.
    pub label: Option<String>,
    /// Start.
    pub src: End,
    /// End.
    pub dst: End,
}

/// One zone of a server and the columns its groups were split into.
#[derive(Debug, Clone)]
pub struct ZonePlan {
    /// The zone panel.
    pub rect: Rect,
    /// Its VLAN key.
    pub vlan: String,
    /// (x, width, group names) per column.
    pub columns: Vec<(f64, f64, Vec<String>)>,
    /// The groups of each column as a range of the zone's groups.
    pub runs: Vec<(usize, usize)>,
}

/// A server card with its parts.
#[derive(Debug, Clone)]
pub struct ServerPlan {
    /// Server id.
    pub id: String,
    /// The body (the tab sits above).
    pub rect: Rect,
    /// Hardware tiles.
    pub hw: Vec<Rect>,
    /// Guest cards with their ids.
    pub guests: Vec<(Rect, String)>,
    /// Zones.
    pub zones: Vec<ZonePlan>,
}

/// The placement of a whole inventory.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    /// Canvas width.
    pub w: f64,
    /// Canvas height.
    pub h: f64,
    /// Centre line of the chain.
    pub cx: f64,
    /// Networks panel.
    pub networks: Option<Rect>,
    /// Legend panel.
    pub legend: Option<Rect>,
    /// Top of the cloud.
    pub cloud_top: f64,
    /// Bottom of the cloud.
    pub cloud_bottom: f64,
    /// Remote access card.
    pub remote: Option<Rect>,
    /// Cloud service cards.
    pub cloud_services: Vec<Rect>,
    /// "Open to the internet" panel.
    pub forwards: Option<Rect>,
    /// Flow panels.
    pub flows: Vec<Rect>,
    /// ISP box body.
    pub isp: Option<Rect>,
    /// (x, port name) of each ISP jack.
    pub isp_ports: Vec<(f64, String)>,
    /// x of the WAN cable.
    pub wan_x: Option<f64>,
    /// Firewall body.
    pub firewall: Option<Rect>,
    /// Firewall hardware tiles.
    pub fw_hw: Vec<Rect>,
    /// Firewall service tiles.
    pub fw_services: Vec<Rect>,
    /// (x, port name) of the firewall uplink jacks.
    pub fw_uplinks: Vec<(f64, String)>,
    /// Switch bodies by id.
    pub switches: IndexMap<String, Rect>,
    /// Port centres by (switch id, port name).
    pub port_x: IndexMap<(String, String), f64>,
    /// Device bodies by id.
    pub devices: IndexMap<String, Rect>,
    /// Servers.
    pub servers: Vec<ServerPlan>,
    /// Cables.
    pub cables: Vec<Cable>,
    /// Logical and console lines.
    pub lines: Vec<Line>,
    /// (x, y, label) of the firewall uplink bundle.
    pub lacp: Option<(f64, f64, String)>,
    /// Width of the server-cable gutter on the right.
    pub gutter: f64,
}

impl Plan {
    /// Every top-level rectangle, cards including their folder tab.
    fn rect_bottoms(&self) -> Vec<f64> {
        let mut out: Vec<f64> = Vec::new();
        out.extend(self.networks.iter().map(Rect::bottom));
        out.extend(self.legend.iter().map(Rect::bottom));
        out.extend(self.remote.iter().map(Rect::bottom));
        out.extend(self.forwards.iter().map(Rect::bottom));
        out.extend(self.cloud_services.iter().map(Rect::bottom));
        out.extend(self.flows.iter().map(Rect::bottom));
        out.push(Rect::new(self.cx - CLOUD_W / 2.0, self.cloud_top, CLOUD_W, CLOUD_H).bottom());
        let tabbed = |r: &Rect| Rect::new(r.x, r.y - TAB, r.w, r.h + TAB).bottom();
        out.extend(self.isp.iter().map(tabbed));
        out.extend(self.firewall.iter().map(tabbed));
        out.extend(self.switches.values().map(tabbed));
        out.extend(self.devices.values().map(tabbed));
        out.extend(self.servers.iter().map(|s| tabbed(&s.rect)));
        out
    }
}

// --------------------------------------------------------------------------------------------------- helpers
/// Split `heights` (in order) into at most `k` contiguous runs minimising the tallest run; returns the run start
/// indices. Ties prefer earlier breaks.
fn balanced(heights: &[f64], k: usize) -> Vec<usize> {
    let n = heights.len();
    let k = k.min(n).max(1);
    let mut pre = vec![0.0];
    for h in heights {
        pre.push(pre[pre.len() - 1] + h);
    }
    let mut best = vec![vec![f64::INFINITY; n + 1]; k + 1];
    let mut cut = vec![vec![0usize; n + 1]; k + 1];
    best[0][0] = 0.0;
    for j in 1..=k {
        for i in 1..=n {
            for s in (j - 1)..i {
                let v = best[j - 1][s].max(pre[i] - pre[s]);
                if v < best[j][i] - 1e-9 {
                    best[j][i] = v;
                    cut[j][i] = s;
                }
            }
        }
    }
    // the first j (1..=k) with the smallest best[j][n]
    let mut j = 1;
    for jj in 2..=k {
        if best[jj][n] < best[j][n] {
            j = jj;
        }
    }
    let (mut starts, mut i) = (Vec::new(), n);
    while j > 0 {
        let s = cut[j][i];
        starts.push(s);
        i = s;
        j -= 1;
    }
    starts.sort_unstable();
    starts
}

fn group_height(m: &Ctx, g: &Group) -> f64 {
    let hs: Vec<f64> = g.guests.iter().map(|x| chip_height(x) + 7.0).collect();
    22.0 + m.sum(&hs) + 14.0
}

fn cross(a: &(Pt, Pt), b: &(Pt, Pt)) -> bool {
    let ((_, ay0), (_, ay1)) = *a;
    let ((_, by0), (_, by1)) = *b;
    let (a_h, b_h) = (ay0 == ay1, by0 == by1);
    if a_h == b_h {
        return false;
    }
    let (h, v) = if a_h { (a, b) } else { (b, a) };
    let ((hx0, hy), (hx1, _)) = *h;
    let ((vx, vy0), (_, vy1)) = *v;
    hx0.min(hx1) < vx && vx < hx0.max(hx1) && vy0.min(vy1) < hy && hy < vy0.max(vy1)
}

/// Do two axis-aligned polylines cross (a proper crossing, not a shared end point)?
#[must_use]
pub fn cables_cross(a: &[Pt], b: &[Pt]) -> bool {
    a.windows(2).any(|s| b.windows(2).any(|t| cross(&(s[0], s[1]), &(t[0], t[1]))))
}

#[expect(clippy::cast_precision_loss, reason = "counts of cards and ports are tiny")]
fn f(n: usize) -> f64 {
    n as f64
}

// --------------------------------------------------------------------------------------------------- plan
/// Place every block of `lab`; `ctx` measures. `width` is the canvas width the theme asks for.
///
/// # Errors
///
/// [`crate::Error::Invalid`] when a flow panel is malformed (Python raises the same `ValueError`).
#[expect(clippy::too_many_lines, reason = "one function in Python; keeping the steps in its order keeps the floats identical")]
pub fn plan(lab: &Lab, ctx: &Ctx, width: f64) -> Res<Plan> {
    let m = ctx;
    let mut p = Plan { w: width, ..Plan::default() };
    let links = port_links(lab);
    let sw0 = lab.switches.first();

    // side columns -------------------------------------------------------------------------------------------
    let has_left = !lab.vlans.is_empty() || !legend_rows(lab).is_empty();
    let lw = if has_left { 500.0_f64.max(vlan_table_min_width(m)) } else { 0.0 };
    let cs = lab.internet.as_ref().map_or(&[][..], |i| &i.cloud_services[..]);
    let has_right = !cs.is_empty() || !lab.port_forwards.is_empty() || !lab.flows.is_empty();
    let rw = if has_right { 570.0 } else { 0.0 };

    // centre chain widths (they decide the canvas width) --------------------------------------------------
    let sw_info = sw0.map_or(0.0, |s| card_size(m, &Card::from(s), 0.0).0.max(300.0));
    let sw_w = sw0.map_or(0.0, |s| sw_info + 20.0 + ports_width(s) + 40.0);
    let fw = lab.firewall.as_ref();
    let svc_w = fw.map_or(0.0, |fw| fw.services.iter().map(|s| service_width(m, s)).reduce(f64::max).unwrap_or(SVC_W));
    let n_svc_cols = fw.map_or(0, |fw| fw.services.len().min(3));
    let fw_w = fw.map_or(0.0, |fw| {
        let cols = if n_svc_cols > 0 { f(n_svc_cols) * svc_w + (f(n_svc_cols) - 1.0) * 9.0 } else { 0.0 };
        card_size(m, &Card::from(fw), 0.0).0.max(16.0 + 200.0 + 30.0 + cols + 16.0)
    });
    let isp = lab.isp.as_ref();
    let full_isp = isp.filter(|i| !i.stub);
    let isp_info = full_isp.map_or(0.0, |i| card_size(m, &Card::from(i), 0.0).0 - 20.0);
    let n_lan = full_isp.map_or(0, |i| i.ports.len().saturating_sub(1));
    let isp_w = if full_isp.is_some() { isp_info + 22.0 + 22.0 + 64.0 + f(n_lan.saturating_sub(1)) * 52.0 + 22.0 + 30.0 } else { 340.0 };
    let half = sw_w.max(fw_w).max(isp_w).max(CLOUD_W) / 2.0;
    let left_half = match &lab.remote {
        Some(r) => half.max(CLOUD_W / 2.0 + 50.0 + remote_width(m, r)),
        None => half,
    };
    let left_edge = if has_left { M + lw + COL_GAP } else { M };
    let right_room = if has_right { rw + COL_GAP } else { 0.0 };
    let need = left_edge + left_half + half + right_room + M;
    let big_w = width.max(need);
    p.w = big_w;
    let (cl, cr) = (left_edge, big_w - M - right_room);
    let cx = round_even((big_w / 2.0).max(cl + left_half).min(cr - half));
    p.cx = cx;

    // left column ---------------------------------------------------------------------------------------------
    let mut left_bottom = 0.0;
    if has_left {
        let mut y = 150.0;
        if !lab.vlans.is_empty() {
            let r = Rect::new(M, y, lw, vlan_table_height(lab));
            y = r.bottom() + GAP;
            p.networks = Some(r);
        }
        if !legend_rows(lab).is_empty() {
            let r = Rect::new(M, y, lw, legend_height(lab));
            y = r.bottom() + GAP;
            p.legend = Some(r);
        }
        left_bottom = y - GAP;
    }

    // right column --------------------------------------------------------------------------------------------
    let mut right_bottom = 0.0;
    if has_right {
        let (rx, mut y) = (big_w - M - rw, 120.0);
        for _ in cs {
            p.cloud_services.push(Rect::new(rx, y, rw, CS_H));
            y += CS_H + 10.0;
        }
        if !cs.is_empty() {
            y += GAP - 10.0;
        }
        if !lab.port_forwards.is_empty() {
            let r = Rect::new(rx, y, rw, forwards_height(lab));
            y = r.bottom() + GAP;
            p.forwards = Some(r);
        }
        for fl in &lab.flows {
            let r = Rect::new(rx, y, rw, flow_height(m, fl, rw)?);
            y = r.bottom() + GAP;
            p.flows.push(r);
        }
        right_bottom = y - GAP;
    }

    // internet, remote access --------------------------------------------------------------------------------
    p.cloud_top = 92.0;
    p.cloud_bottom = p.cloud_top + CLOUD_H;
    if let Some(remote) = &lab.remote {
        let rwid = remote_width(m, remote);
        let r = Rect::new(cx - CLOUD_W / 2.0 - 50.0 - rwid, p.cloud_bottom - 30.0 - REMOTE_H / 2.0, rwid, REMOTE_H);
        p.lines.push(Line {
            id: "remote".into(),
            pts: vec![(r.right(), r.y + 42.0), (cx - CLOUD_W / 2.0 + 18.0, r.y + 42.0)],
            color: end("vlan", "vpn"),
            width: 1.8,
            dash: "2 5".into(),
            label: None,
            src: end("remote", "right"),
            dst: end("internet", "left"),
        });
        p.remote = Some(r);
    }
    for (i, r) in p.cloud_services.clone().iter().enumerate() {
        let y = r.y + r.h / 2.0;
        let right = cx + CLOUD_W / 2.0;
        let (pts, src) = if p.cloud_top + 0.45 * CLOUD_H < y && y < p.cloud_bottom - 12.0 {
            (vec![(right, y), (r.x, y)], end("internet", "right"))
        } else {
            let bx = right - 60.0;
            let edge = if y < p.cloud_top + 0.45 * CLOUD_H { p.cloud_top + 0.45 * CLOUD_H } else { p.cloud_bottom };
            let side = if edge < p.cloud_bottom { "top" } else { "bottom" };
            (vec![(bx, edge), (bx, y), (r.x, y)], end("internet", side))
        };
        p.lines.push(Line {
            id: format!("cloud-{i}"),
            pts,
            color: end("c", "faint"),
            width: 1.6,
            dash: "2 5".into(),
            label: None,
            src,
            dst: (format!("cloud-{i}"), "left".into()),
        });
    }

    let mut y = p.cloud_bottom + 70.0; // speed labels sit between the cloud and the ISP
    // ISP ---------------------------------------------------------------------------------------------------
    if let Some(isp) = isp {
        let rect;
        if isp.stub {
            rect = Rect::new(cx - 170.0, y + TAB, 340.0, 62.0);
            p.wan_x = Some(cx);
        } else {
            let body_y = y + TAB;
            rect = Rect::new(cx - isp_info - 22.0, body_y, isp_w, 104.0);
            let uplink = isp.ports.iter().position(|q| q.kind == "coax").or(if isp.ports.is_empty() { None } else { Some(0) });
            let mut k = 0.0;
            for (i, q) in isp.ports.iter().enumerate() {
                if Some(i) == uplink {
                    p.isp_ports.push((cx, q.name.clone()));
                } else {
                    p.isp_ports.push((cx + 64.0 + k * 52.0, q.name.clone()));
                    k += 1.0;
                }
            }
            let fwp = p.isp_ports.iter().find(|(_, n)| isp.firewall_port.as_deref() == Some(n.as_str())).map(|(x, _)| *x);
            p.wan_x = Some(fwp.unwrap_or_else(|| if p.isp_ports.len() > 1 { p.isp_ports[1].0 } else { cx }));
        }
        y = rect.bottom() + 46.0;
        p.isp = Some(rect);
    } else {
        p.wan_x = fw.map(|_| cx);
    }

    // switch first (horizontal), so the firewall's uplink jacks sit above their switch ports ------------------
    let mut sw_rect = None;
    if let Some(sw) = sw0 {
        let r = Rect::new(cx - sw_w / 2.0, 0.0, sw_w, 112.0);
        for (xx, q) in port_xs(sw, r.x + sw_info + 20.0).into_iter().zip(&sw.ports) {
            p.port_x.insert((sw.id.clone(), q.name.clone()), xx);
        }
        sw_rect = Some(r);
    }
    if let Some(fw) = fw {
        let ents = entity_ids(lab);
        if let Some(sw) = sw0 {
            for q in &sw.ports {
                if ents.get(&ref_key(q.to.as_deref().unwrap_or(""))) == Some(&fw.id) {
                    p.fw_uplinks.push((p.port_x[&(sw.id.clone(), q.name.clone())], q.name.clone()));
                }
            }
        }
        let rows = fw.services.len().div_ceil(3);
        let content = (106.0 + f(fw.hw.len()) * 64.0).max(106.0 + f(rows) * 58.0);
        let h = content + if p.fw_uplinks.is_empty() { 10.0 } else { 70.0 };
        let x = cx - fw_w / 2.0;
        let tab = tab_width(m, &fw.name, fw.type_.as_deref());
        let xs: Vec<f64> = p.fw_uplinks.iter().map(|(u, _)| *u).collect();
        let mut lo = x;
        let mut hi = x + fw_w;
        for u in &xs {
            lo = lo.min(u - 60.0);
        }
        for u in &xs {
            hi = hi.max(u + 60.0);
        }
        if let Some(wx) = p.wan_x {
            lo = lo.min(wx - tab - 50.0);
            hi = hi.max(wx + 120.0);
        }
        let fr = Rect::new(lo, y + TAB, hi - lo, h);
        let (hx, hy) = (fr.x + 16.0, fr.y + 106.0);
        p.fw_hw = (0..fw.hw.len()).map(|i| Rect::new(hx, hy + f(i) * 64.0, 200.0, HW_H)).collect();
        let sx = fr.x + 246.0;
        p.fw_services =
            (0..fw.services.len()).map(|i| Rect::new(sx + f(i % 3) * (svc_w + 9.0), hy + f(i / 3) * 58.0, svc_w, SVC_H)).collect();
        p.firewall = Some(fr);
        if let (Some(isp), Some(wx), Some(ir)) = (isp, p.wan_x, p.isp) {
            p.cables.push(Cable {
                id: "wan".into(),
                pts: vec![(wx, ir.bottom()), (wx, fr.y)],
                speed: Some("1G".into()),
                vlan: nz(isp.vlan.as_deref()).map(str::to_owned).or_else(|| lab.vlan("wan").map(|_| "wan".to_owned())),
                trunk: false,
                bridge: false,
                src: Some(end("isp", "bottom")),
                dst: Some(end("firewall", "top")),
                tag: Some((wx + 6.0, (ir.bottom() + fr.y) / 2.0 + 4.0, "start".into())),
                gutter: false,
            });
        }
        y = fr.bottom() + if p.fw_uplinks.len() > 1 { 92.0 } else { 60.0 };
    }

    // switch (vertical) and its device rows --------------------------------------------------------------------
    let mut servers_top = left_bottom.max(right_bottom).max(y) + 60.0;
    if let (Some(sw), Some(mut sr)) = (sw0, sw_rect) {
        sr.y = y + TAB;
        p.switches.insert(sw.id.clone(), sr);
        if let Some(fr) = p.firewall {
            for (i, (ux, name)) in p.fw_uplinks.clone().iter().enumerate() {
                let q = sw.ports.iter().find(|q| &q.name == name);
                p.cables.push(Cable {
                    id: format!("uplink-{i}"),
                    pts: vec![(*ux, fr.bottom()), (*ux, sr.y)],
                    speed: q.and_then(|q| q.speed.clone()),
                    vlan: q.and_then(|q| q.untagged.clone()),
                    trunk: q.is_some_and(|q| !q.tagged.is_empty()),
                    bridge: false,
                    src: Some(end("firewall", "bottom")),
                    dst: Some((format!("switch-{}", sw.id), "top".into())),
                    tag: None,
                    gutter: false,
                });
            }
        }
        if p.fw_uplinks.len() > 1 {
            if let Some(fr) = p.firewall {
                let xs: Vec<f64> = p.fw_uplinks.iter().map(|(u, _)| *u).collect();
                let first = sw.ports.iter().find(|q| q.name == p.fw_uplinks[0].1);
                let sp = first.and_then(|q| q.speed.as_deref()).unwrap_or("");
                let lo = xs.iter().copied().fold(f64::INFINITY, f64::min);
                let hi = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let count = if xs.len() == 2 { "dual".to_owned() } else { xs.len().to_string() };
                p.lacp = Some(((lo + hi) / 2.0, (fr.bottom() + sr.y) / 2.0, crate::py::strip(&format!("LACP · {count} {sp}")).to_owned()));
            }
        }
        servers_top = device_rows(&mut p, lab, m, sw, sr, &links, left_bottom, right_bottom)?;
    }
    // servers ----------------------------------------------------------------------------------------------
    let mut ys = servers_top;
    let srv_w = big_w - 2.0 * M - p.gutter;
    for srv in &lab.servers {
        let sp = server(m, srv, Rect::new(M, ys + TAB, srv_w, 0.0));
        ys = sp.rect.bottom() + 60.0;
        p.servers.push(sp);
    }
    server_cables(&mut p);
    bridges(&mut p);
    let mut bottoms = p.rect_bottoms();
    bottoms.push(left_bottom);
    bottoms.push(right_bottom);
    p.h = bottoms.iter().copied().fold(f64::NEG_INFINITY, f64::max) + M;
    Ok(p)
}

/// Entity id to the ports of `sw` cabled to it (devices, servers, other switches), `skip` ids excluded.
fn ports_of<'a>(
    lab: &Lab,
    sw: &'a Switch,
    links: &IndexMap<String, (String, String)>,
    skip: &[&str],
) -> IndexMap<String, Vec<&'a Port>> {
    let ents = entity_ids(lab);
    let mut out: IndexMap<String, Vec<&Port>> = IndexMap::new();
    for q in &sw.ports {
        if let Some(eid) = ents.get(&ref_key(q.to.as_deref().unwrap_or(""))) {
            if !eid.is_empty() && !skip.contains(&eid.as_str()) && *eid != sw.id {
                out.entry(eid.clone()).or_default().push(q);
            }
        }
    }
    for (eid, (sid, pn)) in links {
        if *sid == sw.id && !skip.contains(&eid.as_str()) && out.get(eid).is_none_or(|qs| qs.iter().all(|q| q.name != *pn)) {
            if let Some(q) = sw.ports.iter().find(|q| q.name == *pn) {
                out.entry(eid.clone()).or_default().push(q);
            }
        }
    }
    out
}

fn switch_size(m: &Ctx, sw: &Switch) -> (f64, f64) {
    let info = card_size(m, &Card::from(sw), 0.0).0.max(300.0);
    (info + 20.0 + ports_width(sw) + 40.0, 112.0)
}

/// State shared by the rows: the gutter lanes of every server and how many each has used.
struct Gutter {
    lanes: HashMap<String, Vec<usize>>,
    used: HashMap<String, usize>,
}

#[expect(clippy::too_many_arguments, reason = "mirrors the Python function")]
fn device_rows(
    p: &mut Plan,
    lab: &Lab,
    m: &Ctx,
    sw0: &Switch,
    sw_rect: Rect,
    links: &IndexMap<String, (String, String)>,
    left_bottom: f64,
    right_bottom: f64,
) -> Res<f64> {
    let fw_id = lab.firewall.as_ref().map(|f| f.id.as_str());
    let switches: HashMap<&str, &Switch> = lab.switches.iter().map(|s| (s.id.as_str(), s)).collect();
    let servers: Vec<&str> = lab.servers.iter().map(|s| s.id.as_str()).collect();
    let mut skip: Vec<&str> = fw_id.filter(|i| !i.is_empty()).into_iter().collect();
    let skip1: Vec<&str> = skip.iter().copied().chain([sw0.id.as_str()]).collect();
    let row1 = ports_of(lab, sw0, links, &skip1);
    let children: Vec<&str> = row1.keys().map(String::as_str).filter(|e| switches.contains_key(e)).collect();
    skip.push(sw0.id.as_str());
    skip.extend(children.iter().copied());
    let second: IndexMap<&str, IndexMap<String, Vec<&Port>>> =
        children.iter().map(|c| (*c, ports_of(lab, switches[c], links, &skip))).collect();
    let tables: Vec<&IndexMap<String, Vec<&Port>>> = std::iter::once(&row1).chain(second.values()).collect();
    let n_server_cables: usize =
        tables.iter().flat_map(|t| t.iter()).filter(|(e, _)| servers.contains(&e.as_str())).map(|(_, v)| v.len()).sum();
    let any_second = second.values().any(|t| !t.is_empty());
    let gutter_mode = lab.servers.len() > 1 || any_second;
    p.gutter = if gutter_mode && n_server_cables > 0 { 24.0 + 16.0 * f(n_server_cables) } else { 0.0 };
    // gutter lanes in server order, the first (top) server innermost: its cable turns in before the others pass
    let mut lanes: HashMap<String, Vec<usize>> = HashMap::new();
    let mut k = 0;
    for srv in &lab.servers {
        let n: usize = tables.iter().map(|t| t.get(&srv.id).map_or(0, Vec::len)).sum();
        lanes.insert(srv.id.clone(), (0..n).map(|i| k + i).collect());
        k += n;
    }
    let mut state = Gutter { lanes, used: HashMap::new() };
    let env = Env { lab, m, left_bottom, right_bottom };
    let (bottom1, mut routes) = row(p, &env, sw0, sw_rect, &row1, gutter_mode, &mut state, None, None)?;
    let mut row_bottom = bottom1;
    if any_second {
        let lane_base = bottom1 + 10.0;
        let mut x_from = M;
        let mut order: Vec<&str> = children.clone();
        order.sort_by(|a, b| p.switches[*a].x.partial_cmp(&p.switches[*b].x).unwrap_or(std::cmp::Ordering::Equal));
        for c in order {
            let tbl = &second[c];
            if tbl.is_empty() {
                continue;
            }
            let child_rect = p.switches[c];
            let (b, r) = row(p, &env, switches[c], child_rect, tbl, true, &mut state, Some(lane_base), Some(x_from))?;
            row_bottom = row_bottom.max(b);
            routes.extend(r);
            let mut rights: Vec<f64> = tbl.keys().filter_map(|e| p.devices.get(e)).map(Rect::right).collect();
            rights.push(x_from);
            x_from = rights.iter().copied().fold(f64::NEG_INFINITY, f64::max) + DEV_GAP;
        }
    }
    let servers_top = row_bottom.max(left_bottom).max(right_bottom) + 70.0;
    for c in &mut routes {
        // cables to the server band end at its top for now (`server_cables` finishes them)
        if c.dst.as_ref().is_some_and(|d| d.0.starts_with("server-")) && !c.gutter {
            if let Some(last) = c.pts.last_mut() {
                *last = (last.0, servers_top + TAB);
            }
        }
    }
    p.cables.extend(routes);
    for d in &lab.devices {
        // KVM console lines
        if let (Some(console), Some(r)) = (nz(d.console.as_deref()), p.devices.get(&d.id)) {
            p.lines.push(Line {
                id: format!("console-{}", d.id),
                pts: vec![(r.x + r.w / 2.0, r.bottom()), (r.x + r.w / 2.0, servers_top + TAB)],
                color: end("c", "muted"),
                width: 2.0,
                dash: "5 5".into(),
                label: Some("HDMI + USB console".into()),
                src: (format!("device-{}", d.id), "bottom".into()),
                dst: (format!("server-{console}"), "top".into()),
            });
        }
    }
    Ok(servers_top)
}

struct Env<'a> {
    lab: &'a Lab,
    m: &'a Ctx<'a>,
    left_bottom: f64,
    right_bottom: f64,
}

/// A cable entry: (target, port, port x, entry x, via the gutter).
struct Entry<'a> {
    eid: &'a str,
    q: &'a Port,
    px: f64,
    ex: f64,
    via_gutter: bool,
}

/// One device row under `sw`: devices and switches in port order, cables through lanes. Server cables take a
/// channel slot in the row, or (`gutter`) run right to the gutter. Returns (row bottom, cables).
#[expect(clippy::too_many_arguments, clippy::too_many_lines, reason = "mirrors the Python function")]
fn row(
    p: &mut Plan,
    env: &Env,
    sw: &Switch,
    sw_rect: Rect,
    ports_of: &IndexMap<String, Vec<&Port>>,
    gutter: bool,
    state: &mut Gutter,
    lane_base_in: Option<f64>,
    x_from: Option<f64>,
) -> Res<(f64, Vec<Cable>)> {
    let (lab, m) = (env.lab, env.m);
    let order: HashMap<&str, usize> = sw.ports.iter().enumerate().map(|(i, q)| (q.name.as_str(), i)).collect();
    let devices: HashMap<&str, &Device> = lab.devices.iter().map(|d| (d.id.as_str(), d)).collect();
    let switches: HashMap<&str, &Switch> = lab.switches.iter().map(|s| (s.id.as_str(), s)).collect();
    let servers: Vec<&str> = lab.servers.iter().map(|s| s.id.as_str()).collect();
    let min_order = |e: &str| ports_of[e].iter().map(|q| order[q.name.as_str()]).min().unwrap_or(0);
    let mut targets: Vec<&str> = ports_of
        .keys()
        .map(String::as_str)
        .filter(|e| devices.contains_key(e) || servers.contains(e) || switches.contains_key(e))
        .collect();
    targets.sort_by_key(|e| min_order(e));
    let mut sizes: HashMap<&str, (f64, f64)> = HashMap::new();
    for &eid in &targets {
        let n = ports_of[eid].len();
        if let Some(d) = devices.get(eid) {
            let ss = ssids_for(lab, eid);
            let (w, h) = card_size(m, &Card::from(*d), ssid_height(&ss) + if ss.is_empty() { 0.0 } else { 16.0 });
            let third = if ss.is_empty() { 0.0 } else { 280.0 };
            sizes.insert(eid, (w.max(tab_width(m, &d.name, d.type_.as_deref()) + 34.0 + (f(n) - 1.0) * 54.0 + 40.0).max(third), h));
        } else if let Some(s) = switches.get(eid) {
            sizes.insert(eid, switch_size(m, s));
        } else {
            sizes.insert(eid, if gutter { (-DEV_GAP, 0.0) } else { (0.0, 0.0) }); // a channel slot, or nothing (gutter)
        }
    }
    let slots: Vec<&str> = targets.iter().copied().filter(|e| sizes[e].0 >= 0.0).collect();
    let widths: Vec<f64> = slots.iter().map(|e| sizes[e].0).collect();
    let total = m.sum(&widths) + DEV_GAP * f(slots.len().saturating_sub(1));
    let sb = sw_rect.bottom();
    let big_w = p.w;
    let gut = p.gutter;
    let (lane_base, lo, mut hi) = match lane_base_in {
        None => {
            let mut lb = sb;
            let dy_min = sb + LANE0 + LANE + TAB + 6.0; // the highest the row can sit
            let mut lo_ = M;
            if env.left_bottom >= dy_min - TAB - 30.0 && (p.networks.is_some() || p.legend.is_some()) {
                lo_ = p.networks.iter().chain(p.legend.iter()).map(Rect::right).fold(f64::NEG_INFINITY, f64::max) + COL_GAP;
            }
            let mut rcol = big_w;
            for x in p.cloud_services.iter().map(|r| r.x).chain(p.forwards.iter().map(|r| r.x)).chain(p.flows.iter().map(|r| r.x)) {
                rcol = rcol.min(x);
            }
            let mut hi_ = if env.right_bottom < dy_min - TAB - 30.0 { big_w - M - gut } else { rcol - COL_GAP };
            if total > hi_ - lo_ {
                // not between the side columns: lanes and the row go below them, full width
                lb = sb.max(env.left_bottom).max(env.right_bottom) + 10.0;
                lo_ = M;
                hi_ = big_w - M - gut;
            }
            (lb, lo_, hi_)
        }
        Some(lb) => (lb, M.max(x_from.filter(|x| *x != 0.0).unwrap_or(M)), big_w - M - gut),
    };
    if total > hi - lo {
        hi = lo + total; // the canvas grows on the right
        p.w = p.w.max(hi + M + gut);
    }
    let centre = sw_rect.x + sw_rect.w / 2.0;
    let mut x = lo.max((centre - total / 2.0).min(hi - total));
    let mut xs: HashMap<&str, f64> = HashMap::new();
    for &eid in &slots {
        xs.insert(eid, x);
        x += sizes[eid].0 + DEV_GAP;
    }
    // entries
    let mut cab: Vec<Entry> = Vec::new();
    for &eid in &targets {
        let mut qs: Vec<&Port> = ports_of[eid].clone();
        qs.sort_by_key(|q| order[q.name.as_str()]);
        for (k, q) in qs.into_iter().enumerate() {
            let px = p.port_x[&(sw.id.clone(), q.name.clone())];
            let named = devices.get(eid).map(|d| (&d.name, &d.type_)).or_else(|| switches.get(eid).map(|s| (&s.name, &s.type_)));
            if let Some((name, type_)) = named {
                cab.push(Entry { eid, q, px, ex: xs[eid] + tab_width(m, name, type_.as_deref()) + 34.0 + f(k) * 54.0, via_gutter: false });
            } else if gutter {
                let i = *state.used.get(eid).unwrap_or(&0);
                state.used.insert(eid.to_owned(), i + 1);
                let Some(lane) = state.lanes.get(eid).and_then(|l| l.get(i)).copied() else {
                    return invalid(format!("no gutter lane left for {eid}"));
                };
                let gx = p.w - M - p.gutter + 12.0 + 16.0 * f(lane);
                cab.push(Entry { eid, q, px, ex: gx, via_gutter: true });
            } else {
                cab.push(Entry { eid, q, px, ex: xs[eid] + f(k) * 30.0, via_gutter: false });
            }
        }
    }
    let cmp = |a: f64, b: f64| a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal);
    let mut left: Vec<usize> = (0..cab.len()).filter(|i| cab[*i].ex < cab[*i].px - 0.5).collect();
    left.sort_by(|a, b| cmp(cab[*a].px, cab[*b].px));
    let mut right: Vec<usize> = (0..cab.len()).filter(|i| cab[*i].ex > cab[*i].px + 0.5).collect();
    right.sort_by(|a, b| cmp(-cab[*a].px, -cab[*b].px));
    // lanes: within a direction a later cable (further from its entry) goes deeper; a lane is never shared by two
    // cables whose horizontal spans overlap
    let mut lane: HashMap<(&str, &str), usize> = HashMap::new();
    let mut used: HashMap<usize, Vec<(f64, f64)>> = HashMap::new();
    for group in [&left, &right] {
        let mut prev: Option<usize> = None;
        for &ci in group {
            let c = &cab[ci];
            let (lo_x, hi_x) = (c.px.min(c.ex), c.px.max(c.ex));
            let mut k = prev.map_or(0, |v| v + 1);
            while used.get(&k).is_some_and(|v| v.iter().any(|&(a, b)| a < hi_x + 8.0 && lo_x - 8.0 < b)) {
                k += 1;
            }
            lane.insert((c.eid, c.q.name.as_str()), k);
            used.entry(k).or_default().push((lo_x, hi_x));
            prev = Some(k);
        }
    }
    let nl = lane.values().copied().max().unwrap_or(0) + 1;
    let dy = lane_base + LANE0 + f(nl) * LANE + TAB + 6.0;
    for &eid in &slots {
        if let Some(d) = devices.get(eid) {
            let (w, h) = sizes[eid];
            p.devices.insert(d.id.clone(), Rect::new(xs[eid], dy, w, h));
        } else if let Some(s) = switches.get(eid) {
            let (w, h) = sizes[eid];
            let r = Rect::new(xs[eid], dy, w, h);
            p.switches.insert(s.id.clone(), r);
            let info = card_size(m, &Card::from(*s), 0.0).0.max(300.0);
            for (xx, q) in port_xs(s, r.x + info + 20.0).into_iter().zip(&s.ports) {
                p.port_x.insert((s.id.clone(), q.name.clone()), xx);
            }
        }
    }
    let mut bottoms: Vec<f64> = Vec::new();
    for &e in &slots {
        if let Some(r) = p.devices.get(e) {
            bottoms.push(r.bottom());
        }
    }
    for &e in &slots {
        if switches.contains_key(e) {
            if let Some(r) = p.switches.get(e) {
                bottoms.push(r.bottom());
            }
        }
    }
    bottoms.push(dy);
    let row_bottom = bottoms.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut routes: Vec<Cable> = Vec::new();
    for c in &cab {
        let (px, ex, q) = (c.px, c.ex, c.q);
        let end_y = dy;
        let pts = if (ex - px).abs() < 0.5 {
            vec![(px, sb), (px, end_y)]
        } else {
            let Some(l) = lane.get(&(c.eid, q.name.as_str())) else {
                return invalid(format!("no lane for the cable of port {} to {}", q.name, c.eid));
            };
            let ly = lane_base + LANE0 + f(*l) * LANE;
            vec![(px, sb), (px, ly), (ex, ly), (ex, end_y)]
        };
        let kind = if servers.contains(&c.eid) {
            "server"
        } else if switches.contains_key(c.eid) {
            "switch"
        } else {
            "device"
        };
        routes.push(Cable {
            id: format!("port-{}-{}", sw.id, q.name),
            pts,
            speed: q.speed.clone(),
            vlan: q.untagged.clone(),
            trunk: !q.tagged.is_empty(),
            bridge: false,
            src: Some((format!("switch-{}", sw.id), "bottom".into())),
            dst: Some((format!("{kind}-{}", c.eid), if c.via_gutter { "right" } else { "top" }.into())),
            tag: if nz(q.speed.as_deref()).is_some() && !c.via_gutter { Some((ex + 6.0, end_y - 9.0, "start".into())) } else { None },
            gutter: c.via_gutter,
        });
    }
    Ok((row_bottom, routes))
}

fn server(m: &Ctx, srv: &Server, mut r: Rect) -> ServerPlan {
    let mut sp = ServerPlan { id: srv.id.clone(), rect: r, hw: Vec::new(), guests: Vec::new(), zones: Vec::new() };
    let top = r.y + 92.0;
    let mut x = r.x + 20.0;
    let mut col_h = 0.0_f64;
    if !srv.hw.is_empty() {
        sp.hw = (0..srv.hw.len()).map(|i| Rect::new(x, top + 22.0 + f(i) * (HW_H + 6.0), HW_W, HW_H)).collect();
        col_h = col_h.max(22.0 + f(srv.hw.len()) * (HW_H + 6.0));
        x += HW_W + 20.0;
    }
    if !srv.guests.is_empty() {
        let gw = srv.guests.iter().map(|g| guest_card_min_width(m, g)).fold(480.0, f64::max);
        let mut y = top;
        for g in &srv.guests {
            let h = guest_height(m, gw, g);
            sp.guests.push((Rect::new(x, y, gw, h), g.id.clone()));
            y += h + 14.0;
        }
        col_h = col_h.max(y - 14.0 - top);
        x += gw + 20.0;
    }
    let mut zy = top;
    let zw = r.right() - 20.0 - x;
    for z in &srv.zones {
        sp.zones.push(zone(m, z, x, zy, zw));
        let zh = sp.zones[sp.zones.len() - 1].rect.h;
        zy += zh + 20.0;
    }
    if !srv.zones.is_empty() {
        col_h = col_h.max(zy - 20.0 - top);
    } else if srv.hw.is_empty() && srv.guests.is_empty() {
        col_h = 0.0;
    }
    r.h = 92.0 + col_h + 22.0;
    sp.rect = r;
    sp
}

fn zone(m: &Ctx, z: &Zone, x: f64, zy: f64, zw: f64) -> ZonePlan {
    let guests: Vec<&Guest> = z.groups.iter().flat_map(|gr| gr.guests.iter()).collect();
    let cmin = guests.iter().map(|g| chip_min_width(m, g)).fold(280.0, f64::max);
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "floor division of positive widths; negative counts clamp to 1")]
    let fit = floordiv(zw - 32.0 + 14.0, cmin + 14.0).max(1.0) as usize;
    let ncol = match fit.min(z.groups.len()) {
        0 => 1,
        n => n,
    };
    let cw = (zw - 32.0 - 14.0 * (f(ncol) - 1.0)) / f(ncol);
    let heights: Vec<f64> = z.groups.iter().map(|g| group_height(m, g)).collect();
    let starts = if z.groups.is_empty() { vec![0] } else { balanced(&heights, ncol) };
    let n = z.groups.len();
    let ranges: Vec<(usize, usize)> = starts
        .iter()
        .enumerate()
        .map(|(i, s)| (*s, starts.get(i + 1).copied().unwrap_or(n).max(*s)))
        .collect();
    let runs: Vec<&[Group]> = ranges.iter().map(|&(s, e)| z.groups.get(s..e).unwrap_or(&[])).collect();
    let cols: Vec<(f64, f64, Vec<String>)> =
        runs.iter().enumerate().map(|(j, run)| (x + 16.0 + f(j) * (cw + 14.0), cw, run.iter().map(|g| g.name.clone()).collect())).collect();
    let tallest = runs
        .iter()
        .map(|run| m.sum(&run.iter().map(|g| group_height(m, g)).collect::<Vec<_>>()))
        .fold(0.0, f64::max);
    let zh = 56.0 + tallest + 4.0;
    ZonePlan { rect: Rect::new(x, zy, zw, zh), vlan: z.vlan.clone(), columns: cols, runs: ranges }
}

/// Unavoidable crossings, on the final routes: the faster (then later) cable bridges over the other; bridges are
/// drawn last.
fn bridges(p: &mut Plan) {
    let rank = |s: &Option<String>| match nz(s.as_deref()).unwrap_or("1G") {
        "100M" => 0,
        "2.5G" => 2,
        "10G" => 3,
        _ => 1,
    };
    for i in 0..p.cables.len() {
        for j in (i + 1)..p.cables.len() {
            let (a, b) = (&p.cables[i], &p.cables[j]);
            if !(a.bridge || b.bridge) && cables_cross(&a.pts, &b.pts) {
                let top = if (rank(&b.speed), j) > (rank(&a.speed), i) { j } else { i };
                p.cables[top].bridge = true;
            }
        }
    }
    p.cables.sort_by_key(|c| c.bridge);
}

/// Finish the cables to servers: a channel ends on the top of its server card, a gutter cable runs down the gutter
/// and enters its server from the right.
fn server_cables(p: &mut Plan) {
    let srv: HashMap<&str, Rect> = p.servers.iter().map(|s| (s.id.as_str(), s.rect)).collect();
    let mut k = 0.0;
    for c in &mut p.cables {
        let Some(id) = c.dst.as_ref().and_then(|d| d.0.strip_prefix("server-")) else { continue };
        let Some(r) = srv.get(id) else { continue };
        let Some(&(x, _)) = c.pts.last() else { continue };
        if c.gutter {
            let y = r.y + 40.0 + 14.0 * k;
            k += 1.0;
            if let Some(last) = c.pts.last_mut() {
                *last = (x, y);
            }
            c.pts.push((r.right(), y));
            if nz(c.speed.as_deref()).is_some() {
                c.tag = if x - r.right() > 40.0 { Some((r.right() + 6.0, y - 6.0, "start".into())) } else { None };
            }
        } else {
            if let Some(last) = c.pts.last_mut() {
                *last = (x, r.y);
            }
            if let Some(t) = c.tag.as_mut() {
                t.1 = r.y - 9.0;
            }
        }
    }
}

// --------------------------------------------------------------------------------------------------- JSON
fn pts_json(ps: &[Pt]) -> Value {
    Value::Array(ps.iter().map(|(a, b)| json!([a, b])).collect())
}

fn end_json(e: &End) -> Value {
    json!([e.0, e.1])
}

fn opt_rect(r: Option<Rect>) -> Value {
    r.map_or(Value::Null, |r| r.json())
}

/// `plan` as plain data, the shape of `place.plan_json` (rectangles are `[x, y, w, h]`).
#[must_use]
pub fn plan_json(p: &Plan) -> Value {
    let rects = |rs: &[Rect]| Value::Array(rs.iter().map(Rect::json).collect());
    let named = |m: &IndexMap<String, Rect>| Value::Object(m.iter().map(|(k, v)| (k.clone(), v.json())).collect());
    let servers: Vec<Value> = p
        .servers
        .iter()
        .map(|s| {
            json!({
                "id": s.id, "rect": s.rect.json(), "hw": rects(&s.hw),
                "guests": s.guests.iter().map(|(r, id)| json!([r.json(), id])).collect::<Vec<_>>(),
                "zones": s.zones.iter().map(|z| json!({
                    "rect": z.rect.json(), "vlan": z.vlan,
                    "columns": z.columns.iter().map(|(x, w, gs)| json!([x, w, gs])).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let cables: Vec<Value> = p
        .cables
        .iter()
        .map(|c| {
            json!({
                "id": c.id, "pts": pts_json(&c.pts), "speed": c.speed, "vlan": c.vlan, "trunk": c.trunk,
                "bridge": c.bridge, "src": c.src.as_ref().map(end_json), "dst": c.dst.as_ref().map(end_json),
                "tag": c.tag.as_ref().map(|(x, y, a)| json!([x, y, a])), "gutter": c.gutter,
            })
        })
        .collect();
    let lines: Vec<Value> = p
        .lines
        .iter()
        .map(|l| {
            let mut o = json!({
                "id": l.id, "pts": pts_json(&l.pts), "color": end_json(&l.color), "width": l.width, "dash": l.dash,
                "src": end_json(&l.src), "dst": end_json(&l.dst),
            });
            if let (Some(label), Some(map)) = (&l.label, o.as_object_mut()) {
                map.insert("label".into(), json!(label));
            }
            o
        })
        .collect();
    json!({
        "W": p.w, "H": p.h, "cx": p.cx, "networks": opt_rect(p.networks), "legend": opt_rect(p.legend),
        "cloud_top": p.cloud_top, "cloud_bottom": p.cloud_bottom, "remote": opt_rect(p.remote),
        "cloud_services": rects(&p.cloud_services), "forwards": opt_rect(p.forwards), "flows": rects(&p.flows),
        "isp": opt_rect(p.isp), "isp_ports": p.isp_ports.iter().map(|(x, n)| json!([x, n])).collect::<Vec<_>>(),
        "wan_x": p.wan_x, "firewall": opt_rect(p.firewall), "fw_hw": rects(&p.fw_hw),
        "fw_services": rects(&p.fw_services),
        "fw_uplinks": p.fw_uplinks.iter().map(|(x, n)| json!([x, n])).collect::<Vec<_>>(),
        "switches": named(&p.switches),
        "port_x": p.port_x.iter().map(|((s, q), x)| json!([s, q, x])).collect::<Vec<_>>(),
        "devices": named(&p.devices), "servers": servers, "cables": cables, "lines": lines,
        "lacp": p.lacp.as_ref().map(|(x, y, l)| json!([x, y, l])), "gutter": p.gutter,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // expected values come from running `place._balanced` and `place.cables_cross` in Python
    #[test]
    fn balanced_splits_like_python() {
        assert_eq!(balanced(&[100.0], 1), [0]);
        assert_eq!(balanced(&[10.0, 20.0, 30.0, 40.0], 2), [0, 3]);
        assert_eq!(balanced(&[10.0, 20.0, 30.0, 40.0], 3), [0, 2, 3]);
        assert_eq!(balanced(&[5.0; 6], 4), [0, 2, 4]);
        assert_eq!(balanced(&[100.0, 1.0, 1.0, 1.0, 100.0], 3), [0, 1, 4]);
        assert_eq!(balanced(&[30.0, 30.0, 30.0], 5), [0, 1, 2]);
        assert_eq!(balanced(&[1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5], 3), [0, 4, 6]);
    }

    #[test]
    fn crossings_are_proper() {
        assert!(cables_cross(&[(0.0, 5.0), (10.0, 5.0)], &[(5.0, 0.0), (5.0, 10.0)]));
        assert!(!cables_cross(&[(0.0, 5.0), (5.0, 5.0)], &[(5.0, 0.0), (5.0, 10.0)])); // a shared end point
        assert!(!cables_cross(&[(0.0, 0.0), (0.0, 10.0)], &[(0.0, 5.0), (10.0, 5.0)]));
    }

    #[test]
    fn bridges_go_to_the_faster_then_later_cable() {
        let cable = |id: &str, speed: &str, pts: Vec<Pt>| Cable {
            id: id.into(), pts, speed: Some(speed.into()), vlan: None, trunk: false, bridge: false, src: None, dst: None, tag: None, gutter: false,
        };
        let mut p = Plan {
            cables: vec![
                cable("a", "10G", vec![(0.0, 5.0), (10.0, 5.0)]),
                cable("b", "1G", vec![(5.0, 0.0), (5.0, 10.0)]),
                cable("c", "1G", vec![(20.0, 0.0), (20.0, 10.0)]),
            ],
            ..Plan::default()
        };
        bridges(&mut p);
        assert_eq!(p.cables.iter().map(|c| (c.id.as_str(), c.bridge)).collect::<Vec<_>>(), [("b", false), ("c", false), ("a", true)]);
    }
}
