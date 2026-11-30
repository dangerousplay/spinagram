//! Deck to IR: link, run React per slide, lay out, build the IR, collect findings (design §1 "Data flow of one render").

use std::collections::BTreeMap;

use spinagram_slides::css::{Tokens, token_css};
use spinagram_slides::ir::{DeckIr, FontFace, Finding, Provenance, Severity, SlideIr};
use spinagram_slides::layout::TakumiEngine;
use spinagram_slides::render::render_slide;

use crate::deck::{DeckConfig, DeckError};
use crate::host::Host;
use crate::link::link;

/// Longest virtual time a slide may take to settle.
pub const SETTLE_LIMIT_MS: f64 = 5000.0;

/// Everything a render needs.
pub struct RenderInput<'a> {
    /// The deck folder as `path -> source` (TSX, CSS), relative paths, `/` separators.
    pub files: &'a BTreeMap<String, String>,
    /// Entry module, normally `deck.tsx`.
    pub entry: &'a str,
    /// Loaded sources: `{name: {kind, example, facts | rows | value}}` (see `slides-lib`).
    pub data: serde_json::Value,
    /// Font files (TTF/OTF/WOFF/WOFF2).
    pub fonts: Vec<Vec<u8>>,
    /// Theme tokens.
    pub tokens: Tokens,
    /// Time argument (animation seam): 0 in the MVP.
    pub t_ms: u64,
}

/// The neutral default theme tokens.
#[must_use]
pub fn default_tokens() -> Tokens {
    [
        ("surface", "#ffffff"),
        ("card", "#ffffff"),
        ("text", "#1f2933"),
        ("text-muted", "#52606d"),
        ("border", "#d9dee5"),
        ("accent", "#3b6fd4"),
        ("positive", "#1b8a5a"),
        ("warning", "#c0392b"),
        ("tag-bg", "#e6eefc"),
        ("tag-fg", "#2a55a8"),
        ("font-body", "'Noto Sans'"),
    ]
    .iter()
    .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
    .collect()
}

fn finding(rule: &str, severity: Severity, slide: &str, message: String) -> Finding {
    Finding { rule: rule.into(), severity, slide: slide.into(), element: None, rect: None, message }
}

/// What the browser needs to run the deck itself (design §7): the linked script and the style sheets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    /// Linked modules; run after the runtime with `__sp_mount_slide(entry, i)`.
    pub script: String,
    /// Style sheets in cascade order: token block, library CSS, then the deck's CSS imports.
    pub css: Vec<String>,
    /// Whether a sheet imports `tailwindcss`: the browser then also evaluates `tailwind.js` and builds those sheets from the rendered trees.
    pub tailwind: bool,
}

/// Links the deck for the browser path.
///
/// # Errors
/// [`DeckError::Compile`] when a file does not compile.
pub fn bundle(files: &BTreeMap<String, String>, entry: &str, tokens: &Tokens) -> Result<Bundle, DeckError> {
    let linked = link(files, entry).map_err(DeckError::Compile)?;
    let mut css = vec![token_css(tokens), crate::SLIDES_CSS.to_string()];
    css.extend(linked.css);
    let tailwind = css.iter().any(|c| crate::tailwind::needs_tailwind(c));
    Ok(Bundle { script: linked.script, css, tailwind })
}

