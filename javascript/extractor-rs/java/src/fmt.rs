//! Java's `Float.toString` and `Double.toString` (JDK 19+), as used for TRAP values (`TrapWriter`
//! serialises floating-point tuple values via `Number.toString()`) and literal string values.

use std::fmt::Write;

/// Port of `java.lang.Double#toString(double)`.
pub fn double_to_string(d: f64) -> String {
    let mut out = String::new();
    if !special(d, &mut out) {
        let shortest = format!("{:e}", d.abs());
        let closest = format!("{:.*e}", precision(&shortest), d.abs());
        let decimal = if closest.parse() == Ok(d.abs()) {
            closest
        } else {
            next_decimal(&closest)
        };
        render(&decimal, d < 0.0, &mut out);
    }
    out
}

/// Port of `java.lang.Float#toString(float)`.
pub fn float_to_string(f: f32) -> String {
    let mut out = String::new();
    if !special(f64::from(f), &mut out) {
        let shortest = format!("{:e}", f.abs());
        let closest = format!("{:.*e}", precision(&shortest), f.abs());
        let decimal = if closest.parse() == Ok(f.abs()) {
            closest
        } else {
            next_decimal(&closest)
        };
        render(&decimal, f < 0.0, &mut out);
    }
    out
}

/// Writes NaN, infinities and zeros, returning whether `d` was one of them.
fn special(d: f64, out: &mut String) -> bool {
    let negative = d.is_sign_negative();
    let text = if d.is_nan() {
        "NaN"
    } else if d.is_infinite() {
        if negative { "-Infinity" } else { "Infinity" }
    } else if d == 0.0 {
        if negative { "-0.0" } else { "0.0" }
    } else {
        return false;
    };
    out.push_str(text);
    true
}

/// Java renders the shortest decimal that round-trips, but with at least two significant digits,
/// choosing the closest two-digit decimal when one digit would suffice. `{:.*e}` gives the closest
/// decimal of a given length, so we ask for `max(n, 2)` digits where `n` is the shortest length.
/// At powers of two the gap to the next smaller value is half the gap to the next larger one, so
/// the closest decimal may lie below the rounding interval; Java then takes the closest one that
/// round-trips, which is the next decimal up (see [`next_decimal`]).
fn precision(shortest: &str) -> usize {
    let mantissa = shortest.split_once('e').map_or(shortest, |(m, _)| m);
    let digits = mantissa.bytes().filter(u8::is_ascii_digit).count();
    digits.max(2) - 1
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

/// Renders `d.ddde±x` (from `{:e}`) in Java's layout: plain notation for `1e-3 <= |x| < 1e7`,
/// computerised scientific notation (`d.dddEx`) otherwise.
fn render(sci: &str, negative: bool, out: &mut String) {
    let (mantissa, exp) = sci.split_once('e').unwrap_or((sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    if negative {
        out.push('-');
    }
    if (-3..7).contains(&exp) {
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
            out.push_str(int);
            out.push('.');
            out.push_str(frac);
        }
    } else {
        let (first, rest) = digits.split_at(1);
        let _ = write!(
            out,
            "{first}.{}E{exp}",
            if rest.is_empty() { "0" } else { rest }
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(x: f64) -> String {
        double_to_string(x)
    }

    fn f(x: f32) -> String {
        float_to_string(x)
    }

    // Expected values produced by the JDK 25 bundled with the CodeQL CLI.
    #[test]
    fn doubles() {
        let cases: &[(f64, &str)] = &[
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (1.0, "1.0"),
            (0.1, "0.1"),
            (1e7, "1.0E7"),
            (9_999_999.0, "9999999.0"),
            (0.001, "0.001"),
            (9.999e-4, "9.999E-4"),
            (1e21, "1.0E21"),
            (1e23, "1.0E23"),
            (5e-324, "4.9E-324"),
            (f64::MAX, "1.7976931348623157E308"),
            (f64::NAN, "NaN"),
            (f64::INFINITY, "Infinity"),
            (f64::NEG_INFINITY, "-Infinity"),
            (123_456_789_012_345_680.0, "1.2345678901234568E17"),
            (100.0, "100.0"),
            (-2.5e-7, "-2.5E-7"),
            (1.5, "1.5"),
            (0.0001, "1.0E-4"),
            (123_456.789, "123456.789"),
            (2e23, "2.0E23"),
            // Powers of two, where the closest decimal does not round-trip.
            (2f64.powi(-44), "5.684341886080802E-14"),
            (2f64.powi(-24), "5.960464477539063E-8"),
            (2f64.powi(-1017), "7.120236347223045E-307"),
        ];
        for (x, expected) in cases {
            assert_eq!(d(*x), *expected, "{x:e}");
        }
    }

    #[test]
    fn floats() {
        let cases: &[(u32, &str)] = &[
            (0x0000_0000, "0.0"),
            (0x8000_0000, "-0.0"),
            (0x3dcc_cccd, "0.1"),
            (0x4b18_9680, "1.0E7"),
            (0x4b18_967f, "9999999.0"),
            (0x3a83_126f, "0.001"),
            (0x3a83_0f14, "9.999E-4"),
            (0x0000_0001, "1.4E-45"),
            (0x0080_0000, "1.1754944E-38"),
            (0x7f7f_ffff, "3.4028235E38"),
            (0x4b80_0000, "1.6777216E7"),
            (0x47f1_2065, "123456.79"),
            (0xbb0f_1799, "-0.0021834134"),
            (0x3d91_eb15, "0.071249165"),
            (0x565a_475b, "6.0E13"),
            (0x6b00_0000, "1.5474251E26"),
        ];
        for (bits, expected) in cases {
            assert_eq!(f(f32::from_bits(*bits)), *expected, "{bits:#x}");
        }
    }
}
