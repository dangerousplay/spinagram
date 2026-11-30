//! The measuring half of `spinagram/homelab/blocks.py`: the context that measures text with the theme's fonts, and
//! every size function the packer uses. Expressions keep Python's evaluation order so the floats are identical.

use std::collections::HashMap;
use std::sync::Arc;

use spinagram_core::font::{self, Face};
use spinagram_core::pyfmt::py_sum;
use spinagram_core::text::{Font, Measurer};

use crate::error::Res;
use crate::inventory::{
    Device, DiskGroup, Firewall, Guest, Isp, Item, Lab, Pool, Port, Server, Ssid, Switch,
};
use crate::theme::{FontFiles, ThemeJson};

/// Height of a folder tab.
pub const TAB: f64 = 34.0;
/// Width of the internet cloud.
pub const CLOUD_W: f64 = 330.0;
/// Height of the internet cloud.
pub const CLOUD_H: f64 = 150.0;
/// Height of a cloud service card.
pub const CS_H: f64 = 44.0;
/// Height of the remote access card.
pub const REMOTE_H: f64 = 84.0;
/// Width of a hardware tile.
pub const HW_W: f64 = 250.0;
/// Height of a hardware tile.
pub const HW_H: f64 = 58.0;
/// Minimum width of a service tile.
pub const SVC_W: f64 = 190.0;
/// Height of a service tile.
pub const SVC_H: f64 = 50.0;

const REMOTE_W: f64 = 300.0;
pub(crate) const CHIP_H: f64 = 64.0;
pub(crate) const APP_ROW: f64 = 21.0;
pub(crate) const VLAN_ROW: f64 = 60.0;
pub(crate) const LEGEND_ROW: f64 = 27.0;
pub(crate) const FWD_ROW: f64 = 44.0;

/// Does the optional text have content (Python truthiness of a `str | None`)?
#[must_use]
pub fn nz(s: Option<&str>) -> Option<&str> {
    s.filter(|x| !x.is_empty())
}

/// Measures text. The theme's font files load once; a role without a file estimates widths.
pub struct Ctx<'a> {
    /// The inventory.
    pub lab: &'a Lab,
    /// The shown domain (after redaction).
    pub domain: Option<String>,
    /// Whether the unredacted diagram is being built.
    pub unredacted: bool,
    /// Python 3.12+ sums floats with compensation; 3.11 adds left to right.
    pub compensated: bool,
    measurer: Measurer,
    faces: HashMap<(bool, u16), Option<Arc<Face>>>,
}

fn load_faces(files: &FontFiles, mono: bool, out: &mut HashMap<(bool, u16), Option<Arc<Face>>>) -> Res<()> {
    for (weight, path) in files {
        let face = path.as_deref().map(font::load).transpose()?;
        out.insert((mono, *weight), face);
    }
    Ok(())
}

