//! The homelab inventory: typed model, loading from plain data and validation. A port of
//! `spinagram/homelab/inventory.py` (without `from_reference` and `dump`, which stay in Python): the same keys, the
//! same normalisation and the same error messages.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::{invalid, Res};
use crate::py::{isdigit, num_str_f, repr_str, show, strip, Data, NONE_TEXT};

/// Link speeds a port may declare.
pub const SPEEDS: [&str; 4] = ["10G", "2.5G", "1G", "100M"];

/// Top-level keys of a diagram file that are not part of the inventory (`load` skips them).
pub const DIAGRAM_KEYS: [&str; 11] =
    ["type", "id", "title", "subtitle", "theme", "css", "stylesheets", "category", "tags", "output", "requires"];

fn d_title() -> String {
    "My Homelab".into()
}
fn d_mode() -> String {
    "dark".into()
}
fn d_placeholder() -> String {
    "redacted.com".into()
}
fn d_color() -> String {
    "#79c0ff".into()
}
fn d_rj45() -> String {
    "rj45".into()
}
fn d_firewall_id() -> String {
    "firewall".into()
}
fn d_wan_speed() -> String {
    "1G".into()
}
fn d_switch_id() -> String {
    "switch".into()
}
#[expect(clippy::unnecessary_wraps, reason = "serde default of an `Option` field")]
fn d_switch_type() -> Option<String> {
    Some("switch".into())
}
fn d_proto() -> String {
    "TCP".into()
}
fn d_hdd() -> String {
    "hdd".into()
}
fn d_one() -> i64 {
    1
}
fn d_ct() -> String {
    "CT".into()
}
fn d_public() -> String {
    "public".into()
}
fn d_warn() -> f64 {
    85.0
}
#[expect(clippy::unnecessary_wraps, reason = "serde default of an `Option` field")]
fn d_server_type() -> Option<String> {
    Some("server".into())
}

/// Title, date, watermark, shown domain and colour mode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    /// Diagram title.
    #[serde(default = "d_title")]
    pub title: String,
    /// Date line, top right.
    pub date: Option<String>,
    /// Watermark, top right.
    pub watermark: Option<String>,
    /// Public domain: `{domain}` in texts and the host part of public hostnames.
    pub domain: Option<String>,
    /// `dark` or `light`.
    #[serde(default = "d_mode")]
    pub mode: String,
}

impl Default for Meta {
    fn default() -> Self {
        Meta { title: d_title(), date: None, watermark: None, domain: None, mode: d_mode() }
    }
}

/// What the redacted rendering hides.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Redact {
    /// Replace the domain by the placeholder.
    #[serde(default)]
    pub domain: bool,
    /// The shown domain when redacting.
    #[serde(default = "d_placeholder")]
    pub domain_placeholder: String,
    /// Replace SSID names by their `redacted` text.
    #[serde(default)]
    pub ssid_names: bool,
}

impl Default for Redact {
    fn default() -> Self {
        Redact { domain: false, domain_placeholder: d_placeholder(), ssid_names: false }
    }
}

/// A network (VLAN).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Vlan {
    /// Key ports and guests refer to.
    pub key: String,
    /// Name shown in the Networks table.
    pub name: String,
    /// Tag shown in the table; default `VLAN <key>` (or the key when it is not a number).
    pub tag: Option<String>,
    /// Subnet.
    pub subnet: Option<String>,
    /// Colour.
    #[serde(default = "d_color")]
    pub color: String,
    /// Note.
    pub note: Option<String>,
}

impl Default for Vlan {
    fn default() -> Self {
        Vlan { key: String::new(), name: String::new(), tag: None, subnet: None, color: d_color(), note: None }
    }
}

/// A small named entry with an icon: a cloud service, a firewall service, the remote access card.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Item {
    /// Name.
    pub name: String,
    /// Icon name.
    pub icon: Option<String>,
    /// Note.
    pub note: Option<String>,
}

/// Down and up speed of the internet line.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Speed {
    /// Download speed.
    pub down: Option<String>,
    /// Upload speed.
    pub up: Option<String>,
}

/// The internet cloud.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Internet {
    /// Note under the title.
    pub note: Option<String>,
    /// Line speed.
    #[serde(default)]
    pub speed: Speed,
    /// Cloud services listed on the right.
    #[serde(default)]
    pub cloud_services: Vec<Item>,
}

/// A hardware part of a firewall or server.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Hw {
    /// Small caps label.
    pub label: String,
    /// Bold value.
    pub value: String,
    /// Icon name.
    pub icon: Option<String>,
    /// Sub line.
    pub sub: Option<String>,
}

/// A jack on the ISP box.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IspPort {
    /// Unique port name.
    pub name: String,
    /// Text above the jack; default the name.
    pub label: Option<String>,
    /// `rj45`, `coax` or `sfp`.
    #[serde(default = "d_rj45")]
    pub kind: String,
    /// Text under the jack.
    pub note: Option<String>,
}

impl Default for IspPort {
    fn default() -> Self {
        IspPort { name: String::new(), label: None, kind: d_rj45(), note: None }
    }
}

/// The ISP box.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Isp {
    /// Name.
    pub name: String,
    /// Type shown in the tab.
    #[serde(rename = "type")]
    pub type_: Option<String>,
    /// Model.
    pub model: Option<String>,
    /// Address.
    pub ip: Option<String>,
    /// Operating system.
    pub os: Option<String>,
    /// Icon names.
    #[serde(default)]
    pub icons: Vec<String>,
    /// An ISP box you do not manage: small card, no port row.
    #[serde(default)]
    pub stub: bool,
    /// Jacks.
    #[serde(default)]
    pub ports: Vec<IspPort>,
    /// Name of the port the firewall is plugged into.
    pub firewall_port: Option<String>,
    /// Network the WAN cable belongs to (colour).
    pub vlan: Option<String>,
}

