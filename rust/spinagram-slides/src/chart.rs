//! Chart geometry (design §4.8): scales, ticks, the plot rectangle, marks and annotation positions, computed once so the
//! SVG preview and the `PowerPoint` writer draw from the same numbers.
//!
//! Types: `column`, `bar`, `stacked`, `line`, `area`, `waterfall`, `doughnut`, `ring`, `bullet`, `heatmap`.

#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::many_single_char_names,
    reason = "px geometry and category counts fit f32; the layout of ten chart types reads best as one function per family"
)]

use serde::{Deserialize, Serialize};

use crate::ir::{Finding, NodeKind, Rect, Severity, SlideIr};

/// One data series. `slot` pins its colour in the fixed categorical order, so filtering series out never re-colours the rest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Series {
    /// Legend name.
    pub name: String,
    /// One value per category.
    pub values: Vec<f64>,
    /// Palette slot (defaults to the series' own index).
    #[serde(default)]
    pub slot: Option<usize>,
}

/// A horizontal reference line (average, goal).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reference {
    /// Value on the value axis.
    pub value: f64,
    /// Label drawn at the right end.
    pub label: String,
}

/// A goal band between two values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Band {
    /// Lower value.
    pub from: f64,
    /// Upper value.
    pub to: f64,
    /// Label.
    pub label: String,
}

/// An event marker at a category.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// Category index.
    pub category: usize,
    /// Label.
    pub label: String,
}

/// Colours as `#rrggbb`. `palette` is the fixed categorical order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Colors {
    /// Categorical colours in fixed order.
    pub palette: Vec<String>,
    /// The highlighted bar.
    pub highlight: String,
    /// Grid lines and the baseline.
    pub grid: String,
    /// Labels.
    pub text: String,
    /// Reference line.
    pub reference: String,
    /// Waterfall increase.
    pub positive: String,
    /// Waterfall decrease.
    pub negative: String,
}

impl Default for Colors {
    fn default() -> Self {
        Self {
            palette: ["#3b6fd4", "#d1730f", "#2a9d8f", "#8e5bd9", "#c0527a", "#6d8f00"].map(String::from).to_vec(),
            highlight: "#d1730f".into(),
            grid: "#d9dee5".into(),
            text: "#52606d".into(),
            reference: "#c0392b".into(),
            positive: "#1b8a5a".into(),
            negative: "#c0392b".into(),
        }
    }
}

/// What an author declares in `<Chart>`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartSpec {
    /// Chart type.
    #[serde(rename = "type")]
    pub kind: String,
    /// Category labels (columns of a heatmap).
    pub categories: Vec<String>,
    /// Series (rows of a heatmap).
    pub series: Vec<Series>,
    /// Reference line.
    #[serde(default)]
    pub reference: Option<Reference>,
    /// Index of the highlighted category.
    #[serde(default)]
    pub highlight: Option<usize>,
    /// Draw values on bars / cells.
    #[serde(default = "yes", rename = "valueLabels")]
    pub value_labels: bool,
    /// Goal bands.
    #[serde(default)]
    pub bands: Vec<Band>,
    /// Event markers.
    #[serde(default)]
    pub events: Vec<Event>,
    /// First category of a forecast segment (line/area).
    #[serde(default, rename = "forecastFrom")]
    pub forecast_from: Option<usize>,
    /// Label the last point of every series (only with at most four series).
    #[serde(default = "yes", rename = "endLabels")]
    pub end_labels: bool,
    /// Force the legend on or off (default: shown from two series on).
    #[serde(default)]
    pub legend: Option<bool>,
    /// Centre label of a doughnut or ring.
    #[serde(default, rename = "centerLabel")]
    pub center_label: Option<String>,
    /// Ring value (`0..=max`).
    #[serde(default)]
    pub value: Option<f64>,
    /// Ring maximum, or the heatmap colour scale maximum.
    #[serde(default)]
    pub max: Option<f64>,
    /// Bullet target.
    #[serde(default)]
    pub target: Option<f64>,
    /// Bullet range boundaries (ascending).
    #[serde(default)]
    pub ranges: Vec<f64>,
    /// Waterfall: indices that are totals (absolute values) instead of deltas.
    #[serde(default)]
    pub totals: Vec<usize>,
    /// Colours (theme defaults when absent).
    #[serde(default)]
    pub colors: Colors,
}

fn yes() -> bool {
    true
}

/// A bar (or a bullet range, a waterfall step).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bar {
    /// Category index.
    pub index: usize,
    /// Value (a waterfall step carries its delta).
    pub value: f64,
    /// Rectangle in slide pixels.
    pub rect: Rect,
    /// Label text.
    pub label: String,
    /// Highlighted bar.
    pub highlighted: bool,
    /// Baseline y of the label.
    pub label_y: f32,
    /// The label sits inside the bar (white) because above it would touch the reference line.
    pub label_inside: bool,
    /// Fill colour.
    pub color: String,
    /// Waterfall: `up`, `down` or `total`; bullet: `range` or `measure`; otherwise `bar`.
    pub role: String,
    /// Draw the label at all.
    pub show_label: bool,
}

/// A point of a line or area.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pt {
    /// x.
    pub x: f32,
    /// y.
    pub y: f32,
    /// Value.
    pub value: f64,
    /// Part of the forecast segment.
    pub forecast: bool,
}

/// One series laid out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeriesLayout {
    /// Name.
    pub name: String,
    /// Colour from the fixed order.
    pub color: String,
    /// Palette slot.
    pub slot: usize,
    /// Bars (column, bar, stacked, waterfall, bullet).
    pub bars: Vec<Bar>,
    /// Points (line, area).
    pub points: Vec<Pt>,
}

