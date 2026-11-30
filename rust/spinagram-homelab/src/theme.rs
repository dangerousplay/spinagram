//! The resolved theme the packer reads. Python resolves the theme (inheritance, font files, palette) and passes it as
//! JSON, so the crate never reads theme files; only the font files it names are loaded.

use std::collections::BTreeMap;

use serde::Deserialize;

/// Font files of one role by weight (`null`: the theme has no usable file, so text is estimated).
pub type FontFiles = BTreeMap<u16, Option<String>>;

/// The two font roles blocks measure with.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Fonts {
    /// The sans role (`body`).
    pub body: FontFiles,
    /// The monospace role, already resolved to the body role when the theme has none.
    pub mono: FontFiles,
}

/// What `spinagram.homelab.blocks.theme_json` produces.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ThemeJson {
    /// Font files per role and weight.
    pub fonts: Fonts,
    /// The bundled glyph fallback chain (font file paths), after the role font.
    #[serde(default)]
    pub fallbacks: Vec<String>,
    /// The palette after `Ctx.make` (names to lower-case colours).
    #[serde(default)]
    pub palette: BTreeMap<String, String>,
    /// Luminance limit of accents (light mode), if any.
    pub max_luminance: Option<f64>,
    /// Cable widths by speed.
    #[serde(default)]
    pub speeds: BTreeMap<String, f64>,
    /// Colour of a trunk cable.
    pub trunk_cable: Option<String>,
    /// Colour of a trunk cable's core.
    pub trunk_core: Option<String>,
}

impl ThemeJson {
    /// Parse the theme JSON.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Json`] when it is not what `theme_json` writes.
    pub fn parse(json: &str) -> crate::error::Res<ThemeJson> {
        Ok(serde_json::from_str(json)?)
    }
}
