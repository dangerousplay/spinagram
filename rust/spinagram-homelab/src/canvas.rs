//! The drawing context of `blocks.Ctx`: palette and colour helpers (`St`), and the element sink (`Cv`) that records
//! what `Ctx` would add to the `Diagram`, in the shape `yaml_io.dump(.., exact=True)` writes it (an ordinary spec:
//! `nodes`, `edges`, `zones`). Fields at their model default are left out, as `dump` does.

#![expect(clippy::many_single_char_names, reason = "geometry names (x, y, w, h, r, s) follow the Python blocks, so the two read side by side")]
#![expect(clippy::too_many_arguments, reason = "the block functions take what the Python ones take: position, size, colours, options")]

use std::cell::RefCell;
use std::fmt::Write as _;
use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{json, Map, Value};
use spinagram_core::color;
use spinagram_core::pyfmt::{g, repr_f64};
use spinagram_core::route::round2;

use crate::blocks::{nz, Ctx, TAB};
use crate::inventory::Lab;
use crate::theme::ThemeJson;

/// Python `str(n)` of a number that is an `int` at its call site (`1`, not `1.0`) or a float.
#[must_use]
pub fn pynum(v: f64) -> String {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{v:.0}")
    } else {
        repr_f64(v)
    }
}

/// Python `round(x, 5)`.
fn round5(x: f64) -> f64 {
    format!("{x:.5}").parse().unwrap_or(x)
}

/// `blocks.ICON_ALIASES`: icon names of the reference inventory to names in the `selfhosted` pack.
fn icon_alias(name: &str) -> &str {
    match name {
        "actual" => "actual-budget",
        "adguard" => "adguard-home",
        "homeassistant" => "home-assistant",
        "matrix-l" => "matrix",
        "matter-l" => "matter",
        "mikrotik-l" => "mikrotik",
        "openwebui-l" => "open-webui",
        "ollama-l" => "ollama",
        "thread-l" => "thread",
        "paperless" => "paperless-ngx",
        "pelican" => "pelican-panel",
        "penpot-l" => "penpot",
        "stirling" => "stirling-pdf",
        "tandoor" => "tandoor-recipes",
        "truenas" => "truenas-scale",
        "windows" => "microsoft-windows",
        other => other,
    }
}

/// Styling and measuring: the palette, the accent limit, cable widths and text widths. All methods take `&self`;
/// a colour that cannot be parsed is remembered and reported once at the end.
pub struct St<'a> {
    /// The measuring context (inventory, fonts, domain).
    pub ctx: &'a Ctx<'a>,
    pal: &'a BTreeMap<String, String>,
    max_lum: Option<f64>,
    speeds: &'a BTreeMap<String, f64>,
    /// Colour of a trunk cable.
    pub trunk_cable: String,
    /// Colour of a trunk cable's core.
    pub trunk_core: String,
    err: RefCell<Option<String>>,
}

impl<'a> St<'a> {
    /// The drawing style of `theme` for `ctx`.
    #[must_use]
    pub fn new(ctx: &'a Ctx<'a>, theme: &'a ThemeJson) -> St<'a> {
        let bg = theme.palette.get("bg").cloned().unwrap_or_else(|| "#0b0f15".into());
        St {
            ctx,
            pal: &theme.palette,
            max_lum: theme.max_luminance,
            speeds: &theme.speeds,
            trunk_cable: theme.trunk_cable.clone().unwrap_or_else(|| "#d5dde6".into()),
            trunk_core: theme.trunk_core.clone().unwrap_or(bg),
            err: RefCell::new(None),
        }
    }

    /// The inventory.
    #[must_use]
    pub fn lab(&self) -> &'a Lab {
        self.ctx.lab
    }

    /// The first colour error, if any colour could not be parsed.
    #[must_use]
    pub fn error(&self) -> Option<String> {
        self.err.borrow().clone()
    }

    fn fail(&self, what: &str) {
        self.err.borrow_mut().get_or_insert_with(|| format!("invalid colour {what}"));
    }

    /// `ctx.c`: a palette colour (magenta when the theme lacks it).
    #[must_use]
    pub fn c(&self, name: &str) -> &str {
        self.pal.get(name).map_or("#ff00ff", String::as_str)
    }

    /// `ctx.accent`.
    #[must_use]
    pub fn accent(&self, colour: &str) -> String {
        match self.max_lum {
            Some(m) => color::darken_to(colour, m).unwrap_or_else(|| {
                self.fail(colour);
                colour.to_lowercase()
            }),
            None => colour.to_lowercase(),
        }
    }

