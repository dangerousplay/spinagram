//! Tailwind v4 generated CSS (Preflight + utilities, 4.3.5, MIT) through the deck renderer (V-10, V-11).

use std::collections::BTreeMap;

use spinagram_slides_js::render::{RenderInput, default_tokens, render_deck};

const FONTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../spinagram-slides/tests/data/fonts");
const TW: &str = include_str!("data/tailwind-4.3.5-preflight.css");

fn render(slide: &str, css: &str) -> spinagram_slides::ir::DeckIr {
    let files: BTreeMap<String, String> = [
        ("deck.tsx", r#"import { defineDeck } from "@spinagram/slides";
import "./tw.css";
import A from "./a";
export default defineDeck({ slides: [{ id: "a", component: A }] });"#),
        ("tw.css", css),
        ("a.tsx", slide),
    ]
    .iter()
    .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
    .collect();
    let fonts = ["NotoSans-Regular.ttf", "NotoSans-Bold.ttf"].map(|f| std::fs::read(format!("{FONTS}/{f}")).unwrap()).to_vec();
    render_deck(&RenderInput { files: &files, entry: "deck.tsx", data: serde_json::json!({}), fonts, tokens: default_tokens(), t_ms: 0 }).unwrap().1
}

const CLEAN: &str = r#"export default () => <div id="root" className="p-10 bg-slate-100 text-4xl font-bold flex gap-4 rounded-xl border-b-2 w-[400px] shadow-lg">Hello</div>;"#;

#[test]
fn a_full_preflight_and_utilities_sheet_gives_no_findings_on_a_clean_slide() {
    let ir = render(CLEAN, TW);
    assert_eq!(ir.findings.iter().map(|f| format!("{} {} {}", f.rule, f.element.clone().unwrap_or_default(), f.message)).collect::<Vec<_>>(), Vec::<String>::new());
}

#[test]
fn visual_unsupported_css_on_a_real_element_still_fails_and_names_the_element() {
    let css = format!("{TW}\n.fancy {{ backdrop-filter: blur(4px); column-count: 2; }}");
    let slide = r#"export default () => <div id="root" className="p-10"><div id="card" className="fancy">x</div><button id="b">y</button></div>;"#;
    let ir = render(slide, &css);
    let found: Vec<_> = ir.findings.iter().filter(|f| f.rule == "unsupported-css").map(|f| f.element.clone().unwrap_or_default()).collect();
    assert!(!found.is_empty() && found.iter().all(|e| e == "a/root/card" || e == "card"), "{:?}", ir.findings);
}