/// A tick on the value axis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tick {
    /// Value.
    pub value: f64,
    /// Slide position along the value axis (y, or x for horizontal bars).
    pub pos: f32,
    /// Formatted label.
    pub label: String,
}

/// A category label position.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CategoryLabel {
    /// Text.
    pub text: String,
    /// x (centre of a column label, right edge of a horizontal one).
    pub x: f32,
    /// y (top of a column label, centre of a horizontal one).
    pub y: f32,
    /// Index of the category.
    pub index: usize,
}

/// The reference line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RefLine {
    /// Position of the line on the value axis (y; x for horizontal bars).
    pub pos: f32,
    /// Start along the category axis.
    pub from: f32,
    /// End along the category axis.
    pub to: f32,
    /// Label.
    pub label: String,
    /// The label starts at the left end of the line: at the right end it would sit on a bar.
    #[serde(default)]
    pub label_at_start: bool,
}

/// A goal band in slide pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BandRect {
    /// Rectangle.
    pub rect: Rect,
    /// Label.
    pub label: String,
}

/// An event marker line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventLine {
    /// x of the line.
    pub x: f32,
    /// Top y.
    pub y0: f32,
    /// Bottom y.
    pub y1: f32,
    /// Label.
    pub label: String,
}

/// A legend entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LegendItem {
    /// Series name.
    pub name: String,
    /// Colour.
    pub color: String,
    /// Swatch left.
    pub x: f32,
    /// Swatch top.
    pub y: f32,
}

/// A label at the end of a line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EndLabel {
    /// Text.
    pub text: String,
    /// Left of the text.
    pub x: f32,
    /// Baseline y.
    pub y: f32,
    /// Colour.
    pub color: String,
}

/// A doughnut or ring slice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Arc {
    /// Slice name.
    pub name: String,
    /// Value.
    pub value: f64,
    /// Colour.
    pub color: String,
    /// SVG path data of the ring segment.
    pub d: String,
    /// Label position (centre of the segment).
    pub label_x: f32,
    /// Label position.
    pub label_y: f32,
    /// Label text (empty for a ring).
    pub label: String,
}

/// A heatmap cell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    /// Rectangle.
    pub rect: Rect,
    /// Value.
    pub value: f64,
    /// Fill colour.
    pub color: String,
    /// Text colour for the label.
    pub text_color: String,
    /// Label.
    pub label: String,
}

/// Everything a writer needs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartLayout {
    /// Chart type.
    pub kind: String,
    /// The chart's own box.
    pub frame: Rect,
    /// The plot (inner) area: where `PowerPoint` must put the plot area.
    pub plot: Rect,
    /// Horizontal bars (value axis along x).
    pub horizontal: bool,
    /// Axis maximum (minimum is 0).
    pub y_max: f64,
    /// Axis step.
    pub y_step: f64,
    /// Value-axis ticks.
    pub ticks: Vec<Tick>,
    /// Category labels (thinned: see `label_skip`).
    pub categories: Vec<CategoryLabel>,
    /// All category names (tooltips name the category of every mark).
    pub category_names: Vec<String>,
    /// Every `label_skip`-th category is labelled so labels never overlap (same rule in the SVG and the `PowerPoint` axis).
    pub label_skip: usize,
    /// Series in declaration order.
    pub series: Vec<SeriesLayout>,
    /// Reference line.
    pub reference: Option<RefLine>,
    /// Goal bands.
    pub bands: Vec<BandRect>,
    /// Event markers.
    pub events: Vec<EventLine>,
    /// Legend (two or more series).
    pub legend: Vec<LegendItem>,
    /// End labels (at most four series).
    pub end_labels: Vec<EndLabel>,
    /// Doughnut / ring slices.
    pub arcs: Vec<Arc>,
    /// Hole radius fraction of a doughnut.
    pub hole: f32,
    /// Centre label with its centre `(text, x, y)`.
    pub center: Option<(String, f32, f32)>,
    /// Doughnut / ring circle `(cx, cy, outer radius)`.
    pub circle: Option<(f32, f32, f32)>,
    /// Heatmap cells.
    pub cells: Vec<Cell>,
    /// Bullet target line `(x, y0, y1)`.
    pub target: Option<(f32, f32, f32)>,
    /// Gap between bars as a fraction of the bar width (`gapWidth` / 100).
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

const LABEL_SIZE: f32 = 26.0;
const AXIS_SIZE: f32 = 22.0;
const BAR_FRACTION: f32 = 0.6;

/// A "nice" axis step for `max` aiming at about five ticks.
#[must_use]
pub fn nice_step(max: f64) -> f64 {
    if max <= 0.0 {
        return 1.0;
    }
    let raw = max / 5.0;
    let base = 10f64.powf(raw.log10().floor());
    let m = raw / base;
    let nice = if m <= 1.0 {
        1.0
    } else if m <= 2.0 {
        2.0
    } else if m <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * base
}

/// A value as the charts print it: integers without a decimal point.
#[must_use]
pub fn format_value(v: f64) -> String {
    fmt(v)
}

fn fmt(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 { format!("{v:.0}") } else { format!("{v}") }
}

/// Box of a label centred on `x_center`: `(x0, x1, top, bottom)`.
#[must_use]
pub fn label_box(x_center: f32, text: &str, size: f32, baseline: f32) -> (f32, f32, f32, f32) {
    let w = text.chars().count() as f32 * size * 0.62;
    (x_center - w / 2.0, x_center + w / 2.0, baseline - size * 0.8, baseline + size * 0.2)
}

fn color_of(spec: &ChartSpec, i: usize, s: &Series) -> (String, usize) {
    let slot = s.slot.unwrap_or(i);
    (spec.colors.palette[slot % spec.colors.palette.len()].clone(), slot)
}

