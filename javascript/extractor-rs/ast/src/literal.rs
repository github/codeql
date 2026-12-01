//! Literal values and the token types literals carry.

use std::fmt::Write as _;

use crate::JsStr;

/// The jcorn token type of a [`crate::Literal`].
///
/// Literals only ever carry these token types (jcorn `TokenType` and `JSXParser.jsxText`); the parser
/// crate owns the full jcorn token type set.
///
/// Port of the literal subset of `com.semmle.jcorn.TokenType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LiteralKind {
    Num,
    Bigint,
    Regexp,
    String,
    Null,
    True,
    False,
    JsxText,
}

impl LiteralKind {
    /// The jcorn `TokenType.label`.
    pub fn label(self) -> &'static str {
        match self {
            LiteralKind::Num => "num",
            LiteralKind::Bigint => "bigint",
            LiteralKind::Regexp => "regexp",
            LiteralKind::String => "string",
            LiteralKind::Null => "null",
            LiteralKind::True => "true",
            LiteralKind::False => "false",
            LiteralKind::JsxText => "jsxText",
        }
    }
}

/// The value of a [`crate::Literal`], with the Java runtime type it has in the Java extractor.
#[derive(Clone, Copy, Debug)]
pub enum LiteralValue {
    Null,
    Boolean(bool),
    Long(i64),
    Double(f64),
    String(JsStr),
}

impl LiteralValue {
    /// Applies the `Literal` constructor's normalisation: integral doubles in the `long` range become
    /// longs.
    ///
    /// Port of com.semmle.js.ast.Literal#Literal.
    #[must_use]
    pub fn normalize(self) -> Self {
        match self {
            // `d % 1 == 0` is false for NaN and infinities; the range check uses the doubles nearest to
            // Long.MIN_VALUE/MAX_VALUE, and Java's double-to-long cast saturates like Rust's `as`.
            #[allow(clippy::float_cmp, clippy::cast_precision_loss)]
            LiteralValue::Double(d)
                if d >= i64::MIN as f64 && d <= i64::MAX as f64 && d % 1.0 == 0.0 =>
            {
                LiteralValue::Long(d as i64)
            }
            v => v,
        }
    }
}

/// Formats a double like Java's `Double.toString` (JDK 19+).
///
/// Java renders the shortest decimal that round-trips, but with at least two significant digits,
/// choosing the closest two-digit decimal when one digit would suffice, in plain notation for
/// `1e-3 <= |d| < 1e7` and computerized scientific notation otherwise.
///
/// Port of `java.lang.Double#toString(double)`, duplicated from
/// `trap/src/java_fmt.rs#double_to_string` because `ast` and `trap` do not depend on each other.
pub fn java_double_to_string(d: f64) -> String {
    if d.is_nan() {
        return "NaN".into();
    }
    if d.is_infinite() {
        return if d > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if d == 0.0 {
        return if d.is_sign_negative() { "-0.0" } else { "0.0" }.into();
    }
    let a = d.abs();
    // `{:.*e}` gives the closest decimal of a given length, so ask for `max(n, 2)` digits where `n`
    // is the length of the shortest round-trip representation.
    let shortest = format!("{a:e}");
    let mantissa = shortest.split('e').next().unwrap_or_default();
    let n = mantissa.bytes().filter(u8::is_ascii_digit).count();
    let closest = format!("{:.*e}", n.max(2) - 1, a);
    // At powers of two the gap to the next smaller value is half the gap to the next larger one,
    // so the closest decimal may not round-trip; Java then takes the next decimal up.
    let decimal = if closest.parse() == Ok(a) {
        closest
    } else {
        next_decimal(&closest)
    };
    let (mantissa, exp) = decimal.split_once('e').unwrap_or((&decimal, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let mut out = String::new();
    if d < 0.0 {
        out.push('-');
    }
    if (-3..7).contains(&exp) {
        // Number of digits before the decimal point.
        let point = exp + 1;
        if point <= 0 {
            out.push_str("0.");
            out.extend(std::iter::repeat_n('0', (-point) as usize));
            out.push_str(digits);
        } else if point as usize >= digits.len() {
            out.push_str(digits);
            out.extend(std::iter::repeat_n('0', point as usize - digits.len()));
            out.push_str(".0");
        } else {
            let (int, frac) = digits.split_at(point as usize);
            let _ = write!(out, "{int}.{frac}");
        }
    } else {
        let (first, rest) = digits.split_at(1);
        let rest = if rest.is_empty() { "0" } else { rest };
        let _ = write!(out, "{first}.{rest}E{exp}");
    }
    out
}

/// The decimal one unit in the last place above `sci` (in `{:e}` form), e.g. `9.99e3` -> `1.00e4`.
fn next_decimal(sci: &str) -> String {
    let (mantissa, exp) = sci.split_once('e').unwrap_or((sci, "0"));
    let mut exp: i32 = exp.parse().unwrap_or(0);
    let mut digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).collect();
    let mut i = digits.len();
    loop {
        if i == 0 {
            // All nines: 9.99 becomes 10.00, i.e. 1.000 with the next exponent.
            digits.insert(0, b'1');
            digits.pop();
            exp += 1;
            break;
        }
        i -= 1;
        if digits[i] == b'9' {
            digits[i] = b'0';
        } else {
            digits[i] += 1;
            break;
        }
    }
    let (first, rest) = digits.split_at(1);
    format!(
        "{}.{}e{exp}",
        String::from_utf8_lossy(first),
        String::from_utf8_lossy(rest)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_to_string_matches_java() {
        for (d, java) in [
            (1.5, "1.5"),
            (100.0, "100.0"),
            (1e7, "1.0E7"),
            (1e21, "1.0E21"),
            (0.001, "0.001"),
            (0.0001, "1.0E-4"),
            (-2.5e-5, "-2.5E-5"),
            (2e-3, "0.002"),
            (123_456.789, "123456.789"),
            (f64::NAN, "NaN"),
            (f64::NEG_INFINITY, "-Infinity"),
            (-0.0, "-0.0"),
            (5e-324, "4.9E-324"),
            (f64::MAX, "1.7976931348623157E308"),
            (2e23, "2.0E23"),
            (1e23, "1.0E23"),
            (9.999e-4, "9.999E-4"),
            // Powers of two, where the closest decimal does not round-trip.
            (2f64.powi(-44), "5.684341886080802E-14"),
            (2f64.powi(-24), "5.960464477539063E-8"),
            (2f64.powi(-1017), "7.120236347223045E-307"),
        ] {
            assert_eq!(java_double_to_string(d), java, "{d:e}");
        }
    }

    #[test]
    fn normalize_converts_integral_doubles() {
        let long = |d: f64| match LiteralValue::Double(d).normalize() {
            LiteralValue::Long(l) => Some(l),
            _ => None,
        };
        assert_eq!(long(3.0), Some(3));
        assert_eq!(long(-0.0), Some(0));
        assert_eq!(long(0.5), None);
        // 2^63 is the double nearest to Long.MAX_VALUE, so Java accepts it and saturates.
        assert_eq!(long(9.223_372_036_854_776e18), Some(i64::MAX));
        assert_eq!(long(1e19), None);
        assert_eq!(long(f64::INFINITY), None);
        assert_eq!(long(f64::NAN), None);
    }
}
