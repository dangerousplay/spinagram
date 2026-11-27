//! Built-in Tailwind CSS v4 (SLD-33): the official `compile()` runs in its own Boa context, only for decks whose CSS has
//! `@import "tailwindcss"`. The design system is compiled once per deck CSS and the built CSS is cached per candidate set,
//! so `deck serve` re-renders without recompiling.

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, mpsc};

use boa_engine::{Context, Source};
use spinagram_slides::html::{Child, El};

/// The committed Tailwind bundle (`runtime/build.sh` rebuilds it).
pub const TAILWIND_JS: &str = include_str!("../runtime/tailwind.js");

/// The slide preset: it imports `tailwindcss` itself, so importing it alone opts in.
pub const PRESET: &str = "@spinagram/slides/tailwind.css";

/// Whether a style sheet opts into Tailwind: an `@import` of `tailwindcss`, `tailwindcss/...` or the slide preset.
#[must_use]
pub fn needs_tailwind(css: &str) -> bool {
    css.match_indices("@import").any(|(i, _)| {
        let rest = css[i + 7..].trim_start();
        let rest = rest.strip_prefix("url(").unwrap_or(rest).trim_start();
        let Some(rest) = rest.strip_prefix(['"', '\'']) else { return false };
        rest.starts_with(PRESET) || rest.strip_prefix("tailwindcss").is_some_and(|r| r.starts_with(['"', '\'', '/']))
    })
}

/// Every `className` token of the rendered trees (classes built at runtime included): the candidates Tailwind scans.
pub fn collect_candidates(el: &El, out: &mut BTreeSet<String>) {
    if let Some(c) = el.props.get("className").or_else(|| el.props.get("class")).and_then(serde_json::Value::as_str) {
        out.extend(c.split_whitespace().map(str::to_string));
    }
    for ch in &el.children {
        if let Child::El(e) = ch {
            collect_candidates(e, out);
        }
    }
}

/// Why Tailwind could not build.
#[derive(Debug, thiserror::Error)]
pub enum TailwindError {
    /// `compile()` or `build()` threw (an unresolved `@import`, a JS plugin, invalid CSS).
    #[error("tailwind: {0}")]
    Js(String),
}

struct Gen {
    cx: Context,
    compiled: HashSet<u64>,
}

type Job = (String, BTreeSet<String>, mpsc::Sender<Result<String, TailwindError>>);

/// The long-lived generator thread: Boa's `compile()` recurses deeply (a test thread's 2 MiB stack overflows), and one
/// thread keeps the compiled design systems warm for every caller (`deck serve` re-renders from any request thread).
static WORKER: Mutex<Option<mpsc::Sender<Job>>> = Mutex::new(None);
static STARTED: AtomicBool = AtomicBool::new(false);
const STACK_BYTES: usize = 128 * 1024 * 1024;

fn worker_loop(rx: &mpsc::Receiver<Job>) {
    let mut gen: Option<ManuallyDrop<Gen>> = None; // never dropped: Boa's GC lives in thread-local storage
    while let Ok((css, candidates, reply)) = rx.recv() {
        let result = (|| {
            if gen.is_none() {
                gen = Some(ManuallyDrop::new(Gen::new()?));
            }
            let g = gen.as_mut().expect("initialised above");
            let ck = hash(css.as_str());
            g.ensure(ck, &css)?;
            let list = serde_json::to_string(&candidates).unwrap_or_else(|_| "[]".into());
            g.eval_string(&format!("__sp_tw_build('{ck}', {})", serde_json::Value::String(list)))
        })();
        let _ = reply.send(result);
    }
}

fn submit(css: &str, candidates: &BTreeSet<String>) -> Result<String, TailwindError> {
    let (reply, wait) = mpsc::channel();
    {
        let mut w = WORKER.lock().map_err(|_| TailwindError::Js("generator thread poisoned".into()))?;
        if w.is_none() {
            let (tx, rx) = mpsc::channel();
            std::thread::Builder::new().name("spinagram-tailwind".into()).stack_size(STACK_BYTES).spawn(move || worker_loop(&rx)).map_err(|e| TailwindError::Js(e.to_string()))?;
            STARTED.store(true, Ordering::SeqCst);
            *w = Some(tx);
        }
        w.as_ref().expect("started above").send((css.to_string(), candidates.clone(), reply)).map_err(|_| TailwindError::Js("generator thread stopped".into()))?;
    }
    wait.recv().map_err(|_| TailwindError::Js("generator thread stopped".into()))?
}

static BUILT: Mutex<Option<HashMap<(u64, u64), String>>> = Mutex::new(None);

fn hash<T: Hash + ?Sized>(v: &T) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