impl<'a> Ctx<'a> {
    /// `Ctx.make` for measuring: loads the fonts and decides the shown domain.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Font`] when a font file of the theme cannot be loaded.
    pub fn new(lab: &'a Lab, theme: &ThemeJson, unredacted: bool) -> Res<Ctx<'a>> {
        let mut faces = HashMap::new();
        load_faces(&theme.fonts.body, false, &mut faces)?;
        load_faces(&theme.fonts.mono, true, &mut faces)?;
        let fallbacks = theme.fallbacks.iter().map(|p| font::load(p)).collect::<Result<_, _>>()?;
        let domain = match lab.meta.domain.as_deref() {
            Some(d) if !d.is_empty() && lab.redact.domain && !unredacted => Some(lab.redact.domain_placeholder.clone()),
            other => other.map(str::to_owned),
        };
        Ok(Ctx { lab, domain, unredacted, compensated: true, measurer: Measurer { fallbacks }, faces })
    }

    /// Python's `sum()` of floats, as the running interpreter does it.
    #[must_use]
    pub fn sum(&self, xs: &[f64]) -> f64 {
        py_sum(xs, self.compensated)
    }

    fn font(&self, size: f64, weight: u16, mono: bool) -> Font {
        Font { face: self.faces.get(&(mono, weight)).cloned().flatten(), size, weight }
    }

    /// Width of `s` (`None` and the empty text measure 0).
    #[must_use]
    pub fn w(&self, s: Option<&str>, size: f64, weight: u16, mono: bool) -> f64 {
        match nz(s) {
            Some(s) => self.measurer.measure(s, &self.font(size, weight, mono)),
            None => 0.0,
        }
    }

    /// `host.<domain>` (the bare host without a domain).
    #[must_use]
    pub fn fqdn(&self, host: &str) -> String {
        match nz(self.domain.as_deref()) {
            Some(d) => format!("{host}.{d}"),
            None => host.to_owned(),
        }
    }

    /// The host part of an address: the public hostname, else `name.internal` (a name with a dot stays as it is).
    #[must_use]
    pub fn hostname(&self, host: Option<&str>, internal: Option<&str>) -> Option<String> {
        if let Some(h) = nz(host) {
            return Some(self.fqdn(h));
        }
        nz(internal).map(|i| if i.contains('.') { i.to_owned() } else { format!("{i}.internal") })
    }

    /// `ctx.vlan_tag`: the table tag and name of a VLAN, or the key itself when it is unknown.
    #[must_use]
    pub fn vlan_tag(&self, key: &str) -> String {
        match self.lab.vlan(key) {
            None => key.to_owned(),
            Some(v) => {
                if v.tag.as_deref().unwrap_or("").starts_with("VLAN") {
                    format!("{} · {}", v.tag.as_deref().unwrap_or(""), v.name)
                } else {
                    v.name.clone()
                }
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------ folder cards
/// What `card_size` reads of a physical device.
pub struct Card<'a> {
    /// Name in the tab.
    pub name: &'a str,
    /// Type in the tab.
    pub type_: Option<&'a str>,
    /// Icon names.
    pub icons: &'a [String],
    /// Model.
    pub model: Option<&'a str>,
    /// Address.
    pub ip: Option<&'a str>,
    /// Operating system.
    pub os: Option<&'a str>,
    /// Config line.
    pub config: Option<&'a str>,
    /// Internal DNS name.
    pub internal: Option<&'a str>,
}

impl<'a> From<&'a Isp> for Card<'a> {
    fn from(e: &'a Isp) -> Self {
        Card { name: &e.name, type_: e.type_.as_deref(), icons: &e.icons, model: e.model.as_deref(), ip: e.ip.as_deref(), os: e.os.as_deref(), config: None, internal: None }
    }
}

impl<'a> From<&'a Firewall> for Card<'a> {
    fn from(e: &'a Firewall) -> Self {
        Card { name: &e.name, type_: e.type_.as_deref(), icons: &e.icons, model: e.model.as_deref(), ip: e.ip.as_deref(), os: e.os.as_deref(), config: None, internal: e.internal.as_deref() }
    }
}

impl<'a> From<&'a Switch> for Card<'a> {
    fn from(e: &'a Switch) -> Self {
        Card { name: &e.name, type_: e.type_.as_deref(), icons: &e.icons, model: e.model.as_deref(), ip: e.ip.as_deref(), os: e.os.as_deref(), config: e.config.as_deref(), internal: e.internal.as_deref() }
    }
}

impl<'a> From<&'a Device> for Card<'a> {
    fn from(e: &'a Device) -> Self {
        Card { name: &e.name, type_: e.type_.as_deref(), icons: &e.icons, model: e.model.as_deref(), ip: e.ip.as_deref(), os: e.os.as_deref(), config: None, internal: e.internal.as_deref() }
    }
}

impl<'a> From<&'a Server> for Card<'a> {
    fn from(e: &'a Server) -> Self {
        Card { name: &e.name, type_: e.type_.as_deref(), icons: &e.icons, model: e.model.as_deref(), ip: e.ip.as_deref(), os: e.os.as_deref(), config: None, internal: e.internal.as_deref() }
    }
}

