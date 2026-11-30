#!/usr/bin/env bash
# Build spinagram-wasm: the release wasm, then wasm-bindgen glue for the browser (web/src/wasm) and for the
# bun tests (rust/spinagram-wasm/pkg-node, nodejs target).
#
# Needs the wasm32 target and a wasm-bindgen CLI of the same version as the `wasm-bindgen` crate in Cargo.lock:
#   rustup target add wasm32-unknown-unknown
#   cargo install wasm-bindgen-cli --version "$(awk '/name = "wasm-bindgen"$/{getline; gsub(/[^0-9.]/,""); print}' rust/Cargo.lock)" --locked
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
rust="$here/.."
cargo build --manifest-path "$rust/Cargo.toml" -p spinagram-wasm --target wasm32-unknown-unknown --release
wasm="$rust/target/wasm32-unknown-unknown/release/spinagram_wasm.wasm"
wasm-bindgen --target web --out-dir "$rust/../web/src/wasm" --out-name spinagram_wasm "$wasm"
# the bun tests also cover the opt-in homelab exports: pkg-node is built with the `homelab` feature
cargo build --manifest-path "$rust/Cargo.toml" -p spinagram-wasm --target wasm32-unknown-unknown --release --features homelab
wasm-bindgen --target nodejs --out-dir "$here/pkg-node" --out-name spinagram_wasm "$wasm"
# smaller output when binaryen is installed (optional)
if command -v wasm-opt >/dev/null 2>&1; then
  for f in "$rust/../web/src/wasm/spinagram_wasm_bg.wasm" "$here/pkg-node/spinagram_wasm_bg.wasm"; do
    wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int -o "$f.opt" "$f" && mv "$f.opt" "$f"
  done
fi
# slides preview: a separate wasm (Takumi layout) loaded only by the Slides page; web/src/wasm-slides and pkg-node-slides
CARGO_PROFILE_RELEASE_OPT_LEVEL=z CARGO_PROFILE_RELEASE_PANIC=abort CARGO_PROFILE_RELEASE_LTO=fat cargo build --manifest-path "$rust/Cargo.toml" -p spinagram-slides-wasm --target wasm32-unknown-unknown --release --target-dir "$rust/target-slides"
swasm="$rust/target-slides/wasm32-unknown-unknown/release/spinagram_slides_wasm.wasm"
wasm-bindgen --remove-name-section --remove-producers-section --target web --out-dir "$rust/../web/src/wasm-slides" --out-name spinagram_wasm "$swasm"
wasm-bindgen --target nodejs --out-dir "$here/pkg-node-slides" --out-name spinagram_wasm "$swasm"
if command -v wasm-opt >/dev/null 2>&1; then
  f="$rust/../web/src/wasm-slides/spinagram_wasm_bg.wasm"
  wasm-opt -Oz --all-features -o "$f.opt" "$f" && mv "$f.opt" "$f"  # ~16 % smaller raw, same gzip: faster to compile in the browser
else
  echo "wasm-opt not found: the slides wasm is left unoptimised (install binaryen for a smaller raw size)"
fi
echo "slides wasm: $(gzip -c "$rust/../web/src/wasm-slides/spinagram_wasm_bg.wasm" | wc -c | tr -d ' ') bytes gzipped"
echo "wasm: $(gzip -c "$rust/../web/src/wasm/spinagram_wasm_bg.wasm" | wc -c | tr -d ' ') bytes gzipped"
