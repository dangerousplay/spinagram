//! Chart geometry (design §4.8): scales, ticks, the plot rectangle, marks and annotation positions, computed once so the
//! SVG preview and the `PowerPoint` writer draw from the same numbers.
//!
//! M1 covers the column chart with value labels, a reference line and one highlighted bar.

use serde::{Deserialize, Serialize};

use crate::ir::{Finding, NodeKind, Rect, Severity, SlideIr};

/// One data series.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Series {
    /// Legend name.
    pub name: String,
    /// One value per category.
    pub values: Vec<f64>,
}

/// A horizontal reference line (average, goal).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reference {
    /// Value on the y axis.
    pub value: f64,
    /// Label drawn at the right end.
    pub label: String,
}

/// Colours of a chart as `#rrggbb`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Colors {
    /// Bars.
    pub accent: String,
    /// The highlighted bar.
    pub highlight: String,
    /// Grid lines and the baseline.
    pub grid: String,
    /// Labels.
    pub text: String,
    /// Reference line.
    pub reference: String,
}

impl Default for Colors {
    fn default() -> Self {
        Self { accent: "#3b6fd4".into(), highlight: "#e0892b".into(), grid: "#d9dee5".into(), text: "#52606d".into(), reference: "#c0392b".into() }
    }
}

/// What an author declares in `<Chart>`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartSpec {
    /// `column` (the only type in M1).
    #[serde(rename = "type")]
    pub kind: String,
    /// Category labels.
    pub categories: Vec<String>,
    /// Series (M1 draws the first).
    pub series: Vec<Series>,
    /// Reference line.
    #[serde(default)]
    pub reference: Option<Reference>,
    /// Index of the highlighted category.
    #[serde(default)]
    pub highlight: Option<usize>,
    /// Draw the value above each bar.
    #[serde(default = "yes", rename = "valueLabels")]
    pub value_labels: bool,
    /// Colours (theme defaults when absent).
    #[serde(default)]
    pub colors: Colors,
}

fn yes() -> bool {
    true
}

/// A bar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bar {
    /// Category index.
    pub index: usize,
    /// Value.
    pub value: f64,
    /// Bar rectangle in slide pixels.
    pub rect: Rect,
    /// Value label text and anchor (centre x, baseline-ish y of the label top).
    pub label: String,
    /// Highlighted bar.
    pub highlighted: bool,
    /// Baseline y of the value label.
    pub label_y: f32,
    /// The label sits inside the bar top (white) because above the bar it would touch the reference line.
    pub label_inside: bool,
}

/// Box of a value label centred on a bar: `(x0, x1, top, bottom)` in slide pixels.
#[must_use]
pub fn label_box(bar_x_center: f32, text: &str, size: f32, baseline: f32) -> (f32, f32, f32, f32) {
    #[expect(clippy::cast_precision_loss, reason = "label lengths are tiny")]
    let w = text.chars().count() as f32 * size * 0.62;
    (bar_x_center - w / 2.0, bar_x_center + w / 2.0, baseline - size * 0.8, baseline + size * 0.2)
}

/// A tick on the value axis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tick {
    /// Value.
    pub value: f64,
    /// Slide y of the tick.
    pub y: f32,
    /// Formatted label.
    pub label: String,
}

/// A category label position.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CategoryLabel {
    /// Text.
    pub text: String,
    /// Centre x.
    pub x: f32,
    /// Top y of the label box.
    pub y: f32,
}

/// The reference line in slide pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RefLine {
    /// y of the line.
    pub y: f32,
    /// Left end.
    pub x0: f32,
    /// Right end.
    pub x1: f32,
    /// Label.
    pub label: String,
}

/// Everything a writer needs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartLayout {
    /// The chart's own box.
    pub frame: Rect,
    /// The plot (inner) area in slide pixels: where `PowerPoint` must put the plot area.
    pub plot: Rect,
    /// Axis maximum (minimum is 0).
    pub y_max: f64,
    /// Axis step.
    pub y_step: f64,
    /// Value-axis ticks.
    pub ticks: Vec<Tick>,
    /// Bars of the first series.
    pub bars: Vec<Bar>,
    /// Category labels.
    pub categories: Vec<CategoryLabel>,
    /// Reference line.
    pub reference: Option<RefLine>,
    /// Gap between bars as a fraction of the bar width (`PowerPoint` `gapWidth` / 100).
    pub gap: f32,
    /// Colours.
    pub colors: Colors,
    /// Font family of every label.
    pub font_family: String,
    /// Value-label size in px.
    pub label_size: f32,
    /// Axis-label size in px.
    pub axis_size: f32,
}

