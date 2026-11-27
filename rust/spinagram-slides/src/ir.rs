//! The slide IR: what every writer (SVG, PPTX) and every check reads (design §5.1).
//!
//! Animation seams (design §8): every node has a stable `id`, a `transform` and an `opacity`, and the IR is rendered at
//! a time `t_ms` (always 0 in the MVP).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Slide width in CSS pixels.
pub const SLIDE_WIDTH: f32 = 1920.0;
/// Slide height in CSS pixels.
pub const SLIDE_HEIGHT: f32 = 1080.0;
/// The identity transform `[a, b, c, d, e, f]`.
pub const IDENTITY: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// An axis-aligned rectangle in slide pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Rect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

impl Rect {
    /// Right edge.
    #[must_use]
    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    /// Bottom edge.
    #[must_use]
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// Whether the interiors of the two rectangles overlap.
    #[must_use]
    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.right() && other.x < self.right() && self.y < other.bottom() && other.y < self.bottom()
    }
}

/// An sRGB colour with alpha in `0..=1`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Color {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
    /// Alpha.
    pub a: f32,
}

impl Color {
    /// An opaque colour.
    #[must_use]
    pub fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    /// `#rrggbb`, ignoring alpha.
    #[must_use]
    pub fn hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// One gradient stop.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Stop {
    /// Position `0..=1`.
    pub offset: f32,
    /// Colour at the stop.
    pub color: Color,
}

/// What fills a shape. Gradients are kept so `check` can name them and `data-export="image"` can rasterise them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Paint {
    /// One colour.
    Solid {
        /// The colour.
        color: Color,
    },
    /// A linear gradient (not exportable as a native fill).
    Linear {
        /// Angle in degrees, CSS convention.
        angle: f32,
        /// The stops.
        stops: Vec<Stop>,
    },
    /// A radial gradient (not exportable as a native fill).
    Radial {
        /// The stops.
        stops: Vec<Stop>,
    },
    /// A picture fill.
    Image {
        /// The source reference.
        src: String,
    },
}

/// Border line style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LineStyle {
    /// Continuous.
    Solid,
    /// Dashes.
    Dashed,
    /// Dots.
    Dotted,
}

/// One border side.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Edge {
    /// Width in px.
    pub width: f32,
    /// Colour.
    pub color: Color,
    /// Style.
    pub style: LineStyle,
}

/// The four border sides.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Border {
    /// Top side.
    pub top: Option<Edge>,
    /// Right side.
    pub right: Option<Edge>,
    /// Bottom side.
    pub bottom: Option<Edge>,
    /// Left side.
    pub left: Option<Edge>,
}

/// Corner radii in px, clockwise from the top left.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Radii {
    /// Top left.
    pub tl: f32,
    /// Top right.
    pub tr: f32,
    /// Bottom right.
    pub br: f32,
    /// Bottom left.
    pub bl: f32,
}

/// A box shadow.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Shadow {
    /// Horizontal offset.
    pub dx: f32,
    /// Vertical offset.
    pub dy: f32,
    /// Blur radius.
    pub blur: f32,
    /// Spread: how far the shadow's box grows on every side before the blur (CSS `box-shadow` fourth length).
    #[serde(default)]
    pub spread: f32,
    /// Colour.
    pub color: Color,
}

/// One line of text with one style.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TextRun {
    /// The characters of the line.
    pub text: String,
    /// Line box of the run.
    pub rect: Rect,
    /// Zero-based line index inside the node.
    pub line: usize,
    /// Font family name.
    pub family: String,
    /// Font size in px.
    pub size: f32,
    /// Weight `100..=900`.
    pub weight: f32,
    /// Italic.
    pub italic: bool,
    /// Text colour.
    pub color: Color,
    /// Letter spacing in px.
    pub letter_spacing: f32,
    /// Distance from the top of `rect` to the baseline.
    pub baseline: f32,
}

