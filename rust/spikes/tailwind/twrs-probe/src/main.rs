//! Spike: tailwind-rs-core CssGenerator over a class list.
use std::time::Instant;
use tailwind_rs_core::CssGenerator;

fn main() {
    let classes: Vec<String> = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap().split_whitespace().map(str::to_string).collect();
    let t = Instant::now();
    let mut g = CssGenerator::new();
    let mut failed = 0;
    for c in &classes { if g.add_class(c).is_err() { failed += 1; } }
    let css = g.generate_css();
    eprintln!("generate {:.2} ms, {} bytes, {} classes rejected", t.elapsed().as_secs_f64() * 1000.0, css.len(), failed);
    print!("{css}");
}
