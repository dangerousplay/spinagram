//! Spike R6: can rolldown be used as a library to link TSX modules into one script?
use rolldown::{Bundler, BundlerOptions, InputItem};
use std::time::Instant;

#[tokio::main]
async fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("in");
    let t = Instant::now();
    let mut bundler = Bundler::new(BundlerOptions {
        input: Some(vec![InputItem { name: Some("slide".into()), import: "./a.tsx".into() }]),
        cwd: Some(root),
        ..Default::default()
    })
    .expect("bundler");
    let out = bundler.generate().await.expect("generate");
    eprintln!("bundle {:?}", t.elapsed());
    for a in out.assets { println!("{}\n{}", a.filename(), a.content_as_bytes().len()); }
}
