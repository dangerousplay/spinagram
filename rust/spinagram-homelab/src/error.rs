//! Errors of the homelab crate. Messages are Python's: the bindings raise them as `ValueError`.

use spinagram_core::font::FontError;

/// What can go wrong loading an inventory or planning it.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The inventory or a flow is invalid (the message is the one Python raises).
    #[error("{0}")]
    Invalid(String),
    /// The inventory JSON or the theme JSON could not be read.
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    /// A font file of the theme could not be loaded.
    #[error("{0}")]
    Font(#[from] FontError),
}

/// Shorthand for results of this crate.
pub type Res<T> = Result<T, Error>;

/// An [`Error::Invalid`] with `msg`.
///
/// # Errors
///
/// Always: this builds the error.
pub fn invalid<T>(msg: String) -> Res<T> {
    Err(Error::Invalid(msg))
}