fn hex_rgb(c: &str) -> [f32; 3] {
    let v = u32::from_str_radix(c.trim_start_matches('#'), 16).unwrap_or(0);
    [((v >> 16) & 255) as f32, ((v >> 8) & 255) as f32, (v & 255) as f32]
}

fn mix(a: &str, b: &str, t: f32) -> String {
    let (x, y) = (hex_rgb(a), hex_rgb(b));
    let c = |i: usize| (x[i] + (y[i] - x[i]) * t).round() as u8;
    format!("#{:02x}{:02x}{:02x}", c(0), c(1), c(2))
}

fn luminance(c: &str) -> f32 {
    let [r, g, b] = hex_rgb(c);
    (0.299 * r + 0.587 * g + 0.114 * b) / 255.0
}

fn arc_path(center: (f32, f32), r0: f32, r1: f32, a0: f32, a1: f32) -> String {
    let (cx, cy) = center;
    let p = |r: f32, a: f32| (cx + r * a.sin(), cy - r * a.cos());
    let large = i32::from(a1 - a0 > std::f32::consts::PI);
    let (x0, y0) = p(r1, a0);
    let (x1, y1) = p(r1, a1);
    let (x2, y2) = p(r0, a1);
    let (x3, y3) = p(r0, a0);
    format!("M{x0:.2} {y0:.2}A{r1:.2} {r1:.2} 0 {large} 1 {x1:.2} {y1:.2}L{x2:.2} {y2:.2}A{r0:.2} {r0:.2} 0 {large} 0 {x3:.2} {y3:.2}Z")
}

struct Axes {
    plot: Rect,
    y_max: f64,
    step: f64,
}

fn blank(spec: &ChartSpec, frame: Rect, plot: Rect, horizontal: bool) -> ChartLayout {
    ChartLayout {
        kind: spec.kind.clone(),
        frame,
        plot,
        horizontal,
        y_max: 0.0,
        y_step: 1.0,
        ticks: Vec::new(),
        categories: Vec::new(),
        label_skip: 1,
        category_names: spec.categories.clone(),
        series: Vec::new(),
        reference: None,
        bands: Vec::new(),
        events: Vec::new(),
        legend: Vec::new(),
        end_labels: Vec::new(),
        arcs: Vec::new(),
        hole: 0.0,
        center: None,
        circle: None,
        cells: Vec::new(),
        target: None,
        gap: (1.0 - BAR_FRACTION) / BAR_FRACTION,
        colors: spec.colors.clone(),
        font_family: "Noto Sans".into(),
        label_size: LABEL_SIZE,
        axis_size: AXIS_SIZE,
    }
}

/// Lays out a chart inside `frame`.
///
/// # Errors
/// A message when the spec is not drawable (no series, mismatched lengths, unknown type, negative values where unsupported).
pub fn layout_chart(spec: &ChartSpec, frame: Rect) -> Result<ChartLayout, String> {
    if spec.series.is_empty() {
        return Err("a chart needs at least one series".into());
    }
    for s in &spec.series {
        if s.values.len() != spec.categories.len() {
            return Err(format!("series `{}` has {} values for {} categories", s.name, s.values.len(), spec.categories.len()));
        }
    }
    if spec.colors.palette.is_empty() {
        return Err("the colour palette is empty".into());
    }
    match spec.kind.as_str() {
        "column" | "stacked" | "line" | "area" | "waterfall" => cartesian(spec, frame, false),
        "bar" => cartesian(spec, frame, true),
        "doughnut" | "ring" => radial(spec, frame),
        "bullet" => Ok(bullet(spec, frame)),
        "heatmap" => Ok(heatmap(spec, frame)),
        other => Err(format!("chart type `{other}` is not supported (column, bar, stacked, line, area, waterfall, doughnut, ring, bullet, heatmap)")),
    }
}

fn axes(frame: Rect, top: f64, horizontal: bool, legend_row: bool, end_label_room: bool) -> Axes {
    let step = nice_step(top);
    let y_max = (top / step).ceil().max(1.0) * step;
    let (left, bottom, mut up, mut right) = if horizontal { (160.0, 56.0, 24.0, 64.0) } else { (96.0, 64.0, 48.0, 32.0) };
    if legend_row {
        up += 40.0;
    }
    if end_label_room {
        right += 200.0;
    }
    Axes { plot: Rect { x: frame.x + left, y: frame.y + up, w: (frame.w - left - right).max(1.0), h: (frame.h - bottom - up).max(1.0) }, y_max, step }
}

fn ticks_for(a: &Axes, horizontal: bool) -> Vec<Tick> {
    let mut ticks = Vec::new();
    let mut v = 0.0;
    while v <= a.y_max + a.step * 1e-6 {
        let f = (v / a.y_max) as f32;
        let pos = if horizontal { a.plot.x + f * a.plot.w } else { a.plot.bottom() - f * a.plot.h };
        ticks.push(Tick { value: v, pos, label: fmt(v) });
        v += a.step;
    }
    ticks
}

fn legend_items(spec: &ChartSpec, plot: Rect, frame: Rect) -> Vec<LegendItem> {
    if !spec.legend.unwrap_or(spec.series.len() >= 2) {
        return Vec::new();
    }
    let mut x = plot.x;
    spec.series
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let (color, _) = color_of(spec, i, s);
            let it = LegendItem { name: s.name.clone(), color, x, y: frame.y + 8.0 };
            x += 36.0 + s.name.chars().count() as f32 * AXIS_SIZE * 0.6 + 32.0;
            it
        })
        .collect()
}

