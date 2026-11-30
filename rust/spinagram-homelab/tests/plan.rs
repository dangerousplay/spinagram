//! The packer against the plan goldens of `tests/fixtures/homelab/plans` (written by Python's `plan_json`): the
//! three example inventories, planned with the homelab theme's fonts, give the same rectangles and polylines.

use serde_json::Value;
use spinagram_homelab::{load_json, plan, plan_json, Ctx, ThemeJson};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn theme() -> ThemeJson {
    let text = std::fs::read_to_string(format!("{ROOT}/tests/data/theme.json")).unwrap();
    ThemeJson::parse(&text.replace("$SPINAGRAM", &format!("{ROOT}/../../src/spinagram"))).unwrap()
}

/// Where two JSON values first differ (numbers compare by value: Python writes `1627` where Rust has `1627.0`).
fn first_diff(a: &Value, b: &Value, path: &str) -> Option<String> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => (x.as_f64() != y.as_f64()).then(|| format!("{path}: {x} != {y}")),
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                return Some(format!("{path}: length {} != {}", x.len(), y.len()));
            }
            x.iter().zip(y).enumerate().find_map(|(i, (p, q))| first_diff(p, q, &format!("{path}[{i}]")))
        }
        (Value::Object(x), Value::Object(y)) => {
            if let Some(k) = x.keys().chain(y.keys()).find(|k| !x.contains_key(*k) || !y.contains_key(*k)) {
                return Some(format!("{path}.{k}: only on one side"));
            }
            x.iter().find_map(|(k, v)| first_diff(v, &y[k], &format!("{path}.{k}")))
        }
        _ => (a != b).then(|| format!("{path}: {a} != {b}")),
    }
}

#[test]
fn the_examples_plan_like_python() {
    let theme = theme();
    for name in ["small", "multi", "reference"] {
        let lab = load_json(&std::fs::read_to_string(format!("{ROOT}/tests/data/{name}.json")).unwrap()).unwrap();
        let ctx = Ctx::new(&lab, &theme, false).unwrap();
        let got = plan_json(&plan(&lab, &ctx, 2400.0).unwrap());
        let golden: Value =
            serde_json::from_str(&std::fs::read_to_string(format!("{ROOT}/../../tests/fixtures/homelab/plans/{name}.json")).unwrap()).unwrap();
        assert_eq!(first_diff(&golden, &got, "$"), None, "{name}");
    }
}

#[test]
fn a_malformed_flow_fails_with_pythons_message() {
    let theme = theme();
    let lab = load_json(r#"{"flows": [{"title": "t", "edges": ["a to b"], "nodes": [{"id": "a", "name": "A"}]}]}"#).unwrap();
    let ctx = Ctx::new(&lab, &theme, false).unwrap();
    let err = plan(&lab, &ctx, 2400.0).unwrap_err();
    assert_eq!(err.to_string(), "flow 't': edge 'a to b'; write 'a -> b: label'");
    let lab = load_json(r#"{"flows": [{"title": "t", "nodes": [{"id": "a", "name": "A"}], "rows": [["ghost"]]}]}"#).unwrap();
    let ctx = Ctx::new(&lab, &theme, false).unwrap();
    let err = plan(&lab, &ctx, 2400.0).unwrap_err();
    assert_eq!(err.to_string(), "flow 't': rows name 'ghost', which is not a node, stack or share");
}

#[test]
fn an_empty_inventory_is_a_header_and_a_cloud() {
    let theme = theme();
    let lab = load_json("{}").unwrap();
    let ctx = Ctx::new(&lab, &theme, false).unwrap();
    let p = plan(&lab, &ctx, 2400.0).unwrap();
    assert!(p.networks.is_none() && p.firewall.is_none() && p.servers.is_empty());
    assert_eq!(p.cx, 1200.0);
    assert_eq!(p.h, 92.0 + 150.0 + 40.0);
}
