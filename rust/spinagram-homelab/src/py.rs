//! Python semantics the inventory messages and the packer depend on: the plain data `yaml.safe_load` gives (with
//! key order), `repr(str)`, `str(value)`, float floor division and banker's rounding.

use std::fmt::{self, Write as _};

use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use spinagram_core::pyfmt::repr_f64;
use spinagram_core::text::is_space;

/// Plain data as Python holds it after `yaml.safe_load`: maps keep their key order.
#[derive(Debug, Clone, PartialEq)]
pub enum Data {
    /// `None`
    Null,
    /// `True` / `False`
    Bool(bool),
    /// an `int`
    Int(i128),
    /// a `float`
    Float(f64),
    /// a `str`
    Str(String),
    /// a `list`
    List(Vec<Data>),
    /// a `dict`
    Map(Vec<(String, Data)>),
}

impl<'de> Deserialize<'de> for Data {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Data;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }

            fn visit_unit<E>(self) -> Result<Data, E> {
                Ok(Data::Null)
            }

            fn visit_none<E>(self) -> Result<Data, E> {
                Ok(Data::Null)
            }

            fn visit_bool<E>(self, v: bool) -> Result<Data, E> {
                Ok(Data::Bool(v))
            }

            fn visit_i64<E>(self, v: i64) -> Result<Data, E> {
                Ok(Data::Int(i128::from(v)))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Data, E> {
                Ok(Data::Int(i128::from(v)))
            }

            fn visit_f64<E>(self, v: f64) -> Result<Data, E> {
                Ok(Data::Float(v))
            }

            fn visit_str<E>(self, v: &str) -> Result<Data, E> {
                Ok(Data::Str(v.to_owned()))
            }

            fn visit_string<E>(self, v: String) -> Result<Data, E> {
                Ok(Data::Str(v))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Data, A::Error> {
                let mut out = Vec::new();
                while let Some(v) = seq.next_element()? {
                    out.push(v);
                }
                Ok(Data::List(out))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Data, A::Error> {
                let mut out: Vec<(String, Data)> = Vec::new();
                while let Some((k, v)) = map.next_entry::<String, Data>()? {
                    if let Some(slot) = out.iter_mut().find(|(have, _)| *have == k) {
                        slot.1 = v; // a repeated key keeps its first position and the last value, like a dict
                    } else {
                        out.push((k, v));
                    }
                }
                Ok(Data::Map(out))
            }
        }
        d.deserialize_any(V).map_err(de::Error::custom)
    }
}

/// `str.isprintable` for one character: everything except the "Other" categories (controls, format characters,
/// surrogates, private use, unassigned) and the separators other than the ASCII space.
fn printable(c: char) -> bool {
    use unicode_general_category::{get_general_category, GeneralCategory as G};
    c == ' '
        || !matches!(
            get_general_category(c),
            G::Control
                | G::Format
                | G::Surrogate
                | G::PrivateUse
                | G::Unassigned
                | G::LineSeparator
                | G::ParagraphSeparator
                | G::SpaceSeparator
        )
}

/// Stands for a Python `None` held where the Rust model has a `String` (a `null` given for a text field that is not
/// optional): it prints as `None`, as Python's messages do.
pub const NONE_TEXT: &str = "\u{E000}\u{0}None";

/// `str(x)` of a text that may be [`NONE_TEXT`].
#[must_use]
pub fn show(s: &str) -> &str {
    if s == NONE_TEXT {
        "None"
    } else {
        s
    }
}

/// `repr(s)` of a Python `str` (or of `None`, for [`NONE_TEXT`]).
#[must_use]
pub fn repr_str(s: &str) -> String {
    if s == NONE_TEXT {
        return "None".into();
    }
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if printable(c) => out.push(c),
            c => {
                let u = u32::from(c);
                if u < 0x100 {
                    let _ = write!(out, "\\x{u:02x}");
                } else if u < 0x10000 {
                    let _ = write!(out, "\\u{u:04x}");
                } else {
                    let _ = write!(out, "\\U{u:08x}");
                }
            }
        }
    }
    out.push(quote);
    out
}

impl Data {
    /// `repr(value)`
    #[must_use]
    pub fn repr(&self) -> String {
        match self {
            Data::Null => "None".into(),
            Data::Bool(true) => "True".into(),
            Data::Bool(false) => "False".into(),
            Data::Int(i) => i.to_string(),
            Data::Float(f) => repr_f64(*f),
            Data::Str(s) => repr_str(s),
            Data::List(xs) => format!("[{}]", xs.iter().map(Data::repr).collect::<Vec<_>>().join(", ")),
            Data::Map(kv) => format!(
                "{{{}}}",
                kv.iter().map(|(k, v)| format!("{}: {}", repr_str(k), v.repr())).collect::<Vec<_>>().join(", ")
            ),
        }
    }