fn cartesian(spec: &ChartSpec, frame: Rect, horizontal: bool) -> Result<ChartLayout, String> {
    let n_cat = spec.categories.len().max(1);
    let kind = spec.kind.as_str();
    let is_line = matches!(kind, "line" | "area");
    if spec.series.iter().flat_map(|s| &s.values).any(|v| *v < 0.0) && kind != "waterfall" {
        return Err("negative values are not supported yet".into());
    }
    let mut steps: Vec<(f64, f64, &str)> = Vec::new(); // waterfall: (base, height, role)
    if kind == "waterfall" {
        let mut run = 0.0;
        for (i, v) in spec.series[0].values.iter().enumerate() {
            if spec.totals.contains(&i) {
                steps.push((0.0, *v, "total"));
                run = *v;
            } else {
                let next = run + v;
                steps.push((run.min(next), v.abs(), if *v >= 0.0 { "up" } else { "down" }));
                run = next;
            }
        }
    }
    let mut top = match kind {
        "stacked" => (0..n_cat).map(|i| spec.series.iter().map(|s| s.values[i]).sum::<f64>()).fold(0.0, f64::max),
        "waterfall" => steps.iter().map(|(b, h, _)| b + h).fold(0.0, f64::max),
        _ => spec.series.iter().flat_map(|s| s.values.iter().copied()).fold(0.0, f64::max),
    };
    if let Some(r) = &spec.reference {
        top = top.max(r.value);
    }
    for b in &spec.bands {
        top = top.max(b.to);
    }
    let multi = spec.series.len() >= 2;
    let end_room = is_line && spec.end_labels && (1..=4).contains(&spec.series.len());
    let legend_row = !horizontal && spec.legend.unwrap_or(multi);
    let a = axes(frame, top, horizontal, legend_row, end_room);
    let plot = a.plot;
    let mut l = blank(spec, frame, plot, horizontal);
    l.y_max = a.y_max;
    l.y_step = a.step;
    l.ticks = ticks_for(&a, horizontal);
    let val_pos = |v: f64| -> f32 {
        let f = (v / a.y_max) as f32;
        if horizontal { plot.x + f * plot.w } else { plot.bottom() - f * plot.h }
    };
    let band = if horizontal { plot.h } else { plot.w } / n_cat as f32;
    let cat_center = |i: usize| (if horizontal { plot.y } else { plot.x }) + band * (i as f32 + 0.5);
    if !horizontal {
        let widest = spec.categories.iter().map(|c| c.chars().count()).max().unwrap_or(1) as f32 * AXIS_SIZE * 0.6 + 16.0;
        l.label_skip = (widest / band).ceil().max(1.0) as usize;
    }
    l.categories = spec
        .categories
        .iter()
        .enumerate()
        .filter(|(i, _)| i % l.label_skip == 0)
        .map(|(i, t)| {
            if horizontal {
                CategoryLabel { text: t.clone(), x: plot.x - 16.0, y: cat_center(i), index: i }
            } else {
                CategoryLabel { text: t.clone(), x: cat_center(i), y: plot.bottom() + 12.0, index: i }
            }
        })
        .collect();
    if legend_row {
        l.legend = legend_items(spec, plot, frame);
    }
    if let Some(r) = &spec.reference {
        let (from, to) = if horizontal { (plot.y, plot.bottom()) } else { (plot.x, plot.right()) };
        l.reference = Some(RefLine { pos: val_pos(r.value), from, to, label: r.label.clone(), label_at_start: false });
    }
    l.bands = spec
        .bands
        .iter()
        .map(|b| {
            let rect = if horizontal {
                Rect { x: val_pos(b.from), y: plot.y, w: val_pos(b.to) - val_pos(b.from), h: plot.h }
            } else {
                Rect { x: plot.x, y: val_pos(b.to), w: plot.w, h: val_pos(b.from) - val_pos(b.to) }
            };
            BandRect { rect, label: b.label.clone() }
        })
        .collect();
    if !horizontal {
        l.events = spec.events.iter().filter(|e| e.category < n_cat).map(|e| EventLine { x: cat_center(e.category), y0: plot.y, y1: plot.bottom(), label: e.label.clone() }).collect();
    }
    let ref_pos = l.reference.as_ref().map(|r| r.pos);
    let nser = spec.series.len();
    for (si, s) in spec.series.iter().enumerate() {
        let (color, slot) = color_of(spec, si, s);
        let mut sl = SeriesLayout { name: s.name.clone(), color: color.clone(), slot, bars: Vec::new(), points: Vec::new() };
        for (i, &value) in s.values.iter().enumerate() {
            let hi = spec.highlight == Some(i);
            let bar_color = if hi && nser == 1 { spec.colors.highlight.clone() } else { color.clone() };
            match kind {
                "line" | "area" => sl.points.push(Pt { x: cat_center(i), y: val_pos(value), value, forecast: spec.forecast_from.is_some_and(|f| i >= f) }),
                "column" | "bar" => {
                    let group = band * 0.7;
                    let bw = if nser == 1 { band * BAR_FRACTION } else { group / nser as f32 };
                    let off = if nser == 1 { (band - bw) / 2.0 } else { (band - group) / 2.0 + bw * si as f32 };
                    let rect = if horizontal {
                        Rect { x: plot.x, y: plot.y + band * i as f32 + off, w: val_pos(value) - plot.x, h: bw }
                    } else {
                        Rect { x: plot.x + band * i as f32 + off, y: val_pos(value), w: bw, h: plot.bottom() - val_pos(value) }
                    };
                    sl.bars.push(make_bar(spec, i, value, rect, bar_color, horizontal, ref_pos, "bar", nser == 1));
                }
                "stacked" => {
                    let below: f64 = spec.series[..si].iter().map(|x| x.values[i]).sum();
                    let bw = band * BAR_FRACTION;
                    let rect = Rect { x: plot.x + band * i as f32 + (band - bw) / 2.0, y: val_pos(below + value), w: bw, h: val_pos(below) - val_pos(below + value) };
                    sl.bars.push(make_bar(spec, i, value, rect, color.clone(), false, None, "bar", false));
                }
                _ => {}
            }
        }
        if kind == "waterfall" {
            for (i, (base, h, role)) in steps.iter().enumerate() {
                let bw = band * BAR_FRACTION;
                let rect = Rect { x: plot.x + band * i as f32 + (band - bw) / 2.0, y: val_pos(base + h), w: bw, h: val_pos(*base) - val_pos(base + h) };
                let c = match *role {
                    "up" => spec.colors.positive.clone(),
                    "down" => spec.colors.negative.clone(),
                    _ => color.clone(),
                };
                let delta = spec.series[0].values[i];
                let mut b = make_bar(spec, i, delta, rect, c, false, ref_pos, role, true);
                b.label = if *role == "up" { format!("+{}", fmt(delta)) } else { fmt(delta) };
                sl.bars.push(b);
            }
        }
        l.series.push(sl);
        if kind == "waterfall" {
            break;
        }
    }
    if end_room {
        for s in &l.series {
            if let Some(p) = s.points.last() {
                l.end_labels.push(EndLabel { text: s.name.clone(), x: p.x + 16.0, y: p.y + AXIS_SIZE * 0.35, color: s.color.clone() });
            }
        }
    }
    if !horizontal {
        place_reference_label(&mut l);
    }
    Ok(l)
}

