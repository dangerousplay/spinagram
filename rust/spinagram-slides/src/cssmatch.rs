//! Which CSS declarations apply to a rendered element (design §4.5, TW2).
//!
//! The engine reports the declarations it ignored for the whole style sheet; most are rules for elements no slide renders
//! (Tailwind's Preflight styles `button`, `input`, `::placeholder`, ...). A small selector matcher over the element tree
//! attributes each ignored declaration to the elements it really styles; non-visual properties are no-ops.

use std::fmt::Write as _;

use lightningcss::printer::PrinterOptions;
use lightningcss::rules::CssRule;
use lightningcss::stylesheet::{ParserOptions, StyleSheet};
use lightningcss::traits::ToCss;

use crate::html::ElementInfo;

/// A style rule flattened out of `@layer`, `@media` and `@supports` blocks.
#[derive(Debug, Clone)]
pub struct SheetRule {
    /// Selectors as written.
    pub selectors: Vec<String>,
    /// `(property, value)` pairs, value whitespace-free.
    pub decls: Vec<(String, String)>,
    /// `(property, value)` pairs with the value as written.
    pub raw: Vec<(String, String)>,
    /// The `@layer` the rule sits in, as written (`utilities`), if any.
    pub layer: Option<String>,
    /// Whether the rule applies unconditionally (not inside `@media` / `@supports`).
    pub plain: bool,
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase()
}

/// Every style rule of `sheets`, declarations included.
#[must_use]
pub fn rules(sheets: &[String]) -> Vec<SheetRule> {
    let mut out = Vec::new();
    for css in sheets {
        let options = ParserOptions { error_recovery: true, ..ParserOptions::default() };
        if let Ok(sheet) = StyleSheet::parse(css, options) {
            collect(&sheet.rules.0, &mut out, &Ctx { parent: None, layer: None, plain: true });
        }
    }
    out
}

/// Where a rule list sits: the style rule it is nested in (Tailwind v4 nests), its `@layer`, and whether it is conditional.
#[derive(Clone, Copy)]
struct Ctx<'a> {
    parent: Option<&'a [String]>,
    layer: Option<&'a str>,
    plain: bool,
}

type Decls = Vec<(String, String)>;

fn declarations(block: &lightningcss::declaration::DeclarationBlock<'_>) -> (Decls, Decls) {
    let mut decls = Vec::new();
    let mut raw = Vec::new();
    for p in block.declarations.iter().chain(block.important_declarations.iter()) {
        let Ok(value) = p.value_to_css_string(PrinterOptions::default()) else { continue };
        let name = p.property_id().name().to_string();
        decls.push((name.clone(), squash(&value)));
        raw.push((name, value));
    }
    (decls, raw)
}

