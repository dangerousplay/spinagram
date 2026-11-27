//! Slide IR to SVG (design §4.7). Text stays text (`<text>` per engine line, so the line breaks are the engine's);
//! shapes are paths. The output is deterministic: same IR, same bytes.

use std::fmt::Write as _;

use crate::ir::{Border, Color, IrNode, Paint, Radii, Rect, SlideIr, Stop};

fn n(v: f32) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" { "0".into() } else { s.into() }
}

fn rgb(color: Color) -> String {
    color.hex()
}

fn alpha_attr(name: &str, color: Color) -> String {
    if color.a < 1.0 { format!(" {name}-opacity=\"{}\"", n(color.a)) } else { String::new() }
}

/// A rounded-rectangle sub-path (clockwise) as SVG path data.
fn rrect(rect: Rect, radii: &Radii) -> String {
    let Rect { x, y, w, h } = rect;
    let max = (w.min(h)) / 2.0;
    let (tl, tr, br, bl) = (radii.tl.min(max), radii.tr.min(max), radii.br.min(max), radii.bl.min(max));
    format!(
        "M{} {}H{}A{} {} 0 0 1 {} {}V{}A{} {} 0 0 1 {} {}H{}A{} {} 0 0 1 {} {}V{}A{} {} 0 0 1 {} {}Z",
        n(x + tl),
        n(y),
        n(x + w - tr),
        n(tr),
        n(tr),
        n(x + w),
        n(y + tr),
        n(y + h - br),
        n(br),
        n(br),
        n(x + w - br),
        n(y + h),
        n(x + bl),
        n(bl),
        n(bl),
        n(x),
        n(y + h - bl),
        n(y + tl),
        n(tl),
        n(tl),
        n(x + tl),
        n(y),
    )
}

fn stops_svg(stops: &[Stop]) -> String {
    let mut out = String::new();
    for s in stops {
        let _ = write!(out, "<stop offset=\"{}\" stop-color=\"{}\"{}/>", n(s.offset), rgb(s.color), alpha_attr("stop", s.color));
    }
    out
}

fn border_ring(b: &Border, r: Rect, radii: &Radii) -> Option<String> {
    let (top, right, bottom, left) = (b.top?.width, b.right?.width, b.bottom?.width, b.left?.width);
    let inner_r = Radii {
        tl: (radii.tl - left.max(top)).max(0.0),
        tr: (radii.tr - right.max(top)).max(0.0),
        br: (radii.br - right.max(bottom)).max(0.0),
        bl: (radii.bl - left.max(bottom)).max(0.0),
    };
    let outer = rrect(r, radii);
    let inner = rrect(Rect { x: r.x + left, y: r.y + top, w: (r.w - left - right).max(0.0), h: (r.h - top - bottom).max(0.0) }, &inner_r);
    Some(format!("{outer}{inner}"))
}

fn effective_opacity(slide: &SlideIr, node: &IrNode) -> f32 {
    let mut o = node.opacity;
    let mut at = node.parent.as_deref();
    while let Some(id) = at {
        let Some(p) = slide.node(id) else { break };
        o *= p.opacity;
        at = p.parent.as_deref();
    }
    o
}

