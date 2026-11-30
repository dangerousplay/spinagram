//! Colour maths shared by every front end: hex parsing, WCAG luminance and contrast, opaque mixing, and darkening a
//! colour to a luminance ceiling. Ports of `homelab/blocks.py` (`_rgb`, `_hex`, `luminance`, `mix`, `darken_to`)
//! and `backends/html.py` (`_luminance`), with Python's float semantics (`colorsys` as in Python 3.12+, `round()`
//! ties to even), so results are identical to the Python reference.

/// `#rgb` or `#rrggbb` (the `#` optional) as channels in 0..=1; `None` for anything else.
#[must_use]
pub fn rgb(hex: &str) -> Option<[f64; 3]> {
    let h = hex.trim_start_matches('#');
    let full: String = match h.len() {
        3 => h.chars().flat_map(|c| [c, c]).collect(),
        6 => h.to_owned(),
        _ => return None,
    };
    let ch = |i: usize| full.get(i..i + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).map(|v| f64::from(v) / 255.0);
    Some([ch(0)?, ch(2)?, ch(4)?])
}

/// Channels in 0..=1 as `#rrggbb`, each rounded like Python's `round(c * 255)` and clamped to 0..=255.
#[must_use]
pub fn hex(rgb: [f64; 3]) -> String {
    let c = |v: f64| {
        // clamped to 0..=255 first, so the cast cannot truncate or wrap
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to 0..=255")]
        let b = (v * 255.0).round_ties_even().clamp(0.0, 255.0) as u8;
        b
    };
    format!("#{:02x}{:02x}{:02x}", c(rgb[0]), c(rgb[1]), c(rgb[2]))
}

/// WCAG relative luminance of `#rgb`/`#rrggbb` (`blocks.luminance`); `None` when it does not parse.
#[must_use]
pub fn luminance(hex: &str) -> Option<f64> {
    let lin = |c: f64| if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
    rgb(hex).map(|[r, g, b]| 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b))
}

/// The weighted sum of the channels as written, without linearisation (`html._luminance`); only `#rrggbb` parses,
/// anything else is white (1.0).
#[must_use]
pub fn gamma_luminance(hex: &str) -> f64 {
    if hex.trim_start_matches('#').len() != 6 {
        return 1.0;
    }
    rgb(hex).map_or(1.0, |[r, g, b]| 0.2126 * r + 0.7152 * g + 0.0722 * b)
}

/// WCAG contrast ratio between two luminances.
#[must_use]
pub fn contrast(l1: f64, l2: f64) -> f64 {
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

/// `fg` at `alpha` over `bg`, as an opaque colour (`blocks.mix`).
#[must_use]
pub fn mix(fg: &str, bg: &str, alpha: f64) -> Option<String> {
    let (f, b) = (rgb(fg)?, rgb(bg)?);
    Some(hex([0, 1, 2].map(|i| b[i] + (f[i] - b[i]) * alpha)))
}

const ONE_THIRD: f64 = 1.0 / 3.0;
const ONE_SIXTH: f64 = 1.0 / 6.0;
const TWO_THIRD: f64 = 2.0 / 3.0;

/// Python's `x % 1.0` for a float.
fn mod1(x: f64) -> f64 {
    let r = x % 1.0;
    if r != 0.0 && r < 0.0 { r + 1.0 } else { r }
}

/// `colorsys.rgb_to_hls` (Python 3.12+).
#[must_use]
#[expect(clippy::many_single_char_names, reason = "the names of colorsys")]
pub fn rgb_to_hls([r, g, b]: [f64; 3]) -> [f64; 3] {
    let maxc = r.max(g).max(b);
    let minc = r.min(g).min(b);
    let sumc = maxc + minc;
    let rangec = maxc - minc;
    let l = sumc / 2.0;
    #[expect(clippy::float_cmp, reason = "colorsys compares exactly")]
    if minc == maxc {
        return [0.0, l, 0.0];
    }
    let s = if l <= 0.5 { rangec / sumc } else { rangec / (2.0 - maxc - minc) };
    let rc = (maxc - r) / rangec;
    let gc = (maxc - g) / rangec;
    let bc = (maxc - b) / rangec;
    #[expect(clippy::float_cmp, reason = "colorsys compares exactly")]
    let h = if r == maxc {
        bc - gc
    } else if g == maxc {
        2.0 + rc - bc
    } else {
        4.0 + gc - rc
    };
    [mod1(h / 6.0), l, s]
}

fn v(m1: f64, m2: f64, hue: f64) -> f64 {
    let hue = mod1(hue);
    if hue < ONE_SIXTH {
        m1 + (m2 - m1) * hue * 6.0
    } else if hue < 0.5 {
        m2
    } else if hue < TWO_THIRD {
        m1 + (m2 - m1) * (TWO_THIRD - hue) * 6.0
    } else {
        m1
    }
}

/// `colorsys.hls_to_rgb`.
#[must_use]
pub fn hls_to_rgb([h, l, s]: [f64; 3]) -> [f64; 3] {
    if s == 0.0 {
        return [l, l, l];
    }
    let m2 = if l <= 0.5 { l * (1.0 + s) } else { l + s - (l * s) };
    let m1 = 2.0 * l - m2;
    [v(m1, m2, h + ONE_THIRD), v(m1, m2, h), v(m1, m2, h - ONE_THIRD)]
}

/// `hex` darkened (hue and saturation kept, lightness lowered by bisection) until its luminance is at most
/// `max_lum` (`blocks.darken_to`); lower-cased as is when it already is.
#[must_use]
pub fn darken_to(hex_: &str, max_lum: f64) -> Option<String> {
    if luminance(hex_)? <= max_lum {
        return Some(hex_.to_lowercase());
    }
    let [hh, ll, ss] = rgb_to_hls(rgb(hex_)?);
    let (mut lo, mut hi) = (0.0, ll);
    for _ in 0..40 {
        #[expect(clippy::manual_midpoint, reason = "the same operations as Python's (lo + hi) / 2")]
        let mid = (lo + hi) / 2.0;
        // a hex string written by `hex` always parses
        if luminance(&hex(hls_to_rgb([hh, mid, ss]))).unwrap_or(f64::INFINITY) <= max_lum {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(hex(hls_to_rgb([hh, lo, ss])))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Expected values from Python: blocks.luminance / mix / darken_to, html._luminance.
    #[test]
    fn matches_python() {
        assert_eq!(rgb("#fff"), Some([1.0, 1.0, 1.0]));
        assert_eq!(rgb("#12345"), None);
        assert_eq!(hex([0.5, 0.25, 1.2]), "#8040ff");
        assert!((luminance("#58a6ff").unwrap() - 0.365_671_433_378_905_5).abs() < 1e-15);
        assert_eq!(mix("#58a6ff", "#0b0f15", 0.18).as_deref(), Some("#192a3f"));
        assert_eq!(darken_to("#58A6FF", 0.18).as_deref(), Some("#0070f1"));
        assert_eq!(darken_to("#123456", 0.5).as_deref(), Some("#123456"));
        assert!((gamma_luminance("#0b0f15") - 0.057_187_450_980_392_16).abs() < 1e-15);
        assert!((gamma_luminance("white") - 1.0).abs() < f64::EPSILON);
    }
}
