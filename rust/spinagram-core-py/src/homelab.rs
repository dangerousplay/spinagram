//! Homelab bridge: JSON in, JSON out. The inventory crosses as the plain data `yaml.safe_load` gives (as JSON), the
//! theme as the resolved JSON `spinagram.homelab.blocks.theme_json` writes.

use pyo3::prelude::*;
use spinagram_homelab::expand::expand_with;
use spinagram_homelab::{load_json, plan, plan_json, Ctx, ThemeJson};

use super::value_error;

/// The inventory validated and normalised, as JSON (every field, defaults filled in). Raises `ValueError` with
/// the message `inventory.load` raises.
#[pyfunction]
fn homelab_validate(py: Python<'_>, inventory_json: &str) -> PyResult<String> {
    let lab = py.detach(|| load_json(inventory_json)).map_err(value_error)?;
    serde_json::to_string(&lab).map_err(value_error)
}

/// The plan of the inventory (`place.plan_json`) as JSON. `width` is the canvas width of the theme.
#[pyfunction]
fn homelab_plan(py: Python<'_>, inventory_json: &str, theme_json: &str, width: f64, unredacted: bool) -> PyResult<String> {
    let compensated = py.version_info() >= (3, 12);
    py.detach(|| -> Result<String, spinagram_homelab::Error> {
        let lab = load_json(inventory_json)?;
        let theme = ThemeJson::parse(theme_json)?;
        let mut ctx = Ctx::new(&lab, &theme, unredacted)?;
        ctx.compensated = compensated;
        let p = plan(&lab, &ctx, width)?;
        Ok(plan_json(&p).to_string())
    })
    .map_err(value_error)
}

/// The expanded diagram as model JSON (`yaml_io.dump(h, exact=True)` of the derived elements: `zones`, `nodes`, `edges`,
/// `canvas`, `meta.homelab.services`). `reserved` are ids already in the diagram, which new ids must avoid.
#[pyfunction]
#[pyo3(signature = (inventory_json, theme_json, width, unredacted, reserved = Vec::new()))]
fn homelab_expand(py: Python<'_>, inventory_json: &str, theme_json: &str, width: f64, unredacted: bool, reserved: Vec<String>) -> PyResult<String> {
    let compensated = py.version_info() >= (3, 12);
    py.detach(|| -> Result<String, spinagram_homelab::Error> {
        let lab = load_json(inventory_json)?;
        let theme = ThemeJson::parse(theme_json)?;
        let mut ctx = Ctx::new(&lab, &theme, unredacted)?;
        ctx.compensated = compensated;
        Ok(expand_with(&ctx, &theme, width, &reserved)?.to_string())
    })
    .map_err(value_error)
}

/// Adds the homelab functions to the `_core` module.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(homelab_validate, m)?)?;
    m.add_function(wrap_pyfunction!(homelab_plan, m)?)?;
    m.add_function(wrap_pyfunction!(homelab_expand, m)?)?;
    Ok(())
}
