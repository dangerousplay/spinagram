//! Slides, native side: compile TSX with oxc, link modules into one script, run React in Boa (design §4.2, §4.4).

pub mod compile;
pub mod deck;
pub mod host;
pub mod link;
pub mod render;
pub mod tailwind;

/// Source of the `@spinagram/slides` component library and data accessors.
pub const SLIDES_LIB: &str = include_str!("../slides-lib/index.tsx");
/// Library styles (theme tokens only).
pub const SLIDES_CSS: &str = include_str!("../slides-lib/slides.css");