/// The firewall / router.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Firewall {
    /// Name.
    pub name: String,
    /// Id cables refer to.
    #[serde(default = "d_firewall_id")]
    pub id: String,
    /// Type shown in the tab.
    #[serde(rename = "type")]
    pub type_: Option<String>,
    /// Model.
    pub model: Option<String>,
    /// Address.
    pub ip: Option<String>,
    /// Internal DNS name.
    pub internal: Option<String>,
    /// Operating system.
    pub os: Option<String>,
    /// Icon names.
    #[serde(default)]
    pub icons: Vec<String>,
    /// WAN address.
    pub wan_ip: Option<String>,
    /// WAN link speed.
    #[serde(default = "d_wan_speed")]
    pub wan_speed: String,
    /// Hardware parts.
    #[serde(default)]
    pub hw: Vec<Hw>,
    /// Services running on it.
    #[serde(default)]
    pub services: Vec<Item>,
}

impl Default for Firewall {
    fn default() -> Self {
        Firewall {
            name: String::new(),
            id: d_firewall_id(),
            type_: None,
            model: None,
            ip: None,
            internal: None,
            os: None,
            icons: Vec::new(),
            wan_ip: None,
            wan_speed: d_wan_speed(),
            hw: Vec::new(),
            services: Vec::new(),
        }
    }
}

/// A switch port.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Port {
    /// Port name, unique on its switch.
    pub name: String,
    /// What it is cabled to: a device, server or switch id or name, `firewall`, `free`, `rescue` or a label.
    pub to: Option<String>,
    /// Label under the port instead of `to`.
    pub short: Option<String>,
    /// `10G`, `2.5G`, `1G` or `100M`.
    pub speed: Option<String>,
    /// Untagged VLAN key.
    pub untagged: Option<String>,
    /// Tagged VLAN keys.
    #[serde(default)]
    pub tagged: Vec<String>,
    /// `rj45` or `sfp`; default from the name (`sfp*`).
    pub kind: Option<String>,
}

impl Port {
    /// Is this an SFP cage?
    #[must_use]
    pub fn is_sfp(&self) -> bool {
        match self.kind.as_deref().filter(|k| !k.is_empty()) {
            Some(k) => k == "sfp",
            None => self.name.to_lowercase().starts_with("sfp"),
        }
    }

    /// Is it free (or reserved), so nothing is plugged in?
    #[must_use]
    pub fn unused(&self) -> bool {
        matches!(self.to.as_deref().unwrap_or("").to_lowercase().as_str(), "" | "free" | "rescue")
    }
}

/// A switch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Switch {
    /// Name.
    pub name: String,
    /// Id cables refer to.
    #[serde(default = "d_switch_id")]
    pub id: String,
    /// Type shown in the tab.
    #[serde(rename = "type", default = "d_switch_type")]
    pub type_: Option<String>,
    /// Model.
    pub model: Option<String>,
    /// Address.
    pub ip: Option<String>,
    /// Internal DNS name.
    pub internal: Option<String>,
    /// Operating system.
    pub os: Option<String>,
    /// Config line.
    pub config: Option<String>,
    /// Icon names.
    #[serde(default)]
    pub icons: Vec<String>,
    /// Ports in order.
    #[serde(default)]
    pub ports: Vec<Port>,
}

impl Default for Switch {
    fn default() -> Self {
        Switch {
            name: String::new(),
            id: d_switch_id(),
            type_: d_switch_type(),
            model: None,
            ip: None,
            internal: None,
            os: None,
            config: None,
            icons: Vec::new(),
            ports: Vec::new(),
        }
    }
}

/// A device on a switch port.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Device {
    /// Id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Type shown in the tab.
    #[serde(rename = "type")]
    pub type_: Option<String>,
    /// Model.
    pub model: Option<String>,
    /// Address.
    pub ip: Option<String>,
    /// Internal DNS name.
    pub internal: Option<String>,
    /// Operating system.
    pub os: Option<String>,
    /// Icon names.
    #[serde(default)]
    pub icons: Vec<String>,
    /// Network.
    pub vlan: Option<String>,
    /// A trunk port.
    #[serde(default)]
    pub trunk: bool,
    /// `<switch id>.<port name>`; default the port whose `to` names this device.
    pub port: Option<String>,
    /// Id of a server this device is the KVM console of.
    pub console: Option<String>,
}

/// A wireless network.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ssid {
    /// Name.
    pub name: String,
    /// Network.
    pub vlan: Option<String>,
    /// PPSK: the password picks the VLAN.
    #[serde(default)]
    pub vlans: Vec<String>,
    /// Text shown when SSID names are redacted.
    pub redacted: Option<String>,
    /// Device id of the access point; default the first device typed `access point`.
    pub ap: Option<String>,
}

/// A port forward.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Forward {
    /// Port.
    pub port: String,
    /// Target.
    pub to: String,
    /// `TCP`, `UDP` or `TCP/UDP`.
    #[serde(default = "d_proto")]
    pub proto: String,
    /// Purpose.
    pub what: Option<String>,
}

impl Default for Forward {
    fn default() -> Self {
        Forward { port: String::new(), to: String::new(), proto: d_proto(), what: None }
    }
}

/// An application in a guest.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct App {
    /// Name.
    pub name: String,
    /// Icon name.
    pub icon: Option<String>,
    /// Public hostname part: `<host>.<domain>`.
    pub host: Option<String>,
    /// Note.
    pub note: Option<String>,
    /// Link.
    pub url: Option<String>,
}

/// A group of disks in a pool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiskGroup {
    /// `hdd`, `ssd` or `nvme`.
    #[serde(default = "d_hdd")]
    pub kind: String,
    /// Number of disks.
    #[serde(default = "d_one")]
    pub count: i64,
    /// Label.
    pub label: Option<String>,
    /// First sub line.
    pub sub: Option<String>,
    /// Second sub line.
    pub sub2: Option<String>,
}

impl Default for DiskGroup {
    fn default() -> Self {
        DiskGroup { kind: d_hdd(), count: 1, label: None, sub: None, sub2: None }
    }
}

