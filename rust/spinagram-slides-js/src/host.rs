//! The Boa host: runs the slide runtime (React + reconciler) under a deterministic virtual clock (design §4.4).
//!
//! Boa is not `Send`: a [`Host`] must stay on the thread that made it. Timers, `requestAnimationFrame`,
//! `performance.now()` and `Date.now()` all read the virtual clock of `runtime/host.js`; the embedder advances it
//! with [`Host::run_until_settled`], so a slide renders the same frames every time.

use boa_engine::{Context, JsError, JsValue, Source};
use serde::Deserialize;
use spinagram_slides::html::El;

/// The committed runtime bundle (`runtime/build.sh` rebuilds it).
pub const RUNTIME: &str = include_str!("../runtime/runtime.js");

/// Most timer callbacks one settle may run before it gives up (an unbounded `setInterval` loop).
const MAX_STEPS: usize = 200_000;

/// Why the host failed.
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    /// JavaScript threw, or the engine refused the script.
    #[error("javascript: {0}")]
    Js(String),
    /// The tree the runtime returned is not an element tree.
    #[error("element tree: {0}")]
    Tree(#[from] serde_json::Error),
}

/// An error React reported for a slide (render error, uncaught effect error).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RuntimeError {
    /// Slide id.
    pub slide: String,
    /// Message.
    pub message: String,
    /// JavaScript stack.
    pub stack: String,
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settle {
    /// Virtual time reached, in ms.
    pub virtual_ms: f64,
    /// Timer callbacks executed.
    pub steps: usize,
    /// Timers still queued (they would change the slide later: `pending-timers`).
    pub pending_timers: usize,
}

/// A JavaScript context with the slide runtime loaded.
pub struct Host {
    cx: Context,
}

fn js_err(cx: &mut Context, e: &JsError) -> HostError {
    let text = e.try_native(cx).map_or_else(|_| e.to_string(), |n| n.to_string());
    HostError::Js(text)
}

impl Host {
    /// A fresh context with the runtime evaluated (75-140 ms the first time in the spike; keep the host alive).
    ///
    /// # Errors
    /// [`HostError::Js`] if the runtime bundle fails to evaluate.
    pub fn new() -> Result<Self, HostError> {
        let mut host = Self { cx: Context::default() };
        host.eval(RUNTIME)?;
        Ok(host)
    }

    fn eval(&mut self, code: &str) -> Result<JsValue, HostError> {
        match self.cx.eval(Source::from_bytes(code.as_bytes())) {
            Ok(v) => Ok(v),
            Err(e) => Err(js_err(&mut self.cx, &e)),
        }
    }

    fn drain_jobs(&mut self) -> Result<(), HostError> {
        match self.cx.run_jobs() {
            Ok(()) => Ok(()),
            Err(e) => Err(js_err(&mut self.cx, &e)),
        }
    }

    fn eval_string(&mut self, code: &str) -> Result<String, HostError> {
        let v = self.eval(code)?;
        match v.to_string(&mut self.cx) {
            Ok(s) => Ok(s.to_std_string_escaped()),
            Err(e) => Err(js_err(&mut self.cx, &e)),
        }
    }

    /// Evaluates a linked deck script ([`crate::link::Linked::script`]).
    ///
    /// # Errors
    /// [`HostError::Js`] on a script error.
    pub fn load(&mut self, script: &str) -> Result<(), HostError> {
        self.eval(script)?;
        self.drain_jobs()
    }

    /// Mounts `export` of `module` as slide `slide` (optional JSON props).
    ///
    /// # Errors
    /// [`HostError::Js`] when the module or export is missing.
    pub fn mount(&mut self, slide: &str, module: &str, export: &str, props_json: Option<&str>) -> Result<(), HostError> {
        let q = |s: &str| serde_json::Value::String(s.to_string()).to_string();
        let props = props_json.map_or_else(|| "null".to_string(), q);
        self.eval(&format!("__sp_mount({}, {}, {}, {props})", q(slide), q(module), q(export)))?;
        self.drain_jobs()
    }

    /// Advances the virtual clock until no timer is due before `limit_ms`, draining Promise jobs after each callback.
    ///
    /// # Errors
    /// [`HostError::Js`] when a callback throws outside React's error handling.
    pub fn run_until_settled(&mut self, limit_ms: f64) -> Result<Settle, HostError> {
        self.drain_jobs()?;
        let mut steps = 0;
        loop {
            let r = self.eval(&format!("__host.step({limit_ms})"))?;
            self.drain_jobs()?;
            let t = r.as_number().unwrap_or(-1.0);
            if t < 0.0 || steps >= MAX_STEPS {
                break;
            }
            steps += 1;
        }
        let virtual_ms = self.eval("__host.now()")?.as_number().unwrap_or(0.0);
        let pending = self.eval("__host.pending()")?.as_number().unwrap_or(0.0);
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a timer count is a small non-negative integer")]
        let pending_timers = pending as usize;
        Ok(Settle { virtual_ms, steps, pending_timers })
    }

    /// Evaluates the deck entry's `defineDeck` object without rendering: JSON `{title, theme, data, slides}`.
    ///
    /// # Errors
    /// [`HostError::Js`] when the entry has no default deck export.
    pub fn deck_config(&mut self, entry: &str) -> Result<String, HostError> {
        self.eval_string(&format!("__sp_deck({})", serde_json::Value::String(entry.to_string())))
    }

    /// Makes the loaded data sources visible to `fact`, `csv` and `json`.
    ///
    /// # Errors
    /// [`HostError::Js`] when the JSON is rejected.
    pub fn set_data(&mut self, data: &serde_json::Value) -> Result<(), HostError> {
        let json = serde_json::Value::String(data.to_string());
        self.eval(&format!("__sp_set_data({json})"))?;
        Ok(())
    }

    /// Mounts slide `index` of the deck exported by `entry`.
    ///
    /// # Errors
    /// [`HostError::Js`] on a missing slide.
    pub fn mount_slide(&mut self, entry: &str, index: usize) -> Result<(), HostError> {
        self.eval(&format!("__sp_mount_slide({}, {index})", serde_json::Value::String(entry.to_string())))?;
        self.drain_jobs()
    }

    /// Data accesses recorded while `slide` rendered, as JSON objects.
    ///
    /// # Errors
    /// [`HostError::Tree`] on a malformed report.
    pub fn provenance(&mut self, slide: &str) -> Result<Vec<serde_json::Value>, HostError> {
        let json = self.eval_string(&format!("__sp_take_prov({})", serde_json::Value::String(slide.to_string())))?;
        Ok(serde_json::from_str(&json)?)
    }

    /// The element tree of a mounted slide, or `None` before the first commit.
    ///
    /// # Errors
    /// [`HostError::Tree`] when the runtime returns something else.
    pub fn tree(&mut self, slide: &str) -> Result<Option<El>, HostError> {
        let json = self.eval_string(&format!("__sp_tree({})", serde_json::Value::String(slide.to_string())))?;
        Ok(serde_json::from_str(&json)?)
    }

    /// Errors React reported since the last call.
    ///
    /// # Errors
    /// [`HostError::Tree`] on a malformed report.
    pub fn take_errors(&mut self) -> Result<Vec<RuntimeError>, HostError> {
        let json = self.eval_string("__sp_errors()")?;
        Ok(serde_json::from_str(&json)?)
    }
}