/// Draws `slide` as an SVG document.
#[must_use]
pub fn render_svg(slide: &SlideIr) -> String {
    let (w, h) = (n(slide.width), n(slide.height));
    let mut defs = String::new();
    let mut body = String::new();
    let mut gradient = 0usize;
    for node in &slide.nodes {
        let op = effective_opacity(slide, node);
        if op <= 0.0 {
            continue;
        }
        let r = node.rect;
        let group_attr = if op < 1.0 { format!(" opacity=\"{}\"", n(op)) } else { String::new() };
        let mut g = String::new();
        for (i, shadow) in node.shadows.iter().enumerate() {
            let id = format!("sh{}-{}", node_index(slide, node), i);
            let _ = write!(defs, "<filter id=\"{id}\" x=\"-50%\" y=\"-50%\" width=\"200%\" height=\"200%\"><feGaussianBlur stdDeviation=\"{}\"/></filter>", n(shadow.blur / 2.0));
            let _ = write!(
                g,
                "<path d=\"{}\" fill=\"{}\"{} filter=\"url(#{id})\"/>",
                rrect(Rect { x: r.x + shadow.dx, y: r.y + shadow.dy, ..r }, &node.radii),
                rgb(shadow.color),
                alpha_attr("fill", shadow.color)
            );
        }
        for fill in &node.fills {
            let (attr, extra) = match fill {
                Paint::Solid { color } => (format!("fill=\"{}\"{}", rgb(*color), alpha_attr("fill", *color)), String::new()),
                Paint::Linear { stops, .. } => {
                    gradient += 1;
                    let id = format!("g{gradient}");
                    (format!("fill=\"url(#{id})\""), format!("<linearGradient id=\"{id}\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"0\">{}</linearGradient>", stops_svg(stops)))
                }
                Paint::Radial { stops } => {
                    gradient += 1;
                    let id = format!("g{gradient}");
                    (format!("fill=\"url(#{id})\""), format!("<radialGradient id=\"{id}\">{}</radialGradient>", stops_svg(stops)))
                }
                Paint::Image { .. } => continue,
            };
            defs.push_str(&extra);
            let _ = write!(g, "<path d=\"{}\" {attr}/>", rrect(r, &node.radii));
        }
        if let (Some(ring), Some(edge)) = (border_ring(&node.border, r, &node.radii), node.border.top) {
            let _ = write!(g, "<path d=\"{ring}\" fill=\"{}\"{} fill-rule=\"evenodd\"/>", rgb(edge.color), alpha_attr("fill", edge.color));
        }
        if let Some(layout) = chart_layout(node) {
            draw_chart(&mut g, &layout);
        }
        for run in &node.text {
            let mut text = String::new();
            html_escape::encode_text_to_string(&run.text, &mut text);
            let spacing = if run.letter_spacing == 0.0 { String::new() } else { format!(" letter-spacing=\"{}\"", n(run.letter_spacing)) };
            let italic = if run.italic { " font-style=\"italic\"" } else { "" };
            let _ = write!(
                g,
                "<text x=\"{}\" y=\"{}\" font-family=\"'{}'\" font-size=\"{}\" font-weight=\"{}\"{italic} fill=\"{}\"{}{spacing} xml:space=\"preserve\">{text}</text>",
                n(run.rect.x),
                n(run.rect.y + run.baseline),
                run.family,
                n(run.size),
                n(run.weight),
                rgb(run.color),
                alpha_attr("fill", run.color),
            );
        }
        if g.is_empty() {
            continue;
        }
        let _ = writeln!(body, "<g id=\"{}\"{group_attr}>{g}</g>", html_escape::encode_double_quoted_attribute(&node.id));
    }
    let defs = if defs.is_empty() { String::new() } else { format!("<defs>{defs}</defs>\n") };
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n{defs}{body}</svg>\n")
}

fn chart_layout(node: &IrNode) -> Option<crate::chart::ChartLayout> {
    let layout = node.data.as_ref()?.get("layout")?;
    serde_json::from_value(layout.clone()).ok()
}

struct TextStyle<'a> {
    size: f32,
    weight: u16,
    anchor: &'a str,
    color: &'a str,
    family: &'a str,
}

fn svg_text(out: &mut String, (x, y): (f32, f32), st: &TextStyle<'_>, text: &str) {
    let TextStyle { size, weight, anchor, color, family } = *st;
    let mut t = String::new();
    html_escape::encode_text_to_string(text, &mut t);
    let _ = write!(out, "<text x=\"{}\" y=\"{}\" font-family=\"'{family}'\" font-size=\"{}\" font-weight=\"{weight}\" text-anchor=\"{anchor}\" fill=\"{color}\">{t}</text>", n(x), n(y), n(size));
}

/// Draws a column chart from its layout: grid, baseline, bars, labels and the reference line.
fn draw_chart(g: &mut String, l: &crate::chart::ChartLayout) {
    let c = &l.colors;
    for t in &l.ticks {
        let stroke = if t.value == 0.0 { &c.text } else { &c.grid };
        let _ = write!(g, "<path d=\"M{} {}H{}\" stroke=\"{stroke}\" stroke-width=\"{}\" fill=\"none\"/>", n(l.plot.x), n(t.y), n(l.plot.right()), if t.value == 0.0 { "2" } else { "1" });
        svg_text(g, (l.plot.x - 16.0, t.y + l.axis_size * 0.35), &TextStyle { size: l.axis_size, weight: 400, anchor: "end", color: &c.text, family: &l.font_family }, &t.label);
    }
    for b in &l.bars {
        let fill = if b.highlighted { &c.highlight } else { &c.accent };
        let r = b.rect;
        let _ = write!(g, "<path d=\"{}\" fill=\"{fill}\"/>", rrect(r, &Radii { tl: 6.0, tr: 6.0, br: 0.0, bl: 0.0 }));
        let color = if b.label_inside { "#ffffff" } else { "#1f2933" };
        svg_text(g, (r.x + r.w / 2.0, b.label_y), &TextStyle { size: l.label_size, weight: 700, anchor: "middle", color, family: &l.font_family }, &b.label);
    }
    for cat in &l.categories {
        svg_text(g, (cat.x, cat.y + l.axis_size), &TextStyle { size: l.axis_size, weight: 400, anchor: "middle", color: &c.text, family: &l.font_family }, &cat.text);
    }
    if let Some(r) = &l.reference {
        let _ = write!(g, "<path d=\"M{} {}H{}\" stroke=\"{}\" stroke-width=\"3\" stroke-dasharray=\"12 8\" fill=\"none\"/>", n(r.x0), n(r.y), n(r.x1), c.reference);
        svg_text(g, (r.x1, r.y - 12.0), &TextStyle { size: l.axis_size, weight: 700, anchor: "end", color: &c.reference, family: &l.font_family }, &r.label);
    }
}