/// Renders every slide of the deck.
///
/// A slide that fails (React error, missing data id, unsettled timers) is reported as a finding and left out; the
/// others still render (SLD-29). Compile errors anywhere stop the render (`DeckError::Compile`).
///
/// # Errors
/// [`DeckError`] for compile errors, host failures, an invalid `deck.tsx` or a layout failure.
pub fn render_deck(input: &RenderInput<'_>) -> Result<(DeckConfig, DeckIr), DeckError> {
    let linked = link(input.files, input.entry).map_err(DeckError::Compile)?;
    let mut host = Host::new()?;
    host.load(&linked.script)?;
    let config: DeckConfig = serde_json::from_str(&host.deck_config(input.entry)?)?;
    let mut seen = std::collections::BTreeSet::new();
    for s in &config.slides {
        if !seen.insert(s.id.clone()) {
            return Err(DeckError::DuplicateSlide(s.id.clone()));
        }
    }
    host.set_data(&input.data)?;
    let engine = TakumiEngine::new(input.fonts.clone())?;
    let mut css = vec![token_css(&input.tokens), crate::SLIDES_CSS.to_string()];
    css.extend(linked.css.iter().cloned());

    let mut slides: Vec<SlideIr> = Vec::new();
    let mut findings: Vec<Finding> = Vec::new();
    let surface = input.tokens.get("surface").map_or("#ffffff", String::as_str);
    findings.extend(spinagram_slides::qa::check_palette(&spinagram_slides::chart::Colors::default().palette, surface));
    let mut qa_pending: Vec<usize> = Vec::new();
    let mut prepared = Vec::new();
    for (index, decl) in config.slides.iter().enumerate() {
        let id = decl.id.as_str();
        let before = findings.len();
        if let Err(e) = host.mount_slide(input.entry, index) {
            findings.push(finding("slide-runtime-error", Severity::Error, id, e.to_string()));
            continue;
        }
        let settle = host.run_until_settled(SETTLE_LIMIT_MS)?;
        for e in host.take_errors()? {
            let rule = if e.message.contains("data-missing:") { "data-missing" } else { "slide-runtime-error" };
            let message = e.message.trim_start_matches("Error: ").to_string();
            findings.push(finding(rule, Severity::Error, id, message));
        }
        if settle.pending_timers > 0 {
            findings.push(finding("slide-not-settled", Severity::Error, id, format!("{} timer(s) still pending after {SETTLE_LIMIT_MS} ms of virtual time", settle.pending_timers)));
        }
        if findings.len() > before {
            continue;
        }
        let Some(tree) = host.tree(id)? else {
            findings.push(finding("slide-runtime-error", Severity::Error, id, "the slide rendered nothing".into()));
            continue;
        };
        let provenance: Vec<Provenance> = host
            .provenance(id)?
            .into_iter()
            .map(|p| Provenance {
                source: p["source"].as_str().unwrap_or_default().into(),
                id: p["id"].as_str().unwrap_or_default().into(),
                kind: p["kind"].as_str().unwrap_or_default().into(),
                value: p["value"].as_str().unwrap_or_default().into(),
                example: p["example"].as_bool().unwrap_or(false),
            })
            .collect();
        let example = provenance.iter().any(|p| p.example);
        prepared.push((decl, tree, provenance, example));
    }
    // Tailwind (opt-in by `@import "tailwindcss"`): candidates are the class names of every rendered tree, so classes built at
    // runtime count; decks without the import never evaluate the Tailwind bundle
    if css.iter().any(|c| crate::tailwind::needs_tailwind(c)) {
        let mut candidates = std::collections::BTreeSet::new();
        for (_, tree, _, _) in &prepared {
            crate::tailwind::collect_candidates(tree, &mut candidates);
        }
        for message in crate::tailwind::expand(&mut css, &candidates) {
            findings.push(finding("tailwind-error", Severity::Error, "", message));
        }
    }
    for (decl, tree, provenance, example) in prepared {
        let id = decl.id.as_str();
        let (mut slide, chart_findings) = render_slide(&engine, id, &tree, &css, example, input.t_ms)
            .map_err(|e| DeckError::Config(serde::de::Error::custom(e.to_string())))?;
        // an unresolved `@import` is a property of the sheets, not of one slide: report it once
        for f in chart_findings {
            if f.rule != "unresolved-import" || !findings.iter().any(|g| g.rule == f.rule && g.message == f.message) {
                findings.push(f);
            }
        }
        slide.notes.clone_from(&decl.notes);
        slide.provenance = provenance;
        slides.push(slide);
        qa_pending.push(slides.len() - 1);
    }
    let fonts = engine_fonts(&slides);
    for i in qa_pending {
        findings.extend(spinagram_slides::qa::check_slide(&slides[i], &fonts));
    }
    Ok((config, DeckIr { version: 1, slides, theme: input.tokens.get("theme-name").cloned().unwrap_or_else(|| "default".into()), fonts, findings }))
}