/// Folder tab fitting `name · type` (name 20 px bold, type 14 px).
#[must_use]
pub fn tab_width(ctx: &Ctx, name: &str, type_: Option<&str>) -> f64 {
    let mut w = 16.0 + ctx.w(Some(name), 20.0, 700, false);
    if let Some(t) = nz(type_) {
        w += 7.0 + ctx.w(Some("·"), 20.0, 700, false) + 7.0 + ctx.w(Some(t), 14.0, 500, false);
    }
    w + 18.0
}

fn addr_width(ctx: &Ctx, ip: Option<&str>, host: Option<&str>, internal: Option<&str>) -> f64 {
    let name = ctx.hostname(host, internal);
    let mut w = ctx.w(ip, 12.0, 500, true);
    if let Some(n) = name {
        w += (if nz(ip).is_some() { 2.2 * ctx.w(Some("0"), 12.0, 400, true) } else { 0.0 }) + ctx.w(Some(&n), 12.0, 400, true);
    }
    w
}

/// Natural (width, body height) of a physical-device card (tab excluded from the height).
#[must_use]
pub fn card_size(ctx: &Ctx, e: &Card, extra_lines: f64) -> (f64, f64) {
    let tw = tab_width(ctx, e.name, e.type_);
    #[expect(clippy::cast_precision_loss, reason = "icon counts are tiny")]
    let tx = if e.icons.is_empty() { 18.0 } else { 14.0 + e.icons.len() as f64 * 58.0 + 8.0 };
    let lines = [
        ctx.w(Some(nz(e.model).unwrap_or("custom build")), 14.0, 500, false),
        addr_width(ctx, e.ip, None, e.internal),
        ctx.w(e.os, 12.0, 400, false),
        ctx.w(e.config, 12.0, 400, false),
    ];
    let widest = lines.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let w = (tw + 40.0).max(tx + widest + 24.0);
    let h = 86.0 + if nz(e.config).is_some() { 18.0 } else { 0.0 } + extra_lines;
    (w, h)
}

// ------------------------------------------------------------------------------------------------ ports
/// Centre x of each switch port: RJ45 ports first (pitch 58), then SFP ports (pitch 70) after a gap.
#[must_use]
pub fn port_xs(sw: &Switch, x0: f64) -> Vec<f64> {
    #[expect(clippy::cast_precision_loss, reason = "port counts are tiny")]
    let n_rj = sw.ports.iter().filter(|p| !p.is_sfp()).count() as f64;
    let (mut j, mut rj) = (0.0, 0.0);
    sw.ports
        .iter()
        .map(|p: &Port| {
            if p.is_sfp() {
                let x = x0 + n_rj * 58.0 + 22.0 + j * 70.0 + 30.0;
                j += 1.0;
                x
            } else {
                let x = x0 + rj * 58.0 + 24.0;
                rj += 1.0;
                x
            }
        })
        .collect()
}

/// Width of a switch's port row.
#[must_use]
#[expect(clippy::cast_precision_loss, reason = "port counts are tiny")]
pub fn ports_width(sw: &Switch) -> f64 {
    let n_rj = sw.ports.iter().filter(|p| !p.is_sfp()).count();
    let n_sfp = sw.ports.len() - n_rj;
    n_rj as f64 * 58.0 + if n_sfp > 0 { 22.0 + n_sfp as f64 * 70.0 } else { 0.0 }
}

// ------------------------------------------------------------------------------------------------ tiles
/// Width of a service tile.
#[must_use]
pub fn service_width(ctx: &Ctx, s: &Item) -> f64 {
    SVC_W.max(44.0 + ctx.w(Some(&s.name), 14.0, 700, false).max(ctx.w(s.note.as_deref(), 11.5, 400, false)) + 12.0)
}

