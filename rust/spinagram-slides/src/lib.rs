//! Slides for spinagram: the slide IR, the layout-engine seam, writers and checks.
//!
//! The crate has no JS engine and no filesystem access, so it compiles for `wasm32` (design §3).

pub mod chart;
pub mod css;
pub mod cssmatch;
pub mod html;
pub mod ir_build;
pub mod ir;
pub mod layout;
pub mod qa;
pub mod render;
pub mod svg;
