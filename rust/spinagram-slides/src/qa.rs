//! Slide QA rules over the IR (design §4.9): what `deck check` reports before anyone exports.

use crate::ir::{ExportMode, Finding, FontFace, IrNode, Rect, Severity, SlideIr, SLIDE_HEIGHT, SLIDE_WIDTH};

/// A glyph box: the font size scaled by 0.92 and centred in the line box (the rule proven on the spike).
fn glyph_box(r: &crate::ir::TextRun) -> Rect {
    let h = r.size * 0.92;
    Rect { x: r.rect.x, y: r.rect.y + (r.rect.h - h) / 2.0, w: r.rect.w, h }
}

fn paints(n: &IrNode) -> bool {
    !(n.fills.is_empty() && n.text.is_empty() && n.border.top.is_none() && n.border.bottom.is_none() && n.border.left.is_none() && n.border.right.is_none())
}

fn decor(n: &IrNode) -> bool {
    n.data.as_ref().and_then(|d| d.get("data-qa")).and_then(serde_json::Value::as_str) == Some("decor")
}

fn finding(rule: &str, severity: Severity, slide: &SlideIr, node: Option<&IrNode>, message: String) -> Finding {
    Finding { rule: rule.into(), severity, slide: slide.id.clone(), element: node.map(|n| n.id.clone()), rect: node.map(|n| n.rect), message }
}

