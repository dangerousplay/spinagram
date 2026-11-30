//! Parity of the layout adapter with Chromium on the three reference slides (design §11): boxes within 2 px, equal
//! line counts. `*.boxes.json` come from `rust/spikes/slides-layout/reference/chromium_boxes.py`.

use spinagram_slides::layout::{LayoutEngine, LayoutInput, PKind, TakumiEngine};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");

fn engine() -> TakumiEngine {
    let fonts = ["NotoSans-Regular.ttf", "NotoSans-Bold.ttf"].map(|f| std::fs::read(format!("{DATA}/fonts/{f}")).unwrap());
    TakumiEngine::new(fonts).unwrap()
}

fn html(name: &str) -> String {
    std::fs::read_to_string(format!("{DATA}/slides/{name}.html")).unwrap()
}

#[test]
fn boxes_and_lines_match_chromium() {
    let e = engine();
    for slide in ["s1", "s2", "s3"] {
        let html = html(slide);
        let doc = e.paint(&LayoutInput { html: &html, css: &[], viewport: (1920, 1080) }, 0).unwrap();
        let reference: Vec<serde_json::Value> =
            serde_json::from_str(&std::fs::read_to_string(format!("{DATA}/slides/{slide}.boxes.json")).unwrap()).unwrap();
        let mut checked = 0;
        for r in &reference {
            let tag = r["tag"].as_str().unwrap();
            if matches!(tag, "tr" | "thead" | "tbody") {
                continue;
            }
            let id = r["id"].as_str().unwrap();
            let node = doc.by_id(id).unwrap_or_else(|| panic!("{slide}: no node for #{id}"));
            let (x, y) = (f64::from(node.transform[4]), f64::from(node.transform[5]));
            for (name, got, want) in [
                ("x", x, r["x"].as_f64().unwrap()),
                ("y", y, r["y"].as_f64().unwrap()),
                ("w", f64::from(node.width), r["w"].as_f64().unwrap()),
                ("h", f64::from(node.height), r["h"].as_f64().unwrap()),
            ] {
                assert!((got - want).abs() <= 2.0, "{slide} #{id} {name}: got {got}, chromium {want}");
            }
            if let (Some(lines), PKind::Text { runs }) = (r["lines"].as_u64(), &node.kind) {
                let n = runs.iter().map(|run| run.line).max().map_or(0, |m| m + 1);
                assert_eq!(n as u64, lines, "{slide} #{id} line count");
            }
            checked += 1;
        }
        assert!(checked > 25, "{slide}: only {checked} boxes compared");
    }
}

#[test]
fn keyframes_move_the_box_with_time() {
    let e = engine();
    let html = html("anim");
    let x_at = |t| {
        let doc = e.paint(&LayoutInput { html: &html, css: &[], viewport: (1920, 1080) }, t).unwrap();
        doc.by_id("a").map(|n| n.transform[4])
    };
    assert_eq!(x_at(250), Some(200.0));
    assert_eq!(x_at(500), Some(300.0));
}

#[test]
fn engine_reports_ignored_css() {
    let e = engine();
    let html = html("anim");
    let doc = e.paint(&LayoutInput { html: &html, css: &[], viewport: (1920, 1080) }, 0).unwrap();
    assert!(doc.ignored_declarations.iter().any(|d| d.property == "transition"));
    assert!(doc.unpainted.iter().any(|u| u.reason == "opacity-zero"));
}