// ------------------------------------------------------------------------------------------------ guests (chips)
/// A guest chip: 64 px, or a header plus one 21 px row per app.
#[must_use]
#[expect(clippy::cast_precision_loss, reason = "app counts are tiny")]
pub fn chip_height(g: &Guest) -> f64 {
    if g.apps.is_empty() {
        CHIP_H
    } else {
        46.0 + g.apps.len() as f64 * APP_ROW + 8.0
    }
}

/// The chip's right-hand column: `CT 152` / `.152`; a namespace shows `ns` and no address unless given.
pub(crate) fn id_lines(g: &Guest) -> (String, Option<String>) {
    let node = nz(g.node.as_deref()).map_or(String::new(), |n| format!(" · {n}"));
    if g.kind == "ns" {
        return (format!("ns{node}"), g.ip.clone());
    }
    let second = match nz(g.ip.as_deref()) {
        Some(ip) => Some(ip.to_owned()),
        None if crate::py::isdigit(&g.id) => Some(format!(".{}", g.id)),
        None => None,
    };
    (format!("{} {}{node}", g.kind, g.id), second)
}

fn ids_width(ctx: &Ctx, g: &Guest) -> f64 {
    let (first, second) = id_lines(g);
    ctx.w(Some(&first), 12.0, 500, true).max(ctx.w(second.as_deref(), 11.0, 500, true))
}

/// Narrowest chip that fits the guest's text next to its id column.
#[must_use]
#[expect(clippy::cast_precision_loss, reason = "icon counts are tiny")]
pub fn chip_min_width(ctx: &Ctx, g: &Guest) -> f64 {
    let ids = ids_width(ctx, g) + 24.0;
    if !g.apps.is_empty() {
        let rows = g
            .apps
            .iter()
            .map(|a| {
                let tail = match nz(a.host.as_deref()) {
                    Some(h) => ctx.w(Some(&ctx.fqdn(h)), 11.0, 500, true),
                    None => ctx.w(a.note.as_deref(), 11.5, 400, false),
                };
                38.0 + ctx.w(Some(&a.name), 12.5, 700, false).max(90.0) + 12.0 + tail
            })
            .fold(0.0, f64::max);
        return (rows + 12.0).max(14.0 + ctx.w(Some(&g.name), 14.5, 700, false).max(ctx.w(g.note.as_deref(), 11.5, 400, false)) + ids);
    }
    let n = g.icons.len();
    let nx = if n == 4 { 12.0 + 46.0 + 10.0 } else { 10.0 + n as f64 * ((if n == 1 { 32.0 } else { 26.0 }) + 4.0) + 6.0 };
    let host = ctx.hostname(g.host.as_deref(), g.internal.as_deref());
    let host_w = ctx.w(host.as_deref(), 11.5, 500, true)
        + if g.exposure == "local" && host.is_some() { 8.0 + ctx.w(Some("LAN"), 9.5, 500, true) + 8.0 } else { 0.0 };
    nx + ctx.w(Some(&g.name), 14.5, 700, false).max(ctx.w(g.note.as_deref(), 11.5, 400, false)).max(host_w) + ids
}

// ------------------------------------------------------------------------------------------------ guest cards, pools
pub(crate) fn disk_w(kind: &str) -> f64 {
    match kind {
        "hdd" => 30.0,
        "ssd" => 44.0,
        _ => 96.0,
    }
}

/// (disk span, total width incl. labels, height below the row top) of a disk group.
#[expect(clippy::cast_precision_loss, reason = "disk counts are small")]
pub(crate) fn group_layout(ctx: &Ctx, grp: &DiskGroup) -> (f64, f64, f64) {
    let disks = grp.count as f64 * (disk_w(&grp.kind) + 7.0) - 7.0;
    let texts = ctx
        .w(grp.label.as_deref(), 12.5, 500, false)
        .max(ctx.w(grp.sub.as_deref(), 11.5, 400, false))
        .max(ctx.w(grp.sub2.as_deref(), 11.5, 400, false));
    let lines = [&grp.label, &grp.sub, &grp.sub2].iter().filter(|t| nz(t.as_deref()).is_some()).count() as f64;
    if grp.kind == "nvme" {
        return (disks, disks + 8.0 + texts, 40.0_f64.max(10.0 + lines * 15.5));
    }
    (disks, disks.max(texts), 52.0 + lines * 15.5)
}

