//! Slides, native side: compile TSX with oxc, link modules into one script, run React in Boa (design §4.2, §4.4).

pub mod compile;
pub mod host;
pub mod link;
