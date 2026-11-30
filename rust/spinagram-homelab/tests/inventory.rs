//! Inventory loading: the messages are the ones `inventory.load` raises (the expected strings were produced by
//! running the Python loader on the same data).

use spinagram_homelab::inventory::{entity_ids, port_links, schema_json};
use spinagram_homelab::{load_json, Lab};

const CASES: &[(&str, &str)] = &[
        (r#"{"vlans": [{"key": "10", "name": "a"}, {"key": 10, "name": "b"}]}"#, r"homelab inventory: VLAN '10' is listed twice"),
        (r#"{"bogus": 1, "zzz": 2}"#, r"homelab inventory: unknown key 'bogus' in the inventory"),
        (r#"{"switches": [{"name": "s", "ports": [{"to": "x"}]}]}"#, r"homelab inventory: switches[0].ports[0] is missing 'name'"),
        (r#"{"switches": [{"name": "s", "ports": "abc"}]}"#, r"homelab inventory: switches[0].ports must be a list"),
        (r#"{"meta": []}"#, r"homelab inventory: meta must be a mapping"),
        (r#"{"switches": [{"name": "s", "ports": [{"name": "p", "speed": "5G"}]}]}"#, r"homelab inventory: port switch.p speed '5G'; use 10G, 2.5G, 1G, 100M"),
        (r#"{"switches": [{"name": "s", "ports": [{"name": "p", "untagged": "7"}]}]}"#, r"homelab inventory: port switch.p uses unknown VLAN '7'"),
        (r#"{"switches": [{"name": "s", "ports": [{"name": "p", "tagged": [7, null]}]}], "vlans": [{"key": "7", "name": "x"}]}"#, r"homelab inventory: port switch.p uses unknown VLAN 'None'"),
        (r#"{"switches": [{"name": "s", "ports": [{"name": "p"}, {"name": "p"}]}]}"#, r"homelab inventory: switch 'switch' lists port 'p' twice"),
        (r#"{"switches": [{"name": "s", "id": "a"}], "devices": [{"id": "a", "name": "d"}]}"#, r"homelab inventory: id 'a' is used twice"),
        (r#"{"switches": [{"name": "s", "id": "core"}], "devices": [{"id": "d", "name": "d", "port": "core.p9"}]}"#, r"homelab inventory: 'd' is on port 'core.p9', which does not exist"),
        (r#"{"devices": [{"id": "ap", "name": "AP"}], "ssids": [{"name": "it's", "ap": "zzz"}]}"#, r#"homelab inventory: SSID "it's" is on unknown access point 'zzz'"#),
        (r#"{"isp": {"name": "i", "ports": [{"name": "c"}], "firewall_port": "nope"}}"#, r"homelab inventory: isp firewall_port 'nope' is not one of its ports"),
        (r#"{"devices": [{"id": "d", "name": "d", "console": "s9"}]}"#, r"homelab inventory: 'd' is the console of unknown server 's9'"),
        (r#"{"servers": [{"id": "s", "name": "s", "guests": [{"id": 1, "name": "g", "kind": "LXC"}]}]}"#, r"homelab inventory: guest '1' kind 'LXC'; use CT, VM or ns"),
        (r#"{"servers": [{"id": "s", "name": "s", "guests": [{"id": 1, "name": "g", "exposure": "wan"}]}]}"#, r"homelab inventory: guest '1' exposure 'wan'; use public or local"),
        (r#"{"servers": [{"id": "s", "name": "s", "guests": [{"id": 1, "name": "g"}, {"id": "1.0", "name": "h"}, {"id": 1, "name": "i"}]}]}"#, r"homelab inventory: server 's' has two guests with id '1'"),
        (r#"{"servers": [{"id": "s", "name": "s", "zones": [{"vlan": "nope"}]}]}"#, r"homelab inventory: zone of 's' uses unknown VLAN 'nope'"),
        (r#"{"meta": {"mode": "blue"}}"#, r"homelab inventory: meta.mode 'blue'; use dark or light"),
        (r#"{"vlans": [{"key": 10.0, "name": "n"}, {"key": "wan", "name": "w"}, {"key": 2.5, "name": "f", "tag": ""}]}"#, r"OK:10/VLAN 10,wan/wan,2.5/2.5"),
        (r#"{"servers": [{"id": "s", "name": "s", "hw": [{"label": "CPU"}]}]}"#, r"homelab inventory: servers[0].hw[0] is missing 'value'"),
        (r#"{"flows": [{"title": "t", "rows": [["a", null], null, "x"]}]}"#, r"homelab inventory: flows[0].rows[2] must be a list"),
        (r#"{"servers": [{"id": "s", "name": "s", "guests": [{"id": 1, "name": "g", "pools": [{"name": "p", "pct": "x"}]}]}]}"#, r"could not convert string to float: 'x'"),
        (r#"{"servers": [{"id": "s", "name": "s", "guests": [{"id": 1, "name": "g", "pools": [{"name": "p", "groups": [{"count": "2.5"}]}]}]}]}"#, r"invalid literal for int() with base 10: '2.5'"),
        (r#"{"redact": {"domain": "yes"}, "internet": {"speed": null}}"#, r"homelab inventory: internet.speed must be a mapping"),
        (r#"{"type": "homelab", "id": "X", "title": "t", "theme": "homelab", "vlans": []}"#, r"OK"),
];

#[test]
fn every_case_gives_pythons_message() {
    for (json, expected) in CASES {
        let got = match load_json(json) {
            Ok(lab) if expected.starts_with("OK:") => {
                let tags: Vec<String> = lab.vlans.iter().map(|v| format!("{}/{}", v.key, v.tag.clone().unwrap_or_default())).collect();
                format!("OK:{}", tags.join(","))
            }
            Ok(_) => "OK".to_owned(),
            Err(e) => e.to_string(),
        };
        assert_eq!(&got, expected, "for {json}");
    }
}

fn example(name: &str) -> Lab {
    let path = format!("{}/tests/data/{name}.json", env!("CARGO_MANIFEST_DIR"));
    load_json(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_examples_load() {
    for name in ["small", "multi", "reference"] {
        let lab = example(name);
        assert!(!lab.switches.is_empty(), "{name}");
    }
}

#[test]
fn ports_find_their_cables() {
    let lab = example("multi");
    let ids = entity_ids(&lab);
    assert_eq!(ids.get("access").map(String::as_str), Some("access"));
    assert_eq!(ids.get("opnsense").map(String::as_str), Some("firewall"));
    let links = port_links(&lab);
    assert_eq!(links["nas"], ("core".to_owned(), "sfp3".to_owned()));
    assert_eq!(links["access"], ("core".to_owned(), "sfp2".to_owned()));
    assert_eq!(links["desk"], ("access".to_owned(), "ether1".to_owned()));
    // the firewall maps to its first port only
    assert_eq!(links["firewall"], ("core".to_owned(), "sfp1".to_owned()));
}

#[test]
fn a_load_is_stable_through_serde() {
    let lab = example("reference");
    let again: Lab = serde_json::from_str(&serde_json::to_string(&lab).unwrap()).unwrap();
    assert_eq!(lab, again);
}

const SCHEMA_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../schema/homelab.schema.json");

/// `UPDATE_SCHEMA=1 cargo test -p spinagram-homelab schema` rewrites the committed file.
#[test]
fn committed_schema_is_fresh() {
    let fresh = schema_json().unwrap();
    if std::env::var("UPDATE_SCHEMA").is_ok_and(|v| v == "1") {
        std::fs::write(SCHEMA_FILE, &fresh).unwrap();
    }
    let committed = std::fs::read_to_string(SCHEMA_FILE).expect("rust/schema/homelab.schema.json is missing");
    assert!(committed == fresh, "rust/schema/homelab.schema.json is stale: run UPDATE_SCHEMA=1 cargo test -p spinagram-homelab schema");
}

#[test]
fn the_schema_accepts_numbers_for_text_and_the_diagram_keys() {
    let schema: serde_json::Value = serde_json::from_str(&schema_json().unwrap()).unwrap();
    assert!(schema["properties"]["type"].is_object(), "diagram keys are allowed at the top");
    let key = &schema["$defs"]["Vlan"]["properties"]["key"]["type"];
    assert_eq!(key, &serde_json::json!(["string", "number"]));
}