/// A storage pool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Pool {
    /// Name.
    pub name: String,
    /// Layout (`RAIDZ2` ...).
    pub layout: Option<String>,
    /// Usage text.
    pub used: Option<String>,
    /// Usage in percent.
    #[serde(default)]
    pub pct: f64,
    /// Percent from which the bar warns.
    #[serde(default = "d_warn")]
    pub warn: f64,
    /// Disk groups.
    #[serde(default)]
    pub groups: Vec<DiskGroup>,
}

impl Default for Pool {
    fn default() -> Self {
        Pool { name: String::new(), layout: None, used: None, pct: 0.0, warn: d_warn(), groups: Vec::new() }
    }
}

/// A VM, container or Kubernetes namespace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Guest {
    /// Id (a number for Proxmox guests).
    pub id: String,
    /// Name.
    pub name: String,
    /// `CT`, `VM` or `ns`.
    #[serde(default = "d_ct")]
    pub kind: String,
    /// Icon names.
    #[serde(default)]
    pub icons: Vec<String>,
    /// Note.
    pub note: Option<String>,
    /// Full address, or `.<octet>` inside a zone.
    pub ip: Option<String>,
    /// Network.
    pub vlan: Option<String>,
    /// Cluster member it runs on.
    pub node: Option<String>,
    /// Public hostname part.
    pub host: Option<String>,
    /// Internal DNS name.
    pub internal: Option<String>,
    /// `public` or `local` (LAN/VPN only).
    #[serde(default = "d_public")]
    pub exposure: String,
    /// Link.
    pub url: Option<String>,
    /// Runs its apps as Docker containers.
    #[serde(default)]
    pub docker: bool,
    /// Apps.
    #[serde(default)]
    pub apps: Vec<App>,
    /// Storage pools.
    #[serde(default)]
    pub pools: Vec<Pool>,
    /// Add-on icons.
    #[serde(default)]
    pub addons: Vec<String>,
    /// Text after the add-on icons.
    pub addons_text: Option<String>,
    /// Badge icon.
    pub badge: Option<String>,
    /// Footer line.
    pub footer: Option<String>,
}

impl Default for Guest {
    fn default() -> Self {
        Guest {
            id: String::new(),
            name: String::new(),
            kind: d_ct(),
            icons: Vec::new(),
            note: None,
            ip: None,
            vlan: None,
            node: None,
            host: None,
            internal: None,
            exposure: d_public(),
            url: None,
            docker: false,
            apps: Vec::new(),
            pools: Vec::new(),
            addons: Vec::new(),
            addons_text: None,
            badge: None,
            footer: None,
        }
    }
}

/// A named group of guests inside a zone.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Group {
    /// Name.
    pub name: String,
    /// Guests.
    #[serde(default)]
    pub guests: Vec<Guest>,
}

/// A VLAN zone inside a server.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Zone {
    /// Network key.
    pub vlan: String,
    /// Note.
    pub note: Option<String>,
    /// Groups.
    #[serde(default)]
    pub groups: Vec<Group>,
}

/// A server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Server {
    /// Id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Type shown in the tab.
    #[serde(rename = "type", default = "d_server_type")]
    pub type_: Option<String>,
    /// Model.
    pub model: Option<String>,
    /// Address.
    pub ip: Option<String>,
    /// Internal DNS name.
    pub internal: Option<String>,
    /// Operating system.
    pub os: Option<String>,
    /// Icon names.
    #[serde(default)]
    pub icons: Vec<String>,
    /// `<switch id>.<port name>`.
    pub port: Option<String>,
    /// Network.
    pub vlan: Option<String>,
    /// Hardware parts.
    #[serde(default)]
    pub hw: Vec<Hw>,
    /// Guests outside the zones.
    #[serde(default)]
    pub guests: Vec<Guest>,
    /// VLAN zones.
    #[serde(default)]
    pub zones: Vec<Zone>,
}

impl Default for Server {
    fn default() -> Self {
        Server {
            id: String::new(),
            name: String::new(),
            type_: d_server_type(),
            model: None,
            ip: None,
            internal: None,
            os: None,
            icons: Vec::new(),
            port: None,
            vlan: None,
            hw: Vec::new(),
            guests: Vec::new(),
            zones: Vec::new(),
        }
    }
}

/// A node of a flow panel.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FlowNode {
    /// Id arrows refer to.
    pub id: String,
    /// Name.
    pub name: String,
    /// Icon name.
    pub icon: Option<String>,
    /// Container id.
    pub ct: Option<String>,
    /// Address.
    pub ip: Option<String>,
    /// Sub line.
    pub sub: Option<String>,
    /// Public hostname part.
    pub host: Option<String>,
}

/// One container running several apps.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FlowStack {
    /// Id.
    pub id: String,
    /// Container id.
    pub ct: Option<String>,
    /// Members.
    #[serde(default)]
    pub nodes: Vec<FlowNode>,
}

/// A storage share of a flow panel.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FlowShare {
    /// Id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Pool it lives on.
    pub pool: Option<String>,
    /// Mount path.
    pub mounts: Option<String>,
    /// Badge.
    pub badge: Option<String>,
}

/// A flow explainer panel.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Flow {
    /// Title.
    pub title: String,
    /// Note under the title.
    pub note: Option<String>,
    /// Nodes.
    #[serde(default)]
    pub nodes: Vec<FlowNode>,
    /// Stacks.
    #[serde(default)]
    pub stacks: Vec<FlowStack>,
    /// Shares.
    #[serde(default)]
    pub shares: Vec<FlowShare>,
    /// Arrows, `a -> b: label`.
    #[serde(default)]
    pub edges: Vec<String>,
    /// Grid of node, stack and share ids (`null`: an empty cell).
    #[serde(default)]
    pub rows: Vec<Vec<Option<String>>>,
}

