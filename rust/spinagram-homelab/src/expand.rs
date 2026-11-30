//! `spinagram/homelab/expand.py`: draw a planned inventory as model elements, and the service list of the HTML page.
//! The result is the spec `yaml_io.dump(h, exact=True)` writes for the expanded diagram: `nodes`, `edges`, `zones`
//! (each left out when empty), `canvas` and `meta.homelab.services`.

#![expect(clippy::manual_midpoint, reason = "`(a + b) / 2` is Python's expression; `f64::midpoint` may round differently")]

use std::collections::HashMap;

use serde_json::{json, Map, Value};

use crate::blocks::{nz, ssids_for, Card, Ctx, TAB};
use crate::canvas::{Cv, St};
use crate::draw::{
    chip, cloud, cloud_card, folder_card, forwards, guest_card, header, hw_tile, jack, legend, port_row, remote_card,
    section_label, service_tile, ssid_list, ticks, vlan_table, zone_panel, JACK_H,
};
use crate::error::{invalid, Res};
use crate::flow::flow_panel;
use crate::inventory::{Lab, Port};
use crate::place::{plan, Line, Plan};
use crate::theme::ThemeJson;

const M: f64 = 40.0;

/// The VLAN a managed box's address lives in (by its IP's /24), else the one named MGMT, else none.
fn mgmt<'a>(lab: &'a Lab, ip: Option<&str>) -> Option<&'a str> {
    if let Some(ip) = nz(ip) {
        for v in &lab.vlans {
            let Some(sn) = nz(v.subnet.as_deref()) else { continue };
            if sn.ends_with("/24") {
                let base = sn.rsplit_once('.').map_or(sn, |(a, _)| a);
                if ip.starts_with(&format!("{base}.")) {
                    return Some(v.key.as_str());
                }
            }
        }
    }
    lab.vlans.iter().find(|v| v.name.to_uppercase() == "MGMT").map(|v| v.key.as_str())
}

type Ids = HashMap<String, String>;

fn card_id<'i>(ids: &'i Ids, key: &str) -> Option<&'i str> {
    ids.get(key).map(String::as_str)
}

fn logical(cv: &mut Cv, ln: &Line, ids: &Ids) {
    let st = cv.st;
    let (kind, name) = (ln.color.0.as_str(), ln.color.1.as_str());
    let col = if kind == "vlan" {
        if st.lab().vlan(name).is_some() { st.vc(Some(name)) } else { st.c("link").to_owned() }
    } else {
        st.c(name).to_owned()
    };
    let pts = &ln.pts;
    let pos = |side: &str, p: (f64, f64)| if side == "top" || side == "bottom" { p.0 } else { p.1 };
    let s = cv.anchor(card_id(ids, &ln.src.0), &ln.src.1, pos(&ln.src.1, pts[0]));
    let d = cv.anchor(card_id(ids, &ln.dst.0), &ln.dst.1, pos(&ln.dst.1, pts[pts.len() - 1]));
    cv.line(pts, &col, ln.width, Some(ln.dash.as_str()), None, None, if pts.len() == 2 { 0.0 } else { 8.0 }, "hl-logical", s, d, "none");
}

