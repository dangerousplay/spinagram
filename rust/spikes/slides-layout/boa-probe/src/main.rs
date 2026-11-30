//! Spike: React 19 + react-reconciler inside Boa with a deterministic virtual-clock host.
use boa_engine::{js_string, Context, JsValue, Source};
use std::time::Instant;

fn main() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("js");
    let host = std::fs::read_to_string(dir.join("host.js")).unwrap();
    let bundle = std::fs::read_to_string(dir.join("bundle.js")).unwrap();
    let slides: u32 = std::env::args().nth(1).map_or(1, |s| s.parse().unwrap());

    let t0 = Instant::now();
    let mut cx = Context::default();
    cx.eval(Source::from_bytes(host.as_bytes())).unwrap();
    let t_ctx = t0.elapsed();
    let t1 = Instant::now();
    cx.eval(Source::from_bytes(bundle.as_bytes())).unwrap();
    let t_bundle = t1.elapsed();

    let t2 = Instant::now();
    cx.eval(Source::from_bytes(format!("__mountN({slides})").as_bytes())).unwrap();
    cx.run_jobs().unwrap();
    let mut steps = 0;
    let mut snapshots = vec![];
    for limit in [0.0, 300.0, 600.0, 1000.0] {
        loop {
            let r = cx.eval(Source::from_bytes(format!("__host.step({limit})").as_bytes())).unwrap();
            cx.run_jobs().unwrap();
            let v = r.as_number().unwrap_or(-1.0);
            if v < 0.0 { break; }
            steps += 1;
        }
        let c = cx.eval(Source::from_bytes(b"__tree(0)")).unwrap();
        let s = c.to_string(&mut cx).unwrap().to_std_string_escaped();
        let n = cx.eval(Source::from_bytes(b"__count(0)")).unwrap().to_number(&mut cx).unwrap();
        let m = cx.eval(Source::from_bytes(b"(function f(x){ if (x.props && x.props['data-id']==='c') return x.children.map(c=>c.text).join(''); for (const c of x.children||[]) { const r=f(c); if (r) return r; } })(JSON.parse(__tree(0)))")).unwrap();
        let mark = m.to_string(&mut cx).unwrap().to_std_string_escaped();
        let lazy = if s.contains("loaded") { "Suspense=loaded" } else if s.contains("wait") { "Suspense=fallback" } else { "?" };
        snapshots.push(format!("t<={limit}: nodes={n} {mark} {lazy}"));
    }
    let t_run = t2.elapsed();
    let _ = (js_string!(""), JsValue::undefined());
    println!("slides={slides} context+host {:.1} ms, bundle eval {:.1} ms, mount+run(1s virtual, {steps} timer steps) {:.1} ms",
        t_ctx.as_secs_f64() * 1e3, t_bundle.as_secs_f64() * 1e3, t_run.as_secs_f64() * 1e3);
    for s in snapshots { println!("  {s}"); }
}