    /// `str(value)` (a `str` stays as it is).
    #[must_use]
    pub fn py_str(&self) -> String {
        match self {
            Data::Str(s) => s.clone(),
            other => other.repr(),
        }
    }

    /// `bool(value)`
    #[must_use]
    pub fn truthy(&self) -> bool {
        match self {
            Data::Null => false,
            Data::Bool(b) => *b,
            Data::Int(i) => *i != 0,
            Data::Float(f) => *f != 0.0,
            Data::Str(s) => !s.is_empty(),
            Data::List(xs) => !xs.is_empty(),
            Data::Map(kv) => !kv.is_empty(),
        }
    }
}

/// `_num`: an integral float prints as an integer, anything else as `str(value)`.
#[must_use]
pub fn num_str_f(f: f64) -> String {
    if f.is_finite() && f.fract() == 0.0 {
        format!("{f:.0}")
    } else {
        repr_f64(f)
    }
}

/// Python's `float // float`.
#[must_use]
pub fn floordiv(a: f64, b: f64) -> f64 {
    let m = a % b; // C `fmod`
    let mut div = (a - m) / b;
    if m != 0.0 && (b < 0.0) != (m < 0.0) {
        div -= 1.0;
    }
    if div == 0.0 {
        return 0.0_f64.copysign(a / b);
    }
    let mut fl = div.floor();
    if div - fl > 0.5 {
        fl += 1.0;
    }
    fl
}

/// `round(x)` of a float: halves go to the even integer.
#[must_use]
pub fn round_even(x: f64) -> f64 {
    x.round_ties_even()
}

/// `s.strip()`
#[must_use]
pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// `s.isdigit()`: decimal digits of every script, plus the superscript, subscript and circled digits Python counts.
#[must_use]
pub fn isdigit(s: &str) -> bool {
    use unicode_general_category::{get_general_category, GeneralCategory};
    let digit = |c: char| {
        get_general_category(c) == GeneralCategory::DecimalNumber
            || matches!(u32::from(c),
                0xB2 | 0xB3 | 0xB9 | 0x1369..=0x1371 | 0x19DA | 0x2070 | 0x2074..=0x2079 | 0x2080..=0x2089 | 0x2460..=0x2468 | 0x2474..=0x247C
                | 0x2488..=0x2490 | 0x24EA | 0x24F5..=0x24FD | 0x24FF | 0x2776..=0x277E | 0x2780..=0x2788
                | 0x278A..=0x2792 | 0x10A40..=0x10A43 | 0x10E60..=0x10E68 | 0x11052..=0x1105A | 0x1F100..=0x1F10A)
    };
    !s.is_empty() && s.chars().all(digit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repr_picks_quotes_like_python() {
        assert_eq!(repr_str("abc"), "'abc'");
        assert_eq!(repr_str("it's"), "\"it's\"");
        assert_eq!(repr_str("say \"hi\" it's"), "'say \"hi\" it\\'s'");
        assert_eq!(repr_str("a\\b\n\t\u{1}"), "'a\\\\b\\n\\t\\x01'");
        assert_eq!(repr_str("é·"), "'é·'");
        assert_eq!(repr_str("\u{a0}"), "'\\xa0'");
        assert_eq!(repr_str("\u{200b}\u{e000}"), "'\\u200b\\ue000'");
    }

    #[test]
    fn data_repr_follows_python() {
        let d = Data::List(vec![Data::Int(1), Data::Str("a".into()), Data::Null, Data::Bool(true), Data::Float(1.5)]);
        assert_eq!(d.repr(), "[1, 'a', None, True, 1.5]");
        assert_eq!(Data::Map(vec![("k".into(), Data::Float(2.0))]).py_str(), "{'k': 2.0}");
    }

    #[test]
    fn floor_division_matches_python() {
        assert_eq!(floordiv(7.0, 2.0), 3.0);
        assert_eq!(floordiv(-7.0, 2.0), -4.0);
        assert_eq!(floordiv(1.0, 0.1), 9.0); // Python: 1.0 // 0.1 == 9.0
        assert_eq!(floordiv(0.3, 0.1), 2.0);
    }

    #[test]
    fn digits_follow_python() {
        assert!(isdigit("0123") && isdigit("\u{b2}") && isdigit("\u{665}\u{ff11}") && isdigit("\u{2460}"));
        assert!(!isdigit("") && !isdigit("1a") && !isdigit("\u{bd}") && !isdigit("1.0"));
    }

    #[test]
    fn round_halves_to_even() {
        assert_eq!(round_even(0.5), 0.0);
        assert_eq!(round_even(1.5), 2.0);
        assert_eq!(round_even(2.5), 2.0);
        assert_eq!(round_even(-0.5), -0.0);
    }

    #[test]
    fn integral_floats_print_without_a_fraction() {
        assert_eq!(num_str_f(10.0), "10");
        assert_eq!(num_str_f(2.5), "2.5");
        assert_eq!(num_str_f(1e22), "10000000000000000000000");
    }
}