/// A homelab inventory.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Lab {
    /// Title, date, domain, mode.
    #[serde(default)]
    pub meta: Meta,
    /// Redaction switches.
    #[serde(default)]
    pub redact: Redact,
    /// Networks.
    #[serde(default)]
    pub vlans: Vec<Vlan>,
    /// The internet cloud.
    pub internet: Option<Internet>,
    /// The remote access card.
    pub remote: Option<Item>,
    /// The ISP box.
    pub isp: Option<Isp>,
    /// The firewall.
    pub firewall: Option<Firewall>,
    /// Switches; the first is the core switch.
    #[serde(default)]
    pub switches: Vec<Switch>,
    /// Devices.
    #[serde(default)]
    pub devices: Vec<Device>,
    /// Wireless networks.
    #[serde(default)]
    pub ssids: Vec<Ssid>,
    /// Port forwards.
    #[serde(default)]
    pub port_forwards: Vec<Forward>,
    /// Servers.
    #[serde(default)]
    pub servers: Vec<Server>,
    /// Flow panels.
    #[serde(default)]
    pub flows: Vec<Flow>,
}

impl Lab {
    /// The VLAN with this key.
    #[must_use]
    pub fn vlan(&self, key: &str) -> Option<&Vlan> {
        self.vlans.iter().find(|v| v.key == key)
    }
}

// ------------------------------------------------------------------------------------- generic loading from data
const PREFIX: &str = "homelab inventory: ";

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_owned()
    } else {
        format!("{path}.{key}")
    }
}

fn or_inventory(path: &str) -> &str {
    if path.is_empty() {
        "the inventory"
    } else {
        path
    }
}

fn mapping<'a>(d: &'a Data, path: &str, names: &[&str]) -> Res<&'a [(String, Data)]> {
    let Data::Map(kv) = d else {
        return invalid(format!("{PREFIX}{path} must be a mapping"));
    };
    if let Some(unknown) = kv.iter().map(|(k, _)| k.as_str()).filter(|k| !names.contains(k)).min() {
        return invalid(format!("{PREFIX}unknown key {} in {}", repr_str(unknown), or_inventory(path)));
    }
    Ok(kv)
}

/// `_build(str, data)`: numbers become their text, containers their `str()`.
fn text(d: &Data) -> Option<String> {
    match d {
        Data::Null => None,
        Data::Int(i) => Some(i.to_string()),
        Data::Float(f) => Some(num_str_f(*f)),
        other => Some(other.py_str()),
    }
}

thread_local! {
    /// The first `null` found where the model needs text. Python stores `None` there and goes on (it crashes later or
    /// not at all); the Rust model has no such value, so loading finishes (reporting Python's own errors first) and
    /// only then rejects the inventory with this message.
    static NULL_TEXT: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn not_null<T>(path: &str) -> Res<T> {
    invalid(format!("{PREFIX}{path} must not be null"))
}

#[expect(clippy::unnecessary_wraps, reason = "same signature as the other field builders")]
fn s_req(d: &Data, path: &str) -> Res<String> {
    Ok(text(d).unwrap_or_else(|| {
        NULL_TEXT.with_borrow_mut(|n| {
            n.get_or_insert_with(|| format!("{PREFIX}{path} must not be null"));
        });
        NONE_TEXT.to_owned()
    }))
}

#[expect(clippy::unnecessary_wraps, reason = "same signature as the other field builders")]
fn s_opt(d: &Data, _path: &str) -> Res<Option<String>> {
    Ok(text(d))
}

#[expect(clippy::unnecessary_wraps, reason = "same signature as the other field builders")]
fn b_val(d: &Data, _path: &str) -> Res<bool> {
    Ok(d.truthy())
}

fn list<T>(d: &Data, path: &str, f: impl Fn(&Data, &str) -> Res<T>) -> Res<Vec<T>> {
    match d {
        Data::Null => Ok(Vec::new()),
        Data::List(xs) => xs.iter().enumerate().map(|(i, v)| f(v, &format!("{path}[{i}]"))).collect(),
        _ => invalid(format!("{PREFIX}{path} must be a list")),
    }
}

fn strs(d: &Data, path: &str) -> Res<Vec<String>> {
    list(d, path, s_req)
}

/// A list of keys: a `null` item reads as the text `None`, like `_strs` after `_build`.
fn keys(d: &Data, path: &str) -> Res<Vec<String>> {
    list(d, path, |e, _| Ok(text(e).unwrap_or_else(|| "None".into())))
}

fn opt<T>(d: &Data, path: &str, f: impl Fn(&Data, &str) -> Res<T>) -> Res<Option<T>> {
    if matches!(d, Data::Null) {
        Ok(None)
    } else {
        f(d, path).map(Some)
    }
}

#[expect(clippy::cast_precision_loss, reason = "Python's float(int) rounds the same way")]
fn to_f64(d: &Data, path: &str) -> Res<f64> {
    match d {
        Data::Int(i) => Ok(*i as f64),
        Data::Float(f) => Ok(*f),
        Data::Bool(b) => Ok(f64::from(u8::from(*b))),
        Data::Str(s) => strip(s)
            .parse::<f64>()
            .or_else(|_| invalid(format!("could not convert string to float: {}", repr_str(s)))),
        Data::Null => not_null(path),
        other => invalid(format!("{PREFIX}{path}: float() argument must be a string or a real number, not {}", other.type_name())),
    }
}

#[expect(clippy::cast_possible_truncation, reason = "int(float) truncates toward zero")]
fn to_i64(d: &Data, path: &str) -> Res<i64> {
    match d {
        Data::Int(i) => i64::try_from(*i).or_else(|_| invalid(format!("{PREFIX}{path}: integer out of range"))),
        Data::Float(f) if f.is_finite() => Ok(f.trunc() as i64),
        Data::Float(f) => invalid(format!("cannot convert float {} to integer", if f.is_nan() { "NaN" } else { "infinity" })),
        Data::Bool(b) => Ok(i64::from(*b)),
        Data::Str(s) => strip(s)
            .parse::<i64>()
            .or_else(|_| invalid(format!("invalid literal for int() with base 10: {}", repr_str(s)))),
        Data::Null => not_null(path),
        other => invalid(format!("{PREFIX}{path}: int() argument must be a string or a real number, not {}", other.type_name())),
    }
}

impl Data {
    fn type_name(&self) -> &'static str {
        match self {
            Data::Null => "'NoneType'",
            Data::Bool(_) => "'bool'",
            Data::Int(_) => "'int'",
            Data::Float(_) => "'float'",
            Data::Str(_) => "'str'",
            Data::List(_) => "'list'",
            Data::Map(_) => "'dict'",
        }
    }
}