fn collect(list: &[CssRule<'_>], out: &mut Vec<SheetRule>, cx: &Ctx<'_>) {
    for rule in list {
        match rule {
            CssRule::Style(s) => {
                let selectors: Vec<String> = s.selectors.0.iter().filter_map(|sel| sel.to_css_string(PrinterOptions::default()).ok()).collect();
                let (decls, raw) = declarations(&s.declarations);
                collect(&s.rules.0, out, &Ctx { parent: Some(&selectors), layer: cx.layer, plain: cx.plain });
                out.push(SheetRule { selectors, decls, raw, layer: cx.layer.map(str::to_string), plain: cx.plain });
            }
            CssRule::Media(m) => collect(&m.rules.0, out, &Ctx { plain: false, ..*cx }),
            CssRule::Supports(m) => collect(&m.rules.0, out, &Ctx { plain: false, ..*cx }),
            CssRule::LayerBlock(l) => {
                let name = l.name.as_ref().and_then(|n| n.to_css_string(PrinterOptions::default()).ok());
                collect(&l.rules.0, out, &Ctx { layer: name.as_deref().or(cx.layer), ..*cx });
            }
            CssRule::NestedDeclarations(n) => {
                if let Some(parent) = cx.parent {
                    let (decls, raw) = declarations(&n.declarations);
                    out.push(SheetRule { selectors: parent.to_vec(), decls, raw, layer: cx.layer.map(str::to_string), plain: cx.plain });
                }
            }
            _ => {}
        }
    }
}

/// Properties that change nothing a slide draws: browser chrome, input styling, scrolling, hit testing, containers.
#[must_use]
pub fn is_noop(property: &str) -> bool {
    const EXACT: &[&str] = &[
        "appearance", "resize", "touch-action", "cursor", "pointer-events", "user-select", "scroll-behavior", "will-change", "caret-color",
        "accent-color", "color-scheme", "forced-color-adjust", "print-color-adjust", "interpolate-size", "field-sizing", "quotes", "tab-size",
        "text-size-adjust", "content-visibility", "outline-offset", "text-decoration-skip-ink", "font-optical-sizing",
    ];
    property.starts_with("-webkit-") && !property.starts_with("-webkit-text-stroke") && !property.starts_with("-webkit-background-clip")
        || property.starts_with("-moz-")
        || property.starts_with("-ms-")
        || property.starts_with("-o-")
        || property.starts_with("container")
        || property.starts_with("scroll-")
        || property.starts_with("overscroll-")
        || EXACT.contains(&property)
}

// ---- selector matching ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Simple {
    Any,
    Tag(String),
    Class(String),
    Id(String),
    Attr { name: String, op: String, value: String },
    Where(Vec<Vec<Part>>),
    Not(Vec<Vec<Part>>),
    /// A state or pseudo-element no static slide element is in.
    Never,
}

#[derive(Debug, Clone, PartialEq)]
struct Part {
    combinator: char,
    simples: Vec<Simple>,
}