/// Every service of the lab for the HTML page: name, host (with domain), guest, server, VLAN, chip id.
#[must_use]
pub fn services(st: &St) -> Vec<Value> {
    let mut out = Vec::new();
    for srv in &st.lab().servers {
        let top = srv.guests.iter().map(|g| (g, false));
        let zoned = srv.zones.iter().flat_map(|z| z.groups.iter().flat_map(|gr| gr.guests.iter())).map(|g| (g, true));
        let zone_vlans: Vec<&str> = srv.zones.iter().flat_map(|z| z.groups.iter().flat_map(move |gr| gr.guests.iter().map(move |_| z.vlan.as_str()))).collect();
        let all: Vec<(&crate::inventory::Guest, bool, Option<&str>)> = top
            .map(|(g, z)| (g, z, g.vlan.as_deref()))
            .chain(zoned.zip(zone_vlans).map(|((g, z), v)| (g, z, Some(v))))
            .collect();
        for (g, in_zone, vlan) in all {
            let card = if in_zone { format!("hl-chip-{}-{}", srv.id, g.id) } else { format!("hl-guest-{}-{}", srv.id, g.id) };
            let entries: Vec<(String, Option<&str>, Option<&str>)> = if g.apps.is_empty() {
                vec![(g.name.clone(), g.host.as_deref(), g.url.as_deref())]
            } else {
                g.apps.iter().map(|a| (a.name.clone(), a.host.as_deref(), a.url.as_deref())).collect()
            };
            for (name, host, url) in entries {
                let internal = nz(g.internal.as_deref()).map(|i| if i.contains('.') { i.to_owned() } else { format!("{i}.internal") });
                let h = if let Some(h) = nz(host) {
                    Some(st.fqdn(h))
                } else if g.apps.is_empty() {
                    internal
                } else {
                    None
                };
                let url = nz(url).map(str::to_owned).or_else(|| nz(host).map(|h| format!("https://{}", st.fqdn(h))));
                let guest = if g.kind == "ns" { format!("ns {}", g.id) } else { format!("{} {} · {}", g.kind, g.id, g.name) };
                out.push(json!({
                    "name": name, "host": h, "url": url, "guest": guest, "server": srv.name,
                    "vlan": nz(vlan).map(|v| st.vlan_tag(v)), "target": card.replace(' ', "-").to_lowercase(),
                }));
            }
        }
    }
    out
}