/// The reference label sits above the line at its right end; where that spot is on a bar (a tall last column), it moves to the left end.
fn place_reference_label(l: &mut ChartLayout) {
    let Some(r) = &l.reference else { return };
    let w = r.label.chars().count() as f32 * l.axis_size * 0.62;
    let (top, bottom) = (r.pos - 12.0 - l.axis_size * 1.2, r.pos);
    let hits = |x0: f32| l.series.iter().flat_map(|s| &s.bars).any(|b| b.rect.x < x0 + w && b.rect.right() > x0 && b.rect.y < bottom && b.rect.bottom() > top);
    if hits(r.to - w) && !hits(r.from) {
        if let Some(r) = &mut l.reference {
            r.label_at_start = true;
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "one constructor for every bar family")]
fn make_bar(spec: &ChartSpec, i: usize, value: f64, rect: Rect, color: String, horizontal: bool, ref_pos: Option<f32>, role: &str, show: bool) -> Bar {
    let label = fmt(value);
    let highlighted = spec.highlight == Some(i);
    let show_label = show && spec.value_labels;
    if horizontal {
        return Bar { index: i, value, rect, label, highlighted, label_y: rect.y + rect.h / 2.0 + LABEL_SIZE * 0.35, label_inside: false, color, role: role.into(), show_label };
    }
    let above = rect.y - 12.0;
    let hits = |base: f32| {
        ref_pos.is_some_and(|ry| {
            let (_, _, top, bottom) = label_box(rect.x + rect.w / 2.0, &label, LABEL_SIZE, base);
            ry + 2.0 > top && ry - 2.0 < bottom
        })
    };
    let inside = hits(above) && rect.h > LABEL_SIZE + 24.0;
    let label_y = if inside { rect.y + LABEL_SIZE + 8.0 } else { above };
    Bar { index: i, value, rect, label, highlighted, label_y, label_inside: inside, color, role: role.into(), show_label }
}

fn radial(spec: &ChartSpec, frame: Rect) -> Result<ChartLayout, String> {
    let mut l = blank(spec, frame, frame, false);
    let ring = spec.kind == "ring";
    let (names, values): (Vec<String>, Vec<f64>) = if ring {
        let max = spec.max.unwrap_or(100.0);
        let v = spec.value.ok_or("a ring needs `value`")?.clamp(0.0, max);
        (vec![spec.series[0].name.clone(), "rest".into()], vec![v, max - v])
    } else {
        (spec.categories.clone(), spec.series[0].values.clone())
    };
    if values.iter().any(|v| *v < 0.0) {
        return Err("negative values are not supported yet".into());
    }
    let total: f64 = values.iter().sum();
    if total <= 0.0 {
        return Err("the values add up to zero".into());
    }
    let legend_h = if ring || spec.legend == Some(false) { 0.0 } else { 40.0 };
    let side = (frame.w.min(frame.h - legend_h) - 24.0).max(10.0);
    let (cx, cy) = (frame.x + frame.w / 2.0, frame.y + legend_h + (frame.h - legend_h) / 2.0);
    let (r1, hole) = (side / 2.0, if ring { 0.78 } else { 0.62 });
    l.hole = hole;
    l.circle = Some((cx, cy, r1));
    let mut a0 = 0.0_f32;
    let base_slot = spec.series[0].slot.unwrap_or(0);
    for (i, (n, v)) in names.iter().zip(&values).enumerate() {
        let a1 = a0 + ((*v / total) as f32 * std::f32::consts::TAU).min(std::f32::consts::TAU - 0.0001);
        let color = if ring && i == 1 { spec.colors.grid.clone() } else { spec.colors.palette[(base_slot + if ring { 0 } else { i }) % spec.colors.palette.len()].clone() };
        let mid = f32::midpoint(a0, a1);
        let rm = r1 * (1.0 + hole) / 2.0;
        l.arcs.push(Arc {
            name: n.clone(),
            value: *v,
            color,
            d: arc_path((cx, cy), r1 * hole, r1, a0, a1),
            label_x: cx + rm * mid.sin(),
            label_y: cy - rm * mid.cos(),
            label: if ring { String::new() } else { fmt(*v) },
        });
        a0 = a1;
    }
    if let Some(c) = &spec.center_label {
        l.center = Some((c.clone(), cx, cy));
    }
    if legend_h > 0.0 {
        let mut x = frame.x;
        for (i, n) in names.iter().enumerate() {
            l.legend.push(LegendItem { name: n.clone(), color: l.arcs[i].color.clone(), x, y: frame.y + 8.0 });
            x += 36.0 + n.chars().count() as f32 * AXIS_SIZE * 0.6 + 32.0;
        }
    }
    Ok(l)
}

fn bullet(spec: &ChartSpec, frame: Rect) -> ChartLayout {
    let s = &spec.series[0];
    let n = spec.categories.len().max(1);
    let max = spec.ranges.last().copied().unwrap_or(0.0).max(spec.target.unwrap_or(0.0)).max(s.values.iter().copied().fold(0.0, f64::max));
    let a = axes(frame, max, true, false, false);
    let plot = a.plot;
    let mut l = blank(spec, frame, plot, true);
    l.y_max = a.y_max;
    l.y_step = a.step;
    l.ticks = ticks_for(&a, true);
    let pos = |v: f64| plot.x + (v / a.y_max) as f32 * plot.w;
    let band = plot.h / n as f32;
    l.categories = spec.categories.iter().enumerate().map(|(i, t)| CategoryLabel { text: t.clone(), x: plot.x - 16.0, y: plot.y + band * (i as f32 + 0.5), index: i }).collect();
    let shades = ["#c9d0d8", "#dde2e8", "#eef1f4"];
    let (color, slot) = color_of(spec, 0, s);
    let mut ranges = SeriesLayout { name: "ranges".into(), color: shades[0].into(), slot, bars: Vec::new(), points: Vec::new() };
    let mut measure = SeriesLayout { name: s.name.clone(), color: color.clone(), slot, bars: Vec::new(), points: Vec::new() };
    for (i, v) in s.values.iter().enumerate() {
        let y = plot.y + band * i as f32 + band * 0.15;
        let h = band * 0.7;
        for (ri, r) in spec.ranges.iter().enumerate().rev() {
            ranges.bars.push(Bar { index: i, value: *r, rect: Rect { x: plot.x, y, w: pos(*r) - plot.x, h }, label: fmt(*r), highlighted: false, label_y: 0.0, label_inside: false, color: shades[ri.min(2)].into(), role: "range".into(), show_label: false });
        }
        measure.bars.push(Bar {
            index: i,
            value: *v,
            rect: Rect { x: plot.x, y: y + h * 0.3, w: pos(*v) - plot.x, h: h * 0.4 },
            label: fmt(*v),
            highlighted: false,
            label_y: y + h / 2.0 + LABEL_SIZE * 0.35,
            label_inside: false,
            color: color.clone(),
            role: "measure".into(),
            show_label: false,
        });
    }
    l.series = vec![ranges, measure];
    if let Some(t) = spec.target {
        l.target = Some((pos(t), plot.y, plot.bottom()));
    }
    l
}

fn heatmap(spec: &ChartSpec, frame: Rect) -> ChartLayout {
    let (rows, cols) = (spec.series.len(), spec.categories.len().max(1));
    let plot = Rect { x: frame.x + 160.0, y: frame.y + 48.0, w: (frame.w - 160.0 - 32.0).max(1.0), h: (frame.h - 48.0 - 16.0).max(1.0) };
    let mut l = blank(spec, frame, plot, false);
    let all = spec.series.iter().flat_map(|s| s.values.iter().copied());
    let (lo, hi) = (all.clone().fold(f64::MAX, f64::min), spec.max.unwrap_or_else(|| all.fold(f64::MIN, f64::max)));
    let (cw, ch) = (plot.w / cols as f32, plot.h / rows as f32);
    l.categories = spec.categories.iter().enumerate().map(|(i, t)| CategoryLabel { text: t.clone(), x: plot.x + cw * (i as f32 + 0.5), y: plot.y - 16.0, index: i }).collect();
    let base = spec.colors.palette[0].clone();
    for (r, s) in spec.series.iter().enumerate() {
        l.series.push(SeriesLayout { name: s.name.clone(), color: base.clone(), slot: 0, bars: Vec::new(), points: Vec::new() });
        for (c, v) in s.values.iter().enumerate() {
            let t = if hi > lo { ((v - lo) / (hi - lo)).clamp(0.0, 1.0) as f32 } else { 1.0 };
            let color = mix("#eef3fc", &base, t);
            let text_color = if luminance(&color) < 0.5 { "#ffffff".to_string() } else { "#1f2933".to_string() };
            l.cells.push(Cell { rect: Rect { x: plot.x + cw * c as f32, y: plot.y + ch * r as f32, w: cw - 4.0, h: ch - 4.0 }, value: *v, color, text_color, label: fmt(*v) });
        }
    }
    l
}

/// `text-on-line`: a value label whose box crosses the reference line of its chart.
#[must_use]
pub fn check(slide: &SlideIr) -> Vec<Finding> {
    let mut out = Vec::new();
    for node in slide.nodes.iter().filter(|n| n.kind == NodeKind::Chart) {
        let Some(layout) = node.data.as_ref().and_then(|d| d.get("layout")).and_then(|l| serde_json::from_value::<ChartLayout>(l.clone()).ok()) else { continue };
        let Some(r) = &layout.reference else { continue };
        if layout.horizontal {
            continue;
        }
        for b in layout.series.iter().flat_map(|s| &s.bars).filter(|b| b.show_label) {
            let (x0, x1, top, bottom) = label_box(b.rect.x + b.rect.w / 2.0, &b.label, layout.label_size, b.label_y);
            if r.pos + 1.5 > top && r.pos - 1.5 < bottom && x1 > r.from && x0 < r.to {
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
mod tests {
    use super::*;

    const FRAME: Rect = Rect { x: 100.0, y: 200.0, w: 1000.0, h: 500.0 };

    fn spec(kind: &str) -> ChartSpec {
        serde_json::from_value(serde_json::json!({
            "type": kind, "categories": ["Q1", "Q2", "Q3", "Q4"],
            "series": [{ "name": "Deploys", "values": [200.0, 240.0, 280.0, 420.0] }],
            "reference": { "value": 288.0, "label": "avg 288" }, "highlight": 3
        }))
        .unwrap()
    }

    fn two(kind: &str) -> ChartSpec {
        let mut s = spec(kind);
        s.series.push(Series { name: "Failures".into(), values: vec![20.0, 30.0, 25.0, 40.0], slot: None });
        s
    }

    #[test]
    fn nice_steps_follow_1_2_5() {
        assert_eq!([nice_step(420.0), nice_step(7.0), nice_step(0.9), nice_step(0.0)], [100.0, 2.0, 0.2, 1.0]);
    }

    #[test]
    fn column_scale_bars_and_reference_share_one_scale() {
        let l = layout_chart(&spec("column"), FRAME).unwrap();
        assert_eq!((l.y_max, l.y_step), (500.0, 100.0));
        assert_eq!(l.plot, Rect { x: 196.0, y: 248.0, w: 872.0, h: 388.0 });
        let bars = &l.series[0].bars;
        for b in bars {
            assert!((b.rect.bottom() - l.plot.bottom()).abs() < 1e-3);
            assert!((b.rect.h - (b.value / 500.0) as f32 * l.plot.h).abs() < 1e-3);
        }
        assert!(bars[3].highlighted && bars[3].color == l.colors.highlight && bars[0].color == l.colors.palette[0]);
        let r = l.reference.unwrap();
        assert!((r.pos - (l.plot.bottom() - (288.0 / 500.0) as f32 * l.plot.h)).abs() < 1e-3);
    }

    #[test]
    fn a_label_that_would_sit_on_the_reference_line_moves_inside_its_bar() {
        let mut s = spec("column");
        s.series[0].values = vec![200.0, 240.0, 280.0, 260.0, 330.0, 420.0];
        s.categories = ["Q1", "Q2", "Q3", "Q4", "Q5", "Q6"].map(String::from).to_vec();
        let l = layout_chart(&s, Rect { x: 0.0, y: 0.0, w: 1500.0, h: 560.0 }).unwrap();
        let inside: Vec<_> = l.series[0].bars.iter().map(|b| b.label_inside).collect();
        assert_eq!(inside, vec![false, false, true, true, false, false]);
        let mut slide = SlideIr::new("s");
        let mut node = crate::ir::IrNode::new("s/c", "div", NodeKind::Chart, l.frame);
        node.data = Some(serde_json::json!({ "layout": l.clone() }));
        slide.nodes.push(node.clone());
        assert_eq!(check(&slide), vec![]);
        let mut bad = l;
        bad.series[0].bars[3].label_y = bad.series[0].bars[3].rect.y - 12.0;
        bad.series[0].bars[3].label_inside = false;
        node.data = Some(serde_json::json!({ "layout": bad }));
        slide.nodes = vec![node];
        assert_eq!(check(&slide).iter().map(|f| f.rule.as_str()).collect::<Vec<_>>(), vec!["text-on-line"]);
    }

    #[test]
    fn stacked_bars_sit_on_top_of_each_other_and_the_axis_covers_the_sums() {
        let l = layout_chart(&two("stacked"), FRAME).unwrap();
        assert_eq!(l.y_max, 500.0);
        let (a, b) = (&l.series[0].bars[3], &l.series[1].bars[3]);
        assert!((b.rect.bottom() - a.rect.y).abs() < 1e-3, "second series starts where the first ends");
        assert_eq!(l.legend.len(), 2, "two series get a legend");
    }

    #[test]
    fn clustered_columns_split_the_band_and_keep_the_fixed_colour_order() {
        let l = layout_chart(&two("column"), FRAME).unwrap();
        let (a, b) = (&l.series[0].bars[0], &l.series[1].bars[0]);
        assert!(b.rect.x > a.rect.x && (a.rect.w - b.rect.w).abs() < 1e-3);
        assert_eq!((l.series[0].color.as_str(), l.series[1].color.as_str()), (l.colors.palette[0].as_str(), l.colors.palette[1].as_str()));
        let mut s = two("column");
        s.series.remove(0);
        s.series[0].slot = Some(1);
        assert_eq!(layout_chart(&s, FRAME).unwrap().series[0].color, l.colors.palette[1], "filtering keeps a series' colour");
    }

    #[test]
    fn horizontal_bars_swap_the_axes() {
        let l = layout_chart(&spec("bar"), FRAME).unwrap();
        assert!(l.horizontal);
        let b = &l.series[0].bars[3];
        assert!((b.rect.x - l.plot.x).abs() < 1e-3 && (b.rect.w - (420.0 / 500.0) as f32 * l.plot.w).abs() < 1e-3);
        assert!(l.categories[0].x < l.plot.x);
    }

    #[test]
    fn lines_and_areas_have_points_end_labels_and_forecast_flags() {
        let mut s = two("line");
        s.forecast_from = Some(3);
        let l = layout_chart(&s, FRAME).unwrap();
        assert_eq!(l.series[0].points.len(), 4);
        assert_eq!(l.series[0].points.iter().map(|p| p.forecast).collect::<Vec<_>>(), vec![false, false, false, true]);
        assert_eq!(l.end_labels.len(), 2);
        assert!(l.end_labels[0].x > l.series[0].points[3].x);
        assert!(l.plot.right() + 100.0 < l.frame.right(), "room for end labels");
        let mut five = s.clone();
        for i in 0..3 {
            five.series.push(Series { name: format!("S{i}"), values: vec![1.0, 2.0, 3.0, 4.0], slot: None });
        }
        assert!(layout_chart(&five, FRAME).unwrap().end_labels.is_empty(), "no end labels above four series");
        assert!(layout_chart(&spec("area"), FRAME).unwrap().legend.is_empty(), "one series: no legend");
    }

    #[test]
    fn crowded_category_labels_thin_out_and_never_overlap() {
        let mut s = spec("column");
        s.categories = (1..=40).map(|i| format!("W{i:02}")).collect();
        s.series[0].values = (1..=40).map(f64::from).collect();
        s.reference = None;
        let l = layout_chart(&s, FRAME).unwrap();
        assert!(l.label_skip > 1 && l.categories.len() < 40);
        let w = l.plot.w / 40.0 * l.label_skip as f32;
        assert!(w >= 3.0 * AXIS_SIZE * 0.6, "labels are at least a label width apart");
        assert_eq!(layout_chart(&spec("column"), FRAME).unwrap().label_skip, 1);
    }

    #[test]
    fn bands_and_events_are_positioned_on_the_plot() {
        let mut s = spec("line");
        s.bands.push(Band { from: 200.0, to: 300.0, label: "goal".into() });
        s.events.push(Event { category: 2, label: "launch".into() });
        let l = layout_chart(&s, FRAME).unwrap();
        let b = &l.bands[0].rect;
        assert!((b.y + b.h - (l.plot.bottom() - (200.0 / 500.0) as f32 * l.plot.h)).abs() < 1e-3 && (b.w - l.plot.w).abs() < 1e-3);
        assert!((l.events[0].x - (l.plot.x + l.plot.w / 4.0 * 2.5)).abs() < 1e-3);
    }

    #[test]
    fn waterfall_steps_chain_and_colour_by_sign() {
        let mut s = spec("waterfall");
        s.series[0].values = vec![100.0, 50.0, -30.0, 120.0];
        s.totals = vec![3];
        s.reference = None;
        let l = layout_chart(&s, FRAME).unwrap();
        let bars = &l.series[0].bars;
        assert_eq!(bars.iter().map(|b| b.role.as_str()).collect::<Vec<_>>(), vec!["up", "up", "down", "total"]);
        assert!((bars[1].rect.bottom() - bars[0].rect.y).abs() < 1e-3, "second step starts at the first level");
        assert!((bars[2].rect.y - bars[1].rect.y).abs() < 1e-3, "a decrease hangs from the previous level");
        assert_eq!((bars[0].label.as_str(), bars[2].label.as_str()), ("+100", "-30"));
        assert_eq!(bars[2].color, l.colors.negative);
    }

    #[test]
    fn doughnut_and_ring_arcs_cover_the_circle() {
        let mut s = spec("doughnut");
        s.center_label = Some("1,140".into());
        let l = layout_chart(&s, FRAME).unwrap();
        assert_eq!(l.arcs.len(), 4);
        assert!(l.center.is_some() && l.hole > 0.5 && l.legend.len() == 4);
        let mut r = spec("ring");
        r.value = Some(72.0);
        r.max = Some(100.0);
        let l = layout_chart(&r, FRAME).unwrap();
        assert_eq!((l.arcs.len(), l.arcs[0].value, l.arcs[1].color.as_str()), (2, 72.0, l.colors.grid.as_str()));
        r.value = None;
        assert!(layout_chart(&r, FRAME).unwrap_err().contains("needs `value`"));
    }

    #[test]
    fn bullet_has_ranges_measure_and_target() {
        let mut s = spec("bullet");
        s.categories = vec!["Revenue".into()];
        s.series[0].values = vec![270.0];
        s.ranges = vec![150.0, 225.0, 300.0];
        s.target = Some(250.0);
        let l = layout_chart(&s, FRAME).unwrap();
        assert_eq!(l.series[0].bars.len(), 3);
        assert!(l.series[1].bars[0].rect.h < l.series[0].bars[0].rect.h);
        let (x, y0, y1) = l.target.unwrap();
        assert!((x - (l.plot.x + (250.0 / l.y_max) as f32 * l.plot.w)).abs() < 1e-3 && y1 > y0);
    }

    #[test]
    fn heatmap_cells_scale_by_value_and_pick_readable_text() {
        let mut s = spec("heatmap");
        s.series = vec![Series { name: "Mon".into(), values: vec![1.0, 2.0, 3.0, 9.0], slot: None }, Series { name: "Tue".into(), values: vec![9.0, 1.0, 1.0, 1.0], slot: None }];
        let l = layout_chart(&s, FRAME).unwrap();
        assert_eq!(l.cells.len(), 8);
        let (low, high) = (&l.cells[0], &l.cells[3]);
        assert!(luminance(&high.color) < luminance(&low.color), "higher value, darker cell");
        assert_eq!((high.text_color.as_str(), low.text_color.as_str()), ("#ffffff", "#1f2933"));
    }

    #[test]
    fn bad_specs_say_what_is_wrong() {
        let mut s = spec("column");
        s.series[0].values.pop();
        assert!(layout_chart(&s, FRAME).unwrap_err().contains("4 categories"));
        assert!(layout_chart(&spec("pie"), FRAME).unwrap_err().contains("not supported"));
        let mut n = spec("column");
        n.series[0].values[0] = -1.0;
        assert!(layout_chart(&n, FRAME).unwrap_err().contains("negative"));
        n.series.clear();
        assert!(layout_chart(&n, FRAME).unwrap_err().contains("at least one series"));
    }
}
