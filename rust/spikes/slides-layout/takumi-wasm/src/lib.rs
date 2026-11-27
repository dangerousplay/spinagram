//! wasm32 size/time probe: HTML + CSS -> Takumi paint document -> JSON length.
use std::sync::Arc;
use takumi_core::html::{parse_html, FromHtmlOptions};
use takumi_core::paint_tree::{paint_tree, PaintTreeOptions};
use takumi_core::resources::font::FontResource;
use takumi_core::style::StyleSheet;
use takumi_core::viewport::Viewport;
use takumi_core::Fonts;

#[no_mangle]
pub extern "C" fn alloc(n: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(n);
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// # Safety
/// Pointers come from `alloc` with the given lengths.
#[no_mangle]
pub unsafe extern "C" fn run(h: *const u8, hl: usize, f1: *const u8, f1l: usize, f2: *const u8, f2l: usize, t: u64) -> usize {
    let html = std::str::from_utf8(std::slice::from_raw_parts(h, hl)).unwrap();
    let mut fonts = Fonts::default();
    for (p, l) in [(f1, f1l), (f2, f2l)] {
        fonts.register(FontResource::new(std::slice::from_raw_parts(p, l).to_vec())).unwrap();
    }
    let parsed = parse_html(html, FromHtmlOptions::builder().document(true).build()).unwrap();
    let sheet = StyleSheet::parse_list_loosy(&parsed.css);
    let tree = paint_tree(PaintTreeOptions::builder().viewport(Viewport::new((1920, 1080))).fonts(&fonts).node(parsed.node).stylesheet(Arc::new(sheet)).time_ms(t).build()).unwrap();
    serde_json::to_string(&tree.document).unwrap().len()
}
