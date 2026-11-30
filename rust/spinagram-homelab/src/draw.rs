//! The drawing half of `spinagram/homelab/blocks.py`: each block records its elements on the canvas.

#![expect(clippy::many_single_char_names, reason = "geometry names (x, y, w, h, r, s) follow the Python blocks, so the two read side by side")]
#![expect(clippy::too_many_arguments, reason = "the block functions take what the Python ones take: position, size, colours, options")]

use regex::Regex;
use serde_json::json;
use std::sync::LazyLock;

use crate::blocks::{
    chip_height, disk_w, forwards_height, group_layout, guest_height, id_lines, legend_height, legend_rows, nz,
    pool_height, pool_rows, tab_width, vlan_table_height, Card, APP_ROW, CHIP_H, CLOUD_H, CLOUD_W, CS_H, FWD_ROW, HW_H,
    LEGEND_ROW, REMOTE_H, SVC_H, TAB, VLAN_ROW,
};
use crate::canvas::{tab_h, Cv};
use crate::inventory::{App, DiskGroup, Guest, Hw, Item, Pool, Port, Ssid, Switch, Zone};
use crate::py::strip;
use spinagram_core::route::round2;

/// Height of a jack.
pub const JACK_H: f64 = 36.0;

#[expect(clippy::ref_option, reason = "called with the model's `Option<String>` fields")]
fn tr(s: &Option<String>) -> Option<&str> {
    nz(s.as_deref())
}

// ------------------------------------------------------------------------------------------------ folder cards
/// `blocks.addr`: `IP · hostname`. Returns the width.
pub fn addr(cv: &mut Cv, id: &str, x: f64, y: f64, ip: Option<&str>, host: Option<&str>, internal: Option<&str>, url: Option<&str>, colour: &str, size: f64, inside: Option<&str>) -> f64 {
    let st = cv.st;
    let mut w = if nz(ip).is_some() { cv.text(&format!("{id}-ip"), x, y, ip, size, colour, 500, true, "start", 0.0, None, inside, "") } else { 0.0 };
    let dim = st.tint(colour, 0.85, Some(st.c("panel")));
    if let Some((name, link, href)) = st.hostname(host, internal, url) {
        if nz(ip).is_some() {
            // the dot sits 0.6 characters after the IP, the name 1.6 characters after the dot
            let cw = st.w(Some("0"), size, 400, true);
            cv.text(&format!("{id}-dot"), x + w + 0.6 * cw, y, Some("·"), size, st.c("muted"), 400, true, "start", 0.0, None, inside, "");
            w += 2.2 * cw;
        }
        let col = if link { st.c("link") } else { &dim };
        w += cv.text(&format!("{id}-host"), x + w, y, Some(&name), size, col, 400, true, "start", 0.0, href.as_deref(), inside, "");
    }
    w
}

/// `blocks.folder_card`: a physical device. Returns the card's id.
pub fn folder_card(cv: &mut Cv, key: &str, x: f64, y: f64, w: f64, h: f64, e: &Card, colour: &str, fill: Option<&str>, stroke: Option<&str>, sw: f64) -> String {
    let st = cv.st;
    let tw = tab_width(st.ctx, e.name, e.type_);
    let fill = fill.unwrap_or_else(|| st.c("panel")).to_owned();
    let stroke = match stroke {
        Some(s) if !s.is_empty() => s.to_owned(),
        _ => st.tint(colour, 0.67, Some(st.c("bg"))),
    };
    let cid = cv.shape("folder", &format!("card-{key}"), x, y - TAB, w, h + TAB, &fill, Some(&stroke), sw, "hl-card", vec![("tab_w", json!(round2(tw))), ("tab_h", tab_h())]);
    let mut tx = x + 16.0;
    tx += cv.text(&format!("card-{key}-name"), tx, y - 10.0, Some(e.name), 20.0, st.c("text"), 700, false, "start", 0.0, None, Some(&cid), "");
    if let Some(t) = nz(e.type_) {
        let dot = st.tint(st.c("text"), 0.6, Some(st.c("panel")));
        let wd = cv.text(&format!("card-{key}-dot"), tx + 7.0, y - 10.0, Some("·"), 20.0, &dot, 700, false, "start", 0.0, None, Some(&cid), "");
        tx += 7.0 + wd;
        cv.text(&format!("card-{key}-type"), tx + 7.0, y - 10.0, Some(t), 14.0, st.c("text"), 500, false, "start", 0.0, None, Some(&cid), "");
    }
    let mut ix = x + 14.0;
    for (i, ic) in e.icons.iter().enumerate() {
        cv.icon(&format!("card-{key}-icon{i}"), Some(ic), ix, y + 15.0, 54.0, "");
        ix += 58.0;
    }
    let lx = if e.icons.is_empty() { x + 18.0 } else { ix + 8.0 };
    let dy = if nz(e.os).is_some() { 0.0 } else { 8.0 };
    let model = nz(e.model);
    cv.text(&format!("card-{key}-model"), lx, y + 28.0 + dy, Some(model.unwrap_or("custom build")), 14.0, if model.is_some() { st.c("text") } else { st.c("muted") }, 500, false, "start", 0.0, None, Some(&cid), "");
    addr(cv, &format!("card-{key}-addr"), lx, y + 48.0 + dy, e.ip, None, e.internal, None, colour, 12.0, Some(&cid));
    if let Some(os) = nz(e.os) {
        cv.label(&format!("card-{key}-os"), lx, y + 66.0, Some(os), 12.0, st.c("muted"), 400, Some(&cid));
    }
    if let Some(cf) = nz(e.config) {
        cv.label(&format!("card-{key}-config"), lx, y + 84.0, Some(cf), 12.0, st.c("faint"), 400, Some(&cid));
    }
    cid
}

