//! Which CSS declarations apply to a rendered element (design §4.5, TW2).
//!
//! The engine reports the declarations it ignored for the whole style sheet; most are rules for elements no slide renders
//! (Tailwind's Preflight styles `button`, `input`, `::placeholder`, ...). A small selector matcher over the element tree
//! attributes each ignored declaration to the elements it really styles; non-visual properties are no-ops.

use std::fmt::Write as _;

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
///
/// A small tokenizer, not the CSS library's typed parser: it keeps every value exactly as written (`var()` chains, nested rules) and
/// keeps the slides wasm small (printing every typed property value costs about 60 KB gzipped).
#[must_use]
pub fn rules(sheets: &[String]) -> Vec<SheetRule> {
    let mut out = Vec::new();
    for css in sheets {
        parse_items(&strip_comments(css), &Ctx { parent: None, layer: None, plain: true }, &mut out);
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

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let b = css.as_bytes();
    let (mut i, mut quote) = (0, 0u8);
    while i < b.len() {
        let c = b[i];
        if quote != 0 {
            out.push(c as char);
            if c == b'\\' && i + 1 < b.len() {
                out.push(b[i + 1] as char);
                i += 1;
            } else if c == quote {
                quote = 0;
            }
        } else if c == b'"' || c == b'\'' {
            quote = c;
            out.push(c as char);
        } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                i += 1;
            }
            i += 1;
        } else {
            out.push(c as char);
        }
        i += 1;
    }
    out
}

/// Index of the first top-level `;`, `{` or `}` in `s` (outside strings, escapes and parentheses), or the length.
fn head_end(s: &str) -> usize {
    let b = s.as_bytes();
    let (mut i, mut depth, mut quote) = (0, 0i32, 0u8);
    while i < b.len() {
        let c = b[i];
        if quote != 0 {
            if c == b'\\' {
                i += 1;
            } else if c == quote {
                quote = 0;
            }
        } else {
            match c {
                b'\\' => i += 1,
                b'"' | b'\'' => quote = c,
                b'(' | b'[' => depth += 1,
                b')' | b']' => depth -= 1,
                b';' | b'{' | b'}' if depth <= 0 => return i,
                _ => {}
            }
        }
        i += 1;
    }
    b.len()
}

