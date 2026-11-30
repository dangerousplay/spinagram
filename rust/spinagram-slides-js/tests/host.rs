//! The Boa host end to end: TSX source -> oxc -> linker -> React in Boa -> element tree -> HTML (design §4.4).

use std::collections::BTreeMap;

use spinagram_slides::html::to_html;
use spinagram_slides_js::host::Host;
use spinagram_slides_js::link::link;

fn host_with(files: &[(&str, &str)]) -> Host {
    let map: BTreeMap<String, String> = files.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect();
    let linked = link(&map, "slide.tsx").unwrap_or_else(|e| panic!("link: {e:?}"));
    let mut host = Host::new().unwrap();
    host.load(&linked.script).unwrap();
    host
}

fn html_of(host: &mut Host) -> String {
    let tree = host.tree("s").unwrap().expect("mounted");
    to_html("s", &tree).unwrap().html
}

const COUNTER: &str = r#"
import { useState, useEffect } from "react";
export function Slide() {
  const [n, setN] = useState(0);
  useEffect(() => { const id = setTimeout(() => setN((x) => x + 1), 250); return () => clearTimeout(id); }, [n]);
  return <div key="c" style={{ width: 100 + n * 10 }}>tick {n}</div>;
}
"#;

#[test]
fn state_effects_and_timers_follow_the_virtual_clock() {
    let mut host = host_with(&[("slide.tsx", COUNTER)]);
    host.mount("s", "slide.tsx", "Slide", None).unwrap();
    let mut seen = Vec::new();
    for limit in [0.0, 300.0, 600.0, 1000.0] {
        host.run_until_settled(limit).unwrap();
        seen.push(html_of(&mut host));
    }
    let tick = |h: &str| h.split("tick ").nth(1).and_then(|r| r.chars().next()).unwrap();
    assert_eq!(seen.iter().map(|h| tick(h)).collect::<String>(), "0124");
    assert!(seen[3].contains("width:140px"), "{}", seen[3]);
}

#[test]
fn suspense_with_use_resolves_when_its_timer_fires() {
    let src = r#"
import { Suspense, use } from "react";
const p = new Promise((r) => setTimeout(() => r("loaded"), 400));
function Lazy() { return <span key="l">{use(p)}</span>; }
export function Slide() { return <Suspense fallback={<i key="f">wait</i>}><Lazy /></Suspense>; }
"#;
    let mut host = host_with(&[("slide.tsx", src)]);
    host.mount("s", "slide.tsx", "Slide", None).unwrap();
    host.run_until_settled(300.0).unwrap();
    assert!(html_of(&mut host).contains("wait"));
    let end = host.run_until_settled(600.0).unwrap();
    let html = html_of(&mut host);
    assert!(html.contains("loaded") && !html.contains("wait"), "{html}");
    assert_eq!(end.pending_timers, 0);
}

#[test]
fn two_hosts_produce_identical_trees() {
    let run = || {
        let mut host = host_with(&[("slide.tsx", COUNTER)]);
        host.mount("s", "slide.tsx", "Slide", None).unwrap();
        host.run_until_settled(1000.0).unwrap();
        html_of(&mut host)
    };
    assert_eq!(run(), run());
}

#[test]
fn leftover_intervals_are_reported_as_pending_timers() {
    let src = r#"import { useEffect } from "react";
export function Slide() { useEffect(() => { const id = setInterval(() => {}, 100); return () => clearInterval(id); }, []); return <p key="p">x</p>; }"#;
    let mut host = host_with(&[("slide.tsx", src)]);
    host.mount("s", "slide.tsx", "Slide", None).unwrap();
    let s = host.run_until_settled(1000.0).unwrap();
    assert_eq!(s.pending_timers, 1);
    assert!(s.virtual_ms >= 900.0 && s.steps >= 9, "{s:?}");
}

#[test]
fn render_errors_are_reported_per_slide() {
    let src = r#"export function Slide(): JSX.Element { throw new Error("boom in render"); }"#;
    let mut host = host_with(&[("slide.tsx", src)]);
    host.mount("s", "slide.tsx", "Slide", None).unwrap();
    host.run_until_settled(100.0).unwrap();
    let errors = host.take_errors().unwrap();
    assert!(errors.iter().any(|e| e.slide == "s" && e.message.contains("boom in render")), "{errors:?}");
}

#[test]
fn keys_become_stable_ids_and_the_clock_is_virtual() {
    let src = r#"export function Slide() {
  return <ul key="list"><li key="a">{String(Date.now())}</li><li key="b">{String(performance.now())}</li></ul>;
}"#;
    let mut host = host_with(&[("slide.tsx", src)]);
    host.mount("s", "slide.tsx", "Slide", None).unwrap();
    host.run_until_settled(0.0).unwrap();
    let tree = host.tree("s").unwrap().unwrap();
    let h = to_html("s", &tree).unwrap();
    assert_eq!(h.ids, vec!["list", "list/a", "list/b"]);
    assert!(h.html.contains(">1767225600000<") && h.html.contains(">0<"), "{}", h.html);
}

#[test]
fn modules_and_props_flow_through_the_registry() {
    let files = [
        ("slide.tsx", "import { Card } from './card';\nexport function Slide(p: {title: string}) { return <Card key=\"c\" title={p.title} />; }"),
        ("card.tsx", "export const Card = ({ title }: { title: string }) => <section class=\"card\">{title}</section>;"),
    ];
    let mut host = host_with(&files);
    host.mount("s", "slide.tsx", "Slide", Some(r#"{"title":"Hello"}"#)).unwrap();
    host.run_until_settled(0.0).unwrap();
    assert!(html_of(&mut host).contains("<section id=\"s\" class=\"card\">Hello</section>"), "{}", html_of(&mut host));
}

#[test]
fn a_missing_export_is_a_js_error_not_a_panic() {
    let mut host = host_with(&[("slide.tsx", "export const x = 1;")]);
    let e = host.mount("s", "slide.tsx", "Slide", None).unwrap_err();
    assert!(e.to_string().contains("is not a component"), "{e}");
}
