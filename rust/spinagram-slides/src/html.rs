//! Element tree to HTML (design §4.5, §5.2, §5.3).
//!
//! React has already resolved every component, so the tree holds host elements only. Each element gets an `id`
//! attribute that is **stable**: the explicit `id` prop, otherwise the path of keys from the slide root, never a counter.

use std::collections::{BTreeMap, HashSet};

use serde::Deserialize;
use serde_json::Value;

/// A host element as the reconciler produced it.
#[derive(Debug, Clone, Deserialize)]
pub struct El {
    /// Tag name, e.g. `div`.
    #[serde(rename = "type")]
    pub ty: String,
    /// React `key`.
    #[serde(default)]
    pub key: Option<String>,
    /// Explicit stable id.
    #[serde(default)]
    pub id: Option<String>,
    /// Props other than `children`.
    #[serde(default)]
    pub props: BTreeMap<String, Value>,
    /// Children in order.
    #[serde(default)]
    pub children: Vec<Child>,
}

/// An element or a text node.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Child {
    /// A text node.
    Text(String),
    /// An element.
    El(Box<El>),
}

/// Why a tree cannot become HTML.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum HtmlError {
    /// Two elements resolved to the same id.
    #[error("duplicate element id `{0}`")]
    DuplicateId(String),
}

/// The generated document.
#[derive(Debug, Clone)]
pub struct Html {
    /// The HTML text.
    pub html: String,
    /// Every element id in document order.
    pub ids: Vec<String>,
    /// `data-*` attributes by element id (the engine does not expose attributes; semantics travel here).
    pub data: BTreeMap<String, BTreeMap<String, String>>,
    /// What selectors can see of each element, in document order (index = position in `ids`).
    pub elements: Vec<ElementInfo>,
}

/// An element as CSS selectors see it.
#[derive(Debug, Clone, Default)]
pub struct ElementInfo {
    /// Stable id.
    pub id: String,
    /// Tag name.
    pub tag: String,
    /// Whitespace-separated `class` tokens.
    pub classes: Vec<String>,
    /// Other attributes (strings, numbers, `true` as empty), including `style` as written.
    pub attrs: BTreeMap<String, String>,
    /// Index of the parent in `elements`.
    pub parent: Option<usize>,
}

const VOID: &[&str] = &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"];
const UNITLESS: &[&str] = &[
    "opacity", "flex", "flex-grow", "flex-shrink", "font-weight", "line-height", "z-index", "order", "zoom", "orphans", "widows", "column-count", "aspect-ratio",
];

/// `fontSize` to `font-size`, leaving custom properties (`--x`) alone.
#[must_use]
pub fn kebab(name: &str) -> String {
    if name.starts_with("--") {
        return name.to_string();
    }
    let mut out = String::with_capacity(name.len() + 4);
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('-');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn style_attr(style: &Value) -> String {
    let Some(map) = style.as_object() else { return style.as_str().unwrap_or_default().to_string() };
    let mut out = String::new();
    for (k, v) in map {
        let name = kebab(k);
        let value = match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => {
                let unitless = name.starts_with("--") || UNITLESS.contains(&name.as_str()) || n.as_f64() == Some(0.0);
                if unitless { n.to_string() } else { format!("{n}px") }
            }
            _ => continue,
        };
        out.push_str(&name);
        out.push(':');
        out.push_str(&value);
        out.push(';');
    }
    out
}

struct Writer {
    out: String,
    ids: Vec<String>,
    seen: HashSet<String>,
    data: BTreeMap<String, BTreeMap<String, String>>,
    elements: Vec<ElementInfo>,
}

impl Writer {
    fn element(&mut self, el: &El, parent_path: &str, index_in_tag: usize, parent: Option<usize>) -> Result<(), HtmlError> {
        let segment = el.key.clone().unwrap_or_else(|| format!("{}[{index_in_tag}]", el.ty));
        let path = if parent_path.is_empty() { segment } else { format!("{parent_path}/{segment}") };
        let id = el.id.clone().unwrap_or(path);
        if !self.seen.insert(id.clone()) {
            return Err(HtmlError::DuplicateId(id));
        }
        self.out.push('<');
        self.out.push_str(&el.ty);
        self.out.push_str(" id=\"");
        self.out.push_str(&html_escape::encode_double_quoted_attribute(&id));
        self.out.push('"');
        for (k, v) in &el.props {
            let name = match k.as_str() {
                "className" | "class" => "class".to_string(),
                "htmlFor" => "for".to_string(),
                "style" => "style".to_string(),
                k if k.starts_with("on") || k == "ref" || k == "dangerouslySetInnerHTML" => continue,
                k => k.to_string(),
            };
            let value = if name == "style" {
                style_attr(v)
            } else {
                match v {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    Value::Bool(true) => String::new(),
                    _ => continue,
                }
            };
            if name.starts_with("data-") {
                self.data.entry(id.clone()).or_default().insert(name.clone(), value.clone());
            }
            self.out.push(' ');
            self.out.push_str(&name);
            self.out.push_str("=\"");
            self.out.push_str(&html_escape::encode_double_quoted_attribute(&value));
            self.out.push('"');
        }
        self.out.push('>');
        self.ids.push(id.clone());
        let classes = el.props.get("className").or_else(|| el.props.get("class")).and_then(Value::as_str).map_or_else(Vec::new, |c| c.split_whitespace().map(str::to_string).collect());
        let mut attrs = BTreeMap::new();
        for (k, v) in &el.props {
            let val = match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                Value::Bool(true) => String::new(),
                Value::Object(_) if k == "style" => style_attr(v),
                _ => continue,
            };
            attrs.insert(if k == "htmlFor" { "for".to_string() } else { k.clone() }, val);
        }
        let me = self.elements.len();
        self.elements.push(ElementInfo { id: id.clone(), tag: el.ty.clone(), classes, attrs, parent });
        if VOID.contains(&el.ty.as_str()) {
            return Ok(());
        }
        let mut per_tag: BTreeMap<&str, usize> = BTreeMap::new();
        for child in &el.children {
            match child {
                Child::Text(t) => self.out.push_str(&html_escape::encode_text(t)),
                Child::El(c) => {
                    let n = per_tag.entry(c.ty.as_str()).or_insert(0);
                    let idx = *n;
                    *n += 1;
                    self.element(c, &id, idx, Some(me))?;
                }
            }
        }
        self.out.push_str("</");
        self.out.push_str(&el.ty);
        self.out.push('>');
        Ok(())
    }
}

