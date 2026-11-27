//! Module linker: resolves imports inside an in-memory deck folder and emits one script (design §4.2).
//!
//! There is no filesystem here: the caller passes `path -> source`, so an import can never leave the deck folder.

#![expect(clippy::format_push_string, reason = "emits one line per module; readability beats one allocation")]

use std::collections::{BTreeMap, BTreeSet};

use crate::compile::{Diagnostic, compile_module};

/// Modules the runtime provides itself (never looked up in the deck).
pub const RUNTIME_MODULES: &[&str] = &["react", "react/jsx-runtime", "react/jsx-dev-runtime"];

/// Module id of the embedded component library (`import { Card } from "@spinagram/slides"`).
pub const LIB_ID: &str = "@spinagram/slides";

/// The linked deck.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linked {
    /// Script defining every reachable module; run with `__sp_run("<entry>")`.
    pub script: String,
    /// CSS text of every `import "./x.css"`, in first-import order.
    pub css: Vec<String>,
    /// Module ids in definition order.
    pub modules: Vec<String>,
}

fn normalise(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

fn resolve(from: &str, spec: &str, files: &BTreeMap<String, String>) -> Option<String> {
    let dir = from.rsplit_once('/').map_or("", |(d, _)| d);
    let base = normalise(&format!("{dir}/{spec}"))?;
    let candidates = [base.clone(), format!("{base}.tsx"), format!("{base}.ts"), format!("{base}.jsx"), format!("{base}.js"), format!("{base}/index.tsx"), format!("{base}/index.ts")];
    candidates.into_iter().find(|c| files.contains_key(c))
}

/// Links `entry` and everything it imports.
///
/// # Errors
/// Compile diagnostics of any reachable file, plus `unresolved import` for a relative specifier with no file and
/// for a bare specifier that is not a runtime module.
pub fn link(files: &BTreeMap<String, String>, entry: &str) -> Result<Linked, Vec<Diagnostic>> {
    let mut files = files.clone();
    files.entry(LIB_ID.to_string()).or_insert_with(|| crate::SLIDES_LIB.to_string());
    let files = &files;
    let mut script = String::new();
    let mut css = Vec::new();
    let mut modules = Vec::new();
    let mut errors = Vec::new();
    let mut seen = BTreeSet::new();
    let mut todo = vec![entry.to_string()];
    while let Some(id) = todo.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        let Some(source) = files.get(&id) else {
            errors.push(Diagnostic { file: id.clone(), line: 1, col: 1, message: "file not found".into() });
            continue;
        };
        let compile_as = if id == LIB_ID { "spinagram-slides-lib.tsx" } else { id.as_str() };
        let module = match compile_module(compile_as, source) {
            Ok(m) => m,
            Err(mut e) => {
                errors.append(&mut e);
                continue;
            }
        };
        let mut map = BTreeMap::new();
        for spec in &module.imports {
            if spec == crate::tailwind::PRESET {
                // the slide preset: Tailwind plus the theme-token mapping, expanded by the generator (SLD-37)
                let sheet = format!("@import \"{spec}\";");
                if !css.contains(&sheet) {
                    css.push(sheet);
                }
                map.insert(spec.clone(), "__css".to_string());
            } else if std::path::Path::new(spec).extension().is_some_and(|e| e.eq_ignore_ascii_case("css")) {
                match resolve_exact(&id, spec, files) {
                    Some(p) => {
                        if !css.contains(&files[&p]) {
                            css.push(files[&p].clone());
                        }
                        map.insert(spec.clone(), "__css".to_string());
                    }
                    None => errors.push(Diagnostic { file: id.clone(), line: 1, col: 1, message: format!("unresolved import `{spec}`") }),
                }
            } else if spec.starts_with('.') {
                match resolve(&id, spec, files) {
                    Some(p) => {
                        todo.push(p.clone());
                        map.insert(spec.clone(), p);
                    }
                    None => errors.push(Diagnostic { file: id.clone(), line: 1, col: 1, message: format!("unresolved import `{spec}`") }),
                }
            } else if spec == LIB_ID {
                todo.push(LIB_ID.to_string());
                map.insert(spec.clone(), LIB_ID.to_string());
            } else if RUNTIME_MODULES.contains(&spec.as_str()) {
                map.insert(spec.clone(), spec.clone());
            } else {
                errors.push(Diagnostic { file: id.clone(), line: 1, col: 1, message: format!("unresolved import `{spec}`: only relative paths and runtime modules are available") });
            }
        }
        let map_json = serde_json::to_string(&map).unwrap_or_else(|_| "{}".into());
        script.push_str(&format!("__sp_define({}, {map_json}, function(__sp_require, __exports){{\n{}}});\n", serde_json::Value::String(id.clone()), module.body));
        modules.push(id);
    }
    if errors.is_empty() { Ok(Linked { script, css, modules }) } else { Err(errors) }
}