/// Left margin for value-axis labels, bottom for category labels, top for value labels, right padding.
const MARGIN: (f32, f32, f32, f32) = (96.0, 64.0, 48.0, 32.0);
const BAR_FRACTION: f32 = 0.6;
const LABEL_SIZE: f32 = 26.0;

/// A "nice" axis step for `max` aiming at about five ticks.
#[must_use]
pub fn nice_step(max: f64) -> f64 {
    if max <= 0.0 {
        return 1.0;
    }
    let raw = max / 5.0;
    let exp = raw.log10().floor();
    let base = 10f64.powf(exp);
    let m = raw / base;
    let nice = if m <= 1.0 { 1.0 } else if m <= 2.0 { 2.0 } else if m <= 5.0 { 5.0 } else { 10.0 };
    nice * base
}

fn fmt(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 { format!("{v:.0}") } else { format!("{v}") }
}

/// Lays out a column chart inside `frame`.
///
/// # Errors
/// A message when the spec is not drawable (no series, mismatched lengths, unsupported type).
#[expect(clippy::cast_possible_truncation, clippy::cast_precision_loss, reason = "px geometry and category counts fit f32")]
pub fn layout_chart(spec: &ChartSpec, frame: Rect) -> Result<ChartLayout, String> {
    if spec.kind != "column" {
        return Err(format!("chart type `{}` is not supported yet (column)", spec.kind));
    }
    let Some(series) = spec.series.first() else { return Err("a chart needs at least one series".into()) };
    if series.values.len() != spec.categories.len() {
        return Err(format!("series `{}` has {} values for {} categories", series.name, series.values.len(), spec.categories.len()));
    }
    let top = series.values.iter().copied().fold(spec.reference.as_ref().map_or(0.0, |r| r.value), f64::max);
    let step = nice_step(top);
    let y_max = (top / step).ceil().max(1.0) * step;
    let plot = Rect { x: frame.x + MARGIN.0, y: frame.y + MARGIN.2, w: (frame.w - MARGIN.0 - MARGIN.3).max(1.0), h: (frame.h - MARGIN.1 - MARGIN.2).max(1.0) };
    let y_of = |v: f64| plot.bottom() - (v / y_max) as f32 * plot.h;
    let mut ticks = Vec::new();
    let mut v = 0.0;
    while v <= y_max + step * 1e-6 {
        ticks.push(Tick { value: v, y: y_of(v), label: fmt(v) });
        v += step;
    }
    let n = spec.categories.len().max(1) as f32;
    let band = plot.w / n;
    let bar_w = band * BAR_FRACTION;
    let bars = series
        .values
        .iter()
        .enumerate()
        .map(|(i, &value)| {
            let x = plot.x + band * i as f32 + (band - bar_w) / 2.0;
            let y = y_of(value);
            let rect = Rect { x, y, w: bar_w, h: plot.bottom() - y };
            let label = fmt(value);
            let above = y - 12.0;
            let hits = |base: f32| {
                spec.reference.as_ref().is_some_and(|r| {
                    let (_, _, top, bottom) = label_box(x + bar_w / 2.0, &label, LABEL_SIZE, base);
                    let ry = y_of(r.value);
                    ry + 2.0 > top && ry - 2.0 < bottom
                })
            };
            let inside = hits(above) && rect.h > LABEL_SIZE + 24.0;
            let label_y = if inside { y + LABEL_SIZE + 8.0 } else { above };
            Bar { index: i, value, rect, label, highlighted: spec.highlight == Some(i), label_y, label_inside: inside }
        })
        .collect();
    let categories = spec
        .categories
        .iter()
        .enumerate()
        .map(|(i, t)| CategoryLabel { text: t.clone(), x: plot.x + band * (i as f32 + 0.5), y: plot.bottom() + 12.0 })
        .collect();
    let reference = spec.reference.as_ref().map(|r| RefLine { y: y_of(r.value), x0: plot.x, x1: plot.right(), label: r.label.clone() });
    Ok(ChartLayout {
        frame,
        plot,
        y_max,
        y_step: step,
        ticks,
        bars,
        categories,
        reference,
        gap: (1.0 - BAR_FRACTION) / BAR_FRACTION,
        colors: spec.colors.clone(),
        font_family: "Noto Sans".into(),
        label_size: LABEL_SIZE,
        axis_size: 22.0,
    })
}