/// Draw every block of the planned inventory.
///
/// # Errors
///
/// [`crate::Error::Invalid`] when a flow is malformed or a colour cannot be parsed.
#[expect(clippy::too_many_lines, reason = "one function in Python")]
pub fn draw(cv: &mut Cv, p: &Plan) -> Res<()> {
    let st = cv.st;
    let lab = st.lab();
    let mut ids: Ids = HashMap::new();
    header(cv, M, p.w - M, &lab.meta.title, lab.meta.watermark.as_deref(), lab.meta.date.as_deref());
    if let Some(r) = p.networks {
        vlan_table(cv, r.x, r.y, r.w);
    }
    if let Some(r) = p.legend {
        legend(cv, r.x, r.y, r.w);
    }
    let cs = lab.internet.as_ref().map_or(&[][..], |i| &i.cloud_services[..]);
    for (i, (r, s)) in p.cloud_services.iter().zip(cs).enumerate() {
        let id = cloud_card(cv, &i.to_string(), r.x, r.y, r.w, s);
        ids.insert(format!("cloud-{i}"), id);
    }
    if let Some(r) = p.forwards {
        forwards(cv, r.x, r.y, r.w);
    }
    for (i, (r, f)) in p.flows.iter().zip(&lab.flows).enumerate() {
        flow_panel(cv, &i.to_string(), r.x, r.y, r.w, f)?;
    }

    // internet ------------------------------------------------------------------------------------------------
    cloud(cv, p.cx, p.cloud_top, lab.internet.as_ref().and_then(|i| i.note.as_deref()));
    ids.insert("internet".into(), "hl-internet".into());
    if let (Some(r), Some(remote)) = (p.remote, &lab.remote) {
        let vpn = if lab.vlan("vpn").is_some() { st.vc(Some("vpn")) } else { st.c("link").to_owned() };
        let id = remote_card(cv, r.x, r.y, r.w, remote, &vpn);
        ids.insert("remote".into(), id);
    }
    for ln in p.lines.iter().filter(|l| !l.id.starts_with("console-")) {
        logical(cv, ln, &ids); // logical lines: bound to the cloud and the cards
    }
    if let Some(net) = &lab.internet {
        let (down, up) = (nz(net.speed.down.as_deref()), nz(net.speed.up.as_deref()));
        if down.is_some() || up.is_some() {
            let top = p.isp.or(p.firewall).map_or(p.cloud_bottom + 60.0, |r| r.y - TAB);
            let my = (p.cloud_bottom + top) / 2.0 + 5.0;
            if let Some(d) = down {
                cv.tag("speed-down", p.cx - 10.0, my, &format!("↓ {d}"), st.c("soft"), 12.0, "end", None);
            }
            if let Some(u) = up {
                cv.tag("speed-up", p.cx + 10.0, my, &format!("↑ {u}"), st.c("soft"), 12.0, "start", None);
            }
        }
    }

    // ISP ---------------------------------------------------------------------------------------------------
    let wan: Option<&str> = match &lab.isp {
        Some(i) if nz(i.vlan.as_deref()).is_some() => nz(i.vlan.as_deref()),
        _ => lab.vlan("wan").map(|_| "wan"),
    };
    let wan_col = if wan.is_some() { st.vc(wan) } else { st.c("unknown").to_owned() };
    if let (Some(isp), Some(r)) = (&lab.isp, p.isp) {
        if isp.stub {
            let edge = st.tint(&wan_col, 0.67, None);
            let isp_id = cv.rect("isp", r.x, r.y, r.w, r.h, Some(st.c("panel")), Some(&edge), 1.6, 12.0, None, "hl-isp");
            ids.insert("isp".into(), isp_id.clone());
            let name = match nz(isp.type_.as_deref()) {
                Some(t) => format!("{} · {t}", isp.name),
                None => isp.name.clone(),
            };
            cv.text("isp-name", r.x + r.w / 2.0, r.y + 26.0, Some(&name), 16.0, st.c("text"), 700, false, "middle", 0.0, None, Some(&isp_id), "");
            if let Some(m) = nz(isp.model.as_deref()) {
                cv.text("isp-model", r.x + r.w / 2.0, r.y + 46.0, Some(m), 12.5, st.c("muted"), 400, false, "middle", 0.0, None, Some(&isp_id), "");
            }
            let (s, d) = (cv.anchor(Some("hl-internet"), "bottom", p.cx), cv.anchor(Some(&isp_id), "top", p.cx));
            cv.cable(&[(p.cx, p.cloud_bottom), (p.cx, r.y)], Some("1G"), None, false, false, Some(&wan_col), s, d);
        } else {
            let card = Card::from(isp);
            let isp_id = folder_card(cv, "isp", r.x, r.y, r.w, r.h, &card, &wan_col, None, None, 1.6);
            ids.insert("isp".into(), isp_id.clone());
            for (cx, qname) in &p.isp_ports {
                let Some(q) = isp.ports.iter().find(|q| &q.name == qname) else { continue };
                let key = format!("isp-{}", q.name);
                let label = nz(q.label.as_deref()).unwrap_or(&q.name);
                let used = isp.firewall_port.as_deref() == Some(q.name.as_str());
                if q.kind == "coax" {
                    let jack_id = cv.rect(&key, cx - 22.0, r.y + 28.0, 44.0, JACK_H, Some(st.c("jack")), Some(&st.trunk_cable), 1.4, 5.0, None, "hl-jack");
                    cv.rect(&format!("{key}-ring"), cx - 11.0, r.y + 35.0, 22.0, 22.0, Some(st.c("bg")), Some(st.c("disk-edge")), 2.0, 11.0, None, "");
                    cv.rect(&format!("{key}-pin"), cx - 2.5, r.y + 43.5, 5.0, 5.0, Some(&st.trunk_cable), None, 0.0, 2.5, None, "");
                    cv.text(&format!("{key}-label"), cx + 8.0, r.y + 21.0, Some(label), 11.0, st.c("muted"), 500, true, "start", 0.0, None, Some(&isp_id), "");
                    let (s, d) = (cv.anchor(Some("hl-internet"), "bottom", p.cx), cv.anchor(Some(&isp_id), "top", *cx));
                    cv.line(&[(p.cx, p.cloud_bottom), (*cx, r.y)], st.c("unknown"), 3.0, None, None, None, 0.0, "", s, d, "none");
                    let (s, d) = (cv.anchor(Some(&isp_id), "top", *cx), cv.anchor(Some(&jack_id), "top", *cx));
                    cv.line(&[(*cx, r.y), (*cx, r.y + 28.0)], st.c("unknown"), 3.0, None, None, None, 0.0, "", s, d, "none");
                } else {
                    let (fill, stroke) = if used { (st.tint(&wan_col, 0.33, None), wan_col.clone()) } else { (st.c("jack-free").to_owned(), st.c("trunk-border").to_owned()) };
                    jack(cv, &key, cx - 22.0, r.y + 28.0, 44.0, &fill, &stroke, false);
                    cv.text(&format!("{key}-label"), *cx, r.y + 21.0, Some(label), 11.0, st.c("muted"), 500, true, "middle", 0.0, None, Some(&isp_id), "");
                    if used {
                        ticks(cv, &key, *cx, r.y + 69.0, wan, &[], false);
                    }
                }
                if let Some(n) = nz(q.note.as_deref()) {
                    let (col, wt) = if used { (wan_col.as_str(), 700) } else { (st.c("muted"), 500) };
                    cv.text(&format!("{key}-note"), *cx, r.bottom() - 9.0, Some(n), 10.5, col, wt, false, "middle", 0.0, None, Some(&isp_id), "");
                }
            }
        }
    }

    // firewall ------------------------------------------------------------------------------------------------
    if let (Some(fw), Some(r)) = (&lab.firewall, p.firewall) {
        let col = st.vc(mgmt(lab, fw.ip.as_deref()));
        let cid = folder_card(cv, "firewall", r.x, r.y, r.w, r.h, &Card::from(fw), &col, None, Some(st.c("trunk-border")), 1.6);
        ids.insert("firewall".into(), cid.clone());
        if !fw.hw.is_empty() {
            section_label(cv, "firewall-hw", r.x + 20.0, r.y + 96.0, "Hardware", Some(&cid));
        }
        for (i, (hr, hw)) in p.fw_hw.iter().zip(&fw.hw).enumerate() {
            hw_tile(cv, &format!("fw{i}"), hr.x, hr.y, hr.w, hw);
        }
        if let (false, Some(first)) = (fw.services.is_empty(), p.fw_services.first()) {
            section_label(cv, "firewall-svc", first.x + 2.0, r.y + 96.0, "Services", Some(&cid));
        }
        for (i, (sr, s)) in p.fw_services.iter().zip(&fw.services).enumerate() {
            service_tile(cv, &format!("fw{i}"), sr.x, sr.y, sr.w, s);
        }
    }

    // switches ------------------------------------------------------------------------------------------------
    for sw in &lab.switches {
        let Some(r) = p.switches.get(&sw.id) else { continue };
        let col = st.vc(mgmt(lab, sw.ip.as_deref()));
        let cid = folder_card(cv, &format!("switch-{}", sw.id), r.x, r.y, r.w, r.h, &Card::from(sw), &col, Some(st.c("switch-bg")), Some(st.c("trunk-border")), 1.6);
        ids.insert(format!("switch-{}", sw.id), cid.clone());
        let xs: Vec<f64> = sw.ports.iter().map(|q| p.port_x.get(&(sw.id.clone(), q.name.clone())).copied().unwrap_or(0.0)).collect();
        port_row(cv, sw, &xs, r.y + 30.0, r.bottom(), &cid);
    }

    // devices -------------------------------------------------------------------------------------------------
    for d in &lab.devices {
        let Some(r) = p.devices.get(&d.id) else { continue };
        let col = st.vc(nz(d.vlan.as_deref()).or_else(|| mgmt(lab, d.ip.as_deref())));
        let stroke = if d.trunk { Some(st.c("trunk-border")) } else { None };
        let cid = folder_card(cv, &format!("device-{}", d.id), r.x, r.y, r.w, r.h, &Card::from(d), &col, None, stroke, 1.6);
        ids.insert(format!("device-{}", d.id), cid.clone());
        let ss = ssids_for(lab, &d.id);
        if !ss.is_empty() {
            ssid_list(cv, &d.id, r.x, r.y + 96.0, &ss, &cid);
        }
    }

    // servers -------------------------------------------------------------------------------------------------
    for (sp, srv) in p.servers.iter().zip(&lab.servers) {
        let r = sp.rect;
        let col = st.vc(nz(srv.vlan.as_deref()).or_else(|| mgmt(lab, srv.ip.as_deref())));
        let cid = folder_card(cv, &format!("server-{}", srv.id), r.x, r.y, r.w, r.h, &Card::from(srv), &col, Some(st.c("server-bg")), Some(st.c("trunk-border")), 2.0);
        ids.insert(format!("server-{}", srv.id), cid.clone());
        if let Some(first) = sp.hw.first() {
            section_label(cv, &format!("server-{}-hw", srv.id), first.x + 2.0, r.y + 104.0, "Hardware", Some(&cid));
        }
        for (i, (hr, hw)) in sp.hw.iter().zip(&srv.hw).enumerate() {
            hw_tile(cv, &format!("{}-{i}", srv.id), hr.x, hr.y, hr.w, hw);
        }
        for ((gr, _), g) in sp.guests.iter().zip(&srv.guests) {
            guest_card(cv, &format!("{}-{}", srv.id, g.id), gr.x, gr.y, gr.w, g);
        }
        for (zi, (zp, z)) in sp.zones.iter().zip(&srv.zones).enumerate() {
            zone_panel(cv, &format!("{}-{zi}", srv.id), zp.rect.x, zp.rect.y, zp.rect.w, zp.rect.h, z);
            for ((cx, cw, _), &(s, e)) in zp.columns.iter().zip(&zp.runs) {
                let mut y = zp.rect.y + 56.0;
                for group in &z.groups[s..e] {
                    section_label(cv, &format!("group-{}-{}", srv.id, group.name), cx + 2.0, y + 12.0, &group.name, None);
                    y += 22.0;
                    for g in &group.guests {
                        y += chip(cv, &format!("{}-{}", srv.id, g.id), *cx, y, *cw, g, Some(&z.vlan)) + 7.0;
                    }
                    y += 14.0;
                }
            }
        }
    }

    // cables, jacks on the firewall, console lines -----------------------------------------------------------------
    if let (Some(_), Some(r), Some(wx), Some(_)) = (&lab.firewall, p.firewall, p.wan_x, &lab.isp) {
        let fill = st.tint(&wan_col, 0.33, None);
        jack(cv, "firewall-wan", wx - 24.0, r.y + 14.0, 48.0, &fill, &wan_col, false);
        if let Some(last) = cv.last.clone() {
            ids.insert("firewall-wan".into(), last);
        }
    }
    for c in &p.cables {
        let src = c.src.as_ref().and_then(|s| cv.anchor(card_id(&ids, &s.0), &s.1, c.pts[0].0));
        let last = c.pts[c.pts.len() - 1];
        let dst = c.dst.as_ref().and_then(|d| {
            let end = if d.1 == "top" || d.1 == "bottom" { last.0 } else { last.1 };
            cv.anchor(card_id(&ids, &d.0), &d.1, end)
        });
        let colour = if c.id == "wan" { Some(wan_col.as_str()) } else { None };
        cv.cable(&c.pts, c.speed.as_deref(), c.vlan.as_deref(), c.trunk, c.bridge, colour, src, dst);
        if c.id == "wan" && ids.contains_key("firewall-wan") {
            // the last bit, inside the card, into the WAN jack
            if let Some(fr) = p.firewall {
                let fx = last.0;
                let (s, d) = (cv.anchor(card_id(&ids, "firewall"), "top", fx), cv.anchor(card_id(&ids, "firewall-wan"), "top", fx));
                cv.cable(&[(fx, fr.y), (fx, fr.y + 14.0)], c.speed.as_deref(), None, false, false, Some(&wan_col), s, d);
            }
        }
        if let (Some(tag), Some(speed)) = (&c.tag, nz(c.speed.as_deref())) {
            let col = if c.trunk {
                st.trunk_cable.clone()
            } else if c.id == "wan" {
                wan_col.clone()
            } else {
                st.vc(c.vlan.as_deref())
            };
            cv.tag(&format!("tag-{}", c.id), tag.0, tag.1, speed, &col, 11.0, &tag.2, None);
        }
    }
    if let (Some(fw), Some(r)) = (&lab.firewall, p.firewall) {
        let fid = card_id(&ids, "firewall").map(str::to_owned);
        if let (Some(wx), Some(_)) = (p.wan_x, &lab.isp) {
            ticks(cv, "firewall-wan", wx, r.y + 55.0, wan, &[], false);
            if let Some(ip) = nz(fw.wan_ip.as_deref()) {
                cv.text("firewall-wan-ip", wx + 32.0, r.y + 38.0, Some(ip), 14.0, &wan_col, 700, true, "start", 0.0, None, fid.as_deref(), "");
            }
        }
        let sw0 = lab.switches.first();
        for (i, (ux, qname)) in p.fw_uplinks.iter().enumerate() {
            let q: Option<&Port> = sw0.and_then(|s| s.ports.iter().find(|q| &q.name == qname));
            jack(cv, &format!("firewall-up{i}"), ux - 24.0, r.bottom() - 46.0, 48.0, st.c("jack"), &st.trunk_cable, false);
            let (unt, tagged): (Option<&str>, &[String]) = q.map_or((None, &[]), |q| (nz(q.untagged.as_deref()), q.tagged.as_slice()));
            ticks(cv, &format!("firewall-up{i}"), *ux, r.bottom() - 51.0, unt, tagged, true);
        }
        if let (Some((last, _)), Some(ip)) = (p.fw_uplinks.last(), nz(fw.ip.as_deref())) {
            let octet = format!(".{}", ip.rsplit('.').next().unwrap_or(ip));
            cv.text("firewall-octet", last + 32.0, r.bottom() - 22.0, Some(&octet), 14.0, &st.trunk_cable, 700, true, "start", 0.0, None, fid.as_deref(), "");
        }
        if let Some((lx, ly, label)) = &p.lacp {
            let xs: Vec<f64> = p.fw_uplinks.iter().map(|(u, _)| *u).collect();
            let span = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max) - xs.iter().copied().fold(f64::INFINITY, f64::min);
            cv.ring("lacp", lx - span / 2.0 - 22.0, ly - 12.0, span + 44.0, 24.0, &st.trunk_cable);
            cv.tag("lacp-label", lx + span / 2.0 + 30.0, ly + 4.0, label, &st.trunk_cable, 11.0, "start", None);
        }
    }
    for ln in p.lines.iter().filter(|l| l.id.starts_with("console-")) {
        logical(cv, ln, &ids);
        if let Some(label) = &ln.label {
            let (x0, y0) = ln.pts[0];
            let y1 = ln.pts[ln.pts.len() - 1].1;
            cv.tag(&format!("{}-label", ln.id), x0 + 10.0, (y0 + y1) / 2.0 + 5.0, label, st.c("muted"), 12.0, "start", None);
        }
    }
    Ok(())
}