fn split_top(s: &str, sep: char) -> Vec<&str> {
    let (mut depth, mut start, mut quote) = (0i32, 0usize, None::<char>);
    let mut out = Vec::new();
    for (i, c) in s.char_indices() {
        match (c, quote) {
            ('"' | '\'', None) => quote = Some(c),
            (q, Some(open)) if q == open => quote = None,
            ('(' | '[', None) => depth += 1,
            (')' | ']', None) => depth -= 1,
            (c2, None) if c2 == sep && depth == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

fn ident_end(s: &str) -> usize {
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '\\' {
            chars.next(); // an escaped character (`md\:flex`, `w-\[400px\]`) belongs to the identifier
        } else if !(c.is_alphanumeric() || matches!(c, '-' | '_')) {
            return i;
        }
    }
    s.len()
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            if let Some(n) = it.next() {
                out.push(n);
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[expect(clippy::too_many_lines, reason = "one scanner over the selector grammar")]
fn parse_selector(sel: &str) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    let mut comb = ' ';
    let s = sel.trim();
    let mut i = 0;
    let mut cur: Vec<Simple> = Vec::new();
    let flush = |cur: &mut Vec<Simple>, comb: char, parts: &mut Vec<Part>| {
        if !cur.is_empty() {
            parts.push(Part { combinator: comb, simples: std::mem::take(cur) });
        }
    };
    while i < s.len() {
        let rest = &s[i..];
        let c = rest.chars().next().unwrap_or(' ');
        match c {
            ' ' | '>' | '+' | '~' => {
                flush(&mut cur, comb, &mut parts);
                comb = ' ';
                let mut j = i;
                while let Some(ch) = s[j..].chars().next() {
                    if ch == ' ' {
                        j += 1;
                    } else if matches!(ch, '>' | '+' | '~') {
                        comb = ch;
                        j += 1;
                    } else {
                        break;
                    }
                }
                i = j;
            }
            '*' => {
                cur.push(Simple::Any);
                i += 1;
            }
            '.' => {
                let n = ident_end(&rest[1..]);
                cur.push(Simple::Class(unescape(&rest[1..=n])));
                i += 1 + n;
            }
            '#' => {
                let n = ident_end(&rest[1..]);
                cur.push(Simple::Id(rest[1..=n].to_string()));
                i += 1 + n;
            }
            '[' => {
                let end = rest.find(']').unwrap_or(rest.len() - 1);
                let body = &rest[1..end];
                let (name, op, value) = ["~=", "|=", "^=", "$=", "*=", "="]
                    .iter()
                    .find_map(|o| body.find(o).map(|p| (body[..p].trim().to_string(), (*o).to_string(), body[p + o.len()..].trim().trim_end_matches(" i").trim_matches(['"', '\'']).to_string())))
                    .unwrap_or_else(|| (body.trim().to_string(), String::new(), String::new()));
                cur.push(Simple::Attr { name, op, value });
                i += end + 1;
            }
            ':' => {
                let pseudo_element = rest.starts_with("::");
                let body = rest.trim_start_matches(':');
                let skip = rest.len() - body.len();
                let n = ident_end(body);
                let name = &body[..n];
                let mut consumed = skip + n;
                let mut args = "";
                if body[n..].starts_with('(') {
                    let mut depth = 0;
                    let mut end = n;
                    for (k, ch) in body[n..].char_indices() {
                        match ch {
                            '(' => depth += 1,
                            ')' => {
                                depth -= 1;
                                if depth == 0 {
                                    end = n + k;
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                    args = &body[n + 1..end];
                    consumed = skip + end + 1;
                }
                let list = |a: &str| split_top(a, ',').into_iter().map(parse_selector).collect::<Vec<_>>();
                cur.push(if pseudo_element {
                    Simple::Never
                } else {
                    match name {
                        "where" | "is" | "matches" | "-webkit-any" | "-moz-any" => Simple::Where(list(args)),
                        "not" => Simple::Not(list(args)),
                        _ => Simple::Never,
                    }
                });
                i += consumed;
            }
            _ => {
                let n = ident_end(rest).max(1);
                cur.push(Simple::Tag(rest[..n].to_ascii_lowercase()));
                i += n;
            }
        }
    }
    flush(&mut cur, comb, &mut parts);
    parts
}

fn attr_matches(el: &ElementInfo, name: &str, op: &str, value: &str) -> bool {
    let name = if name == "class" { "className" } else { name };
    let Some(have) = el.attrs.get(name).cloned().or_else(|| (name == "className").then(|| el.classes.join(" "))) else { return false };
    match op {
        "" => true,
        "=" => have == value,
        "~=" => have.split_whitespace().any(|t| t == value),
        "|=" => have == value || have.starts_with(&format!("{value}-")),
        "^=" => have.starts_with(value),
        "$=" => have.ends_with(value),
        "*=" => have.contains(value),
        _ => false,
    }
}

fn simple_matches(el: &ElementInfo, all: &[ElementInfo], s: &Simple) -> bool {
    match s {
        Simple::Any => true,
        Simple::Tag(t) => el.tag == *t,
        Simple::Class(c) => el.classes.iter().any(|x| x == c),
        Simple::Id(i) => el.attrs.get("id").is_some_and(|x| x == i) || el.id == *i,
        Simple::Attr { name, op, value } => attr_matches(el, name, op, value),
        Simple::Where(list) => list.iter().any(|p| matches_parts(el, all, p)),
        Simple::Not(list) => !list.iter().any(|p| matches_parts(el, all, p)),
        Simple::Never => false,
    }
}

fn matches_parts(el: &ElementInfo, all: &[ElementInfo], parts: &[Part]) -> bool {
    let Some((last, before)) = parts.split_last() else { return false };
    if !last.simples.iter().all(|s| simple_matches(el, all, s)) {
        return false;
    }
    let Some(prev) = before.last() else { return true };
    let parent = el.parent.and_then(|p| all.get(p));
    match last.combinator {
        '>' => parent.is_some_and(|p| matches_parts(p, all, before)),
        ' ' => {
            let mut cur = parent;
            while let Some(p) = cur {
                if matches_parts(p, all, before) {
                    return true;
                }
                cur = p.parent.and_then(|q| all.get(q));
            }
            false
        }
        '+' | '~' => {
            let me = all.iter().position(|x| std::ptr::eq(x, el)).unwrap_or(0);
            let sibs = all.iter().take(me).enumerate().filter(|(_, x)| x.parent == el.parent);
            let _ = prev;
            if last.combinator == '+' {
                sibs.into_iter().next_back().is_some_and(|(_, x)| matches_parts(x, all, before))
            } else {
                sibs.into_iter().any(|(_, x)| matches_parts(x, all, before))
            }
        }
        _ => false,
    }
}

/// Ids of the elements `selector` matches (pseudo-elements and states match nothing).
#[must_use]
pub fn matching_elements(selector: &str, elements: &[ElementInfo]) -> Vec<String> {
    let parts = parse_selector(selector);
    elements.iter().filter(|e| matches_parts(e, elements, &parts)).map(|e| e.id.clone()).collect()
}

/// Class names written in a selector (`.blur-sm`, `.md\:flex:hover` give `blur-sm`, `md:flex`).
fn selector_classes(sel: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(off) = sel[i..].find('.') {
        let start = i + off + 1;
        let end = start + ident_end(&sel[start..]);
        if end > start {
            out.push(unescape(&sel[start..end]));
        }
        i = end.max(start);
    }
    out
}

/// Whether `property` is a border colour, style or width (any side), not a radius, spacing or image.
fn is_border_line(property: &str) -> bool {
    property.starts_with("border") && !["radius", "spacing", "collapse", "image"].iter().any(|x| property.contains(x))
        && !property.contains("block") && !property.contains("inline")
}

/// The layout engine paints cell borders only in `border-collapse: separate` tables. For each rule that collapses a table the
/// slide renders (Tailwind's Preflight does, for every `table`), this returns a rule that makes those tables `separate` with
/// no spacing: for the bottom rules and row lines slides use, the result is the same size and drawn.
fn separate_tables_css(rules: &[SheetRule], elements: &[ElementInfo]) -> String {
    let mut out = String::new();
    for rule in rules.iter().filter(|r| r.plain && r.decls.iter().any(|(p, v)| p == "border-collapse" && v == "collapse")) {
        for sel in rule.selectors.iter().filter(|s| !s.contains('&')) {
            if matching_elements(sel, elements).iter().any(|id| elements.iter().any(|e| &e.id == id && e.tag == "table")) {
                let _ = write!(out, ":where({sel}){{border-collapse:separate;border-spacing:0}}");
            }
        }
    }
    out
}

/// Row rules for the layout engine, which draws borders on cells but not on `tr`: in a collapsed table a `tr` border is the
/// border of each of its cells (`border-b border-slate-200` on a row, shadcn `TableRow`). For every unconditional rule with
/// border declarations that selects a `tr`, this returns `@layer x { :where(sel) > td, :where(sel) > th { ... } }` so the cells
/// carry the same border. `:where` keeps specificity at the tag, so a cell's own border classes still win.
#[must_use]
pub fn row_border_css(rules: &[SheetRule], elements: &[ElementInfo]) -> Option<String> {
    let mut out = separate_tables_css(rules, elements);
    for rule in rules.iter().filter(|r| r.plain) {
        let borders: Vec<&(String, String)> = rule.raw.iter().filter(|(p, _)| is_border_line(p)).collect();
        if borders.is_empty() {
            continue;
        }
        for sel in rule.selectors.iter().filter(|s| !s.contains('&')) {
            let hits_row = matching_elements(sel, elements).iter().any(|id| elements.iter().any(|e| &e.id == id && e.tag == "tr"));
            if !hits_row {
                continue;
            }
            let mut body = String::new();
            for (p, v) in &borders {
                let _ = write!(body, "{p}:{v};");
            }
            let rule_css = format!(":where({sel}) > td,:where({sel}) > th{{{body}}}");
            match &rule.layer {
                Some(layer) => {
                    let _ = write!(out, "@layer {layer}{{{rule_css}}}");
                }
                None => out.push_str(&rule_css),
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Visual properties the layout engine drops without reporting, so the lint reads them from the style rules.
const SILENT: &[&str] = &["backdrop-filter"];

/// `(property, element id, class)` for every [`SILENT`] declaration (other than `none`) that applies to a rendered element.
#[must_use]
pub fn silent_declarations(rules: &[SheetRule], elements: &[ElementInfo]) -> Vec<(String, String, Option<String>)> {
    let mut out: Vec<(String, String, Option<String>)> = Vec::new();
    for rule in rules {
        for (property, _) in rule.decls.iter().filter(|(p, v)| SILENT.contains(&p.as_str()) && v != "none") {
            for sel in &rule.selectors {
                let classes = selector_classes(sel);
                for id in matching_elements(sel, elements) {
                    let carried: Vec<String> = elements.iter().find(|e| e.id == id).map_or_else(Vec::new, |e| classes.iter().filter(|c| e.classes.contains(c)).cloned().collect());
                    let found: Vec<Option<String>> = if carried.is_empty() { vec![None] } else { carried.into_iter().map(Some).collect() };
                    for class in found {
                        let item = (property.clone(), id.clone(), class);
                        if !out.contains(&item) {
                            out.push(item);
                        }
                    }
                }
            }
        }
    }
    out
}

/// Properties a Tailwind (or hand-written) rule may declare for the same drawn effect as `property`.
fn related(property: &str) -> Vec<&str> {
    match property {
        "transform" => vec!["transform", "rotate", "scale", "translate"],
        "background-image" => vec!["background-image", "background"],
        "filter" => vec!["filter", "-webkit-filter"],
        "backdrop-filter" => vec!["backdrop-filter", "-webkit-backdrop-filter"],
        p => vec![p],
    }
}

/// Elements and the classes whose rules declare `property` for them: `(element id, class)` pairs, one per class (the ones to
/// remove); an empty `value` matches any value. With no rule at all the declaration is looked for in inline styles (class `None`).
#[must_use]
pub fn declaration_sources(rules: &[SheetRule], elements: &[ElementInfo], property: &str, value: &str) -> Vec<(String, Option<String>)> {
    let want = squash(value);
    let props = related(property);
    let pick = || -> Vec<(String, Option<String>)> {
        let mut out: Vec<(String, Option<String>)> = Vec::new();
        for rule in rules.iter().filter(|r| r.decls.iter().any(|(p, v)| props.contains(&p.as_str()) && (v == &want || want.is_empty()))) {
            for sel in &rule.selectors {
                let classes = selector_classes(sel);
                for id in matching_elements(sel, elements) {
                    let carried: Vec<String> = elements.iter().find(|e| e.id == id).map_or_else(Vec::new, |e| classes.iter().filter(|c| e.classes.contains(c)).cloned().collect());
                    if carried.is_empty() && !out.iter().any(|(i, _)| *i == id) {
                        out.push((id.clone(), None));
                    }
                    for c in carried {
                        if !out.contains(&(id.clone(), Some(c.clone()))) {
                            out.push((id.clone(), Some(c)));
                        }
                    }
                }
            }
        }
        out
    };
    let mut out = pick();
    if out.is_empty() {
        out = declaration_targets(rules, elements, property, value).into_iter().map(|id| (id, None)).collect();
    }
    out
}

/// Elements an ignored declaration (`property: value`) styles: through a style rule that holds it, else through an inline style.
#[must_use]
pub fn declaration_targets(rules: &[SheetRule], elements: &[ElementInfo], property: &str, value: &str) -> Vec<String> {
    let want = squash(value);
    let mut out: Vec<String> = Vec::new();
    for rule in rules.iter().filter(|r| r.decls.iter().any(|(p, v)| p == property && (v == &want || want.is_empty()))) {
        for sel in &rule.selectors {
            for id in matching_elements(sel, elements) {
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
    }
    if out.is_empty() {
        let needle = format!("{property}:");
        for e in elements {
            if e.attrs.get("style").is_some_and(|s| s.contains(&needle)) {
                out.push(e.id.clone());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn el(id: &str, tag: &str, classes: &[&str], attrs: &[(&str, &str)], parent: Option<usize>) -> ElementInfo {
        ElementInfo { id: id.into(), tag: tag.into(), classes: classes.iter().map(|s| (*s).into()).collect(), attrs: attrs.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect::<BTreeMap<_, _>>(), parent }
    }

    fn tree() -> Vec<ElementInfo> {
        vec![
            el("root", "div", &["frame"], &[], None),
            el("root/h1", "h1", &["text-4xl", "font-bold"], &[], Some(0)),
            el("root/box", "div", &["p-10"], &[("data-x", "1")], Some(0)),
            el("root/box/p", "p", &[], &[("hidden", "")], Some(2)),
        ]
    }

    #[test]
    fn selectors_match_tags_classes_ids_attributes_and_combinators() {
        let t = tree();
        let m = |s: &str| matching_elements(s, &t);
        assert_eq!(m("h1"), vec!["root/h1"]);
        assert_eq!(m(".p-10"), vec!["root/box"]);
        assert_eq!(m("div.frame > h1.font-bold"), vec!["root/h1"]);
        assert_eq!(m(".frame p"), vec!["root/box/p"]);
        assert_eq!(m("[data-x=\"1\"]"), vec!["root/box"]);
        assert_eq!(m("[hidden]:where(:not([hidden=\"until-found\"]))"), vec!["root/box/p"]);
        assert_eq!(m("h1 + div"), vec!["root/box"]);
        assert_eq!(m("*").len(), 4);
        assert_eq!(m("button, input, select"), Vec::<String>::new());
        assert_eq!(m("::placeholder"), Vec::<String>::new());
        assert_eq!(m("h1:hover"), Vec::<String>::new());
        assert_eq!(m(":is(h1, p)"), vec!["root/h1", "root/box/p"]);
    }

    #[test]
    fn noop_properties_are_the_non_visual_ones() {
        for p in ["-webkit-tap-highlight-color", "-webkit-text-size-adjust", "-moz-tab-size", "appearance", "resize", "touch-action", "container-type", "scroll-behavior", "cursor"] {
            assert!(is_noop(p), "{p}");
        }
        for p in ["background-image", "clip-path", "transform", "-webkit-text-stroke", "filter", "mask-image"] {
            assert!(!is_noop(p), "{p}");
        }
    }

    #[test]
    fn declarations_are_attributed_to_the_elements_their_rule_styles_or_to_inline_styles() {
        let css = vec![".p-10{clip-path:circle(50%)} button{resize:none} @layer utilities{.text-4xl{mask-image:none}}".to_string()];
        let r = rules(&css);
        let t = tree();
        assert_eq!(declaration_targets(&r, &t, "clip-path", "circle(50%)"), vec!["root/box"]);
        assert_eq!(declaration_targets(&r, &t, "resize", "none"), Vec::<String>::new(), "no button on the slide");
        assert_eq!(declaration_targets(&r, &t, "mask-image", "none"), vec!["root/h1"], "layers are flattened");
        let mut inline = tree();
        inline[1].attrs.insert("style".into(), "filter:blur(4px);".into());
        assert_eq!(declaration_targets(&r, &inline, "filter", "blur(4px)"), vec!["root/h1"]);
    }
}