// ------------------------------------------------------------------------------------------------ ports
/// `blocks.jack`.
pub fn jack(cv: &mut Cv, id: &str, x: f64, y: f64, w: f64, fill: &str, stroke: &str, sfp: bool) -> String {
    cv.shape(if sfp { "sfp" } else { "jack" }, id, x, y, w, JACK_H, fill, Some(stroke), 1.4, "hl-jack", vec![])
}

/// `blocks.ticks`: VLAN bars for a port (tall = untagged, short = tagged); `up` grows them upwards from `y`.
pub fn ticks(cv: &mut Cv, id: &str, cx: f64, y: f64, untagged: Option<&str>, tagged: &[String], up: bool) {
    let st = cv.st;
    let mut keys: Vec<&str> = Vec::new();
    if let Some(u) = nz(untagged) {
        keys.push(u);
    }
    keys.extend(tagged.iter().map(String::as_str));
    #[expect(clippy::cast_precision_loss, reason = "tiny counts")]
    let x0 = cx - keys.len() as f64 * 7.0 / 2.0;
    for (j, k) in keys.iter().enumerate() {
        let hh = if Some(*k) == untagged { 8.0 } else { 5.0 };
        #[expect(clippy::cast_precision_loss, reason = "tiny counts")]
        let xj = x0 + j as f64 * 7.0;
        let col = st.vc(Some(k));
        cv.rect(&format!("{id}-tick{j}"), xj, if up { y - hh } else { y }, 5.0, hh, Some(&col), None, 0.0, 1.0, None, "hl-tick");
    }
}

static ETH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\A(?:ether|eth|port|ge-?|lan)?(\d+)\z").expect("constant pattern"));
static TRAIL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d+)\z").expect("constant pattern"));

/// `blocks.port_label`.
#[must_use]
pub fn port_label(p: &Port) -> String {
    let n = &p.name;
    if p.is_sfp() {
        return TRAIL.captures(n).map_or_else(|| n.clone(), |m| format!("SFP+{}", &m[1]));
    }
    ETH.captures(n).map_or_else(|| n.clone(), |m| m[1].to_owned())
}

/// `blocks.port_row`: jacks of a switch at `y` (number above, VLAN ticks below, the peer's name at `bottom`).
pub fn port_row(cv: &mut Cv, sw: &Switch, xs: &[f64], y: f64, bottom: f64, card: &str) {
    let st = cv.st;
    for (p, &cx) in sw.ports.iter().zip(xs) {
        let w = if p.is_sfp() { 60.0 } else { 48.0 };
        let unt = tr(&p.untagged);
        let (fill, stroke);
        if p.unused() {
            fill = st.c("jack-free").to_owned();
            stroke = if unt.is_some() && p.tagged.is_empty() { st.vc(unt) } else { st.trunk_cable.clone() };
        } else if unt.is_none() && p.tagged.is_empty() {
            fill = st.tint(st.c("unknown"), 0.27, None);
            stroke = st.c("unknown").to_owned();
        } else if unt.is_some() && p.tagged.is_empty() {
            fill = st.tint(&st.vc(unt), 0.33, None);
            stroke = st.vc(unt);
        } else {
            fill = st.c("jack").to_owned();
            stroke = st.trunk_cable.clone();
        }
        let key = format!("{}-{}", sw.id, p.name);
        jack(cv, &format!("port-{key}"), cx - w / 2.0, y, w, &fill, &stroke, p.is_sfp());
        cv.text(&format!("port-{key}-num"), cx, y - 7.0, Some(&port_label(p)), 11.0, st.c("muted"), 500, true, "middle", 0.0, None, Some(card), "");
        ticks(cv, &format!("port-{key}"), cx, y + 41.0, unt, &p.tagged, false);
        let label = tr(&p.short).map(str::to_owned).or_else(|| st.peer_name(p.to.as_deref()).filter(|s| !s.is_empty())).unwrap_or_default();
        let col = if p.unused() { st.c("faint") } else { st.c("muted") };
        cv.text(&format!("port-{key}-to"), cx, bottom - 9.0, Some(&label), 10.5, col, 500, false, "middle", 0.0, None, Some(card), "");
    }
}

// ------------------------------------------------------------------------------------------------ tiles
fn fit(cv: &Cv, s: &str, size: f64, avail: f64, weight: u16) -> f64 {
    let w = cv.st.w(Some(s), size, weight, false);
    if w > 0.0 {
        round2(size.min(size * avail / w))
    } else {
        size
    }
}

/// `blocks.hw_tile`: hardware part.
pub fn hw_tile(cv: &mut Cv, key: &str, x: f64, y: f64, w: f64, hw: &Hw) {
    let st = cv.st;
    let tid = cv.rect(&format!("hw-{key}"), x, y, w, HW_H, Some(st.c("hw-bg")), Some(st.c("hw-border")), 1.2, 11.0, None, "hl-hw");
    cv.rect(&format!("hw-{key}-bar"), x + 1.0, y + 12.0, 4.0, HW_H - 24.0, Some(st.c("hw")), None, 0.0, 2.0, None, "hl-hw-bar");
    cv.icon(&format!("hw-{key}-icon"), hw.icon.as_deref(), x + 12.0, y + 15.0, 28.0, "");
    cv.text(&format!("hw-{key}-label"), x + 50.0, y + 17.0, Some(&hw.label.to_uppercase()), 10.0, st.c("hw"), 700, false, "start", 0.13, None, Some(&tid), "");
    let vs = fit(cv, &hw.value, 15.5, w - 62.0, 700);
    cv.label(&format!("hw-{key}-value"), x + 50.0, y + 35.0, Some(&hw.value), vs, st.c("text"), 700, Some(&tid));
    if let Some(sub) = tr(&hw.sub) {
        let ss = fit(cv, sub, 10.5, w - 60.0, 400);
        cv.label(&format!("hw-{key}-sub"), x + 50.0, y + 50.0, Some(sub), ss, st.c("muted"), 400, Some(&tid));
    }
}