/// What a node is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum NodeKind {
    /// A plain box.
    Box,
    /// A box whose content is text runs.
    Text,
    /// A `<table>`.
    Table,
    /// A `<td>` or `<th>`.
    Cell {
        /// Zero-based row.
        row: usize,
        /// Zero-based column.
        col: usize,
    },
    /// A picture.
    Image,
    /// An icon (picture resolved by the icon resolver).
    Icon,
    /// A chart placeholder; payload in `data`.
    Chart,
    /// A diagram placeholder; payload in `data`.
    Diagram,
    /// The "EXAMPLE" badge of example data.
    Badge,
}

/// How the exporter must treat a node.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportMode {
    /// Native shapes and text; unsupported CSS fails the build.
    #[default]
    Native,
    /// Deliberate picture (`data-export="image"`).
    Image,
}

/// One element of a slide. `id`, `transform` and `opacity` are mandatory: they are the animation seams.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct IrNode {
    /// Stable identity across renders and across time.
    pub id: String,
    /// Parent node id; `None` for the slide root.
    pub parent: Option<String>,
    /// HTML tag.
    pub tag: String,
    /// `class` attribute.
    pub class: Option<String>,
    /// What the node is.
    pub kind: NodeKind,
    /// Border box in slide pixels.
    pub rect: Rect,
    /// Local transform `[a, b, c, d, e, f]` (identity when none).
    pub transform: [f32; 6],
    /// Opacity `0..=1`.
    pub opacity: f32,
    /// Rectangle the node clips its content to (`overflow: hidden`), absolute.
    pub clip: Option<Rect>,
    /// Background fills, bottom first.
    pub fills: Vec<Paint>,
    /// Border sides.
    pub border: Border,
    /// Corner radii.
    pub radii: Radii,
    /// Box shadows.
    pub shadows: Vec<Shadow>,
    /// Text lines.
    pub text: Vec<TextRun>,
    /// Export treatment.
    pub export: ExportMode,
    /// Kind specific payload (chart spec, diagram source, ...).
    pub data: Option<serde_json::Value>,
}

impl IrNode {
    /// A node with the seams set to their neutral values.
    #[must_use]
    pub fn new(id: impl Into<String>, tag: impl Into<String>, kind: NodeKind, rect: Rect) -> Self {
        Self {
            id: id.into(),
            parent: None,
            tag: tag.into(),
            class: None,
            kind,
            rect,
            transform: IDENTITY,
            opacity: 1.0,
            clip: None,
            fills: Vec::new(),
            border: Border::default(),
            radii: Radii::default(),
            shadows: Vec::new(),
            text: Vec::new(),
            export: ExportMode::Native,
            data: None,
        }
    }
}

/// CSS the exporter cannot make native.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UnsupportedCss {
    /// Element id.
    pub element: String,
    /// CSS property.
    pub property: String,
    /// The class whose rule declared it (`blur-sm`, `bg-linear-to-r`), when a class selector carries it: the lint names the class.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
}

/// What the stylesheet declared that the MVP does not export.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CssReport {
    /// `@keyframes` names.
    pub keyframes: Vec<String>,
    /// Number of `transition` declarations.
    pub transitions: usize,
    /// Unsupported declarations by element.
    pub unsupported: Vec<UnsupportedCss>,
}

/// Where a number on a slide came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Provenance {
    /// Source id declared in `deck.tsx`.
    pub source: String,
    /// Key inside the source.
    pub id: String,
    /// Source kind: `facts`, `csv` or `json`.
    pub kind: String,
    /// The formatted value shown.
    pub value: String,
    /// The source is marked `example: true`.
    pub example: bool,
}

/// Finding severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Fails `deck check`.
    Error,
    /// Reported, exit code stays 0.
    Warning,
    /// Informational.
    Info,
}

/// One QA result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Finding {
    /// Rule name, e.g. `text-overlap`.
    pub rule: String,
    /// Severity.
    pub severity: Severity,
    /// Slide id.
    pub slide: String,
    /// Element id, when the finding is about one.
    pub element: Option<String>,
    /// Position in slide pixels, when known.
    pub rect: Option<Rect>,
    /// Human readable message.
    pub message: String,
}