/// The expanded diagram as model JSON: what `yaml_io.dump(h, exact=True)` holds for the derived elements.
///
/// # Errors
///
/// [`crate::Error`] for an invalid inventory or theme, a malformed flow or a colour that cannot be parsed.
pub fn expand(lab: &Lab, theme: &ThemeJson, width: f64, unredacted: bool, reserved: &[String]) -> Res<Value> {
    let mut ctx = Ctx::new(lab, theme, unredacted)?;
    ctx.compensated = true;
    expand_with(&ctx, theme, width, reserved)
}

/// [`expand`] with a prepared context (the binding sets `compensated` from the interpreter).
///
/// # Errors
///
/// As [`expand`].
pub fn expand_with(ctx: &Ctx, theme: &ThemeJson, width: f64, reserved: &[String]) -> Res<Value> {
    let p = plan(ctx.lab, ctx, width)?;
    let st = St::new(ctx, theme);
    let mut cv = Cv::new(&st, reserved);
    draw(&mut cv, &p)?;
    if let Some(e) = st.error() {
        return invalid(e);
    }
    let services = services(&st);
    let mut out = Map::new();
    let mut put = |k: &str, rows: Vec<Map<String, Value>>| {
        if !rows.is_empty() {
            out.insert(k.to_owned(), Value::Array(rows.into_iter().map(Value::Object).collect()));
        }
    };
    put("zones", std::mem::take(&mut cv.sink.zones));
    put("nodes", std::mem::take(&mut cv.sink.nodes));
    put("edges", std::mem::take(&mut cv.sink.edges));
    out.insert("canvas".into(), json!([p.w, p.h]));
    out.insert("meta".into(), json!({ "homelab": { "services": services } }));
    Ok(Value::Object(out))
}
