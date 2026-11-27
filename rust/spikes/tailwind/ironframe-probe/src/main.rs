//! Spike: ironframe generator over a class list.
use std::collections::BTreeMap;
use std::time::Instant;
use ironframe::generator::{generate_with_overrides, GeneratorConfig, VariantOverrides};

fn main() {
    let classes: Vec<String> = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap().split_whitespace().map(str::to_string).collect();
    let cfg = GeneratorConfig { minify: false, colors: BTreeMap::new() };
    let ov = VariantOverrides { responsive_breakpoints: vec![], container_breakpoints: vec![], dark_variant_selector: Some("&:where(.dark, .dark *)".into()), custom_variant_selectors: vec![], custom_utilities: vec![], theme_variable_values: vec![], global_theme_reset: false, disabled_namespaces: vec![], disabled_color_families: vec![], declared_theme_vars: vec![] };
    let t = Instant::now();
    let mut css = String::new();
    for _ in 0..20 { css = generate_with_overrides(&classes, &cfg, Some(&ov)).css; }
    eprintln!("generate {:.2} ms/run, {} bytes", t.elapsed().as_secs_f64() * 1000.0 / 20.0, css.len());
    print!("{css}");
}