/// `blocks.service_tile`.
pub fn service_tile(cv: &mut Cv, key: &str, x: f64, y: f64, w: f64, s: &Item) {
    let st = cv.st;
    let tid = cv.rect(&format!("svc-{key}"), x, y, w, SVC_H, Some(st.c("chip")), Some(st.c("border")), 1.0, 9.0, None, "hl-service");
    cv.icon(&format!("svc-{key}-icon"), s.icon.as_deref(), x + 9.0, y + 12.0, 26.0, "");
    cv.label(&format!("svc-{key}-name"), x + 44.0, y + 22.0, Some(&s.name), 14.0, st.c("text"), 700, Some(&tid));
    if let Some(n) = tr(&s.note) {
        cv.label(&format!("svc-{key}-note"), x + 44.0, y + 39.0, Some(n), 11.5, st.c("muted"), 400, Some(&tid));
    }
}

/// `blocks.section_label`: small spaced capitals in the hardware colour.
pub fn section_label(cv: &mut Cv, id: &str, x: f64, y: f64, s: &str, inside: Option<&str>) {
    let st = cv.st;
    cv.text(id, x, y, Some(&s.to_uppercase()), 11.5, st.c("hw"), 700, false, "start", 0.12, None, inside, "");
}

// ------------------------------------------------------------------------------------------------ guests (chips)
fn docker_badge(cv: &mut Cv, id: &str, cx: f64, cy: f64) {
    let st = cv.st;
    cv.rect(&format!("{id}-docker"), cx - 12.0, cy - 12.0, 24.0, 24.0, Some(st.c("panel")), Some(st.c("docker")), 1.2, 12.0, None, "hl-docker");
    cv.icon(&format!("{id}-docker-icon"), Some("docker"), cx - 8.5, cy - 8.5, 17.0, "");
}

/// `blocks.chip`: a guest in a zone. Returns the height.
pub fn chip(cv: &mut Cv, key: &str, x: f64, y: f64, w: f64, g: &Guest, zone_vlan: Option<&str>) -> f64 {
    let st = cv.st;
    let h = chip_height(g);
    let cid = cv.rect(&format!("chip-{key}"), x, y, w, h, Some(st.c("chip")), Some(st.c("border")), 1.0, 9.0, None, "hl-chip");
    if g.apps.is_empty() {
        let icons = &g.icons;
        let nx = if icons.len() == 4 {
            // 2 x 2 grid
            for (k, ic) in icons.iter().enumerate() {
                #[expect(clippy::cast_precision_loss, reason = "tiny counts")]
                let (kx, ky) = ((k % 2) as f64, (k / 2) as f64);
                cv.icon(&format!("chip-{key}-icon{k}"), Some(ic), x + 12.0 + kx * 23.0, y + 13.0 + ky * 21.0, 19.0, "");
            }
            x + 12.0 + 46.0 + 10.0
        } else {
            let isz = if icons.len() == 1 { 32.0 } else { 26.0 };
            let mut ix = x + 10.0;
            for (k, ic) in icons.iter().enumerate() {
                cv.icon(&format!("chip-{key}-icon{k}"), Some(ic), ix, y + (CHIP_H - isz) / 2.0, isz, "");
                ix += isz + 4.0;
            }
            ix + 6.0
        };
        cv.label(&format!("chip-{key}-name"), nx, y + 21.0, Some(&g.name), 14.5, st.c("text"), 700, Some(&cid));
        if let Some(n) = tr(&g.note) {
            cv.label(&format!("chip-{key}-note"), nx, y + 37.0, Some(n), 11.5, st.c("muted"), 400, Some(&cid));
        }
        if let Some((name, link, href)) = st.hostname(g.host.as_deref(), g.internal.as_deref(), g.url.as_deref()) {
            let col = if link { st.c("link") } else { st.c("muted") };
            let hw = cv.text(&format!("chip-{key}-host"), nx, y + 54.0, Some(&name), 11.5, col, 500, true, "start", 0.0, href.as_deref(), Some(&cid), "");
            if g.exposure == "local" {
                cv.pill(&format!("chip-{key}-lan"), nx + hw + 8.0, y + 44.0, "LAN", st.c("muted"), 9.5, true, 14.0, 4.0, "start", 500, Some(&cid));
            }
        }
    } else {
        cv.label(&format!("chip-{key}-name"), x + 14.0, y + 22.0, Some(&g.name), 14.5, st.c("text"), 700, Some(&cid));
        if let Some(n) = tr(&g.note) {
            cv.label(&format!("chip-{key}-note"), x + 14.0, y + 38.0, Some(n), 11.5, st.c("muted"), 400, Some(&cid));
        }
        let name_w = g.apps.iter().map(|a| st.w(Some(&a.name), 12.5, 700, false)).fold(0.0, f64::max);
        let hx = x + 38.0 + 90.0_f64.max(name_w) + 12.0;
        for (k, a) in g.apps.iter().enumerate() {
            #[expect(clippy::cast_precision_loss, reason = "tiny counts")]
            let ry = y + 50.0 + k as f64 * APP_ROW;
            app_row(cv, key, k, a, x, ry, hx, &cid);
        }
    }
    // the id column
    let (first, second) = id_lines(g);
    cv.text(&format!("chip-{key}-id"), x + w - 12.0, y + 21.0, Some(&first), 12.0, st.c("faint"), 500, true, "end", 0.0, None, Some(&cid), "");
    if let Some(sec) = second.as_deref().filter(|s| !s.is_empty()) {
        cv.text(&format!("chip-{key}-ip"), x + w - 12.0, y + 37.0, Some(sec), 11.0, st.c("faint"), 500, true, "end", 0.0, None, Some(&cid), "");
    }
    if let Some(v) = tr(&g.vlan) {
        if Some(v) != zone_vlan {
            let col = st.vc(Some(v));
            cv.rect(&format!("chip-{key}-vlan"), x, y + 8.0, 4.0, h - 16.0, Some(&col), None, 0.0, 2.0, None, "hl-vlan-bar");
        }
    }
    if g.docker && !g.apps.is_empty() {
        docker_badge(cv, &format!("chip-{key}"), x + 2.0, y + 2.0);
    }
    h
}
fn app_row(cv: &mut Cv, key: &str, k: usize, a: &App, x: f64, ry: f64, hx: f64, cid: &str) {
    let st = cv.st;
    cv.icon(&format!("chip-{key}-app{k}-icon"), a.icon.as_deref(), x + 14.0, ry, 17.0, "");
    cv.label(&format!("chip-{key}-app{k}-name"), x + 38.0, ry + 13.0, Some(&a.name), 12.5, st.c("text"), 700, Some(cid));
    if let Some(h) = tr(&a.host) {
        let name = st.fqdn(h);
        let href = tr(&a.url).map_or_else(|| format!("https://{name}"), str::to_owned);
        cv.text(&format!("chip-{key}-app{k}-host"), hx, ry + 13.0, Some(&name), 11.0, st.c("link"), 500, true, "start", 0.0, Some(&href), Some(cid), "");
    } else if let Some(n) = tr(&a.note) {
        cv.label(&format!("chip-{key}-app{k}-note"), hx, ry + 13.0, Some(n), 11.5, st.c("muted"), 400, Some(cid));
    }
}

