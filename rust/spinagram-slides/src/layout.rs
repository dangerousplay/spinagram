//! The layout-engine seam (design §4.3).
//!
//! An engine turns HTML + CSS into a [`PaintDoc`]: every box with its absolute geometry, what to draw in it, and the
//! text lines. The document types below are ours; today they are filled by deserialising the paint document of the
//! engine behind [`takumi`], whose serde shape they mirror. Only that adapter names engine types.

mod takumi;

use serde::Deserialize;

pub use takumi::TakumiEngine;

/// Why a layout failed.
#[derive(Debug, thiserror::Error)]
pub enum LayoutError {
    /// The HTML could not be parsed.
    #[error("html: {0}")]
    Html(String),
    /// A font file could not be registered.
    #[error("font: {0}")]
    Font(String),
    /// The engine failed to lay out or paint.
    #[error("layout: {0}")]
    Engine(String),
    /// The engine output did not match the expected shape.
    #[error("paint document: {0}")]
    Shape(#[from] serde_json::Error),
}

/// What an engine lays out.
pub struct LayoutInput<'a> {
    /// The document (one `<html>` or a fragment); `id` attributes become stable element ids.
    pub html: &'a str,
    /// Style sheets applied after the document's own `<style>` elements, in order.
    pub css: &'a [String],
    /// Viewport in px.
    pub viewport: (u32, u32),
}

/// Something that can lay a document out at a point in time.
pub trait LayoutEngine {
    /// Lays out `input` at animation time `t_ms` (0 for a static slide).
    ///
    /// # Errors
    /// [`LayoutError`] when the document or a font is rejected, or the engine fails.
    fn paint(&self, input: &LayoutInput<'_>, t_ms: u64) -> Result<PaintDoc, LayoutError>;

    /// The font families this engine has registered (empty when it cannot tell).
    fn families(&self) -> Vec<String> {
        Vec::new()
    }
}

/// A rectangle as the engine reports it.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct PRect {
    /// Left.
    pub x: f32,
    /// Top.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

/// The element a node came from.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElementInfo {
    /// The `id` attribute.
    pub id: Option<String>,
    /// Tag name.
    pub tag_name: Option<String>,
    /// The `class` attribute.
    pub class_name: Option<String>,
    /// Child indices from the root.
    #[serde(default)]
    pub path: Vec<usize>,
}

/// A colour as `[r, g, b, a]`, all `0..=255`.
pub type Rgba = [u8; 4];

/// One gradient stop.
#[derive(Debug, Clone, Deserialize)]
pub struct PStop {
    /// Position `0..=1`.
    pub offset: f32,
    /// Colour.
    pub color: Rgba,
}

/// What fills a drawable.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum PPaint {
    /// A colour.
    Color {
        /// The colour.
        color: Rgba,
    },
    /// A linear gradient.
    LinearGradient {
        /// Where offset 0 sits, in the node's own space.
        #[serde(default)]
        start: Option<PPoint>,
        /// Where offset 1 sits.
        #[serde(default)]
        end: Option<PPoint>,
        /// Stops.
        stops: Vec<PStop>,
    },
    /// A radial gradient.
    #[serde(rename_all = "camelCase")]
    RadialGradient {
        /// Stops.
        stops: Vec<PStop>,
    },
    /// A conic gradient.
    #[serde(rename_all = "camelCase")]
    ConicGradient {
        /// Stops.
        stops: Vec<PStop>,
    },
    /// A picture.
    Image {},
    /// A tiled pattern.
    #[serde(rename_all = "camelCase")]
    Pattern {
        /// The repeated tile's paint (a gradient background is one tile over the box).
        #[serde(default)]
        tile: Option<Box<PPaint>>,
    },
}

/// One corner radius pair.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct PPoint {
    /// Horizontal.
    pub x: f32,
    /// Vertical.
    pub y: f32,
}

/// The four corner radii.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PRadii {
    /// Top left.
    pub top_left: PPoint,
    /// Top right.
    pub top_right: PPoint,
    /// Bottom right.
    pub bottom_right: PPoint,
    /// Bottom left.
    pub bottom_left: PPoint,
}

/// A shape, relative to the node origin.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum PShape {
    /// A rectangle.
    Rect {
        /// Its bounds.
        rect: PRect,
    },
    /// A rounded rectangle.
    RoundedRect {
        /// Its bounds.
        rect: PRect,
        /// Its radii.
        radii: PRadii,
    },
    /// Arbitrary path data.
    Path {
        /// SVG path data.
        d: String,
    },
}

/// What a drawable is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PRole {
    /// Element background.
    Background,
    /// Element border (a ring path).
    Border,
    /// Outer or inner box shadow.
    BoxShadow,
    /// Outline.
    Outline,
    /// Replaced element picture.
    Image,
    /// Text glyphs.
    Text,
    /// Text shadow.
    TextShadow,
    /// Text stroke.
    TextStroke,
    /// Underline and friends.
    TextDecoration,
    /// Background of an inline box.
    InlineBackground,
}

/// A stroke.
#[derive(Debug, Clone, Deserialize)]
pub struct PStroke {
    /// Width in px.
    pub width: f32,
    /// Alternating dash and gap lengths; absent for a solid line.
    #[serde(default)]
    pub dash: Option<Vec<f32>>,
    /// The cap at each end of a dash (`butt` or `round`).
    #[serde(default)]
    pub cap: Option<String>,
}

