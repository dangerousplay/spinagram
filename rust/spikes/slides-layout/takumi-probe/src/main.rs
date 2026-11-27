//! Spike: lay out a slide HTML with Takumi, emit per data-id boxes (same JSON shape as reference/*.boxes.json).
use std::sync::Arc;
use std::time::Instant;
use takumi::prelude::*;

fn ids(html: &str) -> Vec<String> {
    let mut v = vec![];
    let mut rest = html;
    while let Some(i) = rest.find("data-id=\"") {
        rest = &rest[i + 9..];
        let j = rest.find('"').unwrap();
        v.push(rest[..j].to_string());
        rest = &rest[j..];
    }
    v
}

struct Flat { x: f32, y: f32, w: f32, h: f32, lines: Option<usize>, text: Option<String> }

fn flatten(m: &MeasuredNode, ox: f32, oy: f32, out: &mut Vec<Flat>) {
    let x = m.transform[4] + 0.0 * ox;
    let y = m.transform[5] + 0.0 * oy;
    let lines = if m.children.is_empty() && !m.runs.is_empty() {
        let mut ys: Vec<i32> = m.runs.iter().map(|r| (y + r.y).round() as i32).collect();
        ys.dedup();
        Some(ys.len())
    } else { None };
    let text = lines.map(|_| m.runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(""));
    out.push(Flat { x, y, w: m.width, h: m.height, lines, text });
    for c in &m.children { flatten(c, x, y, out); }
}

fn shape(n: &Node, depth: usize, out: &mut Vec<(usize, Option<String>, usize)>) {
    let mut c = n.clone();
    let kids = if let NodeKind::Container { children } = &mut c.kind { std::mem::take(children) } else { vec![] };
    let dbg = format!("{:?}", c);
    let id = dbg.find("data-id").and_then(|i| { let r = &dbg[i..]; let a = r.find("\"")? ; let r2 = &r[a+1..]; let b = r2.find('"')?; let r3 = &r2[b+1..]; let a2 = r3.find('"')?; let r4 = &r3[a2+1..]; let b2 = r4.find('"')?; Some(r4[..b2].to_string()) });
    out.push((depth, id, kids.len()));
    for k in &kids { shape(k, depth + 1, out); }
}

fn paint(html: &str, fonts: &Fonts, time_ms: u64) -> std::result::Result<(), Box<dyn std::error::Error>> {
    use takumi_core::paint_tree::{paint_tree, PaintTreeOptions};
    let parsed = takumi::parse_html(html, FromHtmlOptions::builder().document(true).build())?;
    let sheet = StyleSheet::parse_list_loosy(&parsed.css);
    let t = Instant::now();
    let tree = paint_tree(PaintTreeOptions::builder().viewport(Viewport::new((1920, 1080))).fonts(fonts).node(parsed.node).stylesheet(Arc::new(sheet)).time_ms(time_ms).build())?;
    let dt = t.elapsed();
    let json = serde_json::to_string(&tree.document)?;
    eprintln!("paint_tree {:?}: {} nodes, {} fonts, {} unpainted, {} ignored decls, json {} bytes", dt, tree.document.nodes.len(), tree.document.fonts.len(), tree.document.unpainted.len(), tree.document.ignored_declarations.len(), json.len());
    println!("{json}");
    Ok(())
}

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).expect("html path");
    let n: usize = std::env::args().nth(2).map_or(1, |s| s.parse().unwrap());
    let html = std::fs::read_to_string(&path)?;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../fonts");
    let mut fonts = Fonts::default();
    for f in ["NotoSans-Regular.ttf", "NotoSans-Bold.ttf"] {
        fonts.register(FontResource::new(std::fs::read(root.join(f))?))?;
    }
    if std::env::var("PAINT").is_ok() { return paint(&html, &fonts, std::env::var("TIME").ok().and_then(|v| v.parse().ok()).unwrap_or(0)); }
    let mut last = None;
    let mut times = vec![];
    for _ in 0..n {
        let t = Instant::now();
        let parsed = takumi::parse_html(&html, FromHtmlOptions::builder().document(true).build())?;
        if std::env::var("SHAPE").is_ok() { let mut o = vec![]; shape(&parsed.node, 0, &mut o); eprintln!("node preorder count {}", o.len()); }
        let sheet = StyleSheet::parse_list_loosy(&parsed.css);
        let opts = RenderOptions::builder()
            .viewport(Viewport::new((1920, 1080)))
            .node(parsed.node)
            .fonts(&fonts)
            .stylesheet(Arc::new(sheet))
            .time_ms(std::env::var("TIME").ok().and_then(|v| v.parse().ok()).unwrap_or(0))
            .build();
        let m = takumi::measure(opts)?;
        times.push(t.elapsed().as_secs_f64() * 1000.0);
        last = Some(m);
    }
    let m = last.unwrap();
    let mut flat = vec![];
    flatten(&m, 0.0, 0.0, &mut flat);
    let want = ids(&html);
    eprintln!("measured nodes {} expected ids {} median ms {:.2}", flat.len(), want.len(), {
        let mut t = times.clone(); t.sort_by(|a, b| a.partial_cmp(b).unwrap()); t[t.len() / 2] });
    if std::env::var("DUMP").is_ok() { println!("{}", serde_json::to_string_pretty(&m)?); return Ok(()); }
    let out: Vec<_> = flat.iter().map(|f|
        serde_json::json!({"x": f.x, "y": f.y, "w": f.w, "h": f.h, "lines": f.lines, "text": f.text})).collect();
    let _ = want;
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}