// ------------------------------------------------------------------------------------------------ guest cards, pools
fn disk(cv: &mut Cv, id: &str, kind: &str, x: f64, y: f64) -> f64 {
    let st = cv.st;
    let w = disk_w(kind);
    let (oy, h) = match kind {
        "hdd" => (0.0, 40.0),
        "ssd" => (6.0, 28.0),
        _ => (10.0, 20.0),
    };
    let variant = if matches!(kind, "hdd" | "ssd" | "nvme") { kind } else { "nvme" };
    cv.shape("disk", id, x, y + oy, w, h, st.c("disk"), Some(st.c("disk-edge")), 1.2, "hl-disk", vec![("variant", json!(variant))]);
    w
}

fn group_lines<'g>(st: &crate::canvas::St, grp: &'g DiskGroup) -> Vec<(&'g str, f64, String, u16)> {
    [&grp.label, &grp.sub, &grp.sub2]
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            tr(t).map(|t| (t, if i == 0 { 12.5 } else { 11.5 }, if i == 0 { st.c("text").to_owned() } else { st.c("muted").to_owned() }, if i == 0 { 500 } else { 400 }))
        })
        .collect()
}

/// `blocks.pool`: a storage pool. Returns the height.
pub fn pool(cv: &mut Cv, key: &str, x: f64, y: f64, w: f64, p: &Pool) -> f64 {
    let st = cv.st;
    let h = pool_height(st.ctx, w, p);
    let pid = cv.rect(&format!("pool-{key}"), x, y, w, h, Some(st.c("chip")), Some(st.c("border")), 1.0, 10.0, None, "hl-pool");
    let nw = cv.label(&format!("pool-{key}-name"), x + 14.0, y + 24.0, Some(&p.name), 15.5, st.c("text"), 700, Some(&pid));
    if let Some(l) = tr(&p.layout) {
        cv.label(&format!("pool-{key}-layout"), x + 14.0 + nw + 12.0, y + 24.0, Some(l), 12.5, st.c("muted"), 400, Some(&pid));
    }
    if let Some(u) = tr(&p.used) {
        cv.text(&format!("pool-{key}-used"), x + w - 14.0, y + 24.0, Some(u), 12.0, st.c("muted"), 400, false, "end", 0.0, None, Some(&pid), "");
    }
    let bw = w - 28.0;
    cv.rect(&format!("pool-{key}-track"), x + 14.0, y + 34.0, bw, 8.0, Some(st.c("border")), None, 0.0, 4.0, None, "hl-pool-track");
    let bar = if p.pct >= p.warn { st.c("warn").to_owned() } else { st.vc(st.lab().vlans.first().map(|v| v.key.as_str())) };
    cv.rect(&format!("pool-{key}-bar"), x + 14.0, y + 34.0, (bw * p.pct.min(100.0) / 100.0).max(8.0), 8.0, Some(&bar), None, 0.0, 4.0, None, "hl-pool-bar");
    let mut ry = y + 54.0;
    for (r, row) in pool_rows(st.ctx, p, w).iter().enumerate() {
        let mut rh = 0.0_f64;
        for (j, (grp, gx)) in row.iter().enumerate() {
            let gk = format!("{key}-g{r}-{j}");
            let mut dx = x + 14.0 + gx;
            for n in 0..grp.count {
                dx += disk(cv, &format!("pool-{gk}-disk{n}"), &grp.kind, dx, ry) + 7.0;
            }
            let (span, _, gh) = group_layout(st.ctx, grp);
            rh = rh.max(gh);
            let (tx, ty);
            if grp.kind == "nvme" {
                tx = x + 14.0 + gx + span + 8.0;
                ty = ry + 14.0;
            } else {
                let x0 = x + 14.0 + gx;
                cv.rect(&format!("pool-{gk}-bracket"), x0, ry + 48.0, span, 1.2, Some(st.c("disk-edge")), None, 0.0, 0.0, None, "hl-bracket");
                tx = x0;
                ty = ry + 66.0;
            }
            for (i, (t, size, col, wt)) in group_lines(st, grp).iter().enumerate() {
                #[expect(clippy::cast_precision_loss, reason = "tiny counts")]
                let yi = ty + i as f64 * 15.5;
                cv.label(&format!("pool-{gk}-t{i}"), tx, yi, Some(t), *size, col, *wt, Some(&pid));
            }
        }
        ry += rh + 12.0;
    }
    h
}

