//! Slides bridge: JSON in, JSON out (design §4.12). Boa is not `Send`, so every call builds its own host on the calling
//! thread with the GIL released.

use std::collections::BTreeMap;

use pyo3::prelude::*;
use pyo3::types::PyBytes;
use spinagram_slides::css::Tokens;
use spinagram_slides_js::deck::read_config;
use spinagram_slides_js::render::{RenderInput, default_tokens, render_deck};

use super::value_error;

/// The deck declaration (title, theme, data sources, slide ids) as JSON, without rendering a slide.
#[pyfunction]
fn slides_deck_config(py: Python<'_>, files: BTreeMap<String, String>, entry: &str) -> PyResult<String> {
    let cfg = py.detach(|| read_config(&files, entry)).map_err(value_error)?;
    let slides: Vec<_> = cfg.slides.iter().map(|s| serde_json::json!({ "id": s.id, "notes": s.notes })).collect();
    let data: BTreeMap<_, _> = cfg.data.iter().map(|(k, v)| (k.clone(), serde_json::json!({ "kind": v.kind, "path": v.path, "example": v.example }))).collect();
    Ok(serde_json::json!({ "title": cfg.title, "theme": cfg.theme, "data": data, "slides": slides }).to_string())
}

/// Renders the deck and returns the IR (`DeckIr` JSON). `data_json` holds the loaded sources, `tokens_json` the theme
/// tokens (name without `--sp-` to CSS value; empty object keeps the defaults), `fonts` the font file bytes.
#[pyfunction]
#[pyo3(signature = (files, entry, data_json, fonts, tokens_json = "{}", t_ms = 0))]
fn slides_render(
    py: Python<'_>,
    files: BTreeMap<String, String>,
    entry: &str,
    data_json: &str,
    fonts: Vec<Vec<u8>>,
    tokens_json: &str,
    t_ms: u64,
) -> PyResult<String> {
    let data: serde_json::Value = serde_json::from_str(data_json).map_err(value_error)?;
    let overrides: Tokens = serde_json::from_str(tokens_json).map_err(value_error)?;
    let mut tokens = default_tokens();
    tokens.extend(overrides);
    let (_, ir) = py
        .detach(|| render_deck(&RenderInput { files: &files, entry, data, fonts, tokens, t_ms }))
        .map_err(value_error)?;
    serde_json::to_string(&ir).map_err(value_error)
}

/// The SVG of one slide of a rendered deck (`DeckIr` JSON in, SVG text out).
#[pyfunction]
fn slides_svg(ir_json: &str, slide: &str) -> PyResult<String> {
    let ir: spinagram_slides::ir::DeckIr = serde_json::from_str(ir_json).map_err(value_error)?;
    let s = ir.slides.iter().find(|s| s.id == slide).ok_or_else(|| value_error(format!("no slide `{slide}`")))?;
    Ok(spinagram_slides::svg::render_svg(s))
}

/// The browser bundle of a deck as JSON: `{script, css}` (linked modules and style sheets).
#[pyfunction]
#[pyo3(signature = (files, entry, tokens_json = "{}"))]
fn slides_bundle(py: Python<'_>, files: BTreeMap<String, String>, entry: &str, tokens_json: &str) -> PyResult<String> {
    let overrides: Tokens = serde_json::from_str(tokens_json).map_err(value_error)?;
    let mut tokens = default_tokens();
    tokens.extend(overrides);
    let b = py.detach(|| spinagram_slides_js::render::bundle(&files, entry, &tokens)).map_err(value_error)?;
    Ok(serde_json::json!({ "script": b.script, "css": b.css, "tailwind": b.tailwind }).to_string())
}

/// The React runtime script the browser evaluates before the deck script.
#[pyfunction]
fn slides_runtime() -> &'static str {
    spinagram_slides_js::host::RUNTIME
}

/// The Tailwind v4 generator script (evaluated by the browser only for decks that import `tailwindcss`).
#[pyfunction]
fn slides_tailwind() -> &'static str {
    spinagram_slides_js::tailwind::TAILWIND_JS
}

/// The slide IR JSON schema.
#[pyfunction]
fn slides_schema(py: Python<'_>) -> PyResult<Py<PyBytes>> {
    let s = spinagram_slides::ir::schema_json().map_err(value_error)?;
    Ok(PyBytes::new(py, s.as_bytes()).unbind())
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(slides_deck_config, m)?)?;
    m.add_function(wrap_pyfunction!(slides_render, m)?)?;
    m.add_function(wrap_pyfunction!(slides_svg, m)?)?;
    m.add_function(wrap_pyfunction!(slides_schema, m)?)?;
    m.add_function(wrap_pyfunction!(slides_bundle, m)?)?;
    m.add_function(wrap_pyfunction!(slides_runtime, m)?)?;
    m.add_function(wrap_pyfunction!(slides_tailwind, m)?)?;
    Ok(())
}
