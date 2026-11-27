//! Slides preview in the browser (design §7): the page's JS engine runs React and posts the element tree; this renders it
//! with the same Rust pipeline as the native `deck build`, so preview and export produce the same SVG.

#![expect(clippy::missing_errors_doc, reason = "every fallible export throws a JS error with the reason")]

use std::cell::RefCell;

use spinagram_slides::html::El;
use spinagram_slides::layout::TakumiEngine;
use spinagram_slides::render::render_slide;
use spinagram_slides::svg::render_svg;
use wasm_bindgen::prelude::*;

/// A JS `Error` with the error's message.
fn throw(e: impl std::fmt::Display) -> JsValue {
    JsError::new(&e.to_string()).into()
}

thread_local! {
    static FONTS: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
}

/// Adds a font file (TTF/OTF/WOFF/WOFF2) to the slide engine.
#[wasm_bindgen(js_name = slidesRegisterFont)]
pub fn slides_register_font(bytes: &[u8]) {
    FONTS.with(|f| f.borrow_mut().push(bytes.to_vec()));
}

/// Renders one slide: `tree_json` is the element tree, `css_json` a JSON array of style sheets. Returns the IR
/// (`{ "slide": SlideIr, "findings": [...], "svg": "<svg ...>" }`) as JSON. Throws on an invalid tree.
#[wasm_bindgen(js_name = slidesRender)]
pub fn slides_render(slide_id: &str, tree_json: &str, css_json: &str, example: bool, t_ms: f64) -> Result<String, JsValue> {
    let tree: El = serde_json::from_str(tree_json).map_err(throw)?;
    let css: Vec<String> = serde_json::from_str(css_json).map_err(throw)?;
    let engine = FONTS.with(|f| TakumiEngine::new(f.borrow().clone())).map_err(throw)?;
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a time in ms from the page clock")]
    let t = t_ms.max(0.0) as u64;
    let (slide, findings) = render_slide(&engine, slide_id, &tree, &css, example, t).map_err(throw)?;
    let svg = render_svg(&slide);
    serde_json::to_string(&serde_json::json!({ "slide": slide, "findings": findings, "svg": svg })).map_err(throw)
}

/// The HTML document of a tree (what the browser fallback shows in an iframe, next to the style sheets): for comparing the
/// engine render with real browser layout. Throws on an invalid tree.
#[wasm_bindgen(js_name = slidesHtml)]
pub fn slides_html(slide_id: &str, tree_json: &str, example: bool) -> Result<String, JsValue> {
    let mut tree: El = serde_json::from_str(tree_json).map_err(throw)?;
    if example {
        spinagram_slides::render::example_badge(&mut tree);
    }
    spinagram_slides::html::to_html(slide_id, &tree).map(|h| h.html).map_err(throw)
}
