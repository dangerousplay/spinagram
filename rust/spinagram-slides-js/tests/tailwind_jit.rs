//! Built-in Tailwind JIT (SLD-33): the official `compile()` in Boa against the official CLI output (4.3.5) kept as a fixture.

use std::collections::BTreeMap;
use std::path::PathBuf;

use spinagram_slides::ir::DeckIr;
use spinagram_slides_js::render::{RenderInput, default_tokens, render_deck};

const FONTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../spinagram-slides/tests/data/fonts");
const OFFICIAL: &str = include_str!("../../spikes/tailwind/official/official-deck.css");
/// The font token the harness maps `font-sans` to (the engine only has Noto Sans); identical for both variants.
const FONT: &str = "\n:root{--font-sans:'Noto Sans'} html,.font-sans{font-family:'Noto Sans'} html{font-size:24px}\n";

fn deck_files(css: &str) -> BTreeMap<String, String> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../slide-decks/tailwind");
    let mut files = BTreeMap::new();
    for f in ["deck.tsx", "slides/01-title.tsx", "slides/02-kpis.tsx", "slides/03-bars.tsx", "slides/04-table.tsx", "slides/05-dark.tsx"] {
        files.insert(f.to_string(), std::fs::read_to_string(dir.join(f)).unwrap());
    }
    files.insert("tw.css".into(), css.to_string());
    files
}

/// Debug builds of the layout engine recurse deeply on a full Tailwind sheet: give the test a production-sized stack.
fn render(files: &BTreeMap<String, String>) -> DeckIr {
    let files = files.clone();
    std::thread::Builder::new().stack_size(64 << 20).spawn(move || render_inner(&files)).unwrap().join().unwrap()
}

fn render_inner(files: &BTreeMap<String, String>) -> DeckIr {
    let fonts = ["NotoSans-Regular.ttf", "NotoSans-Bold.ttf"].map(|f| std::fs::read(format!("{FONTS}/{f}")).unwrap()).to_vec();
    render_deck(&RenderInput { files, entry: "deck.tsx", data: serde_json::json!({}), fonts, tokens: default_tokens(), t_ms: 0 }).unwrap().1
}

#[test]
fn generated_css_renders_the_deck_exactly_like_the_official_cli_css() {
    let official = render(&deck_files(&format!("{OFFICIAL}{FONT}")));
    let ours = render(&deck_files(&format!("@import \"tailwindcss\";\n@custom-variant dark (&:where(.dark, .dark *));{FONT}")));
    let errors: Vec<_> = ours.findings.iter().filter(|f| f.severity == spinagram_slides::ir::Severity::Error).collect();
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(official.slides.len(), 5);
    assert_eq!(ours.slides.len(), 5);
    let mut nodes = 0;
    for (a, b) in official.slides.iter().zip(&ours.slides) {
        assert_eq!(a.nodes.len(), b.nodes.len(), "{}", a.id);
        for (x, y) in a.nodes.iter().zip(&b.nodes) {
            assert_eq!((x.id.as_str(), x.rect), (y.id.as_str(), y.rect), "box diff on {}", x.id);
            nodes += 1;
        }
        // identical boxes, fills, borders and text: the SVG bytes are equal, so the pixel diff is 0 (limit 0.5 %)
        assert_eq!(spinagram_slides::svg::render_svg(a), spinagram_slides::svg::render_svg(b), "svg of {}", a.id);
    }
    assert!(nodes > 80);
}

#[test]
fn classes_built_at_runtime_are_candidates() {
    let mut files = BTreeMap::new();
    files.insert("deck.tsx".to_string(), "import { defineDeck } from \"@spinagram/slides\";\nimport \"./tw.css\";\nimport A from \"./a\";\nexport default defineDeck({ slides: [{ id: \"a\", component: A }] });".to_string());
    files.insert("tw.css".into(), "@import \"tailwindcss\";".into());
    files.insert(
        "a.tsx".into(),
        r#"const ok = [1, 2, 3].length === 3;
const pad = ["p", String(12)].join("-");
export default () => <div id="r" className={`${pad} ${ok ? "bg-emerald-500" : "bg-red-500"} w-[300px]`}><div id="kid">x</div></div>;"#
            .into(),
    );
    let ir = render(&files);
    assert!(ir.findings.iter().all(|f| f.severity != spinagram_slides::ir::Severity::Error), "{:?}", ir.findings);
    let n = ir.slides[0].nodes.iter().find(|n| n.id.ends_with('r')).expect("root");
    assert!((n.rect.w - 300.0).abs() < 0.5, "w-[300px] applied: {:?}", n.rect);
    let svg = spinagram_slides::svg::render_svg(&ir.slides[0]);
    assert!(svg.contains("0.696") || svg.contains("rgb(") || svg.contains('#'), "fill present");
    // p-12 was built at runtime: the child is inset by 48 px (12 * 4)
    let child = ir.slides[0].nodes.iter().find(|n| n.id.ends_with("kid")).expect("span");
    assert!((child.rect.x - n.rect.x - 48.0).abs() < 0.5, "p-12 applied: {:?} in {:?}", child.rect, n.rect);
}