/// Builds a struct from a mapping in the order of its keys (as `_build` does, so the first bad key reports), then
/// checks the required ones in declaration order.
macro_rules! record {
    ($d:expr, $path:expr, $ty:ty, [$($req:literal),*], { $($f:ident : $key:literal => $b:expr),* $(,)? }) => {{
        let names: &[&str] = &[$($key),*];
        let map = mapping($d, $path, names)?;
        let mut out = <$ty>::default();
        let mut present: Vec<&str> = Vec::new();
        for (k, v) in map {
            let p = join($path, k);
            match k.as_str() {
                $( $key => { out.$f = ($b)(v, p.as_str())?; } )*
                _ => {}
            }
            present.push(k.as_str());
        }
        $( if !present.contains(&$req) {
            return invalid(format!("{PREFIX}{} is missing {}", or_inventory($path), repr_str($req)));
        } )*
        out
    }};
}

fn vlan(d: &Data, path: &str) -> Res<Vlan> {
    Ok(record!(d, path, Vlan, ["key", "name"], {
        key: "key" => s_req, name: "name" => s_req, tag: "tag" => s_opt, subnet: "subnet" => s_opt,
        color: "color" => s_req, note: "note" => s_opt,
    }))
}

fn item(d: &Data, path: &str) -> Res<Item> {
    Ok(record!(d, path, Item, ["name"], { name: "name" => s_req, icon: "icon" => s_opt, note: "note" => s_opt }))
}

fn speed(d: &Data, path: &str) -> Res<Speed> {
    Ok(record!(d, path, Speed, [], { down: "down" => s_opt, up: "up" => s_opt }))
}

fn internet(d: &Data, path: &str) -> Res<Internet> {
    Ok(record!(d, path, Internet, [], {
        note: "note" => s_opt, speed: "speed" => speed,
        cloud_services: "cloud_services" => |d: &Data, p: &str| list(d, p, item),
    }))
}

fn hw(d: &Data, path: &str) -> Res<Hw> {
    Ok(record!(d, path, Hw, ["label", "value"], {
        label: "label" => s_req, value: "value" => s_req, icon: "icon" => s_opt, sub: "sub" => s_opt,
    }))
}

fn isp_port(d: &Data, path: &str) -> Res<IspPort> {
    Ok(record!(d, path, IspPort, ["name"], {
        name: "name" => s_req, label: "label" => s_opt, kind: "kind" => s_req, note: "note" => s_opt,
    }))
}

fn isp(d: &Data, path: &str) -> Res<Isp> {
    Ok(record!(d, path, Isp, ["name"], {
        name: "name" => s_req, type_: "type" => s_opt, model: "model" => s_opt, ip: "ip" => s_opt, os: "os" => s_opt,
        icons: "icons" => strs, stub: "stub" => b_val, ports: "ports" => |d: &Data, p: &str| list(d, p, isp_port),
        firewall_port: "firewall_port" => s_opt, vlan: "vlan" => s_opt,
    }))
}

fn firewall(d: &Data, path: &str) -> Res<Firewall> {
    Ok(record!(d, path, Firewall, ["name"], {
        name: "name" => s_req, id: "id" => s_req, type_: "type" => s_opt, model: "model" => s_opt, ip: "ip" => s_opt,
        internal: "internal" => s_opt, os: "os" => s_opt, icons: "icons" => strs, wan_ip: "wan_ip" => s_opt,
        wan_speed: "wan_speed" => s_req, hw: "hw" => |d: &Data, p: &str| list(d, p, hw),
        services: "services" => |d: &Data, p: &str| list(d, p, item),
    }))
}

fn port(d: &Data, path: &str) -> Res<Port> {
    Ok(record!(d, path, Port, ["name"], {
        name: "name" => s_req, to: "to" => s_opt, short: "short" => s_opt, speed: "speed" => s_opt,
        untagged: "untagged" => s_opt, tagged: "tagged" => keys, kind: "kind" => s_opt,
    }))
}

fn switch(d: &Data, path: &str) -> Res<Switch> {
    Ok(record!(d, path, Switch, ["name"], {
        name: "name" => s_req, id: "id" => s_req, type_: "type" => s_opt, model: "model" => s_opt, ip: "ip" => s_opt,
        internal: "internal" => s_opt, os: "os" => s_opt, config: "config" => s_opt, icons: "icons" => strs,
        ports: "ports" => |d: &Data, p: &str| list(d, p, port),
    }))
}

fn device(d: &Data, path: &str) -> Res<Device> {
    Ok(record!(d, path, Device, ["id", "name"], {
        id: "id" => s_req, name: "name" => s_req, type_: "type" => s_opt, model: "model" => s_opt, ip: "ip" => s_opt,
        internal: "internal" => s_opt, os: "os" => s_opt, icons: "icons" => strs, vlan: "vlan" => s_opt,
        trunk: "trunk" => b_val, port: "port" => s_opt, console: "console" => s_opt,
    }))
}

fn ssid(d: &Data, path: &str) -> Res<Ssid> {
    Ok(record!(d, path, Ssid, ["name"], {
        name: "name" => s_req, vlan: "vlan" => s_opt, vlans: "vlans" => keys, redacted: "redacted" => s_opt,
        ap: "ap" => s_opt,
    }))
}

fn forward(d: &Data, path: &str) -> Res<Forward> {
    Ok(record!(d, path, Forward, ["port", "to"], {
        port: "port" => s_req, to: "to" => s_req, proto: "proto" => s_req, what: "what" => s_opt,
    }))
}

