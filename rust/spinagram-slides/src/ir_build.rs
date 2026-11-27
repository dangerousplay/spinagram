//! Paint document to slide IR (design §4.6).
//!
//! One IR node per element that has an `id`. Text nodes of the engine are merged into their element. Borders are
//! recovered from the ring path the engine paints (outer and inner contour), because the engine records what to
//! draw, not the computed border widths.

use std::collections::{BTreeMap, HashMap};

use svgtypes::{SimplePathSegment, SimplifyingPathParser};

use crate::css::CssModel;
use crate::ir::{
    Border, Color, Edge, ExportMode, IrNode, LineStyle, NodeKind, Paint, Radii, Rect, Shadow, SlideIr, Stop, TextRun,
    UnsupportedCss,
};
use crate::layout::{PDrawable, PKind, PPaint, PRole, PShape, PStop, PaintDoc, PaintNode, Rgba};

fn color(c: Rgba) -> Color {
    Color { r: c[0], g: c[1], b: c[2], a: f32::from(c[3]) / 255.0 }
}

fn stops(s: &[PStop]) -> Vec<Stop> {
    s.iter().map(|s| Stop { offset: s.offset, color: color(s.color) }).collect()
}

fn paint(p: &PPaint) -> Paint {
    match p {
        PPaint::Color { color: c } => Paint::Solid { color: color(*c) },
        PPaint::LinearGradient { start, end, stops: s } => {
            // CSS angle: 0 deg points up, clockwise
            let angle = match (start, end) {
                (Some(a), Some(b)) => (b.x - a.x).atan2(a.y - b.y).to_degrees().rem_euclid(360.0),
                _ => 90.0,
            };
            Paint::Linear { angle, stops: stops(s) }
        }
        PPaint::RadialGradient { stops: s } | PPaint::ConicGradient { stops: s } => Paint::Radial { stops: stops(s) },
        PPaint::Pattern { tile: Some(t) } if matches!(**t, PPaint::LinearGradient { .. } | PPaint::RadialGradient { .. } | PPaint::ConicGradient { .. }) => paint(t),
        PPaint::Image {} | PPaint::Pattern { .. } => Paint::Image { src: String::new() },
    }
}

