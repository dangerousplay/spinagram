//! Q7: dashed/dotted borders, shadow spread and inset, gradient angle and `font-missing` from `font-family` lists, end to end.

use std::collections::BTreeMap;

use spinagram_slides::ir::{DeckIr, LineStyle, Paint};
use spinagram_slides_js::render::{RenderInput, default_tokens, render_deck};

const FONTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../spinagram-slides/tests/data/fonts");

fn render(css: &str, body: &str) -> DeckIr {
    let mut files = BTreeMap::new();
    files.insert("deck.tsx".to_string(), "import { defineDeck } from \"@spinagram/slides\";\nimport \"./x.css\";\nimport A from \"./a\";\nexport default defineDeck({ slides: [{ id: \"a\", component: A }] });".to_string());
    files.insert("x.css".into(), css.into());
    files.insert("a.tsx".into(), format!("export default () => <div id=\"r\" className=\"c\">{body}</div>;"));
    let fonts = ["NotoSans-Regular.ttf", "NotoSans-Bold.ttf"].map(|f| std::fs::read(format!("{FONTS}/{f}")).unwrap()).to_vec();
    render_deck(&RenderInput { files: &files, entry: "deck.tsx", data: serde_json::json!({}), fonts, tokens: default_tokens(), t_ms: 0 }).unwrap().1
}

fn node<'a>(ir: &'a DeckIr, id: &str) -> &'a spinagram_slides::ir::IrNode {
    ir.slides[0].nodes.iter().find(|n| n.id.ends_with(id)).unwrap_or_else(|| panic!("no node {id}"))
}

const BASE: &str = "html,body{width:1920px;height:1080px;font-family:'Noto Sans'} *{margin:0;box-sizing:border-box} ";

#[test]
fn dashed_and_dotted_borders_are_in_the_ir_and_drawn_with_a_dash_pattern() {
    let ir = render(&format!("{BASE}.c{{width:300px;height:100px;border:4px dashed #123456;border-radius:12px}}"), "x");
    let n = node(&ir, "r");
    let e = n.border.top.expect("dashed border in the IR");
    assert_eq!((e.style, e.width), (LineStyle::Dashed, 4.0), "{:?}", n.border);
    assert!(n.border.left.is_some() && n.border.bottom.is_some() && n.border.right.is_some());
    let svg = spinagram_slides::svg::render_svg(&ir.slides[0]);
    assert!(svg.contains("stroke-dasharray=\"8 4\"") && svg.contains("stroke=\"#123456\""), "{svg}");
    assert!(!svg.contains("fill-rule=\"evenodd\""), "no solid ring under the dashes");

    let ir = render(&format!("{BASE}.c{{width:300px;height:100px;border:4px dotted #123456}}"), "x");
    let n = node(&ir, "r");
    assert_eq!(n.border.top.unwrap().style, LineStyle::Dotted, "{:?}", n.border);
    let svg = spinagram_slides::svg::render_svg(&ir.slides[0]);
    assert!(svg.contains("stroke-linecap=\"round\""), "{svg}");
}

#[test]
fn shadow_spread_is_carried_and_inset_shadows_are_findings() {
    let ir = render(&format!("{BASE}.c{{width:300px;height:100px;background:#fff;box-shadow:0 4px 8px 6px rgba(0,0,0,0.3)}}"), "x");
    let n = node(&ir, "r");
    assert_eq!(n.shadows.len(), 1);
    assert!((n.shadows[0].spread - 6.0).abs() < 0.01, "{:?}", n.shadows);
    let svg = spinagram_slides::svg::render_svg(&ir.slides[0]);
    assert!(svg.contains("M-6 -2"), "shadow box grown by the spread and moved by the offset: {svg}");

    let ir = render(&format!("{BASE}.c{{width:300px;height:100px;background:#fff;box-shadow:inset 0 2px 4px #000}}"), "x");
    assert!(node(&ir, "r").shadows.is_empty(), "an inset shadow is not drawn as an outer one");
    assert!(ir.findings.iter().any(|f| f.rule == "unsupported-css" && f.message.contains("box-shadow")), "{:?}", ir.findings);
}

#[test]
fn a_gradient_keeps_its_angle_in_the_ir_and_the_preview() {
    let ir = render(&format!("{BASE}.c{{width:400px;height:200px;background:linear-gradient(45deg, #ff0000, #0000ff)}}"), "x");
    let Some(Paint::Linear { angle, stops }) = node(&ir, "r").fills.iter().find(|f| matches!(f, Paint::Linear { .. })).cloned() else { panic!("{:?}", node(&ir, "r").fills) };
    assert!((angle - 45.0).abs() < 0.5, "angle {angle}");
    assert!(stops.len() >= 2, "the engine may interpolate extra stops");
    let svg = spinagram_slides::svg::render_svg(&ir.slides[0]);
    assert!(svg.contains("gradientUnits=\"userSpaceOnUse\""), "{svg}");
    // 45 deg on 400x200: the line runs up and to the right through the centre
    assert!(svg.contains("x1=\"") && svg.contains("y1=\""), "{svg}");
    let flat = render(&format!("{BASE}.c{{width:400px;height:200px;background:linear-gradient(to right, #ff0000, #0000ff)}}"), "x");
    let Some(Paint::Linear { angle, .. }) = node(&flat, "r").fills.iter().find(|f| matches!(f, Paint::Linear { .. })).cloned() else { panic!() };
    assert!((angle - 90.0).abs() < 0.5, "to right = 90 deg: {angle}");
}

#[test]
fn font_missing_reads_the_css_font_family_list() {
    let ir = render(&format!("{BASE}.c{{width:300px;height:60px;font-family:'Inter','Noto Sans',sans-serif}} .d{{font-family:'Noto Sans'}}"), "x");
    let found: Vec<&str> = ir.findings.iter().filter(|f| f.rule == "font-missing").map(|f| f.message.as_str()).collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("`Inter`"), "{found:?}");
    let ok = render(&format!("{BASE}.c{{font-family:'Noto Sans',serif}}"), "x");
    assert!(ok.findings.iter().all(|f| f.rule != "font-missing"), "{:?}", ok.findings);
}
