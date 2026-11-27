//! The deck: what `deck.tsx` declares (design §4.1).

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::compile::Diagnostic;
use crate::host::{Host, HostError};
use crate::link::link;

/// A declared data source.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SourceDecl {
    /// `facts`, `csv` or `json`.
    pub kind: String,
    /// Path inside the deck folder.
    pub path: String,
    /// Marks the source as example data (slides using it get an EXAMPLE badge).
    #[serde(default)]
    pub example: bool,
}

/// A slide declared in the deck.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SlideDecl {
    /// Slide id (stable, used in element ids).
    pub id: String,
    /// Speaker notes.
    #[serde(default)]
    pub notes: String,
}

/// What `deck.tsx` exports.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DeckConfig {
    /// Deck title.
    #[serde(default)]
    pub title: String,
    /// Theme name.
    #[serde(default)]
    pub theme: String,
    /// Declared sources by name.
    #[serde(default)]
    pub data: BTreeMap<String, SourceDecl>,
    /// Slides in order.
    pub slides: Vec<SlideDecl>,
}

/// Why a deck cannot be read or rendered.
#[derive(Debug, thiserror::Error)]
pub enum DeckError {
    /// A file did not compile or an import did not resolve.
    #[error("{}", .0.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"))]
    Compile(Vec<Diagnostic>),
    /// The JavaScript host failed.
    #[error(transparent)]
    Host(#[from] HostError),
    /// `deck.tsx` is not a valid deck.
    #[error("deck config: {0}")]
    Config(#[from] serde_json::Error),
    /// The layout engine failed.
    #[error(transparent)]
    Layout(#[from] spinagram_slides::layout::LayoutError),
    /// Two slides share an id.
    #[error("duplicate slide id `{0}`")]
    DuplicateSlide(String),
}

/// Reads the deck declaration (sources and slide list) without rendering any slide.
///
/// # Errors
/// [`DeckError`] when files do not compile or `deck.tsx` has no deck export.
pub fn read_config(files: &BTreeMap<String, String>, entry: &str) -> Result<DeckConfig, DeckError> {
    let linked = link(files, entry).map_err(DeckError::Compile)?;
    let mut host = Host::new()?;
    host.load(&linked.script)?;
    let config: DeckConfig = serde_json::from_str(&host.deck_config(entry)?)?;
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_sources_slides_and_notes() {
        let files: BTreeMap<String, String> = [
            ("deck.tsx", r#"import { defineDeck } from "@spinagram/slides";
import A from "./slides/a";
export default defineDeck({ title: "Example Co", data: { facts: { kind: "facts", path: "data/facts.yaml", example: true } }, slides: [{ id: "a", component: A, notes: "say hi" }] });"#),
            ("slides/a.tsx", "export default () => <div />;"),
        ]
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
        let c = read_config(&files, "deck.tsx").unwrap();
        assert_eq!(c.title, "Example Co");
        assert_eq!(c.data["facts"], SourceDecl { kind: "facts".into(), path: "data/facts.yaml".into(), example: true });
        assert_eq!(c.slides, vec![SlideDecl { id: "a".into(), notes: "say hi".into() }]);
    }

    #[test]
    fn a_deck_without_slides_is_a_clear_error() {
        let files: BTreeMap<String, String> = [("deck.tsx".to_string(), "export default {};".to_string())].into();
        let e = read_config(&files, "deck.tsx").unwrap_err();
        assert!(e.to_string().contains("deck.tsx must export default defineDeck"), "{e}");
    }
}