#[test]
fn rejected_tailwind_input_is_a_finding_not_a_crash() {
    let mut files = deck_files("@import \"tailwindcss\"; @plugin \"@x/y\";");
    files.insert("tw.css".into(), "@import \"tailwindcss\"; @plugin \"@x/y\";".into());
    let ir = render(&files);
    assert!(ir.findings.iter().any(|f| f.rule == "tailwind-error" && f.message.contains("not supported")), "{:?}", ir.findings);
}

/// `cargo test --release -p spinagram-slides-js --test tailwind_jit -- --ignored --nocapture`: Boa timings for the research note.
#[test]
#[ignore = "timing probe"]
fn timings() {
    use std::time::Instant;
    let css = format!("@import \"tailwindcss\";\n@custom-variant dark (&:where(.dark, .dark *));{FONT}");
    let files = deck_files(&css);
    let t = Instant::now();
    let cold = spinagram_slides_js::tailwind::build(&css, &["p-4".into()].into_iter().collect()).unwrap();
    println!("cold compile+first build: {:.0} ms ({} bytes)", t.elapsed().as_secs_f64() * 1e3, cold.len());
    let t = Instant::now();
    for i in 0..10 {
        spinagram_slides_js::tailwind::build(&css, &[format!("p-{}", i + 1), "flex".into(), "bg-blue-600".into()].into_iter().collect()).unwrap();
    }
    println!("warm build (new candidate set): {:.1} ms", t.elapsed().as_secs_f64() * 1e2);
    let t = Instant::now();
    let ir = render(&files);
    println!("deck build, tailwind deck (5 slides, warm generator): {:.0} ms, {} slides", t.elapsed().as_secs_f64() * 1e3, ir.slides.len());
}

fn preset_deck(css: &str, classes: &str, tokens: &[(&str, &str)]) -> DeckIr {
    let mut files = BTreeMap::new();
    files.insert("deck.tsx".to_string(), "import { defineDeck } from \"@spinagram/slides\";\nimport \"./tw.css\";\nimport A from \"./a\";\nexport default defineDeck({ slides: [{ id: \"a\", component: A }] });".to_string());
    files.insert("tw.css".into(), css.into());
    files.insert("a.tsx".into(), format!("export default () => <div id=\"r\" className=\"{classes}\">x</div>;"));
    let mut t = default_tokens();
    t.extend(tokens.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())));
    let files2 = files.clone();
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || {
            let fonts = ["NotoSans-Regular.ttf", "NotoSans-Bold.ttf"].map(|f| std::fs::read(format!("{FONTS}/{f}")).unwrap()).to_vec();
            render_deck(&RenderInput { files: &files2, entry: "deck.tsx", data: serde_json::json!({}), fonts, tokens: t, t_ms: 0 }).unwrap().1
        })
        .unwrap()
        .join()
        .unwrap()
}

fn fill_of(ir: &DeckIr) -> String {
    spinagram_slides::svg::render_svg(&ir.slides[0]).split("fill=\"").nth(1).unwrap().split('"').next().unwrap().to_string()
}

#[test]
fn the_slide_preset_maps_theme_tokens_to_tailwind_names() {
    let css = "@import \"@spinagram/slides/tailwind.css\";";
    let ir = preset_deck(css, "bg-accent text-white w-[200px] h-[50px]", &[("accent", "#112233")]);
    assert!(ir.findings.iter().all(|f| f.severity != spinagram_slides::ir::Severity::Error), "{:?}", ir.findings);
    assert_eq!(fill_of(&ir), "#112233", "bg-accent follows the --sp-accent token");
    let ir = preset_deck(css, "bg-accent text-white w-[200px] h-[50px]", &[("accent", "#445566")]);
    assert_eq!(fill_of(&ir), "#445566", "a re-themed deck re-colours without a rebuild of the sheet");
}