fn app(d: &Data, path: &str) -> Res<App> {
    Ok(record!(d, path, App, ["name"], {
        name: "name" => s_req, icon: "icon" => s_opt, host: "host" => s_opt, note: "note" => s_opt, url: "url" => s_opt,
    }))
}

fn disk_group(d: &Data, path: &str) -> Res<DiskGroup> {
    Ok(record!(d, path, DiskGroup, [], {
        kind: "kind" => s_req, count: "count" => to_i64, label: "label" => s_opt, sub: "sub" => s_opt,
        sub2: "sub2" => s_opt,
    }))
}

fn pool(d: &Data, path: &str) -> Res<Pool> {
    Ok(record!(d, path, Pool, ["name"], {
        name: "name" => s_req, layout: "layout" => s_opt, used: "used" => s_opt, pct: "pct" => to_f64,
        warn: "warn" => to_f64, groups: "groups" => |d: &Data, p: &str| list(d, p, disk_group),
    }))
}

fn guest(d: &Data, path: &str) -> Res<Guest> {
    Ok(record!(d, path, Guest, ["id", "name"], {
        id: "id" => s_req, name: "name" => s_req, kind: "kind" => s_req, icons: "icons" => strs, note: "note" => s_opt,
        ip: "ip" => s_opt, vlan: "vlan" => s_opt, node: "node" => s_opt, host: "host" => s_opt,
        internal: "internal" => s_opt, exposure: "exposure" => s_req, url: "url" => s_opt, docker: "docker" => b_val,
        apps: "apps" => |d: &Data, p: &str| list(d, p, app), pools: "pools" => |d: &Data, p: &str| list(d, p, pool),
        addons: "addons" => strs, addons_text: "addons_text" => s_opt, badge: "badge" => s_opt, footer: "footer" => s_opt,
    }))
}

fn group(d: &Data, path: &str) -> Res<Group> {
    Ok(record!(d, path, Group, ["name"], {
        name: "name" => s_req, guests: "guests" => |d: &Data, p: &str| list(d, p, guest),
    }))
}

fn zone(d: &Data, path: &str) -> Res<Zone> {
    Ok(record!(d, path, Zone, ["vlan"], {
        vlan: "vlan" => s_req, note: "note" => s_opt, groups: "groups" => |d: &Data, p: &str| list(d, p, group),
    }))
}

fn server(d: &Data, path: &str) -> Res<Server> {
    Ok(record!(d, path, Server, ["id", "name"], {
        id: "id" => s_req, name: "name" => s_req, type_: "type" => s_opt, model: "model" => s_opt, ip: "ip" => s_opt,
        internal: "internal" => s_opt, os: "os" => s_opt, icons: "icons" => strs, port: "port" => s_opt,
        vlan: "vlan" => s_opt, hw: "hw" => |d: &Data, p: &str| list(d, p, hw),
        guests: "guests" => |d: &Data, p: &str| list(d, p, guest), zones: "zones" => |d: &Data, p: &str| list(d, p, zone),
    }))
}

fn flow_node(d: &Data, path: &str) -> Res<FlowNode> {
    Ok(record!(d, path, FlowNode, ["id", "name"], {
        id: "id" => s_req, name: "name" => s_req, icon: "icon" => s_opt, ct: "ct" => s_opt, ip: "ip" => s_opt,
        sub: "sub" => s_opt, host: "host" => s_opt,
    }))
}

fn flow_stack(d: &Data, path: &str) -> Res<FlowStack> {
    Ok(record!(d, path, FlowStack, ["id"], {
        id: "id" => s_req, ct: "ct" => s_opt, nodes: "nodes" => |d: &Data, p: &str| list(d, p, flow_node),
    }))
}

fn flow_share(d: &Data, path: &str) -> Res<FlowShare> {
    Ok(record!(d, path, FlowShare, ["id", "name"], {
        id: "id" => s_req, name: "name" => s_req, pool: "pool" => s_opt, mounts: "mounts" => s_opt,
        badge: "badge" => s_opt,
    }))
}

fn flow(d: &Data, path: &str) -> Res<Flow> {
    fn row(d: &Data, p: &str) -> Res<Vec<Option<String>>> {
        list(d, p, s_opt)
    }
    Ok(record!(d, path, Flow, ["title"], {
        title: "title" => s_req, note: "note" => s_opt, nodes: "nodes" => |d: &Data, p: &str| list(d, p, flow_node),
        stacks: "stacks" => |d: &Data, p: &str| list(d, p, flow_stack),
        shares: "shares" => |d: &Data, p: &str| list(d, p, flow_share), edges: "edges" => strs,
        rows: "rows" => |d: &Data, p: &str| list(d, p, row),
    }))
}

fn meta(d: &Data, path: &str) -> Res<Meta> {
    Ok(record!(d, path, Meta, [], {
        title: "title" => s_req, date: "date" => s_opt, watermark: "watermark" => s_opt, domain: "domain" => s_opt,
        mode: "mode" => s_req,
    }))
}

fn redact(d: &Data, path: &str) -> Res<Redact> {
    Ok(record!(d, path, Redact, [], {
        domain: "domain" => b_val, domain_placeholder: "domain_placeholder" => s_req, ssid_names: "ssid_names" => b_val,
    }))
}

fn lab(d: &Data, path: &str) -> Res<Lab> {
    Ok(record!(d, path, Lab, [], {
        meta: "meta" => meta, redact: "redact" => redact, vlans: "vlans" => |d: &Data, p: &str| list(d, p, vlan),
        internet: "internet" => |d: &Data, p: &str| opt(d, p, internet),
        remote: "remote" => |d: &Data, p: &str| opt(d, p, item), isp: "isp" => |d: &Data, p: &str| opt(d, p, isp),
        firewall: "firewall" => |d: &Data, p: &str| opt(d, p, firewall),
        switches: "switches" => |d: &Data, p: &str| list(d, p, switch),
        devices: "devices" => |d: &Data, p: &str| list(d, p, device),
        ssids: "ssids" => |d: &Data, p: &str| list(d, p, ssid),
        port_forwards: "port_forwards" => |d: &Data, p: &str| list(d, p, forward),
        servers: "servers" => |d: &Data, p: &str| list(d, p, server),
        flows: "flows" => |d: &Data, p: &str| list(d, p, flow),
    }))
}