/// `blocks.guest_card`: a VM/CT outside the zones. Returns the height.
pub fn guest_card(cv: &mut Cv, key: &str, x: f64, y: f64, w: f64, g: &Guest) -> f64 {
    let st = cv.st;
    let h = guest_height(st.ctx, w, g);
    let vlan = tr(&g.vlan);
    let col = if vlan.is_some() { st.vc(vlan) } else { st.c("trunk-border").to_owned() };
    let edge = st.tint(&col, 0.6, Some(st.c("panel")));
    let cid = cv.rect(&format!("guest-{key}"), x, y, w, h, Some(st.c("panel")), Some(&edge), 1.5, 12.0, None, "hl-guest");
    cv.icon(&format!("guest-{key}-icon"), g.icons.first().map(String::as_str), x + 16.0, y + 14.0, 34.0, "");
    if let Some(b) = tr(&g.badge) {
        cv.rect(&format!("guest-{key}-badge-bg"), x + 34.0, y + 33.0, 22.0, 22.0, Some(st.c("panel")), None, 0.0, 11.0, None, "");
        cv.icon(&format!("guest-{key}-badge"), Some(b), x + 35.0, y + 34.0, 20.0, "");
    }
    cv.label(&format!("guest-{key}-name"), x + 60.0, y + 32.0, Some(&g.name), 17.0, st.c("text"), 700, Some(&cid));
    if let Some(v) = vlan {
        cv.pill(&format!("guest-{key}-vlan"), x + w - 14.0, y + 16.0, &st.vlan_tag(v), &col, 10.5, true, 19.0, 6.0, "end", 500, Some(&cid));
    }
    addr(cv, &format!("guest-{key}-addr"), x + 60.0, y + 51.0, g.ip.as_deref(), g.host.as_deref(), g.internal.as_deref(), g.url.as_deref(), &col, 12.0, Some(&cid));
    if let Some(n) = tr(&g.note) {
        cv.label(&format!("guest-{key}-note"), x + 60.0, y + 69.0, Some(n), 12.5, st.c("muted"), 400, Some(&cid));
    }
    let mut yy = y + 84.0;
    for (i, p) in g.pools.iter().enumerate() {
        yy += pool(cv, &format!("{key}-{i}"), x + 14.0, yy, w - 28.0, p) + 8.0;
    }
    if !g.addons.is_empty() || tr(&g.addons_text).is_some() {
        let mut ax = x + 18.0;
        for (i, ic) in g.addons.iter().enumerate() {
            cv.icon(&format!("guest-{key}-addon{i}"), Some(ic), ax, yy - 4.0, 26.0, "");
            ax += 34.0;
        }
        if let Some(t) = tr(&g.addons_text) {
            cv.label(&format!("guest-{key}-addons"), ax + 8.0, yy + 14.0, Some(t), 12.0, st.c("muted"), 400, Some(&cid));
        }
        yy += 36.0;
    }
    if let Some(f) = tr(&g.footer) {
        cv.label(&format!("guest-{key}-footer"), x + 18.0, yy + 8.0, Some(f), 12.0, st.c("muted"), 400, Some(&cid));
    }
    h
}

// ------------------------------------------------------------------------------------------------ panels
/// `blocks.panel`: a side panel (Networks, Legend, Open to the internet, flows).
pub fn panel(cv: &mut Cv, key: &str, x: f64, y: f64, w: f64, h: f64, title: Option<&str>, sub: Option<&str>) -> String {
    let st = cv.st;
    let pid = cv.rect(&format!("panel-{key}"), x, y, w, h, Some(st.c("panel")), Some(st.c("border")), 1.4, 14.0, None, "hl-panel");
    if let Some(t) = nz(title) {
        cv.label(&format!("panel-{key}-title"), x + 20.0, y + 36.0, Some(t), 19.0, st.c("text"), 700, Some(&pid));
    }
    if let Some(s) = nz(sub) {
        cv.label(&format!("panel-{key}-sub"), x + 20.0, y + 56.0, Some(s), 12.5, st.c("muted"), 400, Some(&pid));
    }
    pid
}

/// `blocks.header`.
pub fn header(cv: &mut Cv, x: f64, right: f64, title: &str, watermark: Option<&str>, date: Option<&str>) {
    let st = cv.st;
    cv.text("title", x, 86.0, Some(title), 46.0, st.c("text"), 700, false, "start", 0.0, None, None, "hl-title");
    if let Some(w) = nz(watermark) {
        cv.text("watermark", right, 74.0, Some(w), 21.0, st.c("watermark"), 700, false, "end", 0.0, None, None, "");
    }
    if let Some(d) = nz(date) {
        cv.text("date", right, 100.0, Some(d), 16.0, st.c("muted"), 400, false, "end", 0.0, None, None, "");
    }
}