#[test]
fn the_preset_scales_rem_with_the_rem_token() {
    let css = "@import \"@spinagram/slides/tailwind.css\";";
    let w = |tokens: &[(&str, &str)]| {
        let ir = preset_deck(css, "w-16 h-8 bg-accent", tokens);
        ir.slides[0].nodes.iter().find(|n| n.id.ends_with('r')).unwrap().rect.w
    };
    assert!((w(&[]) - 96.0).abs() < 0.5, "24 px slide root: w-16 = 4 rem = 96 px");
    assert!((w(&[("rem", "20px")]) - 80.0).abs() < 0.5, "a 20 px root scales rem utilities down from the slide default");
}

#[test]
fn export_findings_name_the_tailwind_class() {
    let ir = preset_deck(
        "@import \"@spinagram/slides/tailwind.css\";",
        "w-[200px] h-[50px] blur-sm backdrop-blur-sm rotate-12 bg-linear-to-r from-blue-500 to-purple-500",
        &[],
    );
    let msgs: Vec<&str> = ir.findings.iter().filter(|f| f.rule == "unsupported-css").map(|f| f.message.as_str()).collect();
    for class in ["blur-sm", "backdrop-blur-sm", "rotate-12", "bg-linear-to-r"] {
        assert!(msgs.iter().any(|m| m.contains(&format!("class `{class}`"))), "{class}: {msgs:?}");
    }
}

#[test]
fn an_unresolved_css_import_is_reported_once() {
    let ir = preset_deck("@import \"./theme.css\";\n.c { color: red; }", "c w-[100px]", &[]);
    let found: Vec<_> = ir.findings.iter().filter(|f| f.rule == "unresolved-import").collect();
    assert_eq!(found.len(), 1, "{:?}", ir.findings);
    assert!(found[0].message.contains("./theme.css"), "{}", found[0].message);
}

#[test]
fn single_side_borders_are_in_the_ir_and_drawn_in_the_svg() {
    let ir = preset_deck("@import \"@spinagram/slides/tailwind.css\";", "w-[300px] h-[80px] border-b-4 border-slate-900", &[]);
    let n = ir.slides[0].nodes.iter().find(|n| n.id.ends_with('r')).unwrap();
    assert!(n.border.top.is_none() && n.border.left.is_none() && n.border.right.is_none());
    let bottom = n.border.bottom.expect("bottom edge in the IR");
    assert!((bottom.width - 4.0).abs() < 0.01);
    let svg = spinagram_slides::svg::render_svg(&ir.slides[0]);
    let y = n.rect.y + n.rect.h - 4.0;
    assert!(svg.contains(&format!("M{} {}H{}V{}H{}Z", n.rect.x, y, n.rect.x + n.rect.w, y + 4.0, n.rect.x)), "bar not drawn: {svg}");
}

#[test]
fn a_table_row_border_reaches_its_cells_and_header_rows_are_kept() {
    let slide = r#"export default () => <table id="t" className="w-full border-collapse">
  <thead><tr className="border-b-2 border-slate-900"><th className="px-4 py-2 text-left">Region</th><th className="px-4 py-2">Days</th></tr></thead>
  <tbody><tr className="border-b border-slate-200"><td className="px-4 py-2">North</td><td className="px-4 py-2">3.8</td></tr>
  <tr className="border-b border-slate-200"><td className="px-4 py-2">South</td><td className="px-4 py-2">4.9</td></tr></tbody></table>;"#;
    let mut files = BTreeMap::new();
    files.insert("deck.tsx".to_string(), "import { defineDeck } from \"@spinagram/slides\";\nimport \"@spinagram/slides/tailwind.css\";\nimport A from \"./a\";\nexport default defineDeck({ slides: [{ id: \"a\", component: A }] });".to_string());
    files.insert("a.tsx".into(), slide.into());
    let ir = render(&files);
    assert!(ir.findings.iter().all(|f| f.severity != spinagram_slides::ir::Severity::Error), "{:?}", ir.findings);
    let cells: Vec<_> = ir.slides[0].nodes.iter().filter_map(|n| if let spinagram_slides::ir::NodeKind::Cell { row, col } = n.kind { Some((row, col, n.border.bottom.map(|e| e.width))) } else { None }).collect();
    assert_eq!(cells, vec![(0, 0, Some(2.0)), (0, 1, Some(2.0)), (1, 0, Some(1.0)), (1, 1, Some(1.0)), (2, 0, Some(1.0)), (2, 1, Some(1.0))]);
}