pub(crate) fn pool_rows<'p>(ctx: &Ctx, p: &'p Pool, w: f64) -> Vec<Vec<(&'p DiskGroup, f64)>> {
    let mut rows: Vec<Vec<(&DiskGroup, f64)>> = vec![Vec::new()];
    let mut gx = 0.0;
    let inner = w - 28.0;
    for grp in &p.groups {
        let (disks, total, _) = group_layout(ctx, grp);
        if rows.last().is_some_and(|r| !r.is_empty()) && (gx + disks > inner || gx + total > inner + 10.0) {
            rows.push(Vec::new());
            gx = 0.0;
        }
        if let Some(last) = rows.last_mut() {
            last.push((grp, gx));
        }
        gx += total + 30.0;
    }
    rows
}

/// Height of a storage pool drawn `w` wide.
#[must_use]
#[expect(clippy::cast_precision_loss, reason = "row counts are tiny")]
pub fn pool_height(ctx: &Ctx, w: f64, p: &Pool) -> f64 {
    let rows = pool_rows(ctx, p, w);
    let hs: Vec<f64> = rows.iter().map(|r| r.iter().map(|(g, _)| group_layout(ctx, g).2).fold(0.0, f64::max)).collect();
    54.0 + ctx.sum(&hs) + 12.0 * (hs.len() as f64 - 1.0) + 6.0
}

/// Height of a guest card `w` wide.
#[must_use]
pub fn guest_height(ctx: &Ctx, w: f64, g: &Guest) -> f64 {
    let mut h = 84.0;
    if !g.pools.is_empty() {
        let hs: Vec<f64> = g.pools.iter().map(|p| pool_height(ctx, w - 28.0, p) + 8.0).collect();
        h += ctx.sum(&hs);
    }
    if !g.addons.is_empty() || nz(g.addons_text.as_deref()).is_some() {
        h += 36.0;
    }
    if nz(g.footer.as_deref()).is_some() {
        h += 22.0;
    }
    h
}

/// Narrowest guest card that fits its text.
#[must_use]
#[expect(clippy::cast_precision_loss, reason = "add-on counts are tiny")]
pub fn guest_card_min_width(ctx: &Ctx, g: &Guest) -> f64 {
    let pill = match nz(g.vlan.as_deref()) {
        Some(v) => ctx.w(Some(&ctx.vlan_tag(v)), 10.5, 500, true) + 12.0,
        None => 0.0,
    };
    let a = 60.0
        + (ctx.w(Some(&g.name), 17.0, 700, false) + 14.0 + pill)
            .max(addr_width(ctx, g.ip.as_deref(), g.host.as_deref(), g.internal.as_deref()))
            .max(ctx.w(g.note.as_deref(), 12.5, 400, false))
        + 16.0;
    let b = if g.addons.is_empty() { 0.0 } else { 60.0 + g.addons.len() as f64 * 34.0 + ctx.w(g.addons_text.as_deref(), 12.0, 400, false) + 16.0 };
    a.max(b).max(360.0)
}

// ------------------------------------------------------------------------------------------------ panels
/// Height of the Networks panel.
#[must_use]
#[expect(clippy::cast_precision_loss, reason = "VLAN counts are tiny")]
pub fn vlan_table_height(lab: &Lab) -> f64 {
    70.0 + lab.vlans.len() as f64 * VLAN_ROW
}

/// Narrowest Networks panel that fits every row.
#[must_use]
pub fn vlan_table_min_width(ctx: &Ctx) -> f64 {
    let widest = ctx
        .lab
        .vlans
        .iter()
        .map(|v| {
            (128.0 - 32.0 + ctx.w(Some(&v.name), 15.5, 700, false) + 24.0 + ctx.w(v.subnet.as_deref(), 13.5, 500, true))
                .max(ctx.w(v.note.as_deref(), 12.0, 400, false))
        })
        .fold(0.0, f64::max);
    widest + 32.0 + 28.0 + 14.0
}