/// `blocks.vlan_table`: the Networks panel.
pub fn vlan_table(cv: &mut Cv, x: f64, y: f64, w: f64) -> f64 {
    let st = cv.st;
    let lab = st.lab();
    let h = vlan_table_height(lab);
    panel(cv, "networks", x, y, w, h, Some("Networks"), None);
    for (i, v) in lab.vlans.iter().enumerate() {
        let col = st.accent(&v.color);
        #[expect(clippy::cast_precision_loss, reason = "tiny counts")]
        let ry = y + 56.0 + i as f64 * VLAN_ROW;
        let edge = st.tint(&col, 0.33, Some(st.c("chip")));
        let rid = cv.rect(&format!("vlan-{}", v.key), x + 14.0, ry, w - 28.0, 52.0, Some(st.c("chip")), Some(&edge), 1.0, 9.0, None, "hl-vlan");
        cv.rect(&format!("vlan-{}-bar", v.key), x + 14.0, ry, 6.0, 52.0, Some(&col), None, 0.0, 3.0, None, "");
        cv.text(&format!("vlan-{}-tag", v.key), x + 32.0, ry + 22.0, v.tag.as_deref(), 13.0, &col, 500, true, "start", 0.0, None, Some(&rid), "");
        cv.label(&format!("vlan-{}-name", v.key), x + 128.0, ry + 22.0, Some(&v.name), 15.5, st.c("text"), 700, Some(&rid));
        if let Some(s) = tr(&v.subnet) {
            cv.text(&format!("vlan-{}-subnet", v.key), x + w - 28.0, ry + 22.0, Some(s), 13.5, st.c("text"), 500, true, "end", 0.0, None, Some(&rid), "");
        }
        if let Some(n) = tr(&v.note) {
            cv.label(&format!("vlan-{}-note", v.key), x + 32.0, ry + 42.0, Some(n), 12.0, st.c("muted"), 400, Some(&rid));
        }
    }
    h
}

// legend ----------------------------------------------------------------------------------------------------------
/// `blocks.sample`: a horizontal line sample centred on `y` drawn with rects.
fn sample(cv: &mut Cv, id: &str, x: f64, y: f64, length: f64, colour: &str, width: f64, dash: Option<(f64, f64)>) {
    let Some((on, off)) = dash else {
        cv.rect(id, x, y - width / 2.0, length, width, Some(colour), None, 0.0, 0.0, None, "");
        return;
    };
    let (mut k, mut px) = (0, x);
    while px < x + length - 0.5 {
        let r = if on <= width { width / 2.0 } else { 0.0 };
        cv.rect(&format!("{id}-{k}"), px, y - width / 2.0, on.min(x + length - px), width, Some(colour), None, 0.0, r, None, "");
        px += on + off;
        k += 1;
    }
}

