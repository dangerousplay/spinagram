//! Spike: minimal Taffy + Parley engine. scraper (html5ever) parses, lightningcss parses the CSS, a small cascade
//! maps declarations to Taffy styles, Parley measures and breaks text. Emits per data-id boxes.
use lightningcss::printer::PrinterOptions;
use lightningcss::rules::CssRule;
use lightningcss::stylesheet::{ParserOptions, StyleAttribute, StyleSheet};
use parley::fontique::{Blob, Collection, CollectionOptions, SourceCache};
use parley::{FontContext, FontWeight, LayoutContext, LineHeight, StyleProperty};
use scraper::{ElementRef, Html, Node, Selector};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use taffy::prelude::*;
use taffy::compute_leaf_layout;

type Decls = HashMap<String, String>;

struct Rule { sel: Selector, spec: u32, decls: Vec<(String, String)> }

fn specificity(s: &str) -> u32 {
    let ids = s.matches('#').count() as u32;
    let cls = (s.matches('.').count() + s.matches('[').count() + s.matches(':').count()) as u32;
    let tags = s.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty() && t.chars().next().is_some_and(char::is_alphabetic)).count() as u32;
    ids * 10000 + cls * 100 + tags.saturating_sub(cls.min(tags))
}

fn decls_of<'a, 'i: 'a>(props: impl Iterator<Item = &'a lightningcss::properties::Property<'i>>) -> Vec<(String, String)> {
    props.filter_map(|p| {
        let s = p.to_css_string(false, PrinterOptions::default()).ok()?;
        let (k, v) = s.split_once(':')?;
        Some((k.trim().to_string(), v.trim().to_string()))
    }).collect()
}

fn expand(k: &str, v: &str, out: &mut Decls) {
    let parts: Vec<&str> = v.split_whitespace().collect();
    let four = |p: &[&str]| -> [String; 4] {
        match p.len() { 1 => [p[0].into(), p[0].into(), p[0].into(), p[0].into()],
            2 => [p[0].into(), p[1].into(), p[0].into(), p[1].into()],
            3 => [p[0].into(), p[1].into(), p[2].into(), p[1].into()],
            _ => [p[0].into(), p[1].into(), p[2].into(), p[3].into()] } };
    match k {
        "padding" | "margin" => { let f = four(&parts); for (i, side) in ["top", "right", "bottom", "left"].iter().enumerate() { out.insert(format!("{k}-{side}"), f[i].clone()); } }
        "border" => { let w = parts.iter().find(|t| t.ends_with("px")).unwrap_or(&"0px"); for side in ["top", "right", "bottom", "left"] { out.insert(format!("border-{side}-width"), (*w).into()); } }
        "border-top" | "border-bottom" | "border-left" | "border-right" => { let w = parts.iter().find(|t| t.ends_with("px")).unwrap_or(&"0px"); out.insert(format!("{k}-width"), (*w).into()); }
        "gap" => { out.insert("row-gap".into(), parts[0].into()); out.insert("column-gap".into(), parts.get(1).unwrap_or(&parts[0]).to_string()); }
        "flex" => { if parts[0] == "1" { out.insert("flex-grow".into(), "1".into()); out.insert("flex-shrink".into(), "1".into()); out.insert("flex-basis".into(), "0%".into()); } }
        _ => { out.insert(k.into(), v.into()); }
    }
}

fn ua(tag: &str) -> Vec<(&'static str, &'static str)> {
    match tag {
        "div" | "p" | "h1" | "h2" | "ul" | "body" | "html" | "thead" | "tbody" | "tr" => vec![("display", "block")],
        "li" => vec![("display", "block")],
        "table" => vec![("display", "table")],
        "td" | "th" => vec![("display", "table-cell")],
        _ => vec![],
    }
}

fn computed(el: ElementRef, rules: &[Rule], parent: Option<&Decls>) -> Decls {
    let mut d: Decls = HashMap::new();
    for (k, v) in ua(el.value().name()) { d.insert(k.into(), v.into()); }
    if matches!(el.value().name(), "h1" | "h2" | "th") { d.insert("font-weight".into(), "700".into()); }
    let mut matched: Vec<&Rule> = rules.iter().filter(|r| r.sel.matches(&el)).collect();
    matched.sort_by_key(|r| r.spec);
    for r in matched { for (k, v) in &r.decls { expand(k, v, &mut d); } }
    if let Some(s) = el.value().attr("style") {
        if let Ok(sa) = StyleAttribute::parse(s, ParserOptions::default()) {
            let list = decls_of(sa.declarations.declarations.iter()); for (k, v) in list { expand(&k, &v, &mut d); }
        }
    }
    if let Some(p) = parent {
        for k in ["font-size", "font-weight", "line-height", "letter-spacing", "font-family", "text-align"] {
            if !d.contains_key(k) { if let Some(v) = p.get(k) { d.insert(k.into(), v.clone()); } }
        }
    }
    d
}