fn resolve_exact(from: &str, spec: &str, files: &BTreeMap<String, String>) -> Option<String> {
    let dir = from.rsplit_once('/').map_or("", |(d, _)| d);
    let p = normalise(&format!("{dir}/{spec}"))?;
    files.contains_key(&p).then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(list: &[(&str, &str)]) -> BTreeMap<String, String> {
        list.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect()
    }

    #[test]
    fn follows_relative_imports_with_extensions_and_index_files() {
        let f = files(&[
            ("deck.tsx", "import { A } from './slides/a';\nimport lib from './lib';\nexport default [A, lib];"),
            ("slides/a.tsx", "import { u } from '../util';\nexport const A = u;"),
            ("util.ts", "export const u = 1;"),
            ("lib/index.ts", "export default 2;"),
        ]);
        let l = link(&f, "deck.tsx").unwrap();
        let mut m = l.modules.clone();
        m.sort();
        assert_eq!(m, vec!["deck.tsx", "lib/index.ts", "slides/a.tsx", "util.ts"]);
        assert!(l.script.contains("__sp_define(\"slides/a.tsx\", {\"../util\":\"util.ts\"}"), "{}", l.script);
    }

    #[test]
    fn css_imports_are_collected_not_executed() {
        let f = files(&[("deck.tsx", "import './x.css';"), ("x.css", ".a{color:red}")]);
        let l = link(&f, "deck.tsx").unwrap();
        assert_eq!(l.css, vec![".a{color:red}"]);
    }

    #[test]
    fn the_slide_preset_import_becomes_a_tailwind_sheet() {
        let f = files(&[("deck.tsx", "import '@spinagram/slides/tailwind.css';")]);
        let l = link(&f, "deck.tsx").unwrap();
        assert_eq!(l.css, vec!["@import \"@spinagram/slides/tailwind.css\";"]);
    }

    #[test]
    fn imports_cannot_leave_the_deck_or_reach_node() {
        let f = files(&[("deck.tsx", "import a from '../secret';\nimport fs from 'node:fs';\nimport r from 'react';\nexport default [a, fs, r];")]);
        let e = link(&f, "deck.tsx").unwrap_err();
        let msgs: Vec<_> = e.iter().map(|d| d.message.as_str()).collect();
        assert!(msgs.iter().any(|m| m.starts_with("unresolved import `../secret`")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.starts_with("unresolved import `node:fs`")), "{msgs:?}");
        assert!(!msgs.iter().any(|m| m.contains("`react`")));
    }

    #[test]
    fn one_broken_file_does_not_hide_the_others_errors() {
        let f = files(&[("deck.tsx", "import './a';\nimport './b';"), ("a.tsx", "const = ;"), ("b.tsx", "export const ok = 1; let (;")]);
        let e = link(&f, "deck.tsx").unwrap_err();
        let files_with_errors: BTreeSet<_> = e.iter().map(|d| d.file.as_str()).collect();
        assert!(files_with_errors.contains("a.tsx") && files_with_errors.contains("b.tsx"), "{e:?}");
    }

    #[test]
    fn cycles_between_modules_terminate() {
        let f = files(&[("a.ts", "import { b } from './b';\nexport function a() { return b }"), ("b.ts", "import { a } from './a';\nexport function b() { return a }")]);
        assert_eq!(link(&f, "a.ts").unwrap().modules.len(), 2);
    }
}