/// `blocks.legend`: only the symbols this diagram uses.
pub fn legend(cv: &mut Cv, x: f64, y: f64, w: f64) -> f64 {
    let st = cv.st;
    let lab = st.lab();
    let rows = legend_rows(lab);
    let h = legend_height(lab);
    let pid = panel(cv, "legend", x, y, w, h, Some("Legend"), None);
    let sx = x + 22.0;
    let tx = (x + 162.0).max(if rows.contains(&"public") { sx + st.w(Some(&st.fqdn("app")), 12.0, 500, true) + 20.0 } else { 0.0 });
    let mut keys: Vec<&str> = lab.vlans.iter().filter(|v| crate::py::isdigit(&v.key)).map(|v| v.key.as_str()).collect();
    if keys.is_empty() {
        keys = lab.vlans.iter().map(|v| v.key.as_str()).collect();
    }
    let first = keys.first().copied();
    let wan = lab.vlans.iter().find(|v| v.key == "wan").map(|v| v.key.as_str());
    let muted = st.c("muted");
    for (i, k) in rows.iter().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "tiny counts")]
        let ry = y + 66.0 + i as f64 * LEGEND_ROW;
        let mut t: Option<&str> = None;
        let lid = format!("legend-{k}");
        match *k {
            "trunk" => {
                let tw = st.speed_w(Some("2.5G")) + 3.4;
                sample(cv, &lid, sx, ry, 50.0, &st.trunk_cable, tw, None);
                sample(cv, &format!("{lid}-core"), sx, ry, 50.0, &st.trunk_core, tw - 4.4, None);
                t = Some("802.1Q trunk (tagged VLANs)");
            }
            "access" => {
                for (j, c) in keys.iter().take(4).enumerate() {
                    #[expect(clippy::cast_precision_loss, reason = "tiny counts")]
                    let xj = sx + j as f64 * 13.0;
                    let col = st.vc(Some(c));
                    cv.rect(&format!("{lid}{j}"), xj, ry - 1.8, 9.0, 3.6, Some(&col), None, 0.0, 0.0, None, "");
                }
                t = Some("access port, colored by VLAN");
            }
            "wan" => {
                let col = if wan.is_some() { st.vc(wan) } else { st.c("unknown").to_owned() };
                sample(cv, &lid, sx, ry, 50.0, &col, 3.0, None);
                t = Some("WAN (ISP network)");
            }
            "kvm" => {
                sample(cv, &lid, sx, ry, 50.0, muted, 2.0, Some((5.0, 5.0)));
                t = Some("KVM console (HDMI + USB)");
            }
            "net" => {
                sample(cv, &lid, sx, ry, 50.0, muted, 1.8, Some((1.8, 5.2)));
                t = Some("over the internet (not a cable)");
            }
            "speed" => {
                cv.label(&format!("{lid}-t"), sx, ry + 4.5, Some("line width = speed"), 12.5, muted, 400, Some(&pid));
                let mut x0 = tx;
                for lbl in ["10G", "2.5G", "1G", "100M"] {
                    let sw = st.speed_w(Some(lbl));
                    let col = st.vc(first);
                    cv.rect(&format!("{lid}-{lbl}"), x0, ry - sw / 2.0, 26.0, sw, Some(&col), None, 0.0, 0.0, None, "");
                    let tw = cv.text(&format!("{lid}-{lbl}-t"), x0 + 32.0, ry + 4.5, Some(lbl), 12.0, st.c("text"), 500, true, "start", 0.0, None, Some(&pid), "");
                    x0 += 32.0 + tw + 20.0;
                }
            }
            "public" => {
                cv.text(&format!("{lid}-t"), sx, ry + 4.5, Some(&st.fqdn("app")), 12.0, st.c("link"), 500, true, "start", 0.0, None, Some(&pid), "");
                t = Some("public via the reverse proxy");
            }
            "internal" => {
                let col = st.tint(&st.vc(first), 0.78, Some(st.c("panel")));
                cv.text(&format!("{lid}-t"), sx, ry + 4.5, Some("name.internal"), 12.0, &col, 400, true, "start", 0.0, None, Some(&pid), "");
                t = Some("local DNS, not proxied");
            }
            "lan" => {
                cv.pill(&lid, sx, ry - 9.0, "LAN", muted, 10.0, true, 17.0, 5.0, "start", 500, Some(&pid));
                t = Some("only from LAN / VPN");
            }
            "ticks" => {
                for (j, c) in keys.iter().take(3).enumerate() {
                    let hh = if j == 0 { 8.0 } else { 5.0 };
                    #[expect(clippy::cast_precision_loss, reason = "tiny counts")]
                    let xj = sx + j as f64 * 7.0;
                    let col = st.vc(Some(c));
                    cv.rect(&format!("{lid}{j}"), xj, if j == 0 { ry - 5.0 } else { ry - 2.0 }, 5.0, hh, Some(&col), None, 0.0, 1.0, None, "");
                }
                t = Some("port VLANs (tall = untagged)");
            }
            "share" => {
                let col = st.vc(first);
                let fill = st.tint(&col, 0.09, Some(st.c("panel")));
                let edge = st.tint(&col, 0.8, Some(st.c("panel")));
                cv.rect(&lid, sx, ry - 8.0, 22.0, 15.0, Some(&fill), Some(&edge), 1.2, 3.0, Some("4 3"), "");
                t = Some("network share, bind-mounted");
            }
            _ => {}
        }
        if let Some(t) = t {
            cv.label(&format!("{lid}-text"), tx, ry + 4.5, Some(t), 13.0, muted, 400, Some(&pid));
        }
    }
    h
}

/// `blocks.forwards`: "Open to the internet": port, target, purpose and one pill per protocol.
pub fn forwards(cv: &mut Cv, x: f64, y: f64, w: f64) -> f64 {
    let st = cv.st;
    let lab = st.lab();
    let h = forwards_height(lab);
    let fw = lab.firewall.as_ref().map_or("the router", |f| f.name.as_str());
    panel(cv, "forwards", x, y, w, h, Some("Open to the internet"), Some(&format!("port forwards on {fw}")));
    for (i, r) in lab.port_forwards.iter().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "tiny counts")]
        let ry = y + 72.0 + i as f64 * FWD_ROW;
        let rid = cv.rect(&format!("fwd-{i}"), x + 14.0, ry, w - 28.0, 38.0, Some(st.c("chip")), Some(st.c("border")), 1.0, 8.0, None, "hl-forward");
        cv.text(&format!("fwd-{i}-port"), x + 26.0, ry + 24.0, Some(&r.port), 13.0, st.c("text"), 500, true, "start", 0.0, None, Some(&rid), "");
        let tx = x + 236.0_f64.max(w * 0.41);
        cv.label(&format!("fwd-{i}-to"), tx, ry + 17.0, Some(&r.to), 13.5, st.c("text"), 700, Some(&rid));
        if let Some(wh) = tr(&r.what) {
            cv.label(&format!("fwd-{i}-what"), tx, ry + 32.0, Some(wh), 11.5, st.c("muted"), 400, Some(&rid));
        }
        let mut px = x + w - 24.0;
        let protos: Vec<String> = r.proto.split('/').map(strip).filter(|p| !p.is_empty()).map(str::to_uppercase).collect();
        for pr in protos.iter().rev() {
            let col = st.accent(st.c(&pr.to_lowercase()));
            px -= cv.pill(&format!("fwd-{i}-{}", pr.to_lowercase()), px, ry + 9.0, pr, &col, 11.0, true, 20.0, 7.0, "end", 500, Some(&rid)) + 6.0;
        }
    }
    h
}

// internet --------------------------------------------------------------------------------------------------------
/// `blocks.cloud`: the internet cloud centred on `cx`; returns (bottom, y of the text centre).
pub fn cloud(cv: &mut Cv, cx: f64, top: f64, note: Option<&str>) -> (f64, f64) {
    let st = cv.st;
    let cid = cv.shape("cloud", "internet", cx - CLOUD_W / 2.0, top, CLOUD_W, CLOUD_H, st.c("cloud"), Some(st.c("cloud-border")), 2.5, "hl-cloud", vec![]);
    let ty = top + CLOUD_H * 0.6;
    cv.text("internet-title", cx, ty, Some("Internet"), 26.0, st.c("text"), 700, false, "middle", 0.0, None, Some(&cid), "");
    if let Some(n) = nz(note) {
        cv.text("internet-note", cx, ty + 26.0, Some(n), 13.0, st.c("muted"), 400, false, "middle", 0.0, None, Some(&cid), "");
    }
    (top + CLOUD_H, ty)
}