/// Index just past the `}` that closes the block whose `{` is at `open`.
fn block_end(s: &str, open: usize) -> usize {
    let b = s.as_bytes();
    let (mut i, mut depth, mut quote) = (open, 0i32, 0u8);
    while i < b.len() {
        let c = b[i];
        if quote != 0 {
            if c == b'\\' {
                i += 1;
            } else if c == quote {
                quote = 0;
            }
        } else {
            match c {
                b'\\' => i += 1,
                b'"' | b'\'' => quote = c,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return i + 1;
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    b.len()
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One block's items: declarations (kept for `cx.parent`), style rules and at-rules.
fn parse_items(s: &str, cx: &Ctx<'_>, out: &mut Vec<SheetRule>) {
    let mut decls: Decls = Vec::new();
    let mut raw: Decls = Vec::new();
    let mut rest = s;
    while !rest.trim().is_empty() {
        let end = head_end(rest);
        let head = rest[..end].trim();
        match rest.as_bytes().get(end) {
            Some(b'{') => {
                let close = block_end(rest, end);
                let inner = &rest[end + 1..close.saturating_sub(1).max(end + 1)];
                block(head, inner, cx, out);
                rest = &rest[close.min(rest.len())..];
            }
            Some(b'}') => rest = &rest[end + 1..],
            _ => {
                if !head.starts_with('@') {
                    if let Some((name, value)) = head.split_once(':') {
                        let value = value.trim().trim_end_matches("!important").trim();
                        let name = name.trim();
                        let name = if name.starts_with("--") { name.to_string() } else { name.to_ascii_lowercase() };
                        decls.push((name.clone(), squash(value)));
                        raw.push((name, value.to_string()));
                    }
                }
                rest = &rest[(end + 1).min(rest.len())..];
            }
        }
    }
    if let (Some(parent), false) = (cx.parent, decls.is_empty()) {
        out.push(SheetRule { selectors: parent.to_vec(), decls, raw, layer: cx.layer.map(str::to_string), plain: cx.plain });
    }
}

fn block(head: &str, inner: &str, cx: &Ctx<'_>, out: &mut Vec<SheetRule>) {
    if let Some(at) = head.strip_prefix('@') {
        let (name, arg) = at.split_once(char::is_whitespace).map_or((at, ""), |(n, a)| (n, a.trim()));
        match name.to_ascii_lowercase().as_str() {
            "layer" => {
                let layer = (!arg.is_empty()).then_some(arg);
                parse_items(inner, &Ctx { layer: layer.or(cx.layer), ..*cx }, out);
            }
            "media" | "supports" | "container" => parse_items(inner, &Ctx { plain: false, ..*cx }, out),
            _ => {} // @keyframes, @font-face, @property, @page: no element styling
        }
        return;
    }
    let selectors = split_top(head, ',').into_iter().map(collapse).filter(|x| !x.is_empty()).collect::<Vec<_>>();
    if selectors.is_empty() {
        return;
    }
    parse_items(inner, &Ctx { parent: Some(&selectors), layer: cx.layer, plain: cx.plain }, out);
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

fn width_nonzero(v: &str) -> bool {
    let v = v.split_whitespace().next().unwrap_or("");
    if v.starts_with("var(") || matches!(v, "thin" | "medium" | "thick") {
        return true;
    }
    v.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%').parse::<f32>().is_ok_and(|n| n > 0.0)
}

/// Which sides `[top, right, bottom, left]` of an element carry a border (non-zero width) after the cascade, source order.
fn border_sides(rules: &[SheetRule], matched: &[Vec<usize>], el: usize) -> [bool; 4] {
    let mut sides = [false; 4];
    for (ri, rule) in rules.iter().enumerate().filter(|(i, r)| r.plain && matched[*i].contains(&el)) {
        let _ = ri;
        for (p, v) in &rule.raw {
            let nz = width_nonzero(v);
            match p.as_str() {
                "border" => sides = [nz; 4],
                "border-width" => {
                    let t: Vec<bool> = v.split_whitespace().map(width_nonzero).collect();
                    sides = match t.as_slice() {
                        [all] => [*all; 4],
                        [vert, horiz] => [*vert, *horiz, *vert, *horiz],
                        [top, horiz, bottom] => [*top, *horiz, *bottom, *horiz],
                        [top, right, bottom, left] => [*top, *right, *bottom, *left],
                        _ => sides,
                    };
                }
                "border-top" | "border-top-width" => sides[0] = nz,
                "border-right" | "border-right-width" => sides[1] = nz,
                "border-bottom" | "border-bottom-width" => sides[2] = nz,
                "border-left" | "border-left-width" => sides[3] = nz,
                _ => {}
            }
        }
    }
    sides
}

fn attr_selector(id: &str) -> String {
    format!("[id=\"{}\"]", id.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Row rules and collapsed borders for the layout engine, which draws borders on cells but not on `tr`, and only in
/// `separate` tables (see [`separate_tables_css`]).
///
/// - A `tr` border is the border of each of its cells (`border-b border-slate-200` on a row, shadcn `TableRow`): for every
///   unconditional rule with border declarations that selects a `tr`, each cell gets the declarations as `[id=...]` rules in the
///   rule's `@layer`, except the properties the cell declares itself (a cell's own border wins).
/// - In a collapsed table two adjacent cells share one border: where a cell's top or left border meets a border on the cell above
///   or to the left, its own is dropped so the line is drawn once, not twice.
#[must_use]
pub fn row_border_css(rules: &[SheetRule], elements: &[ElementInfo]) -> Option<String> {
    let mut out = separate_tables_css(rules, elements);
    let idx: std::collections::HashMap<&str, usize> = elements.iter().enumerate().map(|(i, e)| (e.id.as_str(), i)).collect();
    // which elements each border-bearing rule selects (rules without border declarations are irrelevant here)
    let matched: Vec<Vec<usize>> = rules
        .iter()
        .map(|r| {
            if !r.plain || !r.decls.iter().any(|(p, _)| is_border_line(p)) {
                return Vec::new();
            }
            let mut m: Vec<usize> = Vec::new();
            for sel in r.selectors.iter().filter(|s| !s.contains('&')) {
                m.extend(matching_elements(sel, elements).iter().filter_map(|id| idx.get(id.as_str()).copied()));
            }
            m
        })
        .collect();
    let cells_of = |tr: usize| -> Vec<usize> { elements.iter().enumerate().filter(|(_, e)| e.parent == Some(tr) && (e.tag == "td" || e.tag == "th")).map(|(i, _)| i).collect() };
    let mut hand_down = String::new();
    for (ri, rule) in rules.iter().enumerate().filter(|(_, r)| r.plain) {
        let borders: Vec<&(String, String)> = rule.raw.iter().filter(|(p, _)| is_border_line(p)).collect();
        for &tr in matched[ri].iter().filter(|&&e| elements[e].tag == "tr") {
            for cell in cells_of(tr) {
                // properties the cell sets itself win over the row's
                let own: Vec<&str> = rules.iter().enumerate().filter(|(i, _)| matched[*i].contains(&cell)).flat_map(|(_, r)| r.decls.iter().map(|(p, _)| p.as_str())).collect();
                let body: String = borders.iter().filter(|(p, _)| !own.contains(&p.as_str())).fold(String::new(), |mut a, (p, v)| {
                    let _ = write!(a, "{p}:{v};");
                    a
                });
                if body.is_empty() {
                    continue;
                }
                let css = format!("{}{{{body}}}", attr_selector(&elements[cell].id));
                match &rule.layer {
                    Some(layer) => {
                        let _ = write!(hand_down, "@layer {layer}{{{css}}}");
                    }
                    None => hand_down.push_str(&css),
                }
            }
        }
    }
    out.push_str(&hand_down);
    out.push_str(&collapse_duplicates(rules, elements, &matched, &cells_of));
    (!out.is_empty()).then_some(out)
}

/// `[id=cell]{border-top-width:0}` / `{border-left-width:0}` for cells whose top or left border sits on a neighbour's bottom or
/// right border in a collapsed table.
fn collapse_duplicates(rules: &[SheetRule], elements: &[ElementInfo], matched: &[Vec<usize>], cells_of: &dyn Fn(usize) -> Vec<usize>) -> String {
    let mut out = String::new();
    let collapsed: Vec<usize> = elements
        .iter()
        .enumerate()
        .filter(|(i, e)| e.tag == "table" && rules.iter().any(|r| r.plain && r.decls.iter().any(|(p, v)| p == "border-collapse" && v == "collapse") && r.selectors.iter().any(|s| !s.contains('&') && matching_elements(s, elements).contains(&elements[*i].id))))
        .map(|(i, _)| i)
        .collect();
    let under = |mut e: usize, table: usize| -> bool {
        while let Some(p) = elements[e].parent {
            if p == table {
                return true;
            }
            e = p;
        }
        false
    };
    for table in collapsed {
        let rows: Vec<usize> = elements.iter().enumerate().filter(|(i, e)| e.tag == "tr" && under(*i, table)).map(|(i, _)| i).collect();
        let sides_of = |tr: usize, cell: usize| -> [bool; 4] {
            let (c, r) = (border_sides(rules, matched, cell), border_sides(rules, matched, tr));
            [c[0] || r[0], c[1], c[2] || r[2], c[3]]
        };
        let grid: Vec<Vec<(usize, [bool; 4])>> = rows.iter().map(|&tr| cells_of(tr).into_iter().map(|c| (c, sides_of(tr, c))).collect()).collect();
        for (r, row) in grid.iter().enumerate() {
            for (c, (cell, sides)) in row.iter().enumerate() {
                let id = attr_selector(&elements[*cell].id);
                if r > 0 && sides[0] && grid[r - 1].get(c).is_some_and(|(_, up)| up[2]) {
                    let _ = write!(out, "{id}{{border-top-width:0}}");
                }
                if c > 0 && sides[3] && row[c - 1].1[1] {
                    let _ = write!(out, "{id}{{border-left-width:0}}");
                }
            }
        }
    }
    out
}

/// Resolves `var(--x, fallback)` against the custom properties any rule declares (last declaration wins, four levels deep).
fn resolve_vars(rules: &[SheetRule], value: &str, depth: usize) -> String {
    let Some(start) = value.find("var(") else { return value.to_string() };
    let rest = &value[start + 4..];
    let mut level = 1;
    let mut end = rest.len();
    for (i, c) in rest.char_indices() {
        match c {
            '(' => level += 1,
            ')' => {
                level -= 1;
                if level == 0 {
                    end = i;
                    break;
                }
            }
            _ => {}
        }
    }
    let inner = &rest[..end];
    let (name, fallback) = inner.split_once(',').map_or((inner.trim(), ""), |(n, f)| (n.trim(), f.trim()));
    let found = if depth < 4 { rules.iter().rev().flat_map(|r| r.raw.iter().rev()).find(|(p, _)| p == name).map(|(_, v)| resolve_vars(rules, v, depth + 1)) } else { None };
    let sub = found.unwrap_or_else(|| resolve_vars(rules, fallback, depth + 1));
    format!("{}{}{}", &value[..start], sub, resolve_vars(rules, &rest[(end + 1).min(rest.len())..], depth + 1))
}

const GENERIC_FAMILIES: &[&str] = &["serif", "sans-serif", "monospace", "cursive", "fantasy", "system-ui", "ui-serif", "ui-sans-serif", "ui-monospace", "ui-rounded", "emoji", "math", "fangsong", "inherit", "initial", "unset"];

fn first_family(list: &str) -> Option<String> {
    let first = split_top(list, ',').into_iter().map(|f| f.trim().trim_matches(['"', '\'']).trim().to_string()).find(|f| !f.is_empty())?;
    (!GENERIC_FAMILIES.contains(&first.to_ascii_lowercase().as_str())).then_some(first)
}

/// `(family, element id)` for the first-choice font of every rendered element, from `font-family` rules and inline styles (`var()`
/// resolved): what the author asked for, which the engine may have replaced by a fallback.
#[must_use]
pub fn requested_families(rules: &[SheetRule], elements: &[ElementInfo]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut push = |fam: Option<String>, id: &str| {
        if let Some(f) = fam {
            if !out.iter().any(|(x, _)| x.eq_ignore_ascii_case(&f)) {
                out.push((f, id.to_string()));
            }
        }
    };
    for rule in rules.iter().filter(|r| r.plain) {
        let Some((_, v)) = rule.raw.iter().rev().find(|(p, _)| p == "font-family") else { continue };
        let fam = first_family(&resolve_vars(rules, v, 0));
        for sel in rule.selectors.iter().filter(|s| !s.contains('&')) {
            for id in matching_elements(sel, elements) {
                push(fam.clone(), &id);
            }
        }
    }
    for e in elements {
        if let Some(style) = e.attrs.get("style") {
            if let Some(i) = style.find("font-family:") {
                let v = style[i + 12..].split(';').next().unwrap_or("");
                push(first_family(&resolve_vars(rules, v, 0)), &e.id);
            }
        }
    }
    out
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


#[cfg(test)]
mod rules_tests {
    use super::*;

    #[test]
    fn rules_keep_values_nesting_layers_and_conditions() {
        let css = "/* c */ @layer base { *, ::after { border: 0 solid; } }
@layer utilities { .bg-linear-to-r { --p: to right; @supports (a: b) { --p: to right in oklab; } background-image: linear-gradient(var(--s, )); }
  @media (width >= 40rem) { .sm\\:p-8 { padding: 2rem; } } }
.x { color: red !important; &:hover { color: blue; } } @keyframes k { from { top: 0 } } @import \"a.css\";";
        let r = rules(&[css.to_string()]);
        let find = |sel: &str, prop: &str| r.iter().find(|x| x.selectors.iter().any(|s| s == sel) && x.decls.iter().any(|(p, _)| p == prop));
        let base = find("*", "border").expect("preflight rule");
        assert_eq!(base.layer.as_deref(), Some("base"));
        assert!(base.plain);
        let g = find(".bg-linear-to-r", "background-image").expect("declaration after a nested block");
        assert_eq!(g.raw.iter().find(|(p, _)| p == "background-image").unwrap().1, "linear-gradient(var(--s, ))");
        let sm = find(".sm\\:p-8", "padding").expect("media rule");
        assert!(!sm.plain);
        assert_eq!(find(".x", "color").unwrap().raw[0].1, "red");
        assert!(find("&:hover", "color").is_some());
        assert!(r.iter().all(|x| !x.selectors.iter().any(|s| s.contains("from"))));
    }
}