/// `text-on-line`: a value label whose box crosses the reference line of its chart.
#[must_use]
pub fn check(slide: &SlideIr) -> Vec<Finding> {
    let mut out = Vec::new();
    for node in slide.nodes.iter().filter(|n| n.kind == NodeKind::Chart) {
        let Some(layout) = node.data.as_ref().and_then(|d| d.get("layout")).and_then(|l| serde_json::from_value::<ChartLayout>(l.clone()).ok()) else { continue };
        let Some(r) = &layout.reference else { continue };
        for b in &layout.bars {
            let (x0, x1, top, bottom) = label_box(b.rect.x + b.rect.w / 2.0, &b.label, layout.label_size, b.label_y);
            if r.y + 1.5 > top && r.y - 1.5 < bottom && x1 > r.x0 && x0 < r.x1 {
                out.push(Finding {
                    rule: "text-on-line".into(),
                    severity: Severity::Error,
                    slide: slide.id.clone(),
                    element: Some(node.id.clone()),
                    rect: Some(Rect { x: x0, y: top, w: x1 - x0, h: bottom - top }),
                    message: format!("value label `{}` of {} crosses the reference line `{}`", b.label, node.id, r.label),
                });
            }
        }
    }
    out
}

/// Turns every `chart` node of a slide into a node whose `data` holds `{spec, layout}`; unusable specs become findings.
pub fn enrich(slide: &mut SlideIr) -> Vec<Finding> {
    let mut findings = Vec::new();
    let family = slide.nodes.iter().filter_map(|n| n.text.first()).map(|t| t.family.clone()).next();
    let slide_id = slide.id.clone();
    for node in slide.nodes.iter_mut().filter(|n| n.kind == NodeKind::Chart) {
        let raw = node.data.as_ref().and_then(|d| d.get("data-sp-chart")).and_then(serde_json::Value::as_str).unwrap_or("");
        let fail = |message: String| Finding { rule: "chart-error".into(), severity: Severity::Error, slide: slide_id.clone(), element: Some(node.id.clone()), rect: Some(node.rect), message };
        let spec: ChartSpec = match serde_json::from_str(raw) {
            Ok(s) => s,
            Err(e) => {
                findings.push(fail(format!("invalid chart spec: {e}")));
                continue;
            }
        };
        match layout_chart(&spec, node.rect) {
            Ok(mut layout) => {
                if let Some(f) = &family {
                    layout.font_family.clone_from(f);
                }
                node.data = Some(serde_json::json!({ "spec": spec, "layout": layout }));
            }
            Err(e) => findings.push(fail(e)),
        }
    }
    findings
}

#[cfg(test)]
#[expect(clippy::cast_possible_truncation, reason = "test geometry fits f32")]
mod tests {
    use super::*;

    fn spec() -> ChartSpec {
        ChartSpec {
            kind: "column".into(),
            categories: ["Q1", "Q2", "Q3", "Q4"].map(String::from).to_vec(),
            series: vec![Series { name: "Deploys".into(), values: vec![200.0, 240.0, 280.0, 420.0] }],
            reference: Some(Reference { value: 288.0, label: "avg 288".into() }),
            highlight: Some(3),
            value_labels: true,
            colors: Colors::default(),
        }
    }

    const FRAME: Rect = Rect { x: 100.0, y: 200.0, w: 1000.0, h: 500.0 };

    #[test]
    fn nice_steps_follow_1_2_5() {
        assert_eq!([nice_step(420.0), nice_step(7.0), nice_step(0.9), nice_step(0.0)], [100.0, 2.0, 0.2, 1.0]);
    }