/// Widths of a border ring painted as two contours: `[top, right, bottom, left]`.
#[must_use]
pub fn ring_widths(d: &str) -> Option<[f32; 4]> {
    let mut contours: Vec<Vec<(f64, f64)>> = Vec::new();
    for seg in SimplifyingPathParser::from(d) {
        match seg.ok()? {
            SimplePathSegment::MoveTo { x, y } => contours.push(vec![(x, y)]),
            SimplePathSegment::LineTo { x, y } => contours.last_mut()?.push((x, y)),
            SimplePathSegment::Quadratic { x1, y1, x, y } => contours.last_mut()?.extend([(x1, y1), (x, y)]),
            SimplePathSegment::CurveTo { x1, y1, x2, y2, x, y } => contours.last_mut()?.extend([(x1, y1), (x2, y2), (x, y)]),
            SimplePathSegment::ClosePath => {}
        }
    }
    let bbox = |pts: &[(f64, f64)]| {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for &(x, y) in pts {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        (x0, y0, x1, y1)
    };
    if contours.len() != 2 {
        return None;
    }
    let o = bbox(&contours[0]);
    let i = bbox(&contours[1]);
    #[expect(clippy::cast_possible_truncation, reason = "px widths fit f32")]
    let w = |v: f64| ((v * 100.0).round() / 100.0) as f32;
    Some([w(i.1 - o.1), w(o.2 - i.2), w(o.3 - i.3), w(i.0 - o.0)])
}

/// Border widths from a dashed or dotted stroke's centre line: a closed path sits half a width inside the box (its stroke is drawn
/// wider than the border to fill the clip), a single side's line is stroked at the border width.
#[must_use]
pub fn stroke_border_widths(d: &str, local: Rect, line_width: f32) -> Option<[f32; 4]> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    let mut contours = 0;
    for seg in SimplifyingPathParser::from(d) {
        let pts: Vec<(f64, f64)> = match seg.ok()? {
            SimplePathSegment::MoveTo { x, y } => {
                contours += 1;
                vec![(x, y)]
            }
            SimplePathSegment::LineTo { x, y } => vec![(x, y)],
            SimplePathSegment::Quadratic { x1, y1, x, y } => vec![(x1, y1), (x, y)],
            SimplePathSegment::CurveTo { x1, y1, x2, y2, x, y } => vec![(x1, y1), (x2, y2), (x, y)],
            SimplePathSegment::ClosePath => vec![],
        };
        for (x, y) in pts {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if contours != 1 {
        return None;
    }
    #[expect(clippy::cast_possible_truncation, reason = "px values fit f32")]
    let (x0, y0, x1, y1) = (x0 as f32, y0 as f32, x1 as f32, y1 as f32);
    let r = |v: f32| (v * 100.0).round() / 100.0;
    if (y1 - y0).abs() < 0.01 && x1 - x0 > 0.01 {
        return Some(if y0 < local.h / 2.0 { [line_width, 0.0, 0.0, 0.0] } else { [0.0, 0.0, line_width, 0.0] });
    }
    if (x1 - x0).abs() < 0.01 && y1 - y0 > 0.01 {
        return Some(if x0 < local.w / 2.0 { [0.0, 0.0, 0.0, line_width] } else { [0.0, line_width, 0.0, 0.0] });
    }
    let w = r(2.0 * x0.min(y0));
    (w > 0.0).then_some([w; 4])
}

/// Widths of a border painted as one bar (`border-b`, a table row rule): the contour's box against the element's box.
#[must_use]
pub fn bar_widths(d: &str, rect: Rect) -> Option<[f32; 4]> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    let mut contours = 0;
    for seg in SimplifyingPathParser::from(d) {
        let pts: Vec<(f64, f64)> = match seg.ok()? {
            SimplePathSegment::MoveTo { x, y } => {
                contours += 1;
                vec![(x, y)]
            }
            SimplePathSegment::LineTo { x, y } => vec![(x, y)],
            SimplePathSegment::Quadratic { x1, y1, x, y } => vec![(x1, y1), (x, y)],
            SimplePathSegment::CurveTo { x1, y1, x2, y2, x, y } => vec![(x1, y1), (x2, y2), (x, y)],
            SimplePathSegment::ClosePath => vec![],
        };
        for (x, y) in pts {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if contours != 1 {
        return None;
    }
    #[expect(clippy::cast_possible_truncation, reason = "px values fit f32")]
    let (x0, y0, x1, y1) = (x0 as f32, y0 as f32, x1 as f32, y1 as f32);
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    let (full_w, full_h) = (near(x0, rect.x) && near(x1, rect.right()), near(y0, rect.y) && near(y1, rect.bottom()));
    let (w, h) = (x1 - x0, y1 - y0);
    let round = |v: f32| (v * 100.0).round() / 100.0;
    if full_w && !full_h && h < rect.h {
        if near(y1, rect.bottom()) {
            return Some([0.0, 0.0, round(h), 0.0]);
        }
        if near(y0, rect.y) {
            return Some([round(h), 0.0, 0.0, 0.0]);
        }
    }
    if full_h && !full_w && w < rect.w {
        if near(x0, rect.x) {
            return Some([0.0, 0.0, 0.0, round(w)]);
        }
        if near(x1, rect.right()) {
            return Some([0.0, round(w), 0.0, 0.0]);
        }
    }
    None
}

struct Build<'a> {
    slide: SlideIr,
    doc: &'a PaintDoc,
    data: &'a BTreeMap<String, BTreeMap<String, String>>,
    /// engine node index to IR node index
    owner: HashMap<usize, usize>,
    /// table element id to rows seen
    rows: HashMap<usize, usize>,
}

fn element_id(n: &PaintNode) -> Option<&str> {
    n.element.as_ref().and_then(|e| e.id.as_deref())
}

impl Build<'_> {
    fn unsupported(&mut self, element: &str, property: &str) {
        self.unsupported_via(element, property, None);
    }

    fn unsupported_via(&mut self, element: &str, property: &str, class: Option<String>) {
        let entry = UnsupportedCss { element: element.to_string(), property: property.to_string(), class };
        if !self.slide.css.unsupported.contains(&entry) {
            self.slide.css.unsupported.push(entry);
        }
    }

    fn nearest_owner(&self, mut at: Option<usize>) -> Option<usize> {
        while let Some(i) = at {
            if let Some(&o) = self.owner.get(&i) {
                return Some(o);
            }
            at = self.doc.nodes.get(i)?.parent;
        }
        None
    }

    fn kind_of(&mut self, n: &PaintNode, tag: &str, data: Option<&BTreeMap<String, String>>) -> NodeKind {
        match data.and_then(|d| d.get("data-sp-kind")).map(String::as_str) {
            Some("chart") => return NodeKind::Chart,
            Some("diagram") => return NodeKind::Diagram,
            Some("icon") => return NodeKind::Icon,
            Some("badge") => return NodeKind::Badge,
            Some("image") => return NodeKind::Image,
            _ => {}
        }
        match tag {
            "table" => NodeKind::Table,
            "td" | "th" => {
                let parent_row = self.nearest_owner(n.parent).filter(|&p| self.slide.nodes[p].tag == "tr");
                let (row, col) = match parent_row {
                    Some(r) => {
                        let row_node = &self.slide.nodes[r];
                        let col = self.slide.nodes.iter().filter(|c| c.parent.as_deref() == Some(row_node.id.as_str()) && matches!(c.kind, NodeKind::Cell { .. })).count();
                        let row_ix = row_node.data.as_ref().and_then(|d| d["row"].as_u64()).map_or(0, |v| usize::try_from(v).unwrap_or(0));
                        (row_ix, col)
                    }
                    None => (0, 0),
                };
                NodeKind::Cell { row, col }
            }
            _ => match &n.kind {
                PKind::Image {} => NodeKind::Image,
                _ => NodeKind::Box,
            },
        }
    }

    #[expect(clippy::many_single_char_names, reason = "the six affine matrix entries are conventionally a..f")]
    #[expect(clippy::too_many_lines, reason = "one pass over the drawables of a box")]
    fn add_box(&mut self, ix: usize, n: &PaintNode, id: &str) {
        let el = n.element.as_ref();
        let tag = el.and_then(|e| e.tag_name.clone()).unwrap_or_else(|| "div".into());
        let data = self.data.get(id);
        let mut kind = self.kind_of(n, &tag, data);
        let mut extra = None;
        if tag == "tr" {
            // rows are numbered per table, in document order
            // `thead`, `tbody` and `tfoot` rows share one numbering: the nearest enclosing table, not the nearest section
            let table_ix = self.nearest_ancestor_with_tag(n, "table");
            let row = table_ix.map_or(0, |t| {
                let c = self.rows.entry(t).or_insert(0);
                let r = *c;
                *c += 1;
                r
            });
            extra = Some(serde_json::json!({ "row": row }));
            kind = NodeKind::Box;
        }
        let [a, b, c, d, _, _] = n.transform;
        let mut ir = IrNode::new(id, tag, kind, Rect { x: n.bounds.x, y: n.bounds.y, w: n.bounds.width, h: n.bounds.height });
        ir.class = el.and_then(|e| e.class_name.clone());
        ir.parent = self.nearest_owner(n.parent).map(|p| self.slide.nodes[p].id.clone());
        ir.transform = [a, b, c, d, 0.0, 0.0];
        if let PKind::Box { overflow_clip: Some(PShape::Rect { rect } | PShape::RoundedRect { rect, .. }), .. } = &n.kind {
            ir.clip = Some(Rect { x: n.bounds.x + rect.x, y: n.bounds.y + rect.y, w: rect.width, h: rect.height });
        }
        if let PKind::Box { effects: Some(e), .. } = &n.kind {
            ir.opacity = e.opacity;
            if !e.filters.is_empty() {
                self.unsupported(id, "filter");
            }
            if e.clip.is_some() {
                self.unsupported(id, "clip-path");
            }
            if e.mask.is_some() {
                self.unsupported(id, "mask");
            }
        }
        if (a - 1.0).abs() > 1e-4 || b.abs() > 1e-4 || c.abs() > 1e-4 || (d - 1.0).abs() > 1e-4 {
            self.unsupported(id, "transform");
        }
        if data.is_some_and(|d| d.get("data-export").map(String::as_str) == Some("image")) {
            ir.export = ExportMode::Image;
        }
        let mut payload = extra;
        if let Some(d) = data {
            let mut m = serde_json::Map::new();
            for (k, v) in d {
                m.insert(k.clone(), serde_json::Value::String(v.clone()));
            }
            payload = Some(match payload {
                Some(serde_json::Value::Object(mut o)) => {
                    o.extend(m);
                    serde_json::Value::Object(o)
                }
                _ => serde_json::Value::Object(m),
            });
        }
        ir.data = payload;
        // drawables are in the node's own coordinates
        let local = Rect { x: 0.0, y: 0.0, w: ir.rect.w, h: ir.rect.h };
        let mut ring: Option<(Rgba, [f32; 4])> = None;
        let mut border_style = LineStyle::Solid;
        for dr in &n.drawables {

            match dr {
                PDrawable::Fill { role: PRole::Background | PRole::InlineBackground, shape, paint: p } => {
                    if matches!(p, PPaint::LinearGradient { .. } | PPaint::RadialGradient { .. } | PPaint::ConicGradient { .. } | PPaint::Pattern { .. }) {
                        self.unsupported(id, "background-image");
                    }
                    if let PShape::RoundedRect { radii, .. } = shape {
                        ir.radii = Radii { tl: radii.top_left.x, tr: radii.top_right.x, br: radii.bottom_right.x, bl: radii.bottom_left.x };
                    }
                    ir.fills.push(paint(p));
                }
                PDrawable::Fill { role: PRole::Border, shape: PShape::Path { d }, paint: PPaint::Color { color: c } } => {
                    if let Some(w) = ring_widths(d).or_else(|| bar_widths(d, local)) {
                        ring = Some((*c, w));
                    }
                }
                PDrawable::Fill { role: PRole::Border, shape: PShape::Rect { rect }, paint: PPaint::Color { color: c } } => {
                    let d = format!("M{} {}h{}v{}h-{}Z", rect.x, rect.y, rect.width, rect.height, rect.width);
                    if let Some(w) = bar_widths(&d, local) {
                        // one bar per painted side: merge them into one border
                        ring = Some(ring.map_or((*c, w), |(c0, w0)| (c0, [w0[0].max(w[0]), w0[1].max(w[1]), w0[2].max(w[2]), w0[3].max(w[3])])));
                    }
                }
                PDrawable::Stroke { role: PRole::Border, shape, stroke, paint: PPaint::Color { color: c } } => {
                    let dashed = stroke.dash.is_some();
                    if dashed {
                        border_style = if stroke.cap.as_deref() == Some("round") { LineStyle::Dotted } else { LineStyle::Dashed };
                    }
                    let widths = match shape {
                        PShape::Path { d } if dashed => stroke_border_widths(d, local, stroke.width),
                        _ => None,
                    };
                    let w = widths.unwrap_or([stroke.width; 4]);
                    // dotted borders arrive as one stroke per side: merge them
                    ring = Some(ring.map_or((*c, w), |(c0, w0)| (c0, [w0[0].max(w[0]), w0[1].max(w[1]), w0[2].max(w[2]), w0[3].max(w[3])])));
                }
                PDrawable::Shadow { role: PRole::BoxShadow, shape, offset, blur, color: c, visible } => {
                    if visible.as_deref() == Some("inside") {
                        self.unsupported(id, "box-shadow: inset");
                    } else {
                        let spread = match shape {
                            PShape::Rect { rect } | PShape::RoundedRect { rect, .. } => ((rect.width - ir.rect.w) / 2.0).max(0.0),
                            PShape::Path { .. } => 0.0,
                        };
                        ir.shadows.push(Shadow { dx: offset.x, dy: offset.y, blur: *blur, spread, color: color(*c) });
                    }
                }
                PDrawable::Fill { role: PRole::TextStroke, .. } | PDrawable::Stroke { role: PRole::TextStroke, .. } => {
                    self.unsupported(id, "-webkit-text-stroke");
                }
                _ => {}
            }
        }
        if let Some((c, w)) = ring {
            let edge = |width: f32| (width > 0.0).then_some(Edge { width, color: color(c), style: border_style });
            ir.border = Border { top: edge(w[0]), right: edge(w[1]), bottom: edge(w[2]), left: edge(w[3]) };
        }
        let at = self.slide.nodes.len();
        self.slide.nodes.push(ir);
        self.owner.insert(ix, at);
    }

    fn nearest_ancestor_with_tag(&self, n: &PaintNode, tag: &str) -> Option<usize> {
        let mut at = n.parent;
        while let Some(i) = at {
            if let Some(&o) = self.owner.get(&i) {
                if self.slide.nodes[o].tag == tag {
                    return Some(o);
                }
            }
            at = self.doc.nodes.get(i)?.parent;
        }
        None
    }

    fn add_text(&mut self, n: &PaintNode, runs: &[crate::layout::PRun]) {
        let id = element_id(n);
        let target = id
            .and_then(|id| self.slide.nodes.iter().position(|x| x.id == id))
            .or_else(|| self.nearest_owner(n.parent));
        let Some(target) = target else { return };
        let (ox, oy) = (n.transform[4], n.transform[5]);
        let colors: HashMap<usize, Rgba> = n
            .drawables
            .iter()
            .filter_map(|d| match d {
                PDrawable::Glyphs { run, paint: PPaint::Color { color: c }, role: PRole::Text } => Some((*run, *c)),
                _ => None,
            })
            .collect();
        for (i, r) in runs.iter().enumerate() {
            let font = self.doc.fonts.get(r.font);
            let half_leading = (r.line_height - (r.ascent + r.descent)) / 2.0;
            let top = oy + r.y - r.ascent - half_leading;
            self.slide.nodes[target].text.push(TextRun {
                text: r.text.clone(),
                rect: Rect { x: ox + r.x, y: top, w: r.width, h: r.line_height },
                line: r.line,
                family: font.and_then(|f| f.family.clone()).unwrap_or_default(),
                size: r.font_size,
                weight: font.map_or(400.0, |f| f.weight),
                italic: font.is_some_and(|f| f.style != "normal"),
                color: color(colors.get(&i).copied().unwrap_or([0, 0, 0, 255])),
                letter_spacing: r.letter_spacing,
                baseline: oy + r.y - top,
            });
        }
        if matches!(self.slide.nodes[target].kind, NodeKind::Box) {
            self.slide.nodes[target].kind = NodeKind::Text;
        }
    }
}

/// Builds the IR of one slide from the engine's paint document.
///
/// `data` is [`crate::html::Html::data`]; `t_ms` is the time the document was painted at.
#[must_use]
pub fn build_slide(slide_id: &str, doc: &PaintDoc, data: &BTreeMap<String, BTreeMap<String, String>>, css: &CssModel, t_ms: u64) -> SlideIr {
    build_slide_scoped(slide_id, doc, data, css, t_ms, None)
}

/// [`build_slide`] with the element tree and style rules, so ignored declarations are attributed to the elements they style.
#[must_use]
pub fn build_slide_scoped(slide_id: &str, doc: &PaintDoc, data: &BTreeMap<String, BTreeMap<String, String>>, css: &CssModel, t_ms: u64, scope: Option<(&[crate::cssmatch::SheetRule], &[crate::html::ElementInfo])>) -> SlideIr {
    let mut slide = SlideIr::new(slide_id);
    slide.t_ms = t_ms;
    slide.css.keyframes.clone_from(&css.keyframes);
    slide.css.transitions = css.transitions;
    let mut b = Build { slide, doc, data, owner: HashMap::new(), rows: HashMap::new() };
    for (ix, n) in doc.nodes.iter().enumerate() {
        match &n.kind {
            PKind::Text { runs } => b.add_text(n, runs),
            _ => {
                if let Some(id) = element_id(n) {
                    b.add_box(ix, n, id);
                }
            }
        }
    }
    if let Some((rules, elements)) = scope {
        for d in &doc.ignored_declarations {
            if d.property.starts_with("transition") || d.property.starts_with("animation") || crate::cssmatch::is_noop(&d.property) {
                continue;
            }
            for (id, class) in crate::cssmatch::declaration_sources(rules, elements, &d.property, &d.value) {
                b.unsupported_via(&id, &d.property, class);
            }
        }
    }
    if let Some((rules, elements)) = scope {
        // properties the engine drops without reporting: lint them from the style rules, naming the class
        for (property, id, class) in crate::cssmatch::silent_declarations(rules, elements) {
            b.unsupported_via(&id, &property, class);
        }
        // findings the engine raised without a rule (filter, transform, gradient): attribute them to the classes that declare them
        let plain: Vec<UnsupportedCss> = b.slide.css.unsupported.iter().filter(|u| u.class.is_none()).cloned().collect();
        for u in plain {
            let classes: Vec<String> = crate::cssmatch::declaration_sources(rules, elements, &u.property, "")
                .into_iter()
                .filter(|(id, c)| *id == u.element && c.is_some())
                .filter_map(|(_, c)| c)
                .collect();
            if !classes.is_empty() {
                b.slide.css.unsupported.retain(|x| *x != u);
                for c in classes {
                    b.unsupported_via(&u.element, &u.property, Some(c));
                }
            }
        }
    }
    b.slide
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::{El, to_html};
    use crate::layout::{LayoutEngine, LayoutInput, TakumiEngine};

    const CSS: &str = "*{margin:0;box-sizing:border-box} html,body{width:1920px;height:1080px;font-family:'Noto Sans'} table{border-collapse:collapse} td{padding:8px}";

    fn render(tree: &str, extra_css: &str) -> SlideIr {
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/fonts");
        let fonts = ["NotoSans-Regular.ttf", "NotoSans-Bold.ttf"].map(|f| std::fs::read(format!("{data}/{f}")).unwrap());
        let engine = TakumiEngine::new(fonts).unwrap();
        let root: El = serde_json::from_str(tree).unwrap();
        let h = to_html("s", &root).unwrap();
        let css = vec![CSS.to_string(), extra_css.to_string()];
        let doc = engine.paint(&LayoutInput { html: &h.html, css: &css, viewport: (1920, 1080) }, 0).unwrap();
        build_slide("s", &doc, &h.data, &CssModel::parse(&css), 0)
    }

    const CARD: &str = r##"{"type":"div","props":{"style":{"padding":40}},"children":[
        {"type":"div","key":"card","props":{"style":{"width":400,"height":200,"padding":20,"backgroundColor":"#ffffff","border":"2px solid #d9dee5","borderRadius":20,"boxShadow":"0 4px 8px rgba(0,0,0,0.2)"}},"children":[
            {"type":"p","key":"label","props":{"style":{"fontSize":24,"fontWeight":700,"color":"#3b6fd4"}},"children":["Lead time"]}]}]}"##;

    #[test]
    fn card_has_fill_border_radius_shadow_and_text() {
        let s = render(CARD, "");
        let card = s.node("s/card").unwrap();
        assert_eq!(card.rect, Rect { x: 40.0, y: 40.0, w: 400.0, h: 200.0 });
        assert_eq!(card.fills, vec![Paint::Solid { color: Color::rgb(255, 255, 255) }]);
        assert_eq!(card.radii.tl, 20.0);
        let top = card.border.top.unwrap();
        assert_eq!((top.width, top.color.hex()), (2.0, "#d9dee5".into()));
        assert!(card.border.left.is_some() && card.border.right.is_some() && card.border.bottom.is_some());
        assert_eq!(card.shadows.len(), 1);
        assert_eq!(card.parent.as_deref(), Some("s"));
        let label = s.node("s/card/label").unwrap();
        assert_eq!(label.kind, NodeKind::Text);
        let run = &label.text[0];
        assert_eq!((run.text.as_str(), run.family.as_str(), run.size, run.weight), ("Lead time", "Noto Sans", 24.0, 700.0));
        assert_eq!(run.color.hex(), "#3b6fd4");
        assert!(run.rect.x >= 62.0 && run.rect.h > 24.0 && run.baseline > 0.0);
        assert!(s.css.unsupported.is_empty(), "{:?}", s.css.unsupported);
    }

    #[test]
    fn every_node_carries_the_seams_and_text_keeps_engine_lines() {
        let s = render(
            r#"{"type":"div","children":[{"type":"p","key":"p","props":{"style":{"width":300,"fontSize":30}},"children":["a long sentence that must wrap onto several lines inside this narrow box"]}]}"#,
            "",
        );
        for n in &s.nodes {
            assert_eq!((n.opacity.to_bits(), n.transform.map(f32::to_bits)), (1.0_f32.to_bits(), [1.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0].map(f32::to_bits)));
        }
        let p = s.node("s/p").unwrap();
        assert!(p.text.len() >= 3, "{} lines", p.text.len());
        assert_eq!(p.text.iter().map(|r| r.line).collect::<Vec<_>>(), (0..p.text.len()).collect::<Vec<_>>());
    }

    #[test]
    fn tables_get_cell_rows_and_columns() {
        let t = r#"{"type":"table","key":"t","children":[
          {"type":"tr","children":[{"type":"th","children":["A"]},{"type":"th","children":["B"]}]},
          {"type":"tr","children":[{"type":"td","children":["1"]},{"type":"td","children":["2"]}]}]}"#;
        let s = render(&format!(r#"{{"type":"div","children":[{t}]}}"#), "");
        let cells: Vec<_> = s.nodes.iter().filter_map(|n| if let NodeKind::Cell { row, col } = n.kind { Some((n.text[0].text.clone(), row, col)) } else { None }).collect();
        assert_eq!(cells, vec![("A".into(), 0, 0), ("B".into(), 0, 1), ("1".into(), 1, 0), ("2".into(), 1, 1)]);
        assert!(s.nodes.iter().any(|n| n.kind == NodeKind::Table));
    }

    #[test]
    fn header_and_body_rows_of_a_sectioned_table_are_numbered_together() {
        let t = r#"{"type":"table","key":"t","children":[
          {"type":"thead","children":[{"type":"tr","children":[{"type":"th","children":["A"]}]}]},
          {"type":"tbody","children":[{"type":"tr","children":[{"type":"td","children":["1"]}]},{"type":"tr","children":[{"type":"td","children":["2"]}]}]}]}"#;
        let s = render(&format!(r#"{{"type":"div","children":[{t}]}}"#), "");
        let cells: Vec<_> = s.nodes.iter().filter_map(|n| if let NodeKind::Cell { row, col } = n.kind { Some((n.text[0].text.clone(), row, col)) } else { None }).collect();
        assert_eq!(cells, vec![("A".into(), 0, 0), ("1".into(), 1, 0), ("2".into(), 2, 0)]);
    }

    #[test]
    fn unsupported_css_is_named_per_element() {
        let s = render(
            r##"{"type":"div","children":[{"type":"div","key":"g","props":{"style":{"width":100,"height":100,"background":"linear-gradient(red, blue)"}}},
                {"type":"div","key":"r","props":{"style":{"width":100,"height":100,"transform":"rotate(10deg)","backgroundColor":"#eee"}}},
                {"type":"div","key":"c","props":{"style":{"width":100,"height":100,"clipPath":"circle(50%)","backgroundColor":"#eee"}}}]}"##,
            "",
        );
        let has = |e: &str, p: &str| s.css.unsupported.iter().any(|u| u.element == e && u.property == p);
        assert!(has("s/g", "background-image"), "{:?}", s.css.unsupported);
        assert!(has("s/r", "transform"), "{:?}", s.css.unsupported);
        assert!(has("s/c", "clip-path"), "{:?}", s.css.unsupported);
    }

    #[test]
    fn data_attributes_set_kind_and_export_mode() {
        let s = render(
            r#"{"type":"div","children":[{"type":"div","key":"c","props":{"data-sp-kind":"chart","data-export":"image","style":{"width":50,"height":50}}}]}"#,
            "",
        );
        let c = s.node("s/c").unwrap();
        assert_eq!(c.kind, NodeKind::Chart);
        assert_eq!(c.export, ExportMode::Image);
        assert_eq!(c.data.as_ref().unwrap()["data-sp-kind"], "chart");
    }

    #[test]
    fn keyframes_move_the_ir_with_time_and_ids_stay() {
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/fonts");
        let fonts = ["NotoSans-Regular.ttf"].map(|f| std::fs::read(format!("{data}/{f}")).unwrap());
        let engine = TakumiEngine::new(fonts).unwrap();
        let root: El = serde_json::from_str(r#"{"type":"div","children":[{"type":"div","key":"a","props":{"class":"a"}}]}"#).unwrap();
        let h = to_html("s", &root).unwrap();
        let css = vec!["*{margin:0} html,body{width:1920px;height:1080px} @keyframes m{from{transform:translateX(0px)}to{transform:translateX(200px)}} .a{width:50px;height:50px;background:#333;animation:m 500ms linear forwards}".to_string()];
        let at = |t| {
            let doc = engine.paint(&LayoutInput { html: &h.html, css: &css, viewport: (1920, 1080) }, t).unwrap();
            build_slide("s", &doc, &h.data, &CssModel::parse(&css), t)
        };
        let (a0, a250) = (at(0), at(250));
        assert_eq!(a0.nodes.iter().map(|n| &n.id).collect::<Vec<_>>(), a250.nodes.iter().map(|n| &n.id).collect::<Vec<_>>());
        let dx = a250.node("s/a").unwrap().rect.x - a0.node("s/a").unwrap().rect.x;
        assert!((dx - 100.0).abs() < 0.5, "moved {dx}");
        assert_eq!(a250.t_ms, 250);
        assert_eq!(a250.css.keyframes, vec!["m"]);
        assert!(a250.css.unsupported.is_empty(), "translate is exportable: {:?}", a250.css.unsupported);
    }

    #[test]
    fn ring_widths_reads_uniform_and_uneven_borders() {
        assert_eq!(ring_widths("M0 0h100v50h-100ZM2 3h96v45h-96Z"), Some([3.0, 2.0, 2.0, 2.0]));
        assert_eq!(ring_widths("M0 0h10v10h-10Z"), None);
    }

    #[test]
    fn bar_widths_reads_single_side_borders() {
        let r = Rect { x: 10.0, y: 20.0, w: 100.0, h: 50.0 };
        assert_eq!(bar_widths("M10 68h100v2h-100Z", r), Some([0.0, 0.0, 2.0, 0.0]));
        assert_eq!(bar_widths("M10 20h100v3h-100Z", r), Some([3.0, 0.0, 0.0, 0.0]));
        assert_eq!(bar_widths("M10 20h4v50h-4Z", r), Some([0.0, 0.0, 0.0, 4.0]));
        assert_eq!(bar_widths("M10 30h100v10h-100Z", r), None);
    }
}