#[test]
fn min_font_size_warns_below_18_and_errors_below_12() {
    let css = "@import \"@spinagram/slides/tailwind.css\";";
    let rules = |classes: &str| -> Vec<(String, spinagram_slides::ir::Severity)> {
        preset_deck(css, classes, &[]).findings.iter().filter(|f| f.rule == "min-font-size").map(|f| (f.message.clone(), f.severity)).collect()
    };
    assert!(rules("w-[300px] text-base").is_empty(), "24 px body is fine");
    assert!(rules("w-[300px] text-xs").is_empty(), "18 px label is fine");
    let small = rules("w-[300px] text-[14px]");
    assert_eq!(small.len(), 1, "{small:?}");
    assert_eq!(small[0].1, spinagram_slides::ir::Severity::Warning);
    let tiny = rules("w-[300px] text-[10px]");
    assert_eq!(tiny[0].1, spinagram_slides::ir::Severity::Error);
}

#[test]
fn text_contrast_follows_wcag_for_normal_and_large_text() {
    let css = "@import \"@spinagram/slides/tailwind.css\";";
    let found = |classes: &str| -> Vec<spinagram_slides::ir::Severity> {
        preset_deck(css, classes, &[]).findings.iter().filter(|f| f.rule == "text-contrast").map(|f| f.severity).collect()
    };
    assert_eq!(found("w-[300px] bg-white text-slate-900 text-base"), Vec::<spinagram_slides::ir::Severity>::new());
    // dark blue on dark blue: the V-19 defect
    assert_eq!(found("w-[300px] bg-blue-900 text-blue-800 text-base"), vec![spinagram_slides::ir::Severity::Error]);
    // slate-400 on white is ~2.6:1: an error; slate-500 is ~4.8:1 and passes
    assert_eq!(found("w-[300px] bg-white text-slate-400 text-base").len(), 1);
    assert_eq!(found("w-[300px] bg-white text-slate-500 text-base"), Vec::<spinagram_slides::ir::Severity>::new());
    // 3.3:1 passes as large text (>= 24 px) and fails as normal text
    assert_eq!(found("w-[300px] bg-white text-blue-500 text-2xl"), Vec::<spinagram_slides::ir::Severity>::new());
    assert_eq!(found("w-[300px] bg-white text-blue-500 text-xs"), vec![spinagram_slides::ir::Severity::Warning]);
}

fn table_cells(slide: &str) -> Vec<(usize, usize, [Option<f32>; 4])> {
    let mut files = BTreeMap::new();
    files.insert("deck.tsx".to_string(), "import { defineDeck } from \"@spinagram/slides\";\nimport \"@spinagram/slides/tailwind.css\";\nimport A from \"./a\";\nexport default defineDeck({ slides: [{ id: \"a\", component: A }] });".to_string());
    files.insert("a.tsx".into(), slide.into());
    let ir = render(&files);
    ir.slides[0]
        .nodes
        .iter()
        .filter_map(|n| match n.kind {
            spinagram_slides::ir::NodeKind::Cell { row, col } => Some((row, col, [n.border.top, n.border.right, n.border.bottom, n.border.left].map(|e| e.map(|e| e.width)))),
            _ => None,
        })
        .collect()
}

#[test]
fn a_cells_own_border_beats_the_row_border_handed_down() {
    let cells = table_cells(
        r#"export default () => <table><tbody><tr className="border-b border-slate-200"><td className="border-b-4 border-slate-900 p-2">A</td><td className="p-2">B</td></tr></tbody></table>;"#,
    );
    assert_eq!(cells[0].2[2], Some(4.0), "the cell's own border-b-4 wins: {cells:?}");
    assert_eq!(cells[1].2[2], Some(1.0), "the other cell gets the row's border: {cells:?}");
}

#[test]
fn shared_collapsed_borders_are_drawn_once() {
    let cells = table_cells(
        r#"export default () => <table><tbody><tr><td className="border border-slate-300 p-2">A</td><td className="border border-slate-300 p-2">B</td></tr><tr><td className="border border-slate-300 p-2">C</td><td className="border border-slate-300 p-2">D</td></tr></tbody></table>;"#,
    );
    let d = cells.iter().find(|c| (c.0, c.1) == (1, 1)).unwrap().2;
    assert_eq!(d[0], None, "D's top is A... the cell above's bottom: {cells:?}");
    assert_eq!(d[3], None, "D's left is C's right");
    assert_eq!(d[1], Some(1.0));
    assert_eq!(d[2], Some(1.0));
    let a = cells.iter().find(|c| (c.0, c.1) == (0, 0)).unwrap().2;
    assert_eq!(a, [Some(1.0); 4], "the first cell keeps all four sides");
}