/// A validated [`Lab`] from plain data (`inventory.load`). The diagram keys (`type`, `id`, `title`, `theme`, ...)
/// are ignored.
///
/// # Errors
///
/// [`crate::Error::Invalid`] with Python's message when the data is not a valid inventory.
pub fn load(data: &Data) -> Res<Lab> {
    let filtered = match data {
        Data::Map(kv) => Data::Map(kv.iter().filter(|(k, _)| !DIAGRAM_KEYS.contains(&k.as_str())).cloned().collect()),
        _ => Data::Map(Vec::new()),
    };
    NULL_TEXT.with_borrow_mut(Option::take);
    let built = lab(&filtered, "");
    let deferred = NULL_TEXT.with_borrow_mut(Option::take);
    let mut lab = built?;
    normalise(&mut lab);
    validate(&lab)?;
    deferred.map_or(Ok(lab), invalid)
}

/// `load` from JSON text (the plain data as JSON).
///
/// # Errors
///
/// [`crate::Error::Json`] for malformed JSON, else as [`load`].
pub fn load_json(json: &str) -> Res<Lab> {
    load(&serde_json::from_str::<Data>(json)?)
}

fn normalise(lab: &mut Lab) {
    for v in &mut lab.vlans {
        if v.tag.as_deref().is_none_or(str::is_empty) {
            v.tag = Some(if isdigit(&v.key) { format!("VLAN {}", v.key) } else { v.key.clone() });
        }
    }
}

// --------------------------------------------------------------------------------------------------- validation
/// `_ref`: the lookup form of a name.
#[must_use]
pub fn ref_key(name: &str) -> String {
    strip(name).to_lowercase()
}

/// Every cable endpoint: id and lower-case name to id (firewall, switches, devices, servers).
#[must_use]
pub fn entity_ids(lab: &Lab) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    let ents = lab
        .firewall
        .iter()
        .map(|f| (&f.name, &f.id))
        .chain(lab.switches.iter().map(|s| (&s.name, &s.id)))
        .chain(lab.devices.iter().map(|d| (&d.name, &d.id)))
        .chain(lab.servers.iter().map(|s| (&s.name, &s.id)));
    for (name, id) in ents {
        out.entry(ref_key(name)).or_insert_with(|| id.clone());
        out.insert(ref_key(id), id.clone());
    }
    out
}

/// Entity id to (switch id, port name) of the switch port it is cabled to. An explicit `port:` on a device or
/// server wins; otherwise the first port whose `to` names the entity. The firewall maps to its first port only.
#[must_use]
pub fn port_links(lab: &Lab) -> IndexMap<String, (String, String)> {
    let ents = entity_ids(lab);
    let mut out: IndexMap<String, (String, String)> = IndexMap::new();
    let explicit = lab.devices.iter().map(|d| (&d.id, &d.port)).chain(lab.servers.iter().map(|s| (&s.id, &s.port)));
    for (id, port) in explicit {
        if let Some(p) = port.as_deref().filter(|p| !p.is_empty()) {
            let (sw, _, pn) = partition(p);
            out.insert(id.clone(), (sw.to_owned(), pn.to_owned()));
        }
    }
    for s in &lab.switches {
        for p in &s.ports {
            if let Some(eid) = ents.get(&ref_key(p.to.as_deref().unwrap_or(""))) {
                if !eid.is_empty() && *eid != s.id && !out.contains_key(eid) {
                    out.insert(eid.clone(), (s.id.clone(), p.name.clone()));
                }
            }
        }
    }
    out
}

/// `s.partition(".")` as (before, found, after).
fn partition(s: &str) -> (&str, bool, &str) {
    s.split_once('.').map_or((s, false, ""), |(a, b)| (a, true, b))
}

/// The first element that appears more than once.
fn first_dup<'a>(items: &[&'a str]) -> Option<&'a str> {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for i in items {
        *count.entry(i).or_default() += 1;
    }
    items.iter().copied().find(|i| count[i] > 1)
}

