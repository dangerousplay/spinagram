//! Slide QA rules over the IR (design §4.9): what `deck check` reports before anyone exports.

#![expect(clippy::many_single_char_names, clippy::cast_precision_loss, reason = "colour maths: rgb/xyz/lab channel names; 8-bit channels are exact in f32")]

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

fn nearest_clip(slide: &SlideIr, node: &IrNode) -> Option<Rect> {
    let mut cur = Some(node);
    while let Some(n) = cur {
        if n.clip.is_some() {
            return n.clip;
        }
        cur = n.parent.as_deref().and_then(|p| slide.node(p));
    }
    None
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
        let by = u.class.as_ref().map_or_else(String::new, |c| format!(": class `{c}` sets it"));
        out.push(finding("unsupported-css", Severity::Error, slide, node, format!("`{}` cannot be exported as a native PowerPoint object on {}{by} (remove it, or mark the element data-export=\"image\" to export it as a picture)", u.property, u.element)));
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
    for n in slide.nodes.iter().filter(|n| !decor(n)) {
        let Some(clip) = nearest_clip(slide, n) else { continue };
        for t in &n.text {
            let r = t.rect;
            if r.x < clip.x - 1.0 || r.y < clip.y - 1.0 || r.right() > clip.right() + 1.0 || r.bottom() > clip.bottom() + 1.0 {
                out.push(finding("clipped", Severity::Error, slide, Some(n), format!("text `{}` of {} is cut off by an `overflow: hidden` ancestor", t.text, n.id)));
            }
        }
    }
    out.extend(check_type(slide));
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

/// Smallest readable text at 1920 px width: a warning under 18 px, an error under 12 px (`min-font-size`, SLD-41).
pub const MIN_FONT_WARN: f32 = 18.0;
/// Below this size text is unreadable on any screen.
pub const MIN_FONT_ERROR: f32 = 12.0;

/// The colour a node's text sits on: its ancestors' solid fills composited over the slide surface (white), nearest first.
fn backdrop(slide: &SlideIr, node: &IrNode) -> Option<[f32; 3]> {
    let mut layers: Vec<crate::ir::Color> = Vec::new();
    let mut cur = Some(node);
    while let Some(n) = cur {
        for f in &n.fills {
            match f {
                crate::ir::Paint::Solid { color } if color.a > 0.0 => layers.push(*color),
                crate::ir::Paint::Linear { .. } | crate::ir::Paint::Radial { .. } | crate::ir::Paint::Image { .. } => return None,
                crate::ir::Paint::Solid { .. } => {}
            }
        }
        if layers.last().is_some_and(|c| c.a >= 0.999) {
            break;
        }
        cur = n.parent.as_deref().and_then(|p| slide.node(p));
    }
    let mut rgb = [1.0_f32; 3];
    for c in layers.iter().rev() {
        let src = [c.r, c.g, c.b].map(|v| srgb_to_linear(f32::from(v)));
        for i in 0..3 {
            rgb[i] = src[i] * c.a + rgb[i] * (1.0 - c.a);
        }
    }
    Some(rgb)
}

/// `min-font-size` and `text-contrast` (SLD-41, SLD-42): type that cannot be read at presentation distance.
fn check_type(slide: &SlideIr) -> Vec<Finding> {
    let mut out = Vec::new();
    for n in slide.nodes.iter().filter(|n| !decor(n) && n.export != ExportMode::Image) {
        for t in &n.text {
            if t.size < MIN_FONT_ERROR {
                out.push(finding("min-font-size", Severity::Error, slide, Some(n), format!("`{}` is {:.0} px: below {MIN_FONT_ERROR:.0} px it cannot be read (aim for 24 px body, 18 px labels at 1920 px width)", t.text, t.size)));
            } else if t.size < MIN_FONT_WARN {
                out.push(finding("min-font-size", Severity::Warning, slide, Some(n), format!("`{}` is {:.0} px: labels should be at least {MIN_FONT_WARN:.0} px at 1920 px width", t.text, t.size)));
            }
            let Some(bg) = backdrop(slide, n) else { continue };
            let fg = [t.color.r, t.color.g, t.color.b].map(|v| srgb_to_linear(f32::from(v)));
            let fg = if t.color.a < 1.0 { [0, 1, 2].map(|i| fg[i] * t.color.a + bg[i] * (1.0 - t.color.a)) } else { fg };
            let ratio = contrast(fg, bg);
            let large = t.size >= 24.0 || (t.weight >= 700.0 && t.size >= 18.66);
            let need = if large { 3.0 } else { 4.5 };
            if ratio < need {
                let severity = if ratio < 3.0 { Severity::Error } else { Severity::Warning };
                out.push(finding("text-contrast", severity, slide, Some(n), format!("`{}` has contrast {ratio:.1}:1 on its background (needs {need}:1 for {} text): change the text or the fill colour", t.text, if large { "large" } else { "normal" })));
            }
        }
    }
    out
}

fn srgb_to_linear(c: f32) -> f32 {
    let c = c / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn rgb_of(hex: &str) -> [f32; 3] {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    [((v >> 16) & 255) as f32, ((v >> 8) & 255) as f32, (v & 255) as f32].map(srgb_to_linear)
}

fn lab(lin: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = lin;
    let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
    let f = |t: f32| if t > 0.008_856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

fn delta_e(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Colour-vision-deficiency simulations on linear RGB (Machado et al. 2009, severity 1.0): protan, deutan, tritan.
const CVD: [[[f32; 3]; 3]; 3] = [
    [[0.152_286, 1.052_583, -0.204_868], [0.114_503, 0.786_281, 0.099_216], [-0.003_882, -0.048_116, 1.051_998]],
    [[0.367_322, 0.860_646, -0.227_968], [0.280_085, 0.672_501, 0.047_413], [-0.011_820, 0.042_940, 0.968_881]],
    [[1.255_528, -0.076_749, -0.178_779], [-0.078_411, 0.930_809, 0.147_602], [0.004_733, 0.691_367, 0.303_900]],
];

fn simulate(m: &[[f32; 3]; 3], c: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|i| (m[i][0] * c[0] + m[i][1] * c[1] + m[i][2] * c[2]).clamp(0.0, 1.0))
}

fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    let l = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let (hi, lo) = (l(a).max(l(b)), l(a).min(l(b)));
    (hi + 0.05) / (lo + 0.05)
}

/// `palette`: the categorical palette of the theme must hold up (lightness band, chroma floor, adjacent colours distinguishable
/// under normal vision and the three colour-vision deficiencies with Delta E >= 8, contrast >= 3 against the surface).
#[must_use]
pub fn check_palette(palette: &[String], surface: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut push = |msg: String| out.push(Finding { rule: "palette".into(), severity: Severity::Error, slide: String::new(), element: None, rect: None, message: msg });
    let surf = rgb_of(surface);
    for (i, c) in palette.iter().enumerate() {
        let [l, a, b] = lab(rgb_of(c));
        let chroma = a.hypot(b);
        if !(35.0..=80.0).contains(&l) {
            push(format!("palette slot {i} ({c}): lightness L* {l:.0} is outside 35..80"));
        }
        if chroma < 25.0 {
            push(format!("palette slot {i} ({c}): chroma {chroma:.0} is below the floor of 25 (it reads as grey)"));
        }
        let ratio = contrast(rgb_of(c), surf);
        if ratio < 3.0 {
            push(format!("palette slot {i} ({c}): contrast {ratio:.1}:1 against the surface {surface} is below 3:1"));
        }
    }
    for (i, w) in palette.windows(2).enumerate() {
        let (a, b) = (rgb_of(&w[0]), rgb_of(&w[1]));
        let mut worst = (delta_e(lab(a), lab(b)), "normal vision");
        for (m, name) in CVD.iter().zip(["protanopia", "deuteranopia", "tritanopia"]) {
            let d = delta_e(lab(simulate(m, a)), lab(simulate(m, b)));
            if d < worst.0 {
                worst = (d, name);
            }
        }
        if worst.0 < 8.0 {
            push(format!("palette slots {i} and {} ({} / {}): Delta E {:.1} under {} is below 8", i + 1, w[0], w[1], worst.0, worst.1));
        }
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
        s.css.unsupported.push(UnsupportedCss { element: "s/a".into(), property: "clip-path".into(), class: None });
        s.nodes = vec![a.clone()];
        let f = check_slide(&s, &fonts());
        assert_eq!((f[0].rule.as_str(), f[0].severity), ("unsupported-css", Severity::Error));
        a.export = ExportMode::Image;
        s.nodes = vec![a];
        assert_eq!(rules(&check_slide(&s, &fonts())), Vec::<&str>::new());
    }

    #[test]
    fn text_cut_off_by_an_overflow_hidden_ancestor_is_reported() {
        let mut s = SlideIr::new("s");
        let mut card = node("s/card", Rect { x: 100.0, y: 100.0, w: 150.0, h: 60.0 });
        card.clip = Some(card.rect);
        let mut t = node("s/card/t", Rect { x: 100.0, y: 100.0, w: 600.0, h: 40.0 });
        t.parent = Some("s/card".into());
        t.text.push(run("a line far too long for the card", 100.0, 110.0));
        s.nodes = vec![card, t];
        let f = check_slide(&s, &fonts());
        assert_eq!(rules(&f), vec!["clipped"]);
        s.nodes[1].text[0].rect.w = 100.0;
        assert_eq!(rules(&check_slide(&s, &fonts())), Vec::<&str>::new());
    }

    #[test]
    fn the_default_chart_palette_passes_every_colour_check() {
        let p = crate::chart::Colors::default().palette;
        assert_eq!(check_palette(&p, "#ffffff").iter().map(|f| f.message.clone()).collect::<Vec<_>>(), Vec::<String>::new());
    }

    #[test]
    fn bad_palettes_name_each_failing_slot_and_pair() {
        let bad = ["#3b6fd4", "#3d70d6", "#c8c8c8", "#ffff99"].map(String::from);
        let f = check_palette(&bad, "#ffffff");
        let msgs = f.iter().map(|f| f.message.as_str()).collect::<Vec<_>>().join("\n");
        assert!(msgs.contains("slots 0 and 1") && msgs.contains("Delta E"), "{msgs}");
        assert!(msgs.contains("slot 2 (#c8c8c8): chroma") && msgs.contains("slot 3 (#ffff99): lightness"), "{msgs}");
        assert!(msgs.contains("slot 3 (#ffff99): contrast"), "{msgs}");
        // the CVD check catches a red/green pair that looks fine to normal vision
        let rg = check_palette(&["#d62728".to_string(), "#2ca02c".to_string()], "#ffffff");
        assert!(rg.iter().any(|f| f.message.contains("deuteranopia") || f.message.contains("protanopia")), "{rg:?}");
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
