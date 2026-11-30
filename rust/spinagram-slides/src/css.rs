//! CSS model: what the stylesheets declare that matters beyond layout (design §4.5, animation seam).
//!
//! The engine receives the original CSS text; lightningcss parses the same text so `@keyframes`, `transition` and
//! `animation` are *recorded* even though the MVP does not export them (`animation-not-exported`, design §4.9).

use std::collections::BTreeMap;

use lightningcss::rules::CssRule;
use lightningcss::rules::keyframes::KeyframesName;
use lightningcss::stylesheet::{ParserOptions, StyleSheet};

/// Theme tokens: name (without the leading `--sp-`) to CSS value.
pub type Tokens = BTreeMap<String, String>;

/// What a set of style sheets declares for animation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CssModel {
    /// `@keyframes` names, in order.
    pub keyframes: Vec<String>,
    /// Number of `transition*` declarations.
    pub transitions: usize,
    /// Number of `animation*` declarations.
    pub animations: usize,
    /// `@import` URLs still in the sheets: nothing resolved them, so the browser and the engine would load nothing.
    pub imports: Vec<String>,
    /// Parse errors, one message each (the rest of the sheet is still read).
    pub errors: Vec<String>,
}

impl CssModel {
    /// Parses `sheets` and records the animation related rules.
    #[must_use]
    pub fn parse(sheets: &[String]) -> Self {
        let mut model = Self::default();
        for css in sheets {
            let options = ParserOptions { error_recovery: true, ..ParserOptions::default() };
            match StyleSheet::parse(css, options) {
                Ok(sheet) => model.visit(&sheet.rules.0),
                Err(e) => model.errors.push(e.to_string()),
            }
        }
        model
    }

    fn visit(&mut self, rules: &[CssRule<'_>]) {
        for rule in rules {
            match rule {
                CssRule::Keyframes(k) => {
                    let name = match &k.name {
                        KeyframesName::Ident(i) => i.0.to_string(),
                        KeyframesName::Custom(c) => c.to_string(),
                    };
                    self.keyframes.push(name);
                }
                CssRule::Style(s) => {
                    for p in s.declarations.declarations.iter().chain(s.declarations.important_declarations.iter()) {
                        let name = p.property_id().name().to_string();
                        if name.starts_with("transition") {
                            self.transitions += 1;
                        } else if name.starts_with("animation") {
                            self.animations += 1;
                        }
                    }
                    self.visit(&s.rules.0);
                }
                CssRule::Import(i) => self.imports.push(i.url.to_string()),
                CssRule::Media(m) => self.visit(&m.rules.0),
                CssRule::Supports(m) => self.visit(&m.rules.0),
                _ => {}
            }
        }
    }

    /// Whether anything animated is declared.
    #[must_use]
    pub fn is_animated(&self) -> bool {
        !self.keyframes.is_empty() || self.transitions > 0 || self.animations > 0
    }
}

/// `:root{--sp-<name>:<value>;…}` for the theme tokens, in name order.
#[must_use]
pub fn token_css(tokens: &Tokens) -> String {
    let mut out = String::from(":root{");
    for (k, v) in tokens {
        out.push_str("--sp-");
        out.push_str(k);
        out.push(':');
        out.push_str(v);
        out.push(';');
    }
    out.push('}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_keyframes_transitions_and_animations_even_inside_media() {
        let css = "@keyframes rise{from{opacity:0}to{opacity:1}} .a{animation:rise 1s;transition:transform .2s} @media (min-width:1px){.b{transition:opacity 1s}}";
        let m = CssModel::parse(&[css.to_string()]);
        assert_eq!(m.keyframes, vec!["rise"]);
        assert_eq!(m.animations, 1);
        assert_eq!(m.transitions, 2);
        assert!(m.is_animated());
    }

    #[test]
    fn plain_css_is_not_animated() {
        let m = CssModel::parse(&[".a{color:red;padding:4px}".to_string()]);
        assert!(!m.is_animated());
        assert_eq!(m.errors, Vec::<String>::new());
    }

    #[test]
    fn tokens_become_custom_properties_in_name_order() {
        let mut t = Tokens::new();
        t.insert("surface".into(), "#ffffff".into());
        t.insert("accent".into(), "#3b6fd4".into());
        assert_eq!(token_css(&t), ":root{--sp-accent:#3b6fd4;--sp-surface:#ffffff;}");
    }
}
