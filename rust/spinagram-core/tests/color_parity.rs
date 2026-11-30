//! `spinagram_core::color` against the Python reference: 600 seeded colours, expected values written by
//! `blocks.luminance`, `blocks.mix`, `blocks.darken_to` and `html._luminance` (`tests/data/color_parity.json`).

use spinagram_core::color;

#[derive(serde::Deserialize)]
struct Row {
    a: String,
    b: String,
    alpha: f64,
    max: f64,
    lum: f64,
    mix: String,
    darken: String,
    gamma: f64,
}

#[test]
fn colours_match_python() {
    let rows: Vec<Row> = serde_json::from_str(include_str!("data/color_parity.json")).unwrap();
    assert_eq!(rows.len(), 600);
    for r in rows {
        assert_eq!(color::luminance(&r.a).unwrap().to_bits(), r.lum.to_bits(), "luminance {}", r.a);
        assert_eq!(color::mix(&r.a, &r.b, r.alpha).unwrap(), r.mix, "mix {} {} {}", r.a, r.b, r.alpha);
        assert_eq!(color::darken_to(&r.a, r.max).unwrap(), r.darken, "darken {} {}", r.a, r.max);
        assert_eq!(color::gamma_luminance(&r.a).to_bits(), r.gamma.to_bits(), "gamma {}", r.a);
    }
}
