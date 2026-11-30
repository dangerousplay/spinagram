//! Spike: encre-css over a class list (one per line on stdin-file argv[1]); writes CSS to stdout, timing to stderr.
use std::time::Instant;
use encre_css::{config::DarkMode, Config};

fn main() {
    let classes: Vec<String> = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap().split_whitespace().map(str::to_string).collect();
    let mut config = Config::default();
    config.theme.dark_mode = DarkMode::new_class(".dark");
    let t = Instant::now();
    let mut css = String::new();
    for _ in 0..20 { css = encre_css::generate(classes.iter().map(String::as_str), &config); }
    eprintln!("generate {:.2} ms/run, {} bytes", t.elapsed().as_secs_f64() * 1000.0 / 20.0, css.len());
    print!("{css}");
}