/// Runs every rule on one slide. `fonts` are the registered faces (`font-missing`).
#[must_use]
pub fn check_slide(slide: &SlideIr, fonts: &[FontFace]) -> Vec<Finding> {
    let mut out = Vec::new();
    for u in &slide.css.unsupported {
        let node = slide.node(&u.element);
        if node.is_some_and(|n| n.export == ExportMode::Image) {
            continue;
        }
        out.push(finding("unsupported-css", Severity::Error, slide, node, format!("`{}` cannot be exported as a native PowerPoint object on {} (mark the element data-export=\"image\" to export it as a picture)", u.property, u.element)));
    }
    if !slide.css.keyframes.is_empty() || slide.css.transitions > 0 {
        out.push(finding(
            "animation-not-exported",
            Severity::Info,
            slide,
            None,
            format!("animation is not exported yet ({} @keyframes, {} transition declarations); the slide is drawn at t = {} ms", slide.css.keyframes.len(), slide.css.transitions, slide.t_ms),
        ));
    }
    for n in slide.nodes.iter().filter(|n| paints(n) && !decor(n)) {
        let r = n.rect;
        if r.x < -1.0 || r.y < -1.0 || r.right() > SLIDE_WIDTH + 1.0 || r.bottom() > SLIDE_HEIGHT + 1.0 {
            out.push(finding("outside", Severity::Error, slide, Some(n), format!("{} leaves the {SLIDE_WIDTH}x{SLIDE_HEIGHT} slide: x {:.0}..{:.0}, y {:.0}..{:.0}", n.id, r.x, r.right(), r.y, r.bottom())));
        }
    }
    let runs: Vec<(&IrNode, Rect)> = slide.nodes.iter().filter(|n| !decor(n)).flat_map(|n| n.text.iter().map(move |t| (n, glyph_box(t)))).collect();
    for (i, (a, ra)) in runs.iter().enumerate() {
        for (b, rb) in &runs[i + 1..] {
            if a.id == b.id || !ra.intersects(rb) {
                continue;
            }
            let (w, h) = (ra.right().min(rb.right()) - ra.x.max(rb.x), ra.bottom().min(rb.bottom()) - ra.y.max(rb.y));
            if w * h > 1.0 {
                out.push(finding("text-overlap", Severity::Error, slide, Some(a), format!("text of {} overlaps text of {} ({w:.0}x{h:.0} px)", a.id, b.id)));
            }
        }
    }
    let mut missing: Vec<&str> = Vec::new();
    for t in slide.nodes.iter().flat_map(|n| &n.text) {
        if !fonts.iter().any(|f| f.family == t.family) && !missing.contains(&t.family.as_str()) {
            missing.push(&t.family);
        }
    }
    for fam in missing {
        out.push(finding("font-missing", Severity::Warning, slide, None, format!("font `{fam}` is not registered: the preview uses a fallback and PowerPoint substitutes it")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Color, NodeKind, Paint, TextRun, UnsupportedCss};

    fn run(text: &str, x: f32, y: f32) -> TextRun {
        TextRun {
            text: text.into(),
            rect: Rect { x, y, w: 200.0, h: 40.0 },
            line: 0,
            family: "Noto Sans".into(),
            size: 30.0,
            weight: 400.0,
            italic: false,
            color: Color::rgb(0, 0, 0),
            letter_spacing: 0.0,
            baseline: 30.0,
        }
    }

    fn node(id: &str, rect: Rect) -> IrNode {
        IrNode::new(id, "div", NodeKind::Box, rect)
    }

    fn fonts() -> Vec<FontFace> {
        vec![FontFace { family: "Noto Sans".into(), weight: 400, italic: false }]
    }

    fn rules(f: &[Finding]) -> Vec<&str> {
        f.iter().map(|f| f.rule.as_str()).collect()
    }

    #[test]
    fn overlapping_text_of_two_elements_is_reported_and_decor_is_exempt() {
        let mut s = SlideIr::new("s");
        let mut a = node("s/a", Rect { x: 0.0, y: 0.0, w: 200.0, h: 40.0 });
        a.text.push(run("alpha", 100.0, 100.0));
        let mut b = node("s/b", Rect { x: 0.0, y: 0.0, w: 200.0, h: 40.0 });
        b.text.push(run("beta", 150.0, 110.0));
        s.nodes = vec![a, b];
        let f = check_slide(&s, &fonts());
        assert_eq!(rules(&f), vec!["text-overlap"]);
        assert_eq!(f[0].element.as_deref(), Some("s/a"));
        s.nodes[1].data = Some(serde_json::json!({ "data-qa": "decor" }));
        assert_eq!(rules(&check_slide(&s, &fonts())), Vec::<&str>::new());
    }

    #[test]
    fn lines_of_one_element_and_neighbours_do_not_collide() {
        let mut s = SlideIr::new("s");
        let mut a = node("s/a", Rect { x: 0.0, y: 0.0, w: 200.0, h: 80.0 });
        a.text.push(run("one", 100.0, 100.0));
        a.text.push(run("two", 100.0, 100.0));
        let mut b = node("s/b", Rect { x: 0.0, y: 0.0, w: 200.0, h: 40.0 });
        b.text.push(run("next", 100.0, 140.0));
        s.nodes = vec![a, b];
        assert_eq!(rules(&check_slide(&s, &fonts())), Vec::<&str>::new());
    }

    #[test]
    fn painted_elements_outside_the_slide_are_errors_but_empty_boxes_are_not() {
        let mut s = SlideIr::new("s");
        let mut a = node("s/a", Rect { x: 1800.0, y: 100.0, w: 300.0, h: 50.0 });
        a.fills.push(Paint::Solid { color: Color::rgb(1, 1, 1) });
        let empty = node("s/e", Rect { x: -500.0, y: 0.0, w: 10.0, h: 10.0 });
        s.nodes = vec![a, empty];
        let f = check_slide(&s, &fonts());
        assert_eq!(rules(&f), vec!["outside"]);
        assert_eq!(f[0].element.as_deref(), Some("s/a"));
    }

    #[test]
    fn unsupported_css_is_an_error_unless_the_element_is_an_image() {
        let mut s = SlideIr::new("s");
        let mut a = node("s/a", Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 });
        s.css.unsupported.push(UnsupportedCss { element: "s/a".into(), property: "clip-path".into() });
        s.nodes = vec![a.clone()];
        let f = check_slide(&s, &fonts());
        assert_eq!((f[0].rule.as_str(), f[0].severity), ("unsupported-css", Severity::Error));
        a.export = ExportMode::Image;
        s.nodes = vec![a];
        assert_eq!(rules(&check_slide(&s, &fonts())), Vec::<&str>::new());
    }

    #[test]
    fn animation_is_info_and_unregistered_fonts_warn() {
        let mut s = SlideIr::new("s");
        s.css.keyframes.push("rise".into());
        let mut a = node("s/a", Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 });
        let mut t = run("x", 0.0, 0.0);
        t.family = "Missing Sans".into();
        a.text.push(t);
        s.nodes = vec![a];
        let f = check_slide(&s, &fonts());
        assert_eq!(rules(&f), vec!["animation-not-exported", "font-missing"]);
        assert_eq!((f[0].severity, f[1].severity), (Severity::Info, Severity::Warning));
    }
}
