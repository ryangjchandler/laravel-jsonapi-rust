//! How [`JsonApi`](crate::JsonApi) responses encode their JSON.
//!
//! [`Encoding::Standard`] is `serde_json`'s output. [`Encoding::Php`] matches PHP's `json_encode`
//! with its default flags, for applications that must answer byte for byte like a Laravel PHP
//! API: it escapes `/` as `\/` and every non-ASCII character as `\uXXXX`, and writes floats as
//! PHP does, such as `1.0e-5`, `1.0e+17`, `-0`, and `1` for `1.0`. Both decode to the same value.

use std::io::{self, Write};
use std::sync::atomic::{AtomicU8, Ordering};

use serde::Serialize;
use serde_json::ser::{Formatter, Serializer};

/// How JSON is written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Encoding {
    /// `serde_json`'s output.
    #[default]
    Standard,
    /// PHP's `json_encode` output, with its default flags.
    Php,
}

static DEFAULT: AtomicU8 = AtomicU8::new(0);

/// Sets the encoding of every response that doesn't choose its own with
/// [`JsonApi::encoding`](crate::JsonApi::encoding). Call it once when the application starts.
pub fn set_default(encoding: Encoding) {
    DEFAULT.store(encoding as u8, Ordering::Relaxed);
}

/// The encoding responses use unless they choose their own.
#[must_use]
pub fn default() -> Encoding {
    match DEFAULT.load(Ordering::Relaxed) {
        1 => Encoding::Php,
        _ => Encoding::Standard,
    }
}

/// Encodes a value with `encoding`.
///
/// # Panics
///
/// Panics when the value can't be serialized, such as a map with non-string keys.
pub fn to_vec<T: Serialize + ?Sized>(value: &T, encoding: Encoding) -> Vec<u8> {
    match encoding {
        Encoding::Standard => serde_json::to_vec(value).expect("the value serializes to JSON"),
        Encoding::Php => {
            let mut out = Vec::new();
            value
                .serialize(&mut Serializer::with_formatter(&mut out, PhpFormatter))
                .expect("the value serializes to JSON");
            out
        }
    }
}

struct PhpFormatter;

impl Formatter for PhpFormatter {
    fn write_string_fragment<W: ?Sized + Write>(&mut self, writer: &mut W, fragment: &str) -> io::Result<()> {
        let mut start = 0;
        for (index, ch) in fragment.char_indices() {
            if ch == '/' || !ch.is_ascii() {
                writer.write_all(&fragment.as_bytes()[start..index])?;
                if ch == '/' {
                    writer.write_all(b"\\/")?;
                } else {
                    let mut units = [0u16; 2];
                    for unit in ch.encode_utf16(&mut units) {
                        write!(writer, "\\u{unit:04x}")?;
                    }
                }
                start = index + ch.len_utf8();
            }
        }
        writer.write_all(&fragment.as_bytes()[start..])
    }

    fn write_f64<W: ?Sized + Write>(&mut self, writer: &mut W, value: f64) -> io::Result<()> {
        writer.write_all(php_float(value).as_bytes())
    }

    fn write_f32<W: ?Sized + Write>(&mut self, writer: &mut W, value: f32) -> io::Result<()> {
        self.write_f64(writer, f64::from(value))
    }
}

/// A float as PHP's `json_encode` writes it with `serialize_precision = -1`: the shortest digits
/// that round-trip, in exponential form when the decimal point would sit more than 3 places
/// before the first digit or more than 17 places after it.
fn php_float(value: f64) -> String {
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_owned();
    }
    // `{:e}` gives the shortest round-trip digits, such as `-1.2345e3`. When two candidates of
    // that length are equally close, it takes the higher one, but `zend_dtoa` takes the even
    // one. `{:.N$e}` rounds the exact value half to even, so it agrees with PHP whenever it still
    // round-trips.
    let shortest = format!("{:e}", value.abs());
    let precision = shortest
        .split_once('e')
        .map_or(0, |(mantissa, _)| mantissa.len().saturating_sub(2));
    let even = format!("{:.precision$e}", value.abs());
    let formatted = if even.parse::<f64>() == Ok(value.abs()) {
        even
    } else {
        shortest
    };
    let (mantissa, exponent) = formatted.split_once('e').expect("`{:e}` writes an exponent");
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let exponent: i32 = exponent.parse().expect("the exponent is a number");
    // Where the decimal point goes relative to the first digit, as `zend_dtoa` reports it.
    let point = exponent + 1;
    let sign = if value < 0.0 { "-" } else { "" };

    let exponential = if point < 0 { point < -3 } else { point > 17 };
    if exponential {
        let (first, rest) = digits.split_at(1);
        let rest = if rest.is_empty() { "0" } else { rest };
        let exponent = point - 1;
        let exponent_sign = if exponent < 0 { '-' } else { '+' };
        return format!("{sign}{first}.{rest}e{exponent_sign}{}", exponent.abs());
    }
    #[expect(clippy::cast_sign_loss, reason = "checked to be positive")]
    let text = if point <= 0 {
        format!("0.{}{digits}", "0".repeat((-point) as usize))
    } else if digits.len() <= point as usize {
        format!("{digits}{}", "0".repeat(point as usize - digits.len()))
    } else {
        let (whole, fraction) = digits.split_at(point as usize);
        format!("{whole}.{fraction}")
    };
    format!("{sign}{text}")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn php_encoding_matches_json_encode() {
        let value = json!({
            "url": "http://example.com/a",
            "name": "Barthélemy 😀",
            "floats": [1e-5, 1e17, -0.0, 1.0, 0.5, 0.0001, -2.5e-7, 123.456, 1e15, 51.4775],
            "int": 7,
            "quote": "\"\n",
        });
        assert_eq!(
            String::from_utf8(to_vec(&value, Encoding::Php)).unwrap(),
            r#"{"url":"http:\/\/example.com\/a","name":"Barth\u00e9lemy \ud83d\ude00","floats":[1.0e-5,1.0e+17,-0,1,0.5,0.0001,-2.5e-7,123.456,1000000000000000,51.4775],"int":7,"quote":"\"\n"}"#
        );
    }

    /// Each value lies exactly halfway between two shortest candidates; PHP takes the even one.
    /// The expected output is PHP 8.4's `json_encode`.
    #[test]
    #[expect(
        clippy::excessive_precision,
        reason = "the exact values, halfway between two candidates"
    )]
    fn php_encoding_breaks_float_ties_to_even() {
        let floats = [
            -89.705_596_923_828_125,
            0.507_362_365_722_656_25,
            1.010_536_193_847_656_25,
            -2.131_813_049_316_406_25,
            -0.106_159_210_205_078_125,
        ];
        assert_eq!(
            String::from_utf8(to_vec(&floats, Encoding::Php)).unwrap(),
            "[-89.70559692382812,0.5073623657226562,1.0105361938476562,-2.1318130493164062,-0.10615921020507812]"
        );
    }

    #[test]
    fn standard_encoding_is_serde_json() {
        let value = json!({ "url": "http://x/é", "f": 1e-5 });
        assert_eq!(to_vec(&value, Encoding::Standard), serde_json::to_vec(&value).unwrap());
    }
}