    /// `ctx.vc`: colour of a VLAN (accented for the mode); unknown gives the "unknown" colour.
    #[must_use]
    pub fn vc(&self, key: Option<&str>) -> String {
        match key.and_then(|k| self.lab().vlan(k)) {
            Some(v) => self.accent(&v.color),
            None => self.c("unknown").to_owned(),
        }
    }

    /// `ctx.tint`: `colour` at `alpha` over `over` (default the background).
    #[must_use]
    pub fn tint(&self, colour: &str, alpha: f64, over: Option<&str>) -> String {
        let bg = over.unwrap_or_else(|| self.c("bg"));
        color::mix(colour, bg, alpha).unwrap_or_else(|| {
            self.fail(colour);
            "#ff00ff".into()
        })
    }

    /// Width of `s`.
    #[must_use]
    pub fn w(&self, s: Option<&str>, size: f64, weight: u16, mono: bool) -> f64 {
        self.ctx.w(s, size, weight, mono)
    }

    /// `ctx.fqdn`.
    #[must_use]
    pub fn fqdn(&self, host: &str) -> String {
        self.ctx.fqdn(host)
    }

    /// `ctx.vlan_tag`.
    #[must_use]
    pub fn vlan_tag(&self, key: &str) -> String {
        self.ctx.vlan_tag(key)
    }

    /// `ctx.sub`: fill `{domain}` and apply domain redaction.
    #[must_use]
    pub fn sub(&self, s: &str) -> String {
        let shown = self.ctx.domain.as_deref().filter(|d| !d.is_empty());
        let mut out = s.replace("{domain}", shown.unwrap_or("example.com"));
        if let (Some(real), Some(shown)) = (nz(self.lab().meta.domain.as_deref()), shown) {
            if real != shown {
                out = out.replace(real, shown);
            }
        }
        out
    }

    /// `ctx.hostname`: (text, colour kind, href) of an address's host part. The colour is `true` for the link
    /// colour; `false` for the caller's own colour.
    #[must_use]
    pub fn hostname(&self, host: Option<&str>, internal: Option<&str>, url: Option<&str>) -> Option<(String, bool, Option<String>)> {
        if let Some(h) = nz(host) {
            let name = self.fqdn(h);
            let href = nz(url).map_or_else(|| format!("https://{name}"), str::to_owned);
            return Some((name, true, Some(href)));
        }
        nz(internal).map(|i| (if i.contains('.') { i.to_owned() } else { format!("{i}.internal") }, false, None))
    }

    /// `ctx.peer_name`: the name of the entity a port names by id, else the text itself.
    #[must_use]
    pub fn peer_name(&self, to: Option<&str>) -> Option<String> {
        let to = nz(to).or(to)?;
        let lab = self.lab();
        let names = lab
            .firewall
            .iter()
            .map(|f| (&f.id, &f.name))
            .chain(lab.switches.iter().map(|s| (&s.id, &s.name)))
            .chain(lab.devices.iter().map(|d| (&d.id, &d.name)))
            .chain(lab.servers.iter().map(|s| (&s.id, &s.name)));
        for (id, name) in names {
            if id == to {
                return Some(name.clone());
            }
        }
        Some(to.to_owned())
    }

    /// `ctx.speed_w`.
    #[must_use]
    pub fn speed_w(&self, speed: Option<&str>) -> f64 {
        let key = nz(speed).unwrap_or("1G");
        self.speeds.get(key).or_else(|| self.speeds.get("1G")).copied().unwrap_or(2.4)
    }
}

/// A point or an anchor string: an edge end.
#[derive(Debug, Clone)]
pub enum End {
    /// `id.side@frac`
    Anchor(String),
    /// an absolute point
    At((f64, f64)),
}

/// What `Ctx.rect`, `shape` and friends recorded, plus the id bookkeeping.
#[derive(Default)]
pub struct Sink {
    /// Nodes in `dump` format.
    pub nodes: Vec<Map<String, Value>>,
    /// Edges in `dump` format.
    pub edges: Vec<Map<String, Value>>,
    /// Zones in `dump` format.
    pub zones: Vec<Map<String, Value>>,
    geo: HashMap<String, (f64, f64, f64, f64)>,
    ids: HashSet<String>,
}

fn slug(p: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in p.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.push(c);
        } else {
            dash = true;
        }
    }
    out
}

fn put(m: &mut Map<String, Value>, k: &str, v: Value) {
    m.insert(k.to_owned(), v);
}

/// The drawing canvas: styling plus the sink.
pub struct Cv<'a> {
    /// The style.
    pub st: &'a St<'a>,
    /// The recorded elements.
    pub sink: Sink,
    /// Id of the last shape drawn.
    pub last: Option<String>,
}

