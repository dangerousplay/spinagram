//! spinagram homelab diagrams in Rust: the inventory model and its validation (a port of
//! `spinagram/homelab/inventory.py`). Python stays the reference; the parity harness
//! `rust/bench/homelab_parity.py` compares the two. The packer (`place.py`) follows in the same crate.

#![warn(missing_docs)]

pub mod error;
pub mod inventory;
pub mod py;

pub use error::{Error, Res};
pub use inventory::{load, load_json, schema_json, validate, Lab};