fn js_err(cx: &mut Context, e: &boa_engine::JsError) -> TailwindError {
    TailwindError::Js(e.try_native(cx).map_or_else(|_| e.to_string(), |n| n.to_string()))
}

impl Gen {
    fn new() -> Result<Self, TailwindError> {
        let mut cx = Context::default();
        let shim = "if (typeof globalThis.console === 'undefined') globalThis.console = { log() {}, warn() {}, error() {}, info() {}, debug() {} };";
        for code in [shim, TAILWIND_JS] {
            if let Err(e) = cx.eval(Source::from_bytes(code.as_bytes())) {
                return Err(js_err(&mut cx, &e));
            }
        }
        Ok(Self { cx, compiled: HashSet::new() })
    }

    fn eval_string(&mut self, code: &str) -> Result<String, TailwindError> {
        let v = self.cx.eval(Source::from_bytes(code.as_bytes())).map_err(|e| js_err(&mut self.cx, &e))?;
        let s = v.to_string(&mut self.cx).map_err(|e| js_err(&mut self.cx, &e))?;
        Ok(s.to_std_string_escaped())
    }

    fn ensure(&mut self, key: u64, css: &str) -> Result<(), TailwindError> {
        if self.compiled.contains(&key) {
            return Ok(());
        }
        let q = serde_json::Value::String(css.to_string());
        self.eval_string(&format!("__sp_tw_compile('{key}', {q}); 0"))?;
        self.cx.run_jobs().map_err(|e| js_err(&mut self.cx, &e))?;
        let state = self.eval_string(&format!("__sp_tw_ready('{key}')"))?;
        match state.as_str() {
            "ok" => {
                self.compiled.insert(key);
                Ok(())
            }
            s => Err(TailwindError::Js(s.strip_prefix("error:").unwrap_or("compile did not settle").to_string())),
        }
    }
}

/// Whether this process has started the generator (false for decks that never opted in).
#[must_use]
pub fn loaded() -> bool {
    STARTED.load(Ordering::SeqCst)
}

/// Builds the CSS of `css` (a sheet with `@import "tailwindcss"`) for `candidates`. The design system is cached per `css`, the
/// output per candidate set; both survive across renders on the same thread (the output cache across threads).
///
/// # Errors
/// [`TailwindError::Js`] when Tailwind rejects the sheet.
pub fn build(css: &str, candidates: &BTreeSet<String>) -> Result<String, TailwindError> {
    let (ck, sk) = (hash(css), hash(candidates));
    if let Some(out) = BUILT.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(&(ck, sk)).cloned())) {
        return Ok(out);
    }
    let out = submit(css, candidates)?;
    if let Ok(mut g) = BUILT.lock() {
        g.get_or_insert_with(HashMap::new).insert((ck, sk), out.clone());
    }
    Ok(out)
}

/// Expands every Tailwind sheet in `css` for `candidates`; returns one message per sheet Tailwind rejected (the sheet stays as written).
pub fn expand(css: &mut [String], candidates: &BTreeSet<String>) -> Vec<String> {
    let mut errors = Vec::new();
    for sheet in css.iter_mut().filter(|s| needs_tailwind(s)) {
        match build(sheet, candidates) {
            Ok(out) => *sheet = out,
            Err(e) => errors.push(e.to_string()),
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_the_opt_in_import() {
        assert!(needs_tailwind("@import \"tailwindcss\";"));
        assert!(needs_tailwind("a{}\n@import 'tailwindcss/theme' layer(theme);"));
        assert!(needs_tailwind("@import url(\"tailwindcss\");"));
        assert!(needs_tailwind("@import \"@spinagram/slides/tailwind.css\";"));
        assert!(!needs_tailwind(".tailwindcss{}"));
        assert!(!needs_tailwind("@import \"./x.css\";"));
    }

    #[test]
    fn builds_utilities_for_the_candidates_only() {
        let css = build("@import \"tailwindcss\";", &["p-4".into(), "bg-blue-600".into(), "not-a-class".into()].into_iter().collect()).unwrap();
        assert!(css.contains(".p-4") && css.contains("--spacing") && css.contains("bg-blue-600"));
        assert!(!css.contains(".p-8"));
    }

    #[test]
    fn js_plugins_and_unknown_imports_are_refused() {
        let e = build("@import \"tailwindcss\"; @plugin \"x\";", &BTreeSet::new()).unwrap_err().to_string();
        assert!(e.contains("not supported"), "{e}");
        let e = build("@import \"tailwindcss\"; @import \"./nope.css\";", &BTreeSet::new()).unwrap_err().to_string();
        assert!(e.contains("unresolved @import"), "{e}");
    }
}