fn px(v: &str, font: f32, base: Option<f32>) -> Option<f32> {
    let v = v.trim();
    if let Some(n) = v.strip_suffix("px") { return n.parse().ok(); }
    if let Some(n) = v.strip_suffix("em") { return n.parse::<f32>().ok().map(|x| x * font); }
    if let Some(n) = v.strip_suffix('%') { return base.and_then(|b| n.parse::<f32>().ok().map(|x| x * b / 100.0)); }
    v.parse().ok()
}
fn lp(v: &str, font: f32) -> LengthPercentage {
    if let Some(n) = v.strip_suffix('%') { if let Ok(x) = n.parse::<f32>() { return LengthPercentage::percent(x / 100.0); } }
    LengthPercentage::length(px(v, font, None).unwrap_or(0.0))
}
fn lpa(v: &str, font: f32) -> LengthPercentageAuto {
    if v == "auto" { return LengthPercentageAuto::auto(); }
    if let Some(n) = v.strip_suffix('%') { if let Ok(x) = n.parse::<f32>() { return LengthPercentageAuto::percent(x / 100.0); } }
    LengthPercentageAuto::length(px(v, font, None).unwrap_or(0.0))
}
fn dim(v: Option<&String>, font: f32) -> Dimension {
    match v.map(String::as_str) { None | Some("auto") => Dimension::auto(),
        Some(s) => if let Some(n) = s.strip_suffix('%') { Dimension::percent(n.parse::<f32>().unwrap_or(0.0) / 100.0) } else { Dimension::length(px(s, font, None).unwrap_or(0.0)) } }
}

#[derive(Clone)]
struct TextSpec { text: String, size: f32, weight: f32, line_h: Option<(bool, f32)>, spacing: f32 }

struct Built { id: String, node: NodeId, text: Option<TextSpec>, children: Vec<Built>, emit: bool }

