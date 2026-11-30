//! Homelab bridge: JSON in, JSON out. The inventory crosses as the plain data `yaml.safe_load` gives (as JSON).

use pyo3::prelude::*;
use spinagram_homelab::load_json;

use super::value_error;

/// The inventory validated and normalised, as JSON (every field, defaults filled in). Raises `ValueError` with
/// the message `inventory.load` raises.
#[pyfunction]
fn homelab_validate(py: Python<'_>, inventory_json: &str) -> PyResult<String> {
    let lab = py.detach(|| load_json(inventory_json)).map_err(value_error)?;
    serde_json::to_string(&lab).map_err(value_error)
}

/// Adds the homelab functions to the `_core` module.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(homelab_validate, m)?)?;
    Ok(())
}
