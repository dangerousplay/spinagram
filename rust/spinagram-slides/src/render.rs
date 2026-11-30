//! One slide from an element tree to IR: the shared pipeline of the native deck renderer and the wasm preview, so both
//! produce the same bytes (preview = export, design §7).

use crate::chart;
use crate::css::CssModel;
use crate::html::{Child, El, HtmlError, to_html};
use crate::ir::{Finding, Severity, SlideIr};
use crate::ir_build::build_slide_scoped;
use crate::layout::{LayoutEngine, LayoutError, LayoutInput};

/// Why a slide could not be rendered.
#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    /// The tree is not valid (duplicate ids).
    #[error(transparent)]
    Html(#[from] HtmlError),
    /// The layout engine failed.
    #[error(transparent)]
    Layout(#[from] LayoutError),
}

/// Appends the visible `EXAMPLE` badge element to the slide root.
pub fn example_badge(root: &mut El) {
    let badge = El {
        ty: "div".into(),
        key: Some("example-badge".into()),
        id: None,
        props: [("className".to_string(), "sp-example".into()), ("data-sp-kind".to_string(), "badge".into())].into(),
        children: vec![Child::Text("EXAMPLE".into())],
    };
    root.children.push(Child::El(Box::new(badge)));
}

/// Lays out `tree` (slide `slide_id`) with `css` at time `t_ms` and returns the IR with chart findings.
///
/// # Errors
/// [`RenderError`] for an invalid tree or a layout failure.
pub fn render_slide(
    engine: &dyn LayoutEngine,
    slide_id: &str,
    tree: &El,
    css: &[String],
    example: bool,
    t_ms: u64,
) -> Result<(SlideIr, Vec<Finding>), RenderError> {
    let mut tree = tree.clone();
    if example {
        example_badge(&mut tree);
    }
    let html = to_html(slide_id, &tree)?;
    let rules = crate::cssmatch::rules(css);
    // the engine draws cell borders, not row borders: hand a row's borders to its cells (see `row_border_css`)
    let mut css_in: Vec<String> = css.to_vec();
    css_in.extend(crate::cssmatch::row_border_css(&rules, &html.elements));
    let doc = engine.paint(&LayoutInput { html: &html.html, css: &css_in, viewport: (1920, 1080) }, t_ms)?;
    let model = CssModel::parse(css);
    let mut slide = build_slide_scoped(slide_id, &doc, &html.data, &model, t_ms, Some((&rules, &html.elements)));
    let mut findings = chart::enrich(&mut slide);
    // the author's first-choice fonts that the engine does not have: the preview used a fallback, PowerPoint substitutes (font-missing)
    let registered = engine.families();
    if !registered.is_empty() {
        for (family, element) in crate::cssmatch::requested_families(&rules, &html.elements) {
            if !registered.iter().any(|r| r.eq_ignore_ascii_case(&family)) {
                findings.push(Finding {
                    rule: "font-missing".into(),
                    severity: Severity::Warning,
                    slide: slide_id.into(),
                    element: Some(element),
                    rect: None,
                    message: format!("font `{family}` is not registered: the preview uses a fallback ({}) and PowerPoint substitutes it unless it is installed", registered.join(", ")),
                });
            }
        }
    }
    for url in &model.imports {
        findings.push(Finding {
            rule: "unresolved-import".into(),
            severity: Severity::Error,
            slide: slide_id.into(),
            element: None,
            rect: None,
            message: format!("CSS `@import \"{url}\"` is not resolved: import the file from a slide with `import \"./x.css\"` (the deck's files are linked, nothing is fetched), or use `@import \"tailwindcss\"` / `@import \"@spinagram/slides/tailwind.css\"`"),
        });
    }
    findings.extend(chart::check(&slide));
    Ok((slide, findings))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::TakumiEngine;
    use crate::svg::render_svg;

    const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");

    fn engine() -> TakumiEngine {
        TakumiEngine::new(["NotoSans-Regular.ttf", "NotoSans-Bold.ttf"].map(|f| std::fs::read(format!("{DATA}/fonts/{f}")).unwrap())).unwrap()
    }

    /// The tree fixture is also rendered by `rust/spinagram-wasm/tests/slides.test.ts`; both must equal `golden/tree.svg`.
    #[test]
    fn the_shared_tree_renders_to_the_golden_svg_used_by_the_wasm_test() {
        let tree: El = serde_json::from_str(&std::fs::read_to_string(format!("{DATA}/slides/tree.json")).unwrap()).unwrap();
        let css: Vec<String> = serde_json::from_str(&std::fs::read_to_string(format!("{DATA}/slides/tree.css.json")).unwrap()).unwrap();
        let (slide, findings) = render_slide(&engine(), "demo", &tree, &css, true, 0).unwrap();
        assert!(findings.is_empty(), "{findings:?}");
        assert!(slide.nodes.iter().any(|n| n.text.iter().any(|t| t.text == "EXAMPLE")), "example badge");
        let svg = render_svg(&slide);
        let path = format!("{DATA}/slides/golden/tree.svg");
        if std::env::var("UPDATE_GOLDEN").is_ok_and(|v| v == "1") {
            std::fs::write(&path, &svg).unwrap();
            return;
        }
        assert!(std::fs::read_to_string(&path).unwrap() == svg, "tree.svg changed: UPDATE_GOLDEN=1 cargo test -p spinagram-slides render");
    }

    #[test]
    fn duplicate_ids_are_a_render_error() {
        let tree: El = serde_json::from_str(r#"{"type":"div","children":[{"type":"p","id":"x"},{"type":"p","id":"x"}]}"#).unwrap();
        assert!(matches!(render_slide(&engine(), "s", &tree, &[], false, 0), Err(RenderError::Html(_))));
    }
}
