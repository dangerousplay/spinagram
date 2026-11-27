//! A deck without Tailwind pays nothing: the generator thread is never started (own test binary: the check is per process).

use std::collections::BTreeMap;

use spinagram_slides_js::render::{RenderInput, default_tokens, render_deck};

#[test]
fn a_deck_without_tailwind_never_loads_the_generator() {
    let mut files = BTreeMap::new();
    files.insert("deck.tsx".to_string(), "import { defineDeck } from \"@spinagram/slides\";\nimport \"./x.css\";\nimport A from \"./a\";\nexport default defineDeck({ slides: [{ id: \"a\", component: A }] });".to_string());
    files.insert("x.css".into(), ".c { padding: 8px; }".into());
    files.insert("a.tsx".into(), "export default () => <div id=\"r\" className=\"c p-4\">x</div>;".into());
    let fonts = ["NotoSans-Regular.ttf", "NotoSans-Bold.ttf"].map(|f| std::fs::read(format!("{}/../spinagram-slides/tests/data/fonts/{f}", env!("CARGO_MANIFEST_DIR"))).unwrap()).to_vec();
    let ir = render_deck(&RenderInput { files: &files, entry: "deck.tsx", data: serde_json::json!({}), fonts, tokens: default_tokens(), t_ms: 0 }).unwrap().1;
    assert_eq!(ir.slides.len(), 1);
    assert!(!spinagram_slides_js::tailwind::loaded(), "the Tailwind bundle must not be evaluated");
}