    #[test]
    fn scale_plot_and_ticks_are_consistent() {
        let l = layout_chart(&spec(), FRAME).unwrap();
        assert_eq!((l.y_max, l.y_step), (500.0, 100.0));
        assert_eq!(l.plot, Rect { x: 196.0, y: 248.0, w: 872.0, h: 388.0 });
        assert_eq!(l.ticks.len(), 6);
        assert!((l.ticks[0].y - l.plot.bottom()).abs() < 1e-3 && (l.ticks[5].y - l.plot.y).abs() < 1e-3);
        assert_eq!(l.ticks[5].label, "500");
    }

    #[test]
    fn bars_sit_on_the_baseline_with_height_proportional_to_value() {
        let l = layout_chart(&spec(), FRAME).unwrap();
        for b in &l.bars {
            assert!((b.rect.bottom() - l.plot.bottom()).abs() < 1e-3);
            let want = (b.value / l.y_max) as f32 * l.plot.h;
            assert!((b.rect.h - want).abs() < 1e-3);
        }
        assert!(l.bars[3].highlighted && !l.bars[0].highlighted);
        let band = l.plot.w / 4.0;
        assert!((l.bars[1].rect.x + l.bars[1].rect.w / 2.0 - (l.plot.x + band * 1.5)).abs() < 1e-3, "bars are centred in their band");
    }

    #[test]
    fn reference_line_uses_the_same_scale_as_the_bars() {
        let l = layout_chart(&spec(), FRAME).unwrap();
        let r = l.reference.unwrap();
        let expect = l.plot.bottom() - (288.0 / 500.0) as f32 * l.plot.h;
        assert!((r.y - expect).abs() < 1e-3 && (r.x0, r.x1) == (l.plot.x, l.plot.right()));
        assert!(r.y > l.bars[3].rect.y && r.y < l.bars[0].rect.y, "between the 200 and 420 bars");
    }

    #[test]
    fn a_label_that_would_sit_on_the_reference_line_moves_inside_its_bar() {
        // the example deck: 260 is just below the 288 average line
        let s = ChartSpec { series: vec![Series { name: "d".into(), values: vec![200.0, 240.0, 280.0, 260.0, 330.0, 420.0] }], categories: ["Q1", "Q2", "Q3", "Q4", "Q5", "Q6"].map(String::from).to_vec(), ..spec() };
        let l = layout_chart(&s, Rect { x: 0.0, y: 0.0, w: 1500.0, h: 560.0 }).unwrap();
        assert!(l.bars[3].label_inside && !l.bars[0].label_inside, "{:?}", l.bars.iter().map(|b| b.label_inside).collect::<Vec<_>>());
        let mut slide = SlideIr::new("s");
        let mut node = crate::ir::IrNode::new("s/c", "div", NodeKind::Chart, l.frame);
        node.data = Some(serde_json::json!({ "layout": l.clone() }));
        slide.nodes.push(node.clone());
        assert_eq!(check(&slide), vec![]);
        // forcing the old placement is caught
        let mut bad = l;
        bad.bars[3].label_y = bad.bars[3].rect.y - 12.0;
        node.data = Some(serde_json::json!({ "layout": bad }));
        slide.nodes = vec![node];
        let f = check(&slide);
        assert_eq!((f.len(), f[0].rule.as_str()), (1, "text-on-line"));
    }

    #[test]
    fn the_axis_covers_a_reference_above_every_bar() {
        let mut s = spec();
        s.reference = Some(Reference { value: 900.0, label: "goal".into() });
        assert_eq!(layout_chart(&s, FRAME).unwrap().y_max, 1000.0);
    }

    #[test]
    fn bad_specs_say_what_is_wrong() {
        let mut s = spec();
        s.series[0].values.pop();
        assert!(layout_chart(&s, FRAME).unwrap_err().contains("4 categories"));
        s.kind = "pie".into();
        assert!(layout_chart(&s, FRAME).unwrap_err().contains("not supported yet"));
        s.series.clear();
        s.kind = "column".into();
        assert!(layout_chart(&s, FRAME).unwrap_err().contains("at least one series"));
    }
}