fn node_index(slide: &SlideIr, node: &IrNode) -> usize {
    slide.nodes.iter().position(|x| std::ptr::eq(x, node)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css::CssModel;
    use crate::ir_build::build_slide;
    use crate::layout::{LayoutEngine, LayoutInput, TakumiEngine};
    use std::collections::BTreeMap;

    const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");

    fn slide_from_fixture(name: &str) -> SlideIr {
        let fonts = ["NotoSans-Regular.ttf", "NotoSans-Bold.ttf"].map(|f| std::fs::read(format!("{DATA}/fonts/{f}")).unwrap());
        let engine = TakumiEngine::new(fonts).unwrap();
        let html = std::fs::read_to_string(format!("{DATA}/slides/{name}.html")).unwrap();
        let doc = engine.paint(&LayoutInput { html: &html, css: &[], viewport: (1920, 1080) }, 0).unwrap();
        build_slide(name, &doc, &BTreeMap::new(), &CssModel::default(), 0)
    }

    fn check_golden(name: &str) {
        let svg = render_svg(&slide_from_fixture(name));
        let path = format!("{DATA}/slides/golden/{name}.svg");
        if std::env::var("UPDATE_GOLDEN").is_ok_and(|v| v == "1") {
            std::fs::create_dir_all(format!("{DATA}/slides/golden")).unwrap();
            std::fs::write(&path, &svg).unwrap();
            return;
        }
        let golden = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{path} is missing: UPDATE_GOLDEN=1 cargo test -p spinagram-slides golden"));
        assert!(golden == svg, "{name}.svg changed: review the diff, then UPDATE_GOLDEN=1 cargo test -p spinagram-slides golden");
    }

    #[test]
    fn golden_s1_cards_and_text() {
        check_golden("s1");
    }

    #[test]
    fn golden_s2_table_and_list() {
        check_golden("s2");
    }

    #[test]
    fn golden_s3_bars() {
        check_golden("s3");
    }

    #[test]
    fn output_is_deterministic_and_well_formed() {
        let a = render_svg(&slide_from_fixture("s1"));
        assert_eq!(a, render_svg(&slide_from_fixture("s1")));
        assert!(a.starts_with("<svg ") && a.ends_with("</svg>\n"));
        assert!(a.contains("<text ") && a.contains("font-family=\"'Noto Sans'\""));
        assert!(a.contains("fill-rule=\"evenodd\""), "card borders are rings");
    }

    #[test]
    fn rounded_rect_clamps_radius_and_numbers_are_trimmed() {
        let d = rrect(Rect { x: 0.0, y: 0.0, w: 10.0, h: 4.0 }, &Radii { tl: 9.0, tr: 9.0, br: 9.0, bl: 9.0 });
        assert!(d.starts_with("M2 0H8A2 2 0 0 1 10 2"), "{d}");
        assert_eq!(n(1.50), "1.5");
        assert_eq!(n(-0.001), "0");
    }

    #[test]
    fn transparent_nodes_are_skipped_and_opacity_multiplies_down_the_tree() {
        let mut s = SlideIr::new("o");
        let mut a = IrNode::new("o/a", "div", crate::ir::NodeKind::Box, Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 });
        a.opacity = 0.5;
        a.fills.push(Paint::Solid { color: Color::rgb(1, 2, 3) });
        let mut b = IrNode::new("o/b", "div", crate::ir::NodeKind::Box, Rect { x: 0.0, y: 0.0, w: 4.0, h: 4.0 });
        b.parent = Some("o/a".into());
        b.opacity = 0.5;
        b.fills.push(Paint::Solid { color: Color::rgb(4, 5, 6) });
        let mut z = IrNode::new("o/z", "div", crate::ir::NodeKind::Box, Rect { x: 0.0, y: 0.0, w: 4.0, h: 4.0 });
        z.opacity = 0.0;
        z.fills.push(Paint::Solid { color: Color::rgb(9, 9, 9) });
        s.nodes = vec![a, b, z];
        let svg = render_svg(&s);
        assert!(svg.contains("<g id=\"o/a\" opacity=\"0.5\">") && svg.contains("<g id=\"o/b\" opacity=\"0.25\">"), "{svg}");
        assert!(!svg.contains("o/z"));
    }
}
