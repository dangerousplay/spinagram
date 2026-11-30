//! TSX/TS/JSX to a CommonJS-like module body (design §4.2).
//!
//! oxc strips types and lowers JSX (automatic runtime) but keeps ES modules, so a second, small pass rewrites
//! `import`/`export` into registry calls: `__sp_require("id")` and getters on `__exports`. Bindings stay live (getters),
//! so import cycles between function declarations work.

#![expect(clippy::format_push_string, reason = "emits a few short statements per module; readability beats one allocation")]

use std::path::Path;

use oxc::allocator::Allocator;
use oxc::ast::ast::{
    BindingPattern, Declaration, ExportDefaultDeclarationKind, ImportDeclarationSpecifier, ModuleExportName, Statement,
};
use oxc::codegen::Codegen;
use oxc::parser::Parser;
use oxc::semantic::SemanticBuilder;
use oxc::span::{GetSpan, SourceType};
use oxc::str::JSStr;
use oxc::transformer::{TransformOptions, Transformer};

/// A compile problem with its position (1-based line and column).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{file}:{line}:{col}: {message}")]
pub struct Diagnostic {
    /// File as given.
    pub file: String,
    /// 1-based line.
    pub line: usize,
    /// 1-based column.
    pub col: usize,
    /// What is wrong.
    pub message: String,
}

/// A transformed module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    /// Body for `function(__sp_require, __exports) { ... }`.
    pub body: String,
    /// Every import specifier as written (`./a`, `react`, `./x.css`), in order.
    pub imports: Vec<String>,
}

fn position(source: &str, offset: usize) -> (usize, usize) {
    let before = &source[..offset.min(source.len())];
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (line, col)
}

fn name_of(n: &ModuleExportName<'_>) -> String {
    match n {
        ModuleExportName::IdentifierName(i) => i.name.to_string(),
        ModuleExportName::IdentifierReference(i) => i.name.to_string(),
        ModuleExportName::StringLiteral(s) => js(s.value),
    }
}

fn js(s: JSStr<'_>) -> String {
    s.as_str().map_or_else(String::new, str::to_string)
}

fn pattern_names(p: &BindingPattern<'_>, out: &mut Vec<String>) {
    for id in p.get_binding_identifiers() {
        out.push(id.name.to_string());
    }
}

fn quote(s: &str) -> String {
    serde_json::Value::String(s.to_string()).to_string()
}

/// Compiles one module. `path` decides the language (`.tsx`, `.ts`, `.jsx`, `.js`).
///
/// # Errors
/// Every syntax or transform error, with file, line and column.
pub fn compile_module(path: &str, source: &str) -> Result<Module, Vec<Diagnostic>> {
    let diag = |msg: String, offset: usize| {
        let (line, col) = position(source, offset);
        Diagnostic { file: path.to_string(), line, col, message: msg }
    };
    let Ok(source_type) = SourceType::from_path(Path::new(path)) else {
        return Err(vec![diag("unsupported file type".into(), 0)]);
    };
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source, source_type).parse();
    if !parsed.diagnostics.is_empty() {
        return Err(parsed
            .diagnostics
            .iter()
            .map(|e| diag(e.message.to_string(), e.labels.first().map_or(0, |l| l.offset() as usize)))
            .collect());
    }
    let mut program = parsed.program;
    let sem = SemanticBuilder::new().build(&program);
    let scoping = sem.semantic.into_scoping();
    let result = Transformer::new(&allocator, Path::new(path), &TransformOptions::default()).build_with_scoping(scoping, &mut program);
    if !result.diagnostics.is_empty() {
        return Err(result.diagnostics.iter().map(|e| diag(e.message.to_string(), 0)).collect());
    }
    let js = Codegen::new().build(&program).code;
    rewrite_modules(path, &js)
}

fn js_text(src: &str, span: oxc::span::Span) -> String {
    src[span.start as usize..span.end as usize].to_string()
}