/// One painted thing.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum PDrawable {
    /// A filled shape.
    Fill {
        /// What it is for.
        role: PRole,
        /// Its shape.
        shape: PShape,
        /// Its fill.
        paint: PPaint,
    },
    /// A stroked shape.
    Stroke {
        /// What it is for.
        role: PRole,
        /// Its shape.
        shape: PShape,
        /// Stroke geometry.
        stroke: PStroke,
        /// Its colour.
        paint: PPaint,
    },
    /// A blurred shadow.
    Shadow {
        /// What it is for.
        role: PRole,
        /// The shape that casts it.
        shape: PShape,
        /// Offset.
        offset: PPoint,
        /// Blur standard deviation.
        blur: f32,
        /// Colour.
        color: Rgba,
        /// `inside` for an inset shadow.
        #[serde(default)]
        visible: Option<String>,
    },
    /// A text run's glyphs.
    Glyphs {
        /// What it is for.
        role: PRole,
        /// Index into the node's runs.
        run: usize,
        /// Glyph colour.
        paint: PPaint,
    },
    /// Anything else (not exported).
    #[serde(other)]
    Other,
}

/// One line of text, relative to the node origin.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PRun {
    /// The characters.
    pub text: String,
    /// Left offset.
    pub x: f32,
    /// Baseline offset.
    pub y: f32,
    /// Advance width.
    pub width: f32,
    /// Line index in the node.
    pub line: usize,
    /// Ascent.
    pub ascent: f32,
    /// Descent.
    pub descent: f32,
    /// Index into [`PaintDoc::fonts`].
    pub font: usize,
    /// Font size.
    pub font_size: f32,
    /// Line height.
    pub line_height: f32,
    /// Letter spacing.
    #[serde(default)]
    pub letter_spacing: f32,
}

/// Opacity and friends of a box.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PEffects {
    /// Group opacity.
    pub opacity: f32,
    /// Filters over the group (blur, drop-shadow, ...); not exportable.
    #[serde(default)]
    pub filters: Vec<serde_json::Value>,
    /// `clip-path` shape; not exportable.
    #[serde(default)]
    pub clip: Option<serde_json::Value>,
    /// `mask`; not exportable.
    #[serde(default)]
    pub mask: Option<serde_json::Value>,
}

/// Node specific content.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PKind {
    /// A box.
    #[serde(rename_all = "camelCase")]
    Box {
        /// Content box relative to the node.
        content_box: PRect,
        /// Opacity, filters, clip, mask.
        effects: Option<Box<PEffects>>,
        /// The shape this box clips its content to (`overflow: hidden`).
        overflow_clip: Option<PShape>,
    },
    /// Text.
    #[serde(rename_all = "camelCase")]
    Text {
        /// The lines.
        runs: Vec<PRun>,
    },
    /// A replaced image.
    Image {},
}

/// One node of the paint document.
#[derive(Debug, Clone, Deserialize)]
pub struct PaintNode {
    /// Index in [`PaintDoc::nodes`].
    pub id: usize,
    /// Parent index.
    pub parent: Option<usize>,
    /// Source element.
    pub element: Option<ElementInfo>,
    /// Absolute transform `[a, b, c, d, e, f]`.
    pub transform: [f32; 6],
    /// Border box width.
    pub width: f32,
    /// Border box height.
    pub height: f32,
    /// Absolute bounds.
    pub bounds: PRect,
    /// What to paint.
    pub drawables: Vec<PDrawable>,
    /// Child indices.
    pub children: Vec<usize>,
    /// Kind specific part.
    #[serde(flatten)]
    pub kind: PKind,
}

/// A font face the document used.
#[derive(Debug, Clone, Deserialize)]
pub struct PFont {
    /// Family name.
    pub family: Option<String>,
    /// Weight.
    pub weight: f32,
    /// `normal` or `italic`.
    pub style: String,
}

/// An element the engine left out, with the reason.
#[derive(Debug, Clone, Deserialize)]
pub struct Unpainted {
    /// The element.
    pub element: ElementInfo,
    /// Why, e.g. `opacity-zero`.
    pub reason: String,
}

/// A declaration the engine did not understand.
#[derive(Debug, Clone, Deserialize)]
pub struct IgnoredDecl {
    /// Property name.
    pub property: String,
    /// Value.
    pub value: String,
    /// Why it was ignored.
    pub reason: String,
}

/// What an engine returns.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaintDoc {
    /// Viewport width.
    pub width: f32,
    /// Viewport height.
    pub height: f32,
    /// Nodes, parents before children.
    pub nodes: Vec<PaintNode>,
    /// Fonts used by runs.
    #[serde(default)]
    pub fonts: Vec<PFont>,
    /// Elements not painted.
    #[serde(default)]
    pub unpainted: Vec<Unpainted>,
    /// Declarations the engine ignored.
    #[serde(default)]
    pub ignored_declarations: Vec<IgnoredDecl>,
}

impl PaintDoc {
    /// The node of the element with this `id`.
    #[must_use]
    pub fn by_id(&self, id: &str) -> Option<&PaintNode> {
        self.nodes.iter().find(|n| n.element.as_ref().and_then(|e| e.id.as_deref()) == Some(id))
    }
}