/// Legend entries this inventory needs, in a fixed order.
#[must_use]
pub fn legend_rows(lab: &Lab) -> Vec<&'static str> {
    let ports: Vec<&Port> = lab.switches.iter().flat_map(|s| s.ports.iter()).collect();
    let guests: Vec<&Guest> = lab
        .servers
        .iter()
        .flat_map(|s| s.guests.iter().chain(s.zones.iter().flat_map(|z| z.groups.iter().flat_map(|g| g.guests.iter()))))
        .collect();
    let has = |s: &Option<String>| nz(s.as_deref()).is_some();
    let used = [
        ("trunk", ports.iter().any(|p| !p.tagged.is_empty())),
        ("access", ports.iter().any(|p| has(&p.untagged) && p.tagged.is_empty() && !p.unused())),
        ("wan", lab.isp.is_some() || lab.firewall.is_some()),
        ("kvm", lab.devices.iter().any(|d| has(&d.console))),
        ("net", lab.remote.is_some() || lab.internet.as_ref().is_some_and(|i| !i.cloud_services.is_empty())),
        ("speed", ports.iter().any(|p| has(&p.speed))),
        ("public", guests.iter().any(|g| has(&g.host)) || guests.iter().flat_map(|g| g.apps.iter()).any(|a| has(&a.host))),
        (
            "internal",
            guests.iter().any(|g| has(&g.internal))
                || lab.devices.iter().any(|d| has(&d.internal))
                || lab.servers.iter().any(|s| has(&s.internal))
                || lab.switches.iter().any(|s| has(&s.internal)),
        ),
        ("lan", guests.iter().any(|g| g.exposure == "local" && has(&g.host))),
        ("ticks", !ports.is_empty()),
        ("share", lab.flows.iter().any(|f| !f.shares.is_empty())),
    ];
    used.into_iter().filter_map(|(k, on)| on.then_some(k)).collect()
}

/// Height of the legend panel.
#[must_use]
#[expect(clippy::cast_precision_loss, reason = "row counts are tiny")]
pub fn legend_height(lab: &Lab) -> f64 {
    52.0 + legend_rows(lab).len() as f64 * LEGEND_ROW + 8.0
}

/// Height of the "Open to the internet" panel.
#[must_use]
#[expect(clippy::cast_precision_loss, reason = "forward counts are tiny")]
pub fn forwards_height(lab: &Lab) -> f64 {
    84.0 + lab.port_forwards.len() as f64 * FWD_ROW
}

/// Width of the remote access card.
#[must_use]
pub fn remote_width(ctx: &Ctx, r: &Item) -> f64 {
    REMOTE_W.max(66.0 + ctx.w(Some(&r.name), 18.0, 700, false).max(ctx.w(r.note.as_deref(), 13.0, 400, false)) + 20.0)
}

// SSIDs on an access point -----------------------------------------------------------------------------------------
/// SSIDs shown on a device: those naming it as `ap`, else (unassigned ones) on the first access point.
#[must_use]
pub fn ssids_for<'a>(lab: &'a Lab, device_id: &str) -> Vec<&'a Ssid> {
    let first_ap = lab.devices.iter().find(|d| d.type_.as_deref().unwrap_or("").to_lowercase().contains("access point")).map(|d| d.id.as_str());
    lab.ssids.iter().filter(|s| nz(s.ap.as_deref()).or(first_ap) == Some(device_id)).collect()
}

/// Height of an SSID list.
#[must_use]
#[expect(clippy::cast_precision_loss, reason = "SSID counts are tiny")]
pub fn ssid_height(ssids: &[&Ssid]) -> f64 {
    if ssids.is_empty() {
        0.0
    } else {
        22.0 + ssids.len() as f64 * 17.0 + 8.0
    }
}
