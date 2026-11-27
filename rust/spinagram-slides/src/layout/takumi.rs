//! The only file that names Takumi types (design §4.3). Versions are pinned with `=` in `Cargo.toml`.

use std::sync::Arc;

use takumi_core::Fonts;
use takumi_core::html::{FromHtmlOptions, parse_html};
use takumi_core::paint_tree::{PaintTreeOptions, paint_tree};
use takumi_core::resources::font::FontResource;
use takumi_core::style::StyleSheet;
use takumi_core::viewport::Viewport;

use super::{LayoutEngine, LayoutError, LayoutInput, PaintDoc};

/// Takumi as a [`LayoutEngine`]. Fonts are registered once and reused by every render.
pub struct TakumiEngine {
    fonts: Fonts,
    families: Vec<String>,
}

impl TakumiEngine {
    /// An engine that knows these font files (TTF/OTF/WOFF/WOFF2).
    ///
    /// # Errors
    /// [`LayoutError::Font`] when a file is not a font.
    pub fn new(font_files: impl IntoIterator<Item = Vec<u8>>) -> Result<Self, LayoutError> {
        let mut fonts = Fonts::default();
        let mut families: Vec<String> = Vec::new();
        for data in font_files {
            for f in fonts.register(FontResource::new(data)).map_err(|e| LayoutError::Font(e.to_string()))? {
                if !families.contains(&f.name) {
                    families.push(f.name);
                }
            }
        }
        Ok(Self { fonts, families })
    }
}

impl LayoutEngine for TakumiEngine {
    fn families(&self) -> Vec<String> {
        self.families.clone()
    }

    fn paint(&self, input: &LayoutInput<'_>, t_ms: u64) -> Result<PaintDoc, LayoutError> {
        let parsed = parse_html(input.html, FromHtmlOptions::builder().document(true).build())
            .map_err(|e| LayoutError::Html(e.to_string()))?;
        let mut sheets = parsed.css.clone();
        sheets.extend(input.css.iter().cloned());
        let sheet = StyleSheet::parse_list_loosy(&sheets);
        let tree = paint_tree(
            PaintTreeOptions::builder()
                .viewport(Viewport::new(input.viewport))
                .fonts(&self.fonts)
                .node(parsed.node)
                .stylesheet(Arc::new(sheet))
                .time_ms(t_ms)
                .build(),
        )
        .map_err(|e| LayoutError::Engine(e.to_string()))?;
        Ok(serde_json::from_value(serde_json::to_value(&tree.document)?)?)
    }
}