/// One slide.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SlideIr {
    /// Slide id from `deck.tsx`.
    pub id: String,
    /// Width, always [`SLIDE_WIDTH`].
    pub width: f32,
    /// Height, always [`SLIDE_HEIGHT`].
    pub height: f32,
    /// The time this IR was rendered at (0 in the MVP).
    pub t_ms: u64,
    /// Nodes in paint order.
    pub nodes: Vec<IrNode>,
    /// Speaker notes.
    pub notes: String,
    /// Where each number came from.
    pub provenance: Vec<Provenance>,
    /// CSS report.
    pub css: CssReport,
}

impl SlideIr {
    /// An empty slide at time 0.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            width: SLIDE_WIDTH,
            height: SLIDE_HEIGHT,
            t_ms: 0,
            nodes: Vec::new(),
            notes: String::new(),
            provenance: Vec::new(),
            css: CssReport::default(),
        }
    }

    /// Node by id.
    #[must_use]
    pub fn node(&self, id: &str) -> Option<&IrNode> {
        self.nodes.iter().find(|n| n.id == id)
    }
}

/// A font the deck registered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FontFace {
    /// Family name.
    pub family: String,
    /// Weight.
    pub weight: u16,
    /// Italic.
    pub italic: bool,
}

/// The whole deck.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DeckIr {
    /// Schema version.
    pub version: u32,
    /// Slides in deck order.
    pub slides: Vec<SlideIr>,
    /// Theme name.
    pub theme: String,
    /// Registered fonts.
    pub fonts: Vec<FontFace>,
    /// QA and build findings.
    pub findings: Vec<Finding>,
}

/// The JSON Schema of the IR, as committed in `rust/schema/slide.schema.json`.
///
/// # Errors
/// Never in practice: a derived schema always serializes.
pub fn schema_json() -> Result<String, serde_json::Error> {
    let mut out = serde_json::to_string_pretty(&schemars::schema_for!(DeckIr))?;
    out.push('\n');
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCHEMA_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../schema/slide.schema.json");

    #[test]
    fn node_carries_the_animation_seams() {
        let n = IrNode::new("s/title", "h1", NodeKind::Text, Rect { x: 0.0, y: 0.0, w: 10.0, h: 5.0 });
        let v = serde_json::to_value(&n).unwrap();
        assert_eq!(v["id"], "s/title");
        assert_eq!(v["opacity"], 1.0);
        assert_eq!(v["transform"], serde_json::json!([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]));
        assert_eq!(v["kind"]["type"], "text");
    }

    #[test]
    fn deck_roundtrips_through_json() {
        let mut s = SlideIr::new("one");
        s.nodes.push(IrNode::new("one/a", "div", NodeKind::Cell { row: 1, col: 2 }, Rect { x: 1.0, y: 2.0, w: 3.0, h: 4.0 }));
        let deck = DeckIr { version: 1, slides: vec![s], theme: "neutral".into(), fonts: vec![], findings: vec![] };
        let json = serde_json::to_string(&deck).unwrap();
        let back: DeckIr = serde_json::from_str(&json).unwrap();
        assert_eq!(deck, back);
        assert_eq!(back.slides[0].node("one/a").unwrap().kind, NodeKind::Cell { row: 1, col: 2 });
    }

    #[test]
    fn rect_intersection_ignores_touching_edges() {
        let a = Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 };
        assert!(a.intersects(&Rect { x: 9.0, y: 9.0, w: 5.0, h: 5.0 }));
        assert!(!a.intersects(&Rect { x: 10.0, y: 0.0, w: 5.0, h: 5.0 }));
    }

    /// `UPDATE_SCHEMA=1 cargo test -p spinagram-slides schema` rewrites the committed file.
    #[test]
    fn committed_schema_is_fresh() {
        let fresh = schema_json().unwrap();
        if std::env::var("UPDATE_SCHEMA").is_ok_and(|v| v == "1") {
            std::fs::write(SCHEMA_FILE, &fresh).unwrap();
            return;
        }
        let committed = std::fs::read_to_string(SCHEMA_FILE).expect("rust/schema/slide.schema.json is missing");
        assert!(committed == fresh, "rust/schema/slide.schema.json is stale: run UPDATE_SCHEMA=1 cargo test -p spinagram-slides schema");
    }
}
