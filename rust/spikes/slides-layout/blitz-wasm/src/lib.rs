//! wasm32 size/time probe: HTML -> Blitz document -> resolve -> node count.
use blitz_dom::DocumentConfig;
use blitz_html::HtmlDocument;
use blitz_traits::shell::{ColorScheme, Viewport};
use parley::fontique::{Blob, Collection, CollectionOptions, SourceCache};
use parley::FontContext;
use std::sync::Arc;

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
pub unsafe extern "C" fn run(h: *const u8, hl: usize, f1: *const u8, f1l: usize, f2: *const u8, f2l: usize, _t: u64) -> usize {
    let html = std::str::from_utf8(std::slice::from_raw_parts(h, hl)).unwrap();
    let mut ctx = FontContext {
        source_cache: SourceCache::new_shared(),
        collection: Collection::new(CollectionOptions { shared: false, system_fonts: false }),
    };
    for (p, l) in [(f1, f1l), (f2, f2l)] {
        ctx.collection.register_fonts(Blob::new(Arc::new(std::slice::from_raw_parts(p, l).to_vec()) as _), None);
    }
    let cfg = DocumentConfig { viewport: Some(Viewport::new(1920, 1080, 1.0, ColorScheme::Light)), font_ctx: Some(ctx), ..Default::default() };
    let mut doc = HtmlDocument::from_html(html, cfg);
    doc.resolve(0.0);
    let mut n = 0;
    doc.visit(|_, _| n += 1);
    n
}
