//! wasm32 size probe: ironframe's generator over a whitespace-separated class list; returns the CSS length.
use std::collections::BTreeMap;
use ironframe::generator::{generate_with_overrides, GeneratorConfig, VariantOverrides};

#[no_mangle]
pub extern "C" fn alloc(n: usize) -> *mut u8 { let mut v = Vec::<u8>::with_capacity(n); let p = v.as_mut_ptr(); std::mem::forget(v); p }

/// # Safety
/// `p` comes from `alloc` with length `n`.
#[no_mangle]
pub unsafe extern "C" fn run(p: *const u8, n: usize) -> usize {
    let classes: Vec<String> = std::str::from_utf8(std::slice::from_raw_parts(p, n)).unwrap().split_whitespace().map(str::to_string).collect();
    let cfg = GeneratorConfig { minify: false, colors: BTreeMap::new() };
    let ov = VariantOverrides { responsive_breakpoints: vec![], container_breakpoints: vec![], dark_variant_selector: Some("&:where(.dark, .dark *)".into()), custom_variant_selectors: vec![], custom_utilities: vec![], theme_variable_values: vec![], global_theme_reset: false, disabled_namespaces: vec![], disabled_color_families: vec![], declared_theme_vars: vec![] };
    generate_with_overrides(&classes, &cfg, Some(&ov)).css.len()
}