fn text_of(el: ElementRef) -> String {
    let mut s = String::new();
    for c in el.children() { if let Node::Text(t) = c.value() { s.push_str(t); } }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn build(el: ElementRef, rules: &[Rule], parent: Option<&Decls>, tree: &mut TaffyTree<TextSpec>, in_flex: bool) -> Built {
    let d = computed(el, rules, parent);
    let tag = el.value().name();
    let font = d.get("font-size").and_then(|v| px(v, parent.and_then(|p| p.get("font-size")).and_then(|v| px(v, 16.0, None)).unwrap_or(16.0), None)).unwrap_or(16.0);
    let mut d = d; d.insert("font-size".into(), format!("{font}px"));
    let g = |k: &str| d.get(k);
    let mut st = Style { box_sizing: if g("box-sizing").map(String::as_str) == Some("border-box") { BoxSizing::BorderBox } else { BoxSizing::ContentBox }, ..Default::default() };
    let disp = g("display").map(String::as_str).unwrap_or("inline");
    st.display = match disp { "flex" => Display::Flex, "table" => Display::Grid, "none" => Display::None, _ => Display::Block };
    if in_flex || disp == "inline-block" { /* blockified / sized below */ }
    st.position = if matches!(g("position").map(String::as_str), Some("absolute")) { Position::Absolute } else { Position::Relative };
    st.size = Size { width: dim(g("width"), font), height: dim(g("height"), font) };
    st.min_size = Size { width: g("min-width").map_or(LengthPercentageAuto::auto(), |v| lpa(v, font)), height: g("min-height").map_or(LengthPercentageAuto::auto(), |v| lpa(v, font)) };
    st.max_size = Size { width: g("max-width").map_or(LengthPercentageAuto::auto(), |v| lpa(v, font)), height: g("max-height").map_or(LengthPercentageAuto::auto(), |v| lpa(v, font)) };
    let side = |p: &str, s: &str| g(&format!("{p}-{s}")).map_or(LengthPercentage::length(0.0), |v| lp(v, font));
    st.padding = Rect { top: side("padding", "top"), right: side("padding", "right"), bottom: side("padding", "bottom"), left: side("padding", "left") };
    let bw = |s: &str| g(&format!("border-{s}-width")).map_or(LengthPercentage::length(0.0), |v| lp(v, font));
    st.border = Rect { top: bw("top"), right: bw("right"), bottom: bw("bottom"), left: bw("left") };
    let ma = |s: &str| g(&format!("margin-{s}")).map_or(LengthPercentageAuto::length(0.0), |v| lpa(v, font));
    st.margin = Rect { top: ma("top"), right: ma("right"), bottom: ma("bottom"), left: ma("left") };
    let inset = |s: &str| g(s).map_or(LengthPercentageAuto::auto(), |v| lpa(v, font));
    st.inset = Rect { top: inset("top"), right: inset("right"), bottom: inset("bottom"), left: inset("left") };
    st.gap = Size { width: g("column-gap").map_or(LengthPercentage::length(0.0), |v| lp(v, font)), height: g("row-gap").map_or(LengthPercentage::length(0.0), |v| lp(v, font)) };
    st.flex_direction = if g("flex-direction").map(String::as_str) == Some("column") { FlexDirection::Column } else { FlexDirection::Row };
    st.align_items = (match g("align-items").map(String::as_str) { Some("flex-end") => AlignItems::FLEX_END, Some("center") => AlignItems::CENTER, Some("flex-start") => AlignItems::FLEX_START, _ => AlignItems::NORMAL }).into();
    st.justify_content = (match g("justify-content").map(String::as_str) { Some("space-around") => JustifyContent::SPACE_AROUND, Some("space-between") => JustifyContent::SPACE_BETWEEN, Some("center") => JustifyContent::CENTER, _ => JustifyContent::NORMAL }).into();
    if let Some(v) = g("flex-grow") { st.flex_grow = v.parse().unwrap_or(0.0); }
    if let Some(v) = g("flex-shrink") { st.flex_shrink = v.parse().unwrap_or(1.0); }
    if let Some(v) = g("flex-basis") { st.flex_basis = dim(Some(v), font); }
    if tag == "span" && in_flex { st.display = Display::Block; }
    // children
    let kids: Vec<ElementRef> = el.children().filter_map(ElementRef::wrap).collect();
    let own_text = text_of(el);
    let is_leaf_text = !own_text.is_empty() && !kids.iter().any(|k| computed(*k, rules, Some(&d)).get("display").is_some_and(|x| x == "block" || x == "flex"));
    let mut children = vec![];
    let mut spec = None;
    if tag == "table" {
        // flatten thead/tbody/tr to a grid of cells
        let mut cells = vec![]; let mut ncols = 0;
        for sec in &kids { for tr in sec.children().filter_map(ElementRef::wrap) { let row: Vec<_> = tr.children().filter_map(ElementRef::wrap).collect(); ncols = ncols.max(row.len()); cells.extend(row); } }
        st.grid_template_columns = (0..ncols).map(|_| auto()).collect();
        let _ = cells.len();
        for c in cells { children.push(build(c, rules, Some(&d), tree, false)); }
    } else if is_leaf_text {
        let lh = g("line-height").and_then(|v| if v == "normal" { None } else if let Some(p) = v.strip_suffix("px") { p.parse().ok().map(|x| (true, x)) } else { v.parse().ok().map(|x| (false, x)) });
        spec = Some(TextSpec { text: own_text, size: font, weight: g("font-weight").and_then(|v| v.parse().ok()).unwrap_or(400.0), line_h: lh, spacing: g("letter-spacing").and_then(|v| px(v, font, None)).unwrap_or(0.0) });
    } else {
        let child_flex = disp == "flex";
        for k in kids { children.push(build(k, rules, Some(&d), tree, child_flex)); }
    }
    let ids: Vec<NodeId> = children.iter().map(|c| c.node).collect();
    let node = match &spec { Some(s) => tree.new_leaf_with_context(st, s.clone()).unwrap(), None => tree.new_with_children(st, &ids).unwrap() };
    Built { id: el.value().attr("data-id").unwrap_or("").to_string(), node, text: spec, children, emit: true }
}

fn shape(spec: &TextSpec, width: Option<f32>, fcx: &mut FontContext, lcx: &mut LayoutContext<()>) -> parley::Layout<()> {
    let mut b = lcx.ranged_builder(fcx, &spec.text, 1.0, true);
    b.push_default(StyleProperty::FontSize(spec.size));
    b.push_default(StyleProperty::FontFamily(parley::FontFamily::named("Noto Sans").into()));
    b.push_default(StyleProperty::FontWeight(FontWeight::new(spec.weight)));
    b.push_default(StyleProperty::LetterSpacing(spec.spacing));
    if let Some((abs, v)) = spec.line_h { b.push_default(StyleProperty::LineHeight(if abs { LineHeight::Absolute(v) } else { LineHeight::FontSizeRelative(v) })); }
    let mut l = b.build(&spec.text);
    l.break_all_lines(width);
    l
}

fn emit(b: &Built, tree: &TaffyTree<TextSpec>, ox: f32, oy: f32, fcx: &mut FontContext, lcx: &mut LayoutContext<()>, out: &mut Vec<serde_json::Value>) {
    let l = tree.layout(b.node).unwrap();
    let (x, y) = (ox + l.location.x, oy + l.location.y);
    let (lines, text) = match &b.text {
        Some(s) => { let cw = l.size.width - l.padding.left - l.padding.right - l.border.left - l.border.right; let lay = shape(s, Some(cw), fcx, lcx); (Some(lay.len()), Some(s.text.clone())) }
        None => (None, None) };
    if !b.id.is_empty() { out.push(serde_json::json!({"id": b.id, "x": x, "y": y, "w": l.size.width, "h": l.size.height, "lines": lines, "text": text})); }
    for c in &b.children { emit(c, tree, x, y, fcx, lcx, out); }
}

fn main() {
    let path = std::env::args().nth(1).expect("html");
    let n: usize = std::env::args().nth(2).map_or(1, |s| s.parse().unwrap());
    let html = std::fs::read_to_string(path).unwrap();
    let fonts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../fonts");
    let mut times = vec![];
    let mut out = vec![];
    for _ in 0..n {
        let t = Instant::now();
        let mut fcx = FontContext { source_cache: SourceCache::new_shared(), collection: Collection::new(CollectionOptions { shared: false, system_fonts: false }) };
        for f in ["NotoSans-Regular.ttf", "NotoSans-Bold.ttf"] { fcx.collection.register_fonts(Blob::new(Arc::new(std::fs::read(fonts.join(f)).unwrap()) as _), None); }
        let mut lcx = LayoutContext::<()>::new();
        let doc = Html::parse_document(&html);
        let css: String = doc.select(&Selector::parse("style").unwrap()).map(|e| e.text().collect::<String>()).collect();
        let sheet = StyleSheet::parse(&css, ParserOptions::default()).unwrap();
        let mut rules = vec![];
        for r in &sheet.rules.0 { if let CssRule::Style(sr) = r {
            let decls = decls_of(sr.declarations.declarations.iter());
            for s in sr.selectors.0.iter() {
                let txt = lightningcss::traits::ToCss::to_css_string(s, PrinterOptions::default()).unwrap();
                if txt.contains("::") { continue; }
                if let Some(sel) = Selector::parse(&txt).ok() { rules.push(Rule { spec: specificity(&txt), sel, decls: decls.clone() }); }
            } } }
        let body = doc.select(&Selector::parse("body").unwrap()).next().unwrap();
        let mut tree: TaffyTree<TextSpec> = TaffyTree::new();
        let built = build(body, &rules, None, &mut tree, false);
        let fc = RefCell::new((&mut fcx, &mut lcx));
        tree.compute_layout_with_measure(built.node, Size { width: AvailableSpace::Definite(1920.0), height: AvailableSpace::Definite(1080.0) },
            |inputs, _id, ctx, style| {
                let Some(spec) = ctx else { return compute_leaf_layout(inputs, style, |_, _| 0.0, |_, _| Size::ZERO) };
                compute_leaf_layout(inputs, style, |_, _| 0.0, |known, avail| {
                    let w = known.width.or(match avail.width { AvailableSpace::Definite(w) => Some(w), AvailableSpace::MinContent => Some(0.0), AvailableSpace::MaxContent => None });
                    let mut g = fc.borrow_mut();
                    let (f, l) = &mut *g;
                    let lay = shape(spec, w, f, l);
                    Size { width: known.width.unwrap_or(lay.full_width().max(lay.width())), height: known.height.unwrap_or(lay.height()) }
                })
            }).unwrap();
        drop(fc);
        out.clear();
        emit(&built, &tree, 0.0, 0.0, &mut fcx, &mut lcx, &mut out);
        times.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    eprintln!("median ms {:.2}", times[times.len() / 2]);
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}
