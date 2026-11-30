//! Spike: lay out a slide HTML with Blitz (Stylo + Taffy + Parley) and emit per data-id boxes.
use blitz_dom::DocumentConfig;
use blitz_html::HtmlDocument;
use blitz_traits::shell::{ColorScheme, Viewport};
use parley::fontique::{Blob, Collection, CollectionOptions, SourceCache};
use parley::FontContext;
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let path = std::env::args().nth(1).expect("html path");
    let n: usize = std::env::args().nth(2).map_or(1, |s| s.parse().unwrap());
    let html = std::fs::read_to_string(&path).unwrap();
    let fonts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../fonts");
    let mut times = vec![];
    let mut out = vec![];
    for _ in 0..n {
        let t = Instant::now();
        let mut ctx = FontContext {
            source_cache: SourceCache::new_shared(),
            collection: Collection::new(CollectionOptions { shared: false, system_fonts: false }),
        };
        for f in ["NotoSans-Regular.ttf", "NotoSans-Bold.ttf"] {
            let bytes = std::fs::read(fonts.join(f)).unwrap();
            ctx.collection.register_fonts(Blob::new(Arc::new(bytes) as _), None);
        }
        let cfg = DocumentConfig {
            viewport: Some(Viewport::new(1920, 1080, 1.0, ColorScheme::Light)),
            font_ctx: Some(ctx),
            ..Default::default()
        };
        let mut doc = HtmlDocument::from_html(&html, cfg);
        doc.resolve(0.0);
        times.push(t.elapsed().as_secs_f64() * 1000.0);
        out.clear();
        doc.visit(|id, node| {
            let Some(el) = node.element_data() else { return };
            let Some(did) = el.attrs().iter().find(|a| &*a.name.local == "data-id").map(|a| a.value.clone()) else { return };
            let p = node.absolute_position(0.0, 0.0);
            let l = node.final_layout();
            let lines = if node.children.iter().all(|c| doc.get_node(*c).is_some_and(|c| c.is_text_node())) {
                el.inline_layout_data.as_ref().map(|tl| tl.layout.len())
            } else { None };
            let text = lines.map(|_| node.text_content());
            let _ = id;
            out.push(serde_json::json!({"id": did, "x": p.x, "y": p.y, "w": l.size.width, "h": l.size.height, "lines": lines, "text": text}));
        });
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    eprintln!("median ms {:.2}", times[times.len() / 2]);
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}
