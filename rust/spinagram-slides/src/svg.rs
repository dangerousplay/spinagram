//! Slide IR to SVG (design §4.7). Text stays text (`<text>` per engine line, so the line breaks are the engine's);
//! shapes are paths. The output is deterministic: same IR, same bytes.

use std::fmt::Write as _;

use crate::ir::{Border, Color, Edge, IrNode, Paint, Radii, Rect, SlideIr, Stop};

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

fn grow(r: &Radii, by: f32) -> Radii {
    let g = |v: f32| if v > 0.0 { v + by } else { 0.0 };
    Radii { tl: g(r.tl), tr: g(r.tr), br: g(r.br), bl: g(r.bl) }
}

/// The CSS gradient line for `angle` (0 deg points up, clockwise) over `r`: its length is |w sin a| + |h cos a| and it passes through the centre.
fn gradient_line(angle: f32, r: Rect) -> (f32, f32, f32, f32) {
    let a = angle.to_radians();
    let (dx, dy) = (a.sin(), -a.cos());
    let len = (r.w * dx).abs() + (r.h * dy).abs();
    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    (cx - dx * len / 2.0, cy - dy * len / 2.0, cx + dx * len / 2.0, cy + dy * len / 2.0)
}

/// Dashed and dotted borders: the centre line stroked with a dash pattern (all four sides as one outline, otherwise one line per side).
fn draw_dashed(g: &mut String, b: &Border, r: Rect, radii: &Radii) {
    use crate::ir::LineStyle;
    let edges = [b.top, b.right, b.bottom, b.left];
    let Some(first) = edges.iter().flatten().find(|e| e.style != LineStyle::Solid) else { return };
    let w = first.width;
    let dash = if first.style == LineStyle::Dotted { format!("0 {}\" stroke-linecap=\"round", n(w * 2.0)) } else { format!("{} {}", n(w * 2.0), n(w)) };
    let paint = |g: &mut String, d: String, e: crate::ir::Edge, width: f32| {
        let _ = write!(g, "<path d=\"{d}\" fill=\"none\" stroke=\"{}\"{} stroke-width=\"{}\" stroke-dasharray=\"{dash}\"/>", rgb(e.color), alpha_attr("stroke", e.color), n(width));
    };
    if edges.iter().all(Option::is_some) {
        let half = w / 2.0;
        let inner = Rect { x: r.x + half, y: r.y + half, w: (r.w - w).max(0.0), h: (r.h - w).max(0.0) };
        paint(g, rrect(inner, &Radii { tl: (radii.tl - half).max(0.0), tr: (radii.tr - half).max(0.0), br: (radii.br - half).max(0.0), bl: (radii.bl - half).max(0.0) }), *first, w);
        return;
    }
    if let Some(e) = b.top {
        paint(g, format!("M{} {}H{}", n(r.x), n(r.y + e.width / 2.0), n(r.right())), e, e.width);
    }
    if let Some(e) = b.bottom {
        paint(g, format!("M{} {}H{}", n(r.x), n(r.bottom() - e.width / 2.0), n(r.right())), e, e.width);
    }
    if let Some(e) = b.left {
        paint(g, format!("M{} {}V{}", n(r.x + e.width / 2.0), n(r.y), n(r.bottom())), e, e.width);
    }
    if let Some(e) = b.right {
        paint(g, format!("M{} {}V{}", n(r.right() - e.width / 2.0), n(r.y), n(r.bottom())), e, e.width);
    }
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

/// Borders on some sides only (`border-b`, a table row's rule): one filled bar per side, so `border-b-2` baselines and row rules
/// show. Corner radii are ignored for these (the sides are straight bars).
fn draw_sides(g: &mut String, b: &Border, r: Rect) {
    let top = b.top.map_or(0.0, |e| e.width);
    let bottom = b.bottom.map_or(0.0, |e| e.width);
    let bar = |g: &mut String, e: Edge, x: f32, y: f32, w: f32, h: f32| {
        let _ = write!(g, "<path d=\"M{} {}H{}V{}H{}Z\" fill=\"{}\"{}/>", n(x), n(y), n(x + w), n(y + h), n(x), rgb(e.color), alpha_attr("fill", e.color));
    };
    if let Some(e) = b.top {
        bar(g, e, r.x, r.y, r.w, e.width);
    }
    if let Some(e) = b.bottom {
        bar(g, e, r.x, r.y + r.h - e.width, r.w, e.width);
    }
    let inner = (r.h - top - bottom).max(0.0);
    if let Some(e) = b.left {
        bar(g, e, r.x, r.y + top, e.width, inner);
    }
    if let Some(e) = b.right {
        bar(g, e, r.x + r.w - e.width, r.y + top, e.width, inner);
    }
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
                rrect(Rect { x: r.x + shadow.dx - shadow.spread, y: r.y + shadow.dy - shadow.spread, w: r.w + 2.0 * shadow.spread, h: r.h + 2.0 * shadow.spread }, &grow(&node.radii, shadow.spread)),
                rgb(shadow.color),
                alpha_attr("fill", shadow.color)
            );
        }
        for fill in &node.fills {
            let (attr, extra) = match fill {
                Paint::Solid { color } => (format!("fill=\"{}\"{}", rgb(*color), alpha_attr("fill", *color)), String::new()),
                Paint::Linear { angle, stops } => {
                    gradient += 1;
                    let id = format!("g{gradient}");
                    let (x1, y1, x2, y2) = gradient_line(*angle, r);
                    (format!("fill=\"url(#{id})\""), format!("<linearGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">{}</linearGradient>", n(x1), n(y1), n(x2), n(y2), stops_svg(stops)))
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
        let dashed = [node.border.top, node.border.right, node.border.bottom, node.border.left].iter().flatten().any(|e| e.style != crate::ir::LineStyle::Solid);
        if dashed {
            // drawn as a dashed centre line below
        } else if let (Some(ring), Some(edge)) = (border_ring(&node.border, r, &node.radii), node.border.top) {
            let _ = write!(g, "<path d=\"{ring}\" fill=\"{}\"{} fill-rule=\"evenodd\"/>", rgb(edge.color), alpha_attr("fill", edge.color));
        } else {
            draw_sides(&mut g, &node.border, r);
        }
        draw_dashed(&mut g, &node.border, r, &node.radii);
        if let Some(svg) = diagram_svg(node) {
            g.push_str(&nest_svg(&svg, r));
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

fn diagram_svg(node: &IrNode) -> Option<String> {
    if !matches!(node.kind, crate::ir::NodeKind::Diagram | crate::ir::NodeKind::Icon) {
        return None;
    }
    node.data.as_ref()?.get("svg")?.as_str().map(str::to_string)
}

/// A diagram's own SVG document placed into `r` (aspect-fit, centred): the root becomes a nested `<svg>`.
fn nest_svg(doc: &str, r: Rect) -> String {
    let Some(start) = doc.find("<svg") else { return String::new() };
    let Some(end) = doc[start..].find('>').map(|i| start + i) else { return String::new() };
    let tag = &doc[start..end];
    let attr = |name: &str| -> Option<f32> {
        let key = format!(" {name}=\"");
        let i = tag.find(&key)? + key.len();
        tag[i..].split('"').next()?.trim_end_matches("px").parse().ok()
    };
    let view: Option<Vec<f32>> = tag.find(" viewBox=\"").and_then(|i| {
        let v = &tag[i + 10..];
        let nums: Vec<f32> = v.split('"').next()?.split([' ', ',']).filter_map(|t| t.parse().ok()).collect();
        (nums.len() == 4).then_some(nums)
    });
    let (w, h) = (attr("width").unwrap_or(r.w), attr("height").unwrap_or(r.h));
    let vb = view.map_or_else(|| format!("0 0 {} {}", n(w), n(h)), |v| format!("{} {} {} {}", n(v[0]), n(v[1]), n(v[2]), n(v[3])));
    let body = doc[end + 1..].trim_end().trim_end_matches("</svg>");
    format!("<svg x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" viewBox=\"{vb}\" preserveAspectRatio=\"xMidYMid meet\" overflow=\"hidden\">{body}</svg>", n(r.x), n(r.y), n(r.w), n(r.h))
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

/// Draws a chart from its layout: grid, bands, marks, labels, annotations and the legend.
fn tip(l: &crate::chart::ChartLayout, series: &str, index: usize, value: f64) -> String {
    let cat = l.category_names.get(index).map_or("", String::as_str);
    let mut out = String::new();
    html_escape::encode_text_to_string(format!("{series} · {cat}: {}", crate::chart::format_value(value)), &mut out);
    format!("<title>{out}</title>")
}

fn draw_chart(g: &mut String, l: &crate::chart::ChartLayout) {
    let c = &l.colors;
    let fam = l.font_family.as_str();
    let axis = |anchor, color| TextStyle { size: l.axis_size, weight: 400, anchor, color, family: fam };
    for band in &l.bands {
        let r = band.rect;
        let _ = write!(g, "<path d=\"M{} {}h{}v{}h-{}Z\" fill=\"{}\" fill-opacity=\"0.18\"/>", n(r.x), n(r.y), n(r.w), n(r.h), n(r.w), c.positive);
        svg_text(g, (r.x + 12.0, r.y + l.axis_size + 4.0), &TextStyle { size: l.axis_size, weight: 700, anchor: "start", color: &c.positive, family: fam }, &band.label);
    }
    if !matches!(l.kind.as_str(), "doughnut" | "ring" | "heatmap") {
        for t in &l.ticks {
            let base = t.value == 0.0;
            let stroke = if base { &c.text } else { &c.grid };
            let width = if base { "2" } else { "1" };
            if l.horizontal {
                let _ = write!(g, "<path d=\"M{} {}V{}\" stroke=\"{stroke}\" stroke-width=\"{width}\" fill=\"none\"/>", n(t.pos), n(l.plot.y), n(l.plot.bottom()));
                svg_text(g, (t.pos, l.plot.bottom() + 12.0 + l.axis_size), &axis("middle", &c.text), &t.label);
            } else {
                let _ = write!(g, "<path d=\"M{} {}H{}\" stroke=\"{stroke}\" stroke-width=\"{width}\" fill=\"none\"/>", n(l.plot.x), n(t.pos), n(l.plot.right()));
                svg_text(g, (l.plot.x - 16.0, t.pos + l.axis_size * 0.35), &axis("end", &c.text), &t.label);
            }
        }
    }
    for cat in &l.categories {
        if l.horizontal {
            svg_text(g, (cat.x, cat.y + l.axis_size * 0.35), &axis("end", &c.text), &cat.text);
        } else if l.kind == "heatmap" {
            svg_text(g, (cat.x, cat.y), &axis("middle", &c.text), &cat.text);
        } else {
            svg_text(g, (cat.x, cat.y + l.axis_size), &axis("middle", &c.text), &cat.text);
        }
    }
    for (row, s) in l.series.iter().enumerate().filter(|_| l.kind == "heatmap") {
        svg_text(g, (l.plot.x - 16.0, l.cells.get(row * l.categories.len().max(1)).map_or(0.0, |c| c.rect.y + c.rect.h / 2.0 + l.axis_size * 0.35)), &axis("end", &c.text), &s.name);
    }
    for (ci, cell) in l.cells.iter().enumerate() {
        let r = cell.rect;
        let (row, col) = (ci / l.categories.len().max(1), ci % l.categories.len().max(1));
        let tipt = tip(l, l.series.get(row).map_or("", |s| s.name.as_str()), col, cell.value);
        let _ = write!(g, "<g>{tipt}<path d=\"{}\" fill=\"{}\"/></g>", rrect(r, &Radii { tl: 6.0, tr: 6.0, br: 6.0, bl: 6.0 }), cell.color);
        svg_text(g, (r.x + r.w / 2.0, r.y + r.h / 2.0 + l.label_size * 0.35), &TextStyle { size: l.label_size, weight: 700, anchor: "middle", color: &cell.text_color, family: fam }, &cell.label);
    }
    for s in &l.series {
        for b in &s.bars {
            let r = b.rect;
            let radii = if l.horizontal || b.role == "range" { Radii::default() } else { Radii { tl: 6.0, tr: 6.0, br: 0.0, bl: 0.0 } };
            let _ = write!(g, "<g>{}<path d=\"{}\" fill=\"{}\"/></g>", tip(l, &s.name, b.index, b.value), rrect(r, &radii), b.color);
            if b.show_label {
                let color = if b.label_inside { "#ffffff" } else { "#1f2933" };
                if l.horizontal {
                    svg_text(g, (r.x + r.w + 12.0, b.label_y), &TextStyle { size: l.label_size, weight: 700, anchor: "start", color, family: fam }, &b.label);
                } else {
                    svg_text(g, (r.x + r.w / 2.0, b.label_y), &TextStyle { size: l.label_size, weight: 700, anchor: "middle", color, family: fam }, &b.label);
                }
            }
        }
        draw_line_series(g, l, s);
    }
    if let Some((x, y0, y1)) = l.target {
        let _ = write!(g, "<path d=\"M{} {}V{}\" stroke=\"#1f2933\" stroke-width=\"6\" fill=\"none\"/>", n(x), n(y0 + 6.0), n(y1 - 6.0));
    }
    for e in &l.events {
        let _ = write!(g, "<path d=\"M{} {}V{}\" stroke=\"{}\" stroke-width=\"2\" stroke-dasharray=\"4 6\" fill=\"none\"/>", n(e.x), n(e.y0), n(e.y1), c.text);
        svg_text(g, (e.x + 8.0, e.y0 + l.axis_size), &TextStyle { size: l.axis_size, weight: 700, anchor: "start", color: &c.text, family: fam }, &e.label);
    }
    for arc in &l.arcs {
        let _ = write!(g, "<g><title>{}: {}</title><path d=\"{}\" fill=\"{}\" stroke=\"#ffffff\" stroke-width=\"3\"/></g>", arc.name, crate::chart::format_value(arc.value), arc.d, arc.color);
        if !arc.label.is_empty() {
            svg_text(g, (arc.label_x, arc.label_y + l.label_size * 0.35), &TextStyle { size: l.label_size, weight: 700, anchor: "middle", color: "#ffffff", family: fam }, &arc.label);
        }
    }
    if let Some((text, x, y)) = &l.center {
        svg_text(g, (*x, *y + l.label_size * 0.9 * 0.5 + 20.0), &TextStyle { size: l.label_size * 2.2, weight: 700, anchor: "middle", color: "#1f2933", family: fam }, text);
    }
    if let Some(r) = &l.reference {
        let (d, lx, ly, anchor) = if l.horizontal {
            (format!("M{} {}V{}", n(r.pos), n(r.from), n(r.to)), r.pos, r.from - 8.0, "middle")
        } else {
            (format!("M{} {}H{}", n(r.from), n(r.pos), n(r.to)), if r.label_at_start { r.from } else { r.to }, r.pos - 12.0, if r.label_at_start { "start" } else { "end" })
        };
        let _ = write!(g, "<path d=\"{d}\" stroke=\"{}\" stroke-width=\"3\" stroke-dasharray=\"12 8\" fill=\"none\"/>", c.reference);
        svg_text(g, (lx, ly), &TextStyle { size: l.axis_size, weight: 700, anchor, color: &c.reference, family: fam }, &r.label);
    }
    for it in &l.legend {
        let _ = write!(g, "<path d=\"M{} {}h24v24h-24Z\" fill=\"{}\"/>", n(it.x), n(it.y), it.color);
        svg_text(g, (it.x + 36.0, it.y + 20.0), &axis("start", &c.text), &it.name);
    }
    for e in &l.end_labels {
        svg_text(g, (e.x, e.y), &TextStyle { size: l.axis_size, weight: 700, anchor: "start", color: &e.color, family: fam }, &e.text);
    }
}

fn draw_line_series(g: &mut String, l: &crate::chart::ChartLayout, s: &crate::chart::SeriesLayout) {
    if s.points.is_empty() {
        return;
    }
    let pts: Vec<String> = s.points.iter().map(|p| format!("{} {}", n(p.x), n(p.y))).collect();
    if l.kind == "area" {
        let (first, last) = (&s.points[0], &s.points[s.points.len() - 1]);
        let _ = write!(g, "<path d=\"M{}L{}L{} {}L{} {}Z\" fill=\"{}\" fill-opacity=\"0.25\"/>", pts[0], pts.join("L"), n(last.x), n(l.plot.bottom()), n(first.x), n(l.plot.bottom()), s.color);
    }
    let split = s.points.iter().position(|p| p.forecast).unwrap_or(s.points.len());
    let solid_end = if split < s.points.len() { split } else { s.points.len() - 1 };
    let _ = write!(g, "<path d=\"M{}\" stroke=\"{}\" stroke-width=\"4\" stroke-linejoin=\"round\" fill=\"none\"/>", pts[..=solid_end].join("L"), s.color);
    if split < s.points.len() && split > 0 {
        let _ = write!(g, "<path d=\"M{}\" stroke=\"{}\" stroke-width=\"4\" stroke-dasharray=\"10 8\" fill=\"none\"/>", pts[split - 1..].join("L"), s.color);
    }
    for (pi, p) in s.points.iter().enumerate() {
        let tipt = tip(l, &s.name, pi, p.value);
        let (fill, stroke) = if p.forecast { ("#ffffff", s.color.as_str()) } else { (s.color.as_str(), s.color.as_str()) };
        let _ = write!(g, "<g>{tipt}<circle cx=\"{}\" cy=\"{}\" r=\"6\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"3\"/></g>", n(p.x), n(p.y));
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
    fn a_diagram_svg_is_nested_into_its_box_keeping_the_aspect() {
        let mut s = SlideIr::new("d");
        let mut n = IrNode::new("d/g", "div", crate::ir::NodeKind::Diagram, Rect { x: 100.0, y: 50.0, w: 800.0, h: 400.0 });
        n.data = Some(serde_json::json!({ "svg": "<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1920\" height=\"1080\"><rect width=\"10\" height=\"10\"/></svg>\n" }));
        s.nodes.push(n);
        let out = render_svg(&s);
        assert!(out.contains("<svg x=\"100\" y=\"50\" width=\"800\" height=\"400\" viewBox=\"0 0 1920 1080\" preserveAspectRatio=\"xMidYMid meet\""), "{out}");
        assert!(out.contains("<rect width=\"10\" height=\"10\"/></svg></g>"));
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