fn rewrite_modules(path: &str, js_src: &str) -> Result<Module, Vec<Diagnostic>> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, js_src, SourceType::mjs()).parse();
    if !parsed.diagnostics.is_empty() {
        let e = &parsed.diagnostics[0];
        let (line, col) = position(js_src, e.labels.first().map_or(0, |l| l.offset() as usize));
        return Err(vec![Diagnostic { file: path.to_string(), line, col, message: format!("internal: transformed code does not parse: {}", e.message) }]);
    }
    let mut imports = Vec::new();
    let mut head = String::new();
    let mut body = String::new();
    let mut counter = 0usize;
    for stmt in &parsed.program.body {
        let span = stmt.span();
        let text = &js_src[span.start as usize..span.end as usize];
        match stmt {
            Statement::ImportDeclaration(d) => {
                let src = js(d.source.value);
                imports.push(src.clone());
                counter += 1;
                let m = format!("__m{counter}");
                body.push_str(&format!("const {m}=__sp_require({});", quote(&src)));
                for s in d.specifiers.iter().flatten() {
                    match s {
                        ImportDeclarationSpecifier::ImportSpecifier(s) => body.push_str(&format!("const {}={m}[{}];", s.local.name, quote(&name_of(&s.imported)))),
                        ImportDeclarationSpecifier::ImportDefaultSpecifier(s) => body.push_str(&format!("const {}={m}.default;", s.local.name)),
                        ImportDeclarationSpecifier::ImportNamespaceSpecifier(s) => body.push_str(&format!("const {}={m};", s.local.name)),
                    }
                }
            }
            Statement::ExportFromDeclaration(d) => {
                let src = js(d.source.value);
                imports.push(src.clone());
                counter += 1;
                let m = format!("__m{counter}");
                body.push_str(&format!("const {m}=__sp_require({});", quote(&src)));
                for s in &d.specifiers {
                    head.push_str(&format!("__sp_get(__exports,{},()=>{m}[{}]);", quote(&name_of(&s.exported)), quote(&name_of(&s.local))));
                }
            }
            Statement::ExportDeclaration(d) => {
                let decl = &d.declaration;
                let mut names = Vec::new();
                match decl {
                    Declaration::VariableDeclaration(v) => v.declarations.iter().for_each(|x| pattern_names(&x.id, &mut names)),
                    Declaration::FunctionDeclaration(f) => names.extend(f.id.iter().map(|i| i.name.to_string())),
                    Declaration::ClassDeclaration(c) => names.extend(c.id.iter().map(|i| i.name.to_string())),
                    _ => {}
                }
                for n in &names {
                    head.push_str(&format!("__sp_get(__exports,{},()=>{n});", quote(n)));
                }
                let inner = decl.span();
                body.push_str(&js_text(js_src, inner));
                body.push('\n');
            }
            Statement::ExportNamedDeclaration(d) => {
                for s in &d.specifiers {
                    head.push_str(&format!("__sp_get(__exports,{},()=>{});", quote(&name_of(&s.exported)), name_of(&s.local)));
                }
            }
            Statement::ExportDefaultDeclaration(d) => {
                let inner = d.declaration.span();
                let code = &js_src[inner.start as usize..inner.end as usize];
                match &d.declaration {
                    ExportDefaultDeclarationKind::FunctionDeclaration(f) if f.id.is_some() => {
                        let n = f.id.as_ref().map_or_else(String::new, |i| i.name.to_string());
                        head.push_str(&format!("__sp_get(__exports,\"default\",()=>{n});"));
                        body.push_str(code);
                    }
                    ExportDefaultDeclarationKind::ClassDeclaration(c) if c.id.is_some() => {
                        let n = c.id.as_ref().map_or_else(String::new, |i| i.name.to_string());
                        head.push_str(&format!("__sp_get(__exports,\"default\",()=>{n});"));
                        body.push_str(code);
                    }
                    _ => {
                        head.push_str("__sp_get(__exports,\"default\",()=>__default);");
                        body.push_str(&format!("const __default={code};"));
                    }
                }
                body.push('\n');
            }
            Statement::ExportAllDeclaration(d) => {
                let src = js(d.source.value);
                imports.push(src.clone());
                counter += 1;
                let m = format!("__m{counter}");
                body.push_str(&format!("const {m}=__sp_require({});", quote(&src)));
                match &d.exported {
                    Some(n) => head.push_str(&format!("__sp_get(__exports,{},()=>{m});", quote(&name_of(n)))),
                    None => body.push_str(&format!("for(const k of Object.keys({m}))if(k!==\"default\")__sp_get(__exports,k,()=>{m}[k]);")),
                }
            }
            _ => {
                body.push_str(text);
                body.push('\n');
            }
        }
    }
    Ok(Module { body: format!("{head}{body}"), imports })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typescript_and_jsx_become_plain_calls() {
        let m = compile_module("a.tsx", "type P = {n: number};\nexport const Slide = (p: P): JSX.Element => <div id=\"x\">{p.n}</div>;").unwrap();
        assert!(m.body.contains("__sp_get(__exports,\"Slide\""), "{}", m.body);
        assert!(m.body.contains("jsx") && !m.body.contains("type P"), "{}", m.body);
        assert_eq!(m.imports, vec!["react/jsx-runtime"]);
    }

    #[test]
    fn imports_and_exports_use_the_registry() {
        let m = compile_module(
            "m.ts",
            "import d, { a as b, c } from './x';\nimport * as ns from './y';\nimport './z.css';\nexport default function f() { return b + c + d + ns.k }\nexport { c as cc };\nexport * from './w';\nexport * as w2 from './w';\nexport { q } from './v';",
        )
        .unwrap();
        assert_eq!(m.imports, vec!["./x", "./y", "./z.css", "./w", "./w", "./v"]);
        for needle in ["const d=__m1.default;", "const b=__m1[\"a\"];", "const ns=__m2;", "__sp_get(__exports,\"default\",()=>f)", "__sp_get(__exports,\"cc\",()=>c)", "Object.keys(__m4)", "__sp_get(__exports,\"w2\",()=>__m5)", "__sp_get(__exports,\"q\",()=>__m6[\"q\"])"] {
            assert!(m.body.contains(needle), "missing {needle} in\n{}", m.body);
        }
    }

    #[test]
    fn destructured_and_class_exports_are_named() {
        let m = compile_module("m.ts", "export const { x, y: [z] } = obj;\nexport class K {}\nexport default 41 + 1;").unwrap();
        for needle in ["\"x\"", "\"z\"", "\"K\"", "const __default=41 + 1;"] {
            assert!(m.body.contains(needle), "missing {needle} in\n{}", m.body);
        }
    }

    #[test]
    fn syntax_errors_have_file_line_and_column() {
        let e = compile_module("bad.tsx", "const a = 1;\nconst b = <div>;\n").unwrap_err();
        assert!(e[0].file == "bad.tsx" && e[0].line >= 2, "{e:?}");
        assert!(e[0].to_string().starts_with("bad.tsx:2:"), "{}", e[0]);
    }

    #[test]
    fn unknown_extension_is_a_diagnostic() {
        assert_eq!(compile_module("a.txt", "x").unwrap_err()[0].message, "unsupported file type");
    }
}