/// Turns the tree rooted at `root` into a full HTML document for slide `slide_id`.
///
/// The root element's id is `slide_id` (unless it carries its own), and every other id extends it.
///
/// # Errors
/// [`HtmlError::DuplicateId`] when two elements get the same id.
pub fn to_html(slide_id: &str, root: &El) -> Result<Html, HtmlError> {
    let mut root = root.clone();
    if root.id.is_none() && root.key.is_none() {
        root.id = Some(slide_id.to_string());
    }
    let mut w = Writer { out: String::from("<!doctype html><html><head><meta charset=\"utf-8\"></head><body>"), ids: Vec::new(), seen: HashSet::new(), data: BTreeMap::new(), elements: Vec::new() };
    w.element(&root, "", 0, None)?;
    w.out.push_str("</body></html>");
    Ok(Html { html: w.out, ids: w.ids, data: w.data, elements: w.elements })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{LayoutEngine, LayoutInput, TakumiEngine};

    fn tree(json: &str) -> El {
        serde_json::from_str(json).unwrap()
    }

    const SLIDE: &str = r##"{"type":"div","props":{"style":{"display":"flex","width":1920,"height":1080,"padding":40,"opacity":1}},"children":[
        {"type":"h1","props":{"className":"title"},"children":["Revenue & growth"]},
        {"type":"div","key":"card","props":{"style":{"width":300,"height":100,"backgroundColor":"#eee"}},"children":[
            {"type":"span","children":["a"]},{"type":"span","children":["b"]}]}]}"##;

    #[test]
    fn ids_follow_the_key_path_and_tag_index() {
        let h = to_html("intro", &tree(SLIDE)).unwrap();
        assert_eq!(h.ids, vec!["intro", "intro/h1[0]", "intro/card", "intro/card/span[0]", "intro/card/span[1]"]);
    }

    #[test]
    fn ids_are_identical_across_renders() {
        let a = to_html("intro", &tree(SLIDE)).unwrap();
        let b = to_html("intro", &tree(SLIDE)).unwrap();
        assert_eq!(a.html, b.html);
    }

    #[test]
    fn style_objects_class_and_escaping() {
        let h = to_html("s", &tree(SLIDE)).unwrap().html;
        assert!(h.contains("style=\"display:flex;height:1080px;opacity:1;padding:40px;width:1920px;\""), "{h}");
        assert!(h.contains("class=\"title\""));
        assert!(h.contains("Revenue &amp; growth"));
        assert!(h.contains("background-color:#eee;"));
    }

    #[test]
    fn explicit_id_wins_and_duplicates_fail() {
        let t = tree(r#"{"type":"div","children":[{"type":"p","id":"x"},{"type":"p","id":"x"}]}"#);
        assert_eq!(to_html("s", &t).unwrap_err(), HtmlError::DuplicateId("x".into()));
    }

    #[test]
    fn event_handlers_and_refs_are_dropped() {
        let t = tree(r#"{"type":"div","props":{"onClick":"f","ref":"r","data-x":"1"}}"#);
        let h = to_html("s", &t).unwrap().html;
        assert!(!h.contains("onClick") && !h.contains("ref=") && h.contains("data-x=\"1\""));
    }

    #[test]
    fn generated_ids_reach_the_layout_engine() {
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/fonts");
        let fonts = ["NotoSans-Regular.ttf", "NotoSans-Bold.ttf"].map(|f| std::fs::read(format!("{data}/{f}")).unwrap());
        let engine = TakumiEngine::new(fonts).unwrap();
        let h = to_html("intro", &tree(SLIDE)).unwrap();
        let css = vec!["*{margin:0;box-sizing:border-box} html,body{width:1920px;height:1080px} h1{font-family:'Noto Sans';font-size:48px}".to_string()];
        let doc = engine.paint(&LayoutInput { html: &h.html, css: &css, viewport: (1920, 1080) }, 0).unwrap();
        let card = doc.by_id("intro/card").expect("card");
        assert!((card.width - 300.0).abs() < 0.01 && (card.height - 100.0).abs() < 0.01);
        assert!((card.transform[5] - 40.0).abs() < 0.01, "the 40 px padding puts the flex items at y=40, got {}", card.transform[5]);
    }
}