/// `blocks.cloud_card`.
pub fn cloud_card(cv: &mut Cv, key: &str, x: f64, y: f64, w: f64, s: &Item) -> String {
    let st = cv.st;
    let rid = cv.rect(&format!("cloud-{key}"), x, y, w, CS_H, Some(st.c("panel2")), Some(st.c("border")), 1.0, 10.0, None, "hl-cloud-service");
    cv.icon(&format!("cloud-{key}-icon"), s.icon.as_deref(), x + 10.0, y + 9.0, 26.0, "");
    cv.label(&format!("cloud-{key}-name"), x + 46.0, y + 20.0, Some(&s.name), 14.0, st.c("text"), 700, Some(&rid));
    if let Some(n) = tr(&s.note) {
        cv.label(&format!("cloud-{key}-note"), x + 46.0, y + 36.0, Some(n), 12.0, st.c("muted"), 400, Some(&rid));
    }
    rid
}

/// `blocks.remote_card`.
pub fn remote_card(cv: &mut Cv, x: f64, y: f64, w: f64, r: &Item, colour: &str) -> String {
    let st = cv.st;
    let edge = st.tint(colour, 0.67, Some(st.c("panel")));
    let rid = cv.rect("remote", x, y, w, REMOTE_H, Some(st.c("panel")), Some(&edge), 1.6, 12.0, None, "hl-remote");
    cv.icon("remote-icon", r.icon.as_deref(), x + 16.0, y + 22.0, 38.0, "");
    cv.label("remote-name", x + 66.0, y + 38.0, Some(&r.name), 18.0, st.c("text"), 700, Some(&rid));
    if let Some(n) = tr(&r.note) {
        cv.label("remote-note", x + 66.0, y + 60.0, Some(n), 13.0, st.c("muted"), 400, Some(&rid));
    }
    rid
}

/// `blocks.ssid_list`: `SSIDs` and one line per network.
pub fn ssid_list(cv: &mut Cv, key: &str, x: f64, y: f64, ssids: &[&Ssid], card: &str) {
    let st = cv.st;
    let lab = st.lab();
    cv.text(&format!("ssids-{key}"), x + 18.0, y, Some("SSIDs"), 11.0, st.c("faint"), 700, false, "start", 0.11, None, Some(card), "");
    let hide = lab.redact.ssid_names && !st.ctx.unredacted;
    for (i, s) in ssids.iter().enumerate() {
        let name = if hide {
            tr(&s.redacted).map_or_else(|| format!("SSID {}", i + 1), str::to_owned)
        } else {
            s.name.clone()
        };
        let vlan = tr(&s.vlan);
        let col = if vlan.is_some() { st.vc(vlan) } else { st.trunk_cable.clone() };
        #[expect(clippy::cast_precision_loss, reason = "tiny counts")]
        let sy = y + 10.0 + i as f64 * 17.0;
        cv.rect(&format!("ssids-{key}-{i}-dot"), x + 20.0, sy + 1.0, 8.0, 8.0, Some(&col), None, 0.0, 4.0, None, "");
        cv.label(&format!("ssids-{key}-{i}-name"), x + 36.0, sy + 9.0, Some(&name), 13.0, st.c("text"), 500, Some(card));
        if !s.vlans.is_empty() {
            cv.text(&format!("ssids-{key}-{i}-ppsk"), x + 150.0, sy + 9.0, Some("PPSK"), 11.0, &st.trunk_cable, 700, true, "start", 0.0, None, Some(card), "");
            for (j, k) in s.vlans.iter().enumerate() {
                #[expect(clippy::cast_precision_loss, reason = "tiny counts")]
                let xj = x + 190.0 + j as f64 * 13.0;
                let c = st.vc(Some(k));
                cv.rect(&format!("ssids-{key}-{i}-v{j}"), xj, sy + 0.5, 9.0, 9.0, Some(&c), None, 0.0, 4.5, None, "");
            }
        } else if let Some(v) = vlan {
            cv.text(&format!("ssids-{key}-{i}-vlan"), x + 150.0, sy + 9.0, Some(&st.vlan_tag(v)), 12.0, &col, 500, true, "start", 0.0, None, Some(card), "");
        }
    }
}

/// `blocks.zone_panel`: a VLAN zone inside a server.
pub fn zone_panel(cv: &mut Cv, key: &str, x: f64, y: f64, w: f64, h: f64, z: &Zone) -> String {
    let st = cv.st;
    let col = st.vc(Some(&z.vlan));
    let fill = st.tint(&col, 0.05, Some(st.c("server-bg")));
    let edge = st.tint(&col, 0.53, Some(st.c("server-bg")));
    let zid = cv.rect(&format!("zone-{key}"), x, y, w, h, Some(&fill), Some(&edge), 1.5, 14.0, None, "hl-zone");
    cv.pill(&format!("zone-{key}-vlan"), x + w - 14.0, y + 16.0, &st.vlan_tag(&z.vlan), &col, 10.5, true, 19.0, 6.0, "end", 500, Some(&zid));
    if let Some(n) = tr(&z.note) {
        cv.label(&format!("zone-{key}-note"), x + 18.0, y + 31.0, Some(n), 12.5, st.c("muted"), 400, Some(&zid));
    }
    zid
}
