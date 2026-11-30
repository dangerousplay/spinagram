//! The expansion against what Python's `dump(h, exact=True)` holds for the examples (counts and a few elements;
//! the full comparison is `rust/bench/homelab_parity.py --model`).

use serde_json::Value;
use spinagram_homelab::{expand, load_json, ThemeJson};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn model(name: &str) -> Value {
    let text = std::fs::read_to_string(format!("{ROOT}/tests/data/theme.json")).unwrap();
    let theme = ThemeJson::parse(&text.replace("$SPINAGRAM", &format!("{ROOT}/../../src/spinagram"))).unwrap();
    let json = std::fs::read_to_string(format!("{ROOT}/tests/data/{name}.json")).unwrap();
    let lab = load_json(&json).unwrap();
    expand(&lab, &theme, 2400.0, false, &[]).unwrap()
}

fn count(m: &Value, key: &str) -> usize {
    m[key].as_array().map_or(0, Vec::len)
}

// expected counts from `dump(Homelab.from_inventory(..).expand(..), exact=True)` in Python
#[test]
fn small_has_pythons_elements() {
    let m = model("small");
    assert_eq!((count(&m, "nodes"), count(&m, "edges"), count(&m, "zones")), (351, 11, 0));
    assert_eq!(m["canvas"], serde_json::json!([2694.0, 1842.0]));
    let first = &m["nodes"][0];
    assert_eq!(first["id"], "hl-title");
    assert_eq!(first["kind"], "text");
    assert_eq!(first["class"], "hl hl-title");
}

#[test]
fn services_list_the_apps_with_their_chips() {
    let m = model("reference");
    let services = m["meta"]["homelab"]["services"].as_array().unwrap();
    assert_ne!(services.len(), 0);
    assert!(services.iter().all(|s| s["target"].as_str().is_some_and(|t| t.starts_with("hl-chip-") || t.starts_with("hl-guest-"))));
}

#[test]
fn reserved_ids_are_avoided() {
    let text = std::fs::read_to_string(format!("{ROOT}/tests/data/theme.json")).unwrap();
    let theme = ThemeJson::parse(&text.replace("$SPINAGRAM", &format!("{ROOT}/../../src/spinagram"))).unwrap();
    let lab = load_json("{}").unwrap();
    let m = expand(&lab, &theme, 2400.0, false, &["hl-title".to_owned(), "hl-internet".to_owned()]).unwrap();
    let ids: Vec<&str> = m["nodes"].as_array().unwrap().iter().map(|n| n["id"].as_str().unwrap()).collect();
    assert!(ids.contains(&"hl-title-2") && ids.contains(&"hl-internet-2"), "{ids:?}");
}