/// Checks the inventory (`inventory.validate`).
///
/// # Errors
///
/// [`crate::Error::Invalid`] with the first problem, worded like Python.
#[expect(clippy::too_many_lines, reason = "one pass in Python's check order, so the first error is the same")]
pub fn validate(lab: &Lab) -> Res<()> {
    let keys: Vec<&str> = lab.vlans.iter().map(|v| v.key.as_str()).collect();
    if let Some(dup) = first_dup(&keys) {
        return invalid(format!("{PREFIX}VLAN {} is listed twice", repr_str(dup)));
    }
    let known: HashSet<&str> = keys.iter().copied().collect();
    let vlan_ok = |key: Option<&str>, place: &str| -> Res<()> {
        match key {
            Some(k) if !known.contains(k) => invalid(format!("{PREFIX}{place} uses unknown VLAN {}", repr_str(k))),
            _ => Ok(()),
        }
    };

    let ids: Vec<&str> = lab
        .firewall
        .iter()
        .map(|f| f.id.as_str())
        .chain(lab.switches.iter().map(|s| s.id.as_str()))
        .chain(lab.devices.iter().map(|d| d.id.as_str()))
        .chain(lab.servers.iter().map(|s| s.id.as_str()))
        .collect();
    if let Some(dup) = first_dup(&ids) {
        return invalid(format!("{PREFIX}id {} is used twice", repr_str(dup)));
    }
    let switches: HashMap<&str, &Switch> = lab.switches.iter().map(|s| (s.id.as_str(), s)).collect();
    for s in &lab.switches {
        let names: Vec<&str> = s.ports.iter().map(|p| p.name.as_str()).collect();
        if let Some(dup) = first_dup(&names) {
            return invalid(format!("{PREFIX}switch {} lists port {} twice", repr_str(&s.id), repr_str(dup)));
        }
        for p in &s.ports {
            let place = format!("port {}.{}", show(&s.id), show(&p.name));
            vlan_ok(p.untagged.as_deref(), &place)?;
            for t in &p.tagged {
                vlan_ok(Some(t.as_str()), &place)?;
            }
            if let Some(sp) = p.speed.as_deref() {
                if !SPEEDS.contains(&sp) {
                    return invalid(format!("{PREFIX}port {}.{} speed {}; use {}", show(&s.id), show(&p.name), repr_str(sp), SPEEDS.join(", ")));
                }
            }
        }
    }
    let ends = lab.devices.iter().map(|d| (&d.id, &d.vlan, &d.port)).chain(lab.servers.iter().map(|s| (&s.id, &s.vlan, &s.port)));
    for (id, vlan, port) in ends {
        vlan_ok(vlan.as_deref(), &repr_str(id))?;
        if let Some(p) = port.as_deref().filter(|p| !p.is_empty()) {
            let (sw, _, pn) = partition(p);
            if !switches.get(sw).is_some_and(|s| s.ports.iter().any(|q| q.name == pn)) {
                return invalid(format!("{PREFIX}{} is on port {}, which does not exist", repr_str(id), repr_str(p)));
            }
        }
    }
    let dev_ids: HashSet<&str> = lab.devices.iter().map(|d| d.id.as_str()).collect();
    for s in &lab.ssids {
        let place = format!("SSID {}", repr_str(&s.name));
        vlan_ok(s.vlan.as_deref(), &place)?;
        for v in &s.vlans {
            vlan_ok(Some(v.as_str()), &place)?;
        }
        if let Some(ap) = s.ap.as_deref().filter(|a| !a.is_empty()) {
            if !dev_ids.contains(ap) {
                return invalid(format!("{PREFIX}{place} is on unknown access point {}", repr_str(ap)));
            }
        }
    }
    if let Some(isp) = &lab.isp {
        vlan_ok(isp.vlan.as_deref(), "isp")?;
        if let Some(fp) = isp.firewall_port.as_deref().filter(|p| !p.is_empty()) {
            if !isp.ports.iter().any(|p| p.name == fp) {
                return invalid(format!("{PREFIX}isp firewall_port {} is not one of its ports", repr_str(fp)));
            }
        }
    }
    let server_ids: HashSet<&str> = lab.servers.iter().map(|s| s.id.as_str()).collect();
    for d in &lab.devices {
        if let Some(c) = d.console.as_deref().filter(|c| !c.is_empty()) {
            if !server_ids.contains(c) {
                return invalid(format!("{PREFIX}{} is the console of unknown server {}", repr_str(&d.id), repr_str(c)));
            }
        }
    }
    for srv in &lab.servers {
        let mut seen: HashSet<&str> = HashSet::new();
        let guests = srv.guests.iter().chain(srv.zones.iter().flat_map(|z| z.groups.iter().flat_map(|g| g.guests.iter())));
        for z in &srv.zones {
            vlan_ok(Some(z.vlan.as_str()), &format!("zone of {}", repr_str(&srv.id)))?;
        }
        for g in guests {
            vlan_ok(g.vlan.as_deref(), &format!("guest {} on {}", repr_str(&g.id), repr_str(&srv.id)))?;
            if !seen.insert(g.id.as_str()) {
                return invalid(format!("{PREFIX}server {} has two guests with id {}", repr_str(&srv.id), repr_str(&g.id)));
            }
            if !matches!(g.kind.as_str(), "CT" | "VM" | "ns") {
                return invalid(format!("{PREFIX}guest {} kind {}; use CT, VM or ns", repr_str(&g.id), repr_str(&g.kind)));
            }
            if !matches!(g.exposure.as_str(), "public" | "local") {
                return invalid(format!("{PREFIX}guest {} exposure {}; use public or local", repr_str(&g.id), repr_str(&g.exposure)));
            }
        }
    }
    if !matches!(lab.meta.mode.as_str(), "dark" | "light") {
        return invalid(format!("{PREFIX}meta.mode {}; use dark or light", repr_str(&lab.meta.mode)));
    }
    Ok(())
}

// ------------------------------------------------------------------------------------------------------ schema
/// The JSON Schema of the inventory, as committed in `rust/schema/homelab.schema.json`. Text fields also take a
/// number (YAML reads `vlan: 10` as an integer; the loader turns it into text), and the diagram keys the file may
/// carry next to the inventory are allowed at the top.
///
/// # Errors
///
/// Never in practice: a derived schema always serializes.
pub fn schema_json() -> Result<String, serde_json::Error> {
    let mut schema = serde_json::to_value(schemars::schema_for!(Lab))?;
    widen_text(&mut schema);
    if let Some(props) = schema.get_mut("properties").and_then(serde_json::Value::as_object_mut) {
        for k in DIAGRAM_KEYS {
            props.entry(k).or_insert_with(|| serde_json::json!({ "description": "a diagram key, not part of the inventory" }));
        }
    }
    let mut out = serde_json::to_string_pretty(&schema)?;
    out.push('\n');
    Ok(out)
}

/// `"type": "string"` becomes `["string", "number"]` for every text field (and `"null"` stays where it was).
fn widen_text(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(map) => {
            if let Some(t) = map.get_mut("type") {
                match t {
                    serde_json::Value::String(s) if s == "string" => *t = serde_json::json!(["string", "number"]),
                    serde_json::Value::Array(ts) if ts.iter().any(|x| x == "string") && !ts.iter().any(|x| x == "number") => {
                        ts.insert(1, serde_json::json!("number"));
                    }
                    _ => {}
                }
            }
            for x in map.values_mut() {
                widen_text(x);
            }
        }
        serde_json::Value::Array(xs) => xs.iter_mut().for_each(widen_text),
        _ => {}
    }
}