fn engine_fonts(slides: &[SlideIr]) -> Vec<FontFace> {
    let mut out: Vec<FontFace> = Vec::new();
    for r in slides.iter().flat_map(|s| s.nodes.iter()).flat_map(|n| n.text.iter()) {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "weights are 100..=900")]
        let f = FontFace { family: r.family.clone(), weight: r.weight as u16, italic: r.italic };
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const FONTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../spinagram-slides/tests/data/fonts");

    fn deck(extra: &[(&str, &str)]) -> BTreeMap<String, String> {
        let mut m: BTreeMap<String, String> = [
            ("deck.tsx", r#"import { defineDeck } from "@spinagram/slides";
import Title from "./slides/title";
import Kpis from "./slides/kpis";
export default defineDeck({ title: "Example Co", data: { facts: { kind: "facts", path: "data/facts.yaml", example: true } },
  slides: [{ id: "title", component: Title, notes: "Welcome" }, { id: "kpis", component: Kpis }] });"#),
            ("slides/title.tsx", r#"import { Frame, Title, Text } from "@spinagram/slides";
export default () => <Frame><Title>Quarterly review</Title><Text>Synthetic numbers for illustration.</Text></Frame>;"#),
            ("slides/kpis.tsx", r#"import { Frame, Row, Stat, Table, fact } from "@spinagram/slides";
export default () => <Frame><Row><Stat label="Lead time" value={fact("lead_time")} delta="-18%" /><Stat label="Deploys" value="312" /></Row>
<Table columns={["Region", "Days"]} rows={[["North", "3.8"], ["South", "4.9"]]} numeric={[1]} /></Frame>;"#),
        ]
        .iter()
        .chain(extra.iter())
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
        m.entry("data/x".into()).or_default();
        m
    }

    fn input(files: &BTreeMap<String, String>) -> RenderInput<'_> {
        let fonts = ["NotoSans-Regular.ttf", "NotoSans-Bold.ttf"].map(|f| std::fs::read(format!("{FONTS}/{f}")).unwrap()).to_vec();
        RenderInput {
            files,
            entry: "deck.tsx",
            data: serde_json::json!({ "facts": { "kind": "facts", "example": true, "facts": { "lead_time": { "value": 4.2, "text": "4.2 d" } } } }),
            fonts,
            tokens: default_tokens(),
            t_ms: 0,
        }
    }

    #[test]
    fn renders_slides_with_notes_provenance_and_example_badge() {
        let files = deck(&[]);
        let (config, ir) = render_deck(&input(&files)).unwrap();
        assert_eq!(config.slides.len(), 2);
        assert!(ir.findings.is_empty(), "{:?}", ir.findings);
        let [title, kpis] = &ir.slides[..] else { panic!("two slides") };
        assert_eq!(title.notes, "Welcome");
        assert!(title.node("title/h1[0]").is_some_and(|n| n.text[0].text == "Quarterly review" && n.text[0].size > 60.0), "{:?}", title.nodes.iter().map(|n| &n.id).collect::<Vec<_>>());
        assert_eq!(kpis.provenance.len(), 1);
        assert_eq!((kpis.provenance[0].id.as_str(), kpis.provenance[0].value.as_str(), kpis.provenance[0].example), ("lead_time", "4.2 d", true));
        assert!(kpis.nodes.iter().any(|n| n.tag == "div" && n.text.iter().any(|t| t.text == "EXAMPLE")), "example badge");
        assert!(!title.nodes.iter().any(|n| n.text.iter().any(|t| t.text == "EXAMPLE")), "no badge without data");
        assert!(kpis.nodes.iter().any(|n| matches!(n.kind, spinagram_slides::ir::NodeKind::Cell { row: 1, col: 1 })), "table cells");
        assert!(kpis.css.unsupported.is_empty(), "{:?}", kpis.css.unsupported);
    }

    #[test]
    fn a_missing_fact_fails_that_slide_only_and_names_it() {
        let files = deck(&[("slides/kpis.tsx", r#"import { Frame, fact } from "@spinagram/slides";
export default () => <Frame>{fact("lead_tme")}</Frame>;"#)]);
        let (_, ir) = render_deck(&input(&files)).unwrap();
        assert_eq!(ir.slides.len(), 1, "the other slide still renders");
        let f = ir.findings.iter().find(|f| f.rule == "data-missing").expect("finding");
        assert_eq!(f.slide, "kpis");
        assert!(f.message.contains("lead_tme"), "{}", f.message);
    }

    #[test]
    fn qa_findings_ride_along_with_the_ir() {
        let files = deck(&[("slides/title.tsx", r##"import { Frame } from "@spinagram/slides";
export default () => <Frame>
  <div style={{ position: "absolute", left: 100, top: 100, fontSize: 40 }}>First line of text</div>
  <div style={{ position: "absolute", left: 140, top: 110, fontSize: 40 }}>Second line of text</div>
  <div style={{ position: "absolute", left: 1800, top: 900, width: 300, height: 60, backgroundColor: "#333" }} />
  <div style={{ width: 100, height: 100, background: "linear-gradient(red, blue)" }} />
</Frame>;"##)]);
        let (_, ir) = render_deck(&input(&files)).unwrap();
        let rules: Vec<_> = ir.findings.iter().map(|f| (f.rule.as_str(), f.slide.as_str())).collect();
        for want in ["text-overlap", "outside", "unsupported-css"] {
            assert!(rules.contains(&(want, "title")), "{want} missing in {rules:?}");
        }
        assert!(!ir.findings.iter().any(|f| f.slide == "kpis" && f.severity == Severity::Error), "{:?}", ir.findings);
    }

    const CHART_SLIDE: &str = r#"import { Frame, Title, Chart } from "@spinagram/slides";
export default () => <Frame><Title>Deploys</Title>
  <Chart width={1500} height={560} spec={{ type: "column", categories: ["Q1", "Q2", "Q3", "Q4"],
    series: [{ name: "Deploys", values: [200, 240, 280, 420] }], reference: { value: 288, label: "avg 288" }, highlight: 3 }} /></Frame>;"#;

    #[test]
    fn a_chart_gets_a_layout_in_the_ir_and_is_drawn_in_the_svg() {
        let files = deck(&[("slides/kpis.tsx", CHART_SLIDE)]);
        let (_, ir) = render_deck(&input(&files)).unwrap();
        assert!(ir.findings.is_empty(), "{:?}", ir.findings);
        let kpis = &ir.slides[1];
        let chart = kpis.nodes.iter().find(|n| n.kind == spinagram_slides::ir::NodeKind::Chart).expect("chart node");
        assert!((chart.rect.w - 1500.0).abs() < 0.01 && (chart.rect.h - 560.0).abs() < 0.01);
        let layout: spinagram_slides::chart::ChartLayout = serde_json::from_value(chart.data.as_ref().unwrap()["layout"].clone()).unwrap();
        assert_eq!(layout.series[0].bars.len(), 4);
        assert!(layout.series[0].bars[3].highlighted && layout.plot.x > chart.rect.x && layout.plot.bottom() < chart.rect.bottom());
        let svg = spinagram_slides::svg::render_svg(kpis);
        assert!(svg.contains("<title>Deploys · Q4: 420</title>"), "tooltips name series, category and value");
        assert!(svg.contains(">avg 288<") && svg.contains(">420<") && svg.contains("stroke-dasharray"), "{svg}");
    }

    #[test]
    fn a_bad_chart_spec_is_a_finding_naming_the_element() {
        let bad = CHART_SLIDE.replace("values: [200, 240, 280, 420]", "values: [200, 240]");
        let files = deck(&[("slides/kpis.tsx", &bad)]);
        let (_, ir) = render_deck(&input(&files)).unwrap();
        let f = ir.findings.iter().find(|f| f.rule == "chart-error").expect("finding");
        assert!(f.message.contains("2 values for 4 categories") && f.element.is_some(), "{f:?}");
    }

    #[test]
    fn overflow_hidden_clipping_text_is_found_end_to_end() {
        let files = deck(&[("slides/title.tsx", r#"import { Frame } from "@spinagram/slides";
export default () => <Frame><div style={{ width: 200, height: 40, overflow: "hidden" }}><div style={{ width: 600, fontSize: 30, whiteSpace: "nowrap" }}>This sentence is much longer than its box</div></div></Frame>;"#)]);
        let (_, ir) = render_deck(&input(&files)).unwrap();
        assert!(ir.findings.iter().any(|f| f.rule == "clipped" && f.slide == "title"), "{:?}", ir.findings);
    }

    #[test]
    fn placeholders_in_text_resolve_from_facts_with_provenance_and_missing_ids_fail() {
        let src = r#"import { Frame, Text, tpl } from "@spinagram/slides";
export default () => <Frame><Text>{tpl("Lead time is {{lead_time}} and again {{ lead_time }}.")}</Text></Frame>;"#;
        let files = deck(&[("slides/kpis.tsx", src)]);
        let (_, ir) = render_deck(&input(&files)).unwrap();
        let kpis = &ir.slides[1];
        assert!(kpis.nodes.iter().any(|n| n.text.iter().any(|t| t.text.contains("Lead time is 4.2 d and again 4.2 d."))), "{:?}", ir.findings);
        assert_eq!(kpis.provenance.len(), 2, "one record per use");
        let bad = deck(&[("slides/kpis.tsx", &src.replace("{{lead_time}}", "{{nope}}"))]);
        let (_, ir) = render_deck(&input(&bad)).unwrap();
        assert!(ir.findings.iter().any(|f| f.rule == "data-missing" && f.message.contains("nope")));
    }

    #[test]
    fn layered_author_css_beats_the_library_base_layer() {
        // Tailwind v4 emits spacing utilities inside `@layer utilities`; the library reset must not outrank them (V-10)
        let css = "@layer theme { :root { --spacing: 4px; } } @layer utilities { .p-10 { padding: calc(var(--spacing) * 10); } }";
        let files = deck(&[
            ("u.css", css),
            ("slides/title.tsx", r#"import "../u.css";
import { Frame } from "@spinagram/slides";
export default () => <Frame><div className="p-10" id="pad" style={{ width: 400 }}><div id="in" style={{ height: 20 }}>x</div></div></Frame>;"#),
        ]);
        let (_, ir) = render_deck(&input(&files)).unwrap();
        let title = &ir.slides[0];
        let (outer, inner) = (title.node("pad").unwrap().rect, title.node("in").unwrap().rect);
        assert!((inner.x - outer.x - 40.0).abs() < 0.5 && (inner.y - outer.y - 40.0).abs() < 0.5, "padding was {} / {}", inner.x - outer.x, inner.y - outer.y);
    }

    #[test]
    fn compile_errors_stop_the_render_with_file_and_line() {
        let files = deck(&[("slides/title.tsx", "export default () => <div>;")]);
        let e = render_deck(&input(&files)).map(|_| ()).unwrap_err();
        assert!(e.to_string().contains("slides/title.tsx:1:"), "{e}");
    }

    #[test]
    fn unsettled_timers_and_duplicate_ids_are_reported() {
        let files = deck(&[("slides/title.tsx", r#"import { useEffect } from "react";
export default () => { useEffect(() => { const i = setInterval(() => {}, 100); return () => clearInterval(i); }, []); return <div />; };"#)]);
        let (_, ir) = render_deck(&input(&files)).unwrap();
        assert!(ir.findings.iter().any(|f| f.rule == "slide-not-settled" && f.slide == "title"), "{:?}", ir.findings);
        let dup = deck(&[("deck.tsx", r#"import { defineDeck } from "@spinagram/slides";
import A from "./slides/title";
export default defineDeck({ slides: [{ id: "x", component: A }, { id: "x", component: A }] });"#)]);
        assert!(matches!(render_deck(&input(&dup)).map(|_| ()).unwrap_err(), DeckError::DuplicateSlide(id) if id == "x"));
    }
}