impl<'a> Cv<'a> {
    /// A canvas whose ids avoid `reserved` (the ids already in the diagram).
    #[must_use]
    pub fn new(st: &'a St<'a>, reserved: &[String]) -> Cv<'a> {
        let mut sink = Sink::default();
        sink.ids.extend(reserved.iter().cloned());
        Cv { st, sink, last: None }
    }

    /// `ctx.uid(id)`.
    pub fn uid(&mut self, id: &str) -> String {
        let base = format!("hl-{}", slug(id));
        let mut out = base.clone();
        let mut n = 2;
        while self.sink.ids.contains(&out) {
            out = format!("{base}-{n}");
            n += 1;
        }
        self.sink.ids.insert(out.clone());
        out
    }
    fn node(&mut self, id: &str, kind: &str, x: f64, y: f64, w: f64, h: f64, fields: Vec<(&str, Value)>) {
        let mut row = Map::new();
        put(&mut row, "id", json!(id));
        if kind != "box" {
            put(&mut row, "kind", json!(kind));
        }
        let mut at = vec![json!(x), json!(y)];
        if w != 0.0 || h != 0.0 {
            at.extend([json!(w), json!(h)]);
        }
        put(&mut row, "at", Value::Array(at));
        for (k, v) in fields {
            put(&mut row, k, v);
        }
        self.sink.geo.insert(id.to_owned(), (x, y, w, h));
        self.sink.nodes.push(row);
    }

    /// `ctx.rect`: a box with fill and stroke; returns its id.
    pub fn rect(&mut self, id: &str, x: f64, y: f64, w: f64, h: f64, fill: Option<&str>, stroke: Option<&str>, sw: f64, r: f64, dash: Option<&str>, cls: &str) -> String {
        let stroke = nz(stroke);
        let mut css = format!(
            "fill: {}; stroke: {}; stroke-width: {}",
            nz(fill).unwrap_or("none"),
            stroke.unwrap_or("none"),
            if stroke.is_some() { pynum(sw) } else { "0".into() }
        );
        if let Some(d) = dash {
            let _ = write!(css, "; stroke-dasharray: {d}");
        }
        let nid = self.uid(id);
        self.last = Some(nid.clone());
        let class = format!("hl {cls}");
        self.node(
            &nid,
            "box",
            round2(x),
            round2(y),
            round2(w),
            round2(h),
            vec![("radius", json!(r)), ("class", json!(class.trim())), ("css", json!(css))],
        );
        nid
    }

    /// `ctx.shape`: a symbol (`folder`, `jack`, `sfp`, `cloud`, `disk`); `extra` are its own keys.
    pub fn shape(&mut self, kind: &str, id: &str, x: f64, y: f64, w: f64, h: f64, fill: &str, stroke: Option<&str>, sw: f64, cls: &str, extra: Vec<(&str, Value)>) -> String {
        let stroke = nz(stroke);
        let css = format!(
            "fill: {fill}; stroke: {}; stroke-width: {}",
            stroke.unwrap_or("none"),
            if stroke.is_some() { pynum(sw) } else { "0".into() }
        );
        let nid = self.uid(id);
        self.last = Some(nid.clone());
        let class = format!("hl {cls}");
        let mut fields = vec![("class", json!(class.trim())), ("css", json!(css))];
        fields.extend(extra);
        self.node(&nid, kind, round2(x), round2(y), round2(w), round2(h), fields);
        nid
    }

    /// `ctx.ring`: a dashed rounded outline, a zone.
    pub fn ring(&mut self, id: &str, x: f64, y: f64, w: f64, h: f64, colour: &str) {
        let zid = self.uid(id);
        let mut z = Map::new();
        put(&mut z, "id", json!(zid));
        put(&mut z, "dash", json!([3, 3]));
        put(&mut z, "stroke", json!(colour));
        put(&mut z, "stroke_width", json!(1.4));
        put(&mut z, "fill", json!("none"));
        put(&mut z, "header", json!("none"));
        put(&mut z, "class", json!("hl hl-ring"));
        for (k, v) in [("x", x), ("y", y), ("w", w), ("h", h)] {
            put(&mut z, k, json!(round2(v)));
        }
        self.sink.zones.push(z);
    }
    /// A plain zone panel (flow panels): `x` and `w` as given, `h` rounded.
    pub fn zone_panel(&mut self, id: &str, x: f64, y: f64, w: f64, h: f64, fill: &str, stroke: &str) {
        let zid = self.uid(id);
        let mut z = Map::new();
        put(&mut z, "id", json!(zid));
        put(&mut z, "stroke", json!(stroke));
        put(&mut z, "stroke_width", json!(1.4));
        put(&mut z, "fill", json!(fill));
        put(&mut z, "header", json!("none"));
        put(&mut z, "class", json!("hl hl-flow"));
        for (k, v) in [("x", x), ("y", y), ("w", w), ("h", h)] {
            put(&mut z, k, json!(v));
        }
        self.sink.zones.push(z);
    }

    /// `ctx.text`: a free label at (x, y) (the baseline at the anchor). Returns its width.
    pub fn text(&mut self, id: &str, x: f64, y: f64, s: Option<&str>, size: f64, colour: &str, weight: u16, mono: bool, anchor: &str, tracking: f64, href: Option<&str>, inside: Option<&str>, cls: &str) -> f64 {
        let s = self.st.sub(s.unwrap_or(""));
        #[expect(clippy::cast_precision_loss, reason = "text lengths are tiny")]
        let width = self.st.w(Some(&s), size, weight, mono) + tracking * size * s.chars().count() as f64;
        if s.is_empty() {
            return width;
        }
        let align = match anchor {
            "middle" => "center",
            "end" => "right",
            _ => "left",
        };
        let nid = self.uid(id);
        let class = format!("hl {cls}");
        let mut fields = vec![("title", json!(s))];
        if align != "left" {
            fields.push(("align", json!(align)));
        }
        fields.push(("color", json!(colour)));
        fields.push(("class", json!(class.trim())));
        fields.push(("size", json!(size)));
        fields.push(("weight", json!(weight)));
        if mono {
            fields.push(("font", json!("mono")));
        }
        if tracking != 0.0 {
            fields.push(("tracking", json!(tracking)));
        }
        if let Some(h) = href.filter(|h| !h.is_empty()) {
            fields.push(("href", json!(h.trim())));
        }
        if let Some(i) = inside.filter(|i| !i.is_empty()) {
            fields.push(("inside", json!(i)));
        }
        self.node(&nid, "text", round2(x), round2(y), 0.0, 0.0, fields);
        width
    }

    /// Shorthand for the common label: sans, left anchored, no tracking, link or card.
    pub fn label(&mut self, id: &str, x: f64, y: f64, s: Option<&str>, size: f64, colour: &str, weight: u16, inside: Option<&str>) -> f64 {
        self.text(id, x, y, s, size, colour, weight, false, "start", 0.0, None, inside, "")
    }

    /// `ctx.icon`: an icon box (nothing when `name` is empty).
    pub fn icon(&mut self, id: &str, name: Option<&str>, x: f64, y: f64, size: f64, cls: &str) {
        let Some(name) = nz(name) else { return };
        let nid = self.uid(id);
        let class = format!("hl hl-icon {cls}");
        let fields = vec![
            ("icon", json!(icon_alias(name))),
            ("icon_size", json!(size)),
            ("align", json!("center")),
            ("class", json!(class.trim())),
            ("css", json!("fill: none; stroke: none")),
        ];
        self.node(&nid, "box", round2(x), round2(y), size, size, fields);
    }

    /// `ctx.pill`: a rounded tag with its top at `y`. Returns its width.
    pub fn pill(&mut self, id: &str, x: f64, y: f64, s: &str, colour: &str, size: f64, mono: bool, h: f64, pad: f64, anchor: &str, weight: u16, inside: Option<&str>) -> f64 {
        let w = self.st.w(Some(s), size, weight, mono) + 2.0 * pad;
        let x0 = if anchor == "end" { x - w } else { x };
        let fill = self.st.tint(colour, 0.14, Some(self.st.c("panel")));
        self.rect(&format!("{id}-pill"), x0, y, w, h, Some(&fill), Some(colour), 1.0, h / 2.0, None, "");
        self.text(&format!("{id}-pill-t"), x0 + w / 2.0, y + h / 2.0 + size * 0.36, Some(s), size, colour, weight, mono, "middle", 0.0, None, inside, "");
        w
    }

    /// `ctx.anchor`: an edge end bound to a node side at an absolute position.
    #[must_use]
    pub fn anchor(&self, node_id: Option<&str>, side: &str, pos: f64) -> Option<End> {
        let id = node_id?;
        let &(x, y, w, h) = self.sink.geo.get(id)?;
        let frac = if side == "top" || side == "bottom" { (pos - x) / w } else { (pos - y) / h };
        Some(End::Anchor(format!("{id}.{side}@{}", g(round5(frac.clamp(0.0, 1.0))))))
    }

    /// `ctx.line`: a polyline edge without arrowheads (or with `arrow`).
    pub fn line(&mut self, pts: &[(f64, f64)], colour: &str, width: f64, dash: Option<&str>, casing: Option<&str>, casing_w: Option<f64>, radius: f64, cls: &str, src: Option<End>, dst: Option<End>, arrow: &str) {
        if pts.len() < 2 {
            return;
        }
        let pts: Vec<(f64, f64)> = pts.iter().map(|(x, y)| (round2(*x), round2(*y))).collect();
        let mut css = if radius == 0.0 { String::new() } else { format!("corner-radius: {}", pynum(radius)) };
        if let Some(d) = dash {
            let sep = if css.is_empty() { "" } else { "; " };
            let _ = write!(css, "{sep}stroke-dasharray: {d}");
        }
        let end = |e: Option<End>, p: (f64, f64)| match e {
            Some(End::Anchor(s)) => json!(s),
            Some(End::At(p)) => json!([p.0, p.1]),
            None => json!([p.0, p.1]),
        };
        let mut e = Map::new();
        put(&mut e, "from", end(src, pts[0]));
        put(&mut e, "to", end(dst, pts[pts.len() - 1]));
        put(&mut e, "color", json!(colour));
        put(&mut e, "width", json!(round2(width)));
        if pts.len() > 2 {
            put(&mut e, "via", Value::Array(pts[1..pts.len() - 1].iter().map(|p| json!([p.0, p.1])).collect()));
        }
        if arrow != "end" {
            put(&mut e, "arrow", json!(arrow));
        }
        let class = format!("hl {cls}");
        put(&mut e, "class", json!(class.trim()));
        if !css.is_empty() {
            put(&mut e, "css", json!(css));
        }
        if let Some(c) = casing.filter(|c| !c.is_empty()) {
            put(&mut e, "casing", json!(c));
            put(&mut e, "casing_width", json!(round2(casing_w.filter(|w| *w != 0.0).unwrap_or(width + 4.0))));
        }
        self.sink.edges.push(e);
    }

    /// `ctx.tag`: text on a line with a background knock-out. Returns the width.
    pub fn tag(&mut self, id: &str, x: f64, y: f64, s: &str, colour: &str, size: f64, anchor: &str, bg: Option<&str>) -> f64 {
        let w = self.st.w(Some(s), size, 500, true) + 12.0;
        let x0 = if anchor == "middle" {
            x - w / 2.0
        } else if anchor == "start" {
            x
        } else {
            x - w
        };
        let fill = bg.unwrap_or_else(|| self.st.c("bg")).to_owned();
        self.rect(&format!("{id}-bg"), x0, y - size - 2.0, w, size + 9.0, Some(&fill), None, 0.0, 5.0, None, "");
        self.text(id, x0 + w / 2.0, y + 1.0, Some(s), size, colour, 500, true, "middle", 0.0, None, None, "");
        w
    }

    /// `ctx.cable`: width = link speed; access in the VLAN colour, trunks a light cable with a dark core.
    pub fn cable(&mut self, pts: &[(f64, f64)], speed: Option<&str>, vlan: Option<&str>, trunk: bool, bridge: bool, colour: Option<&str>, src: Option<End>, dst: Option<End>) {
        let st = self.st;
        let w = st.speed_w(speed);
        if trunk {
            let tw = w + 3.4;
            if bridge {
                self.line(pts, st.c("bg"), tw + 8.0, None, None, None, 12.0, "hl-cable hl-knockout", src.clone(), dst.clone(), "none");
            }
            self.line(pts, &st.trunk_core, (tw - 4.4).max(1.0), None, Some(&st.trunk_cable), Some(tw), 12.0, "hl-cable hl-trunk", src, dst, "none");
        } else {
            let col = nz(colour).map_or_else(|| st.vc(vlan), str::to_owned);
            let (casing, cw) = if bridge { (Some(st.c("bg")), Some(w + 8.0)) } else { (None, None) };
            self.line(pts, &col, w, None, casing, cw, 10.0, "hl-cable", src, dst, "none");
        }
    }
}

/// `TAB` as the folder tab height value of a shape.
#[must_use]
pub fn tab_h() -> Value {
    json!(TAB)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_slugs_with_counters() {
        assert_eq!(slug("Card-Switch core"), "card-switch-core");
        assert_eq!(slug("-a--b-"), "a-b");
        assert_eq!(slug("日本 x"), "x");
        assert_eq!(pynum(1.0), "1");
        assert_eq!(pynum(1.4), "1.4");
        assert_eq!(round5(0.123_456_7), 0.123_46);
    }
}
