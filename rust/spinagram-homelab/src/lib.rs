//! spinagram homelab diagrams in Rust: the inventory model and its validation (a port of
//! `spinagram/homelab/inventory.py`) and the packer (`place.py`, with the measuring helpers of `blocks.py` and
//! `flow.py`). Python stays the reference; the parity harness `rust/bench/homelab_parity.py` compares the two.
//!
//! The crate reads no theme files: Python resolves the theme and passes it as JSON ([`theme::ThemeJson`]). Text is
//! measured through `spinagram_core::text`, so widths are the ones Python gets.

#![warn(missing_docs)]

pub mod blocks;
pub mod canvas;
pub mod draw;
pub mod error;
pub mod expand;
pub mod flow;
pub mod inventory;
pub mod place;
pub mod py;
pub mod theme;

pub use blocks::Ctx;
pub use error::{Error, Res};
pub use inventory::{load, load_json, schema_json, validate, Lab};
pub use expand::expand;
pub use place::{plan, plan_json, Plan};
pub use theme::ThemeJson;
