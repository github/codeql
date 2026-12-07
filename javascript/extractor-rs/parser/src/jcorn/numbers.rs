//! Number conversions of `com.semmle.jcorn.Parser`.
//!
//! `parse_int` is derived from Mozilla Rhino's `ScriptRuntime.stringToNumber` (Mozilla Public
//! License 2.0), via the Java port; see `../../NOTICE`.

/// Port of com.semmle.jcorn.Parser#parseInt (Rhino's `ScriptRuntime.stringToNumber`) for the
/// radixes it is called with: 8, 10 and 16.
#[allow(clippy::cast_precision_loss)] // the rounded mantissa is at most 2^53
pub(crate) fn parse_int(s: &str, radix: u32) -> f64 {
    let digit = |c: u8| char::from(c).to_digit(radix).unwrap_or(0);
    let digits = s
        .split(|c: char| !c.is_digit(radix))
        .next()
        .unwrap_or_default();
    if digits.is_empty() {
        f64::NAN
    } else if radix == 10 {
        // Accumulating a decimal number >= 2^53 by repeated multiply-add may be inaccurate, so
        // parse the digits as a decimal number instead (Java's `Double.parseDouble`).
        digits.parse().unwrap_or(f64::NAN)
    } else {
        // The number may also be inaccurate for a power-of-two radix. This happens if the addition
        // in value*radix + digit causes a round-down to an even least significant mantissa bit
        // when the first dropped bit is a one. If any of the following digits in the number
        // (which haven't been added in yet) are nonzero then the correct action would have been
        // to round up instead of down. An example of this occurs when reading the number
        // 0x1000000000000081, which rounds to 0x1000000000000000 instead of 0x1000000000000100.
        // So round the bits from the first one bit on to 53 bits, to nearest, ties to even.
        let width = radix.trailing_zeros();
        let mut bits = digits
            .bytes()
            .flat_map(|c| (0..width).rev().map(move |i| digit(c) >> i & 1 == 1))
            .skip_while(|&bit| !bit);
        let mantissa = bits
            .by_ref()
            .take(53)
            .fold(0u64, |m, bit| m << 1 | u64::from(bit));
        let first_dropped = bits.next();
        // The dropped-bit count saturates: from 1,024 dropped bits on, the result is infinite.
        let (dropped, sticky) = bits.fold(
            (i32::from(first_dropped.is_some()), false),
            |(n, sticky), bit| (n.saturating_add(1), sticky | bit),
        );
        let round_up = first_dropped == Some(true) && (mantissa & 1 == 1 || sticky);
        (mantissa + u64::from(round_up)) as f64 * 2f64.powi(dropped)
    }
}

/// Java `Double.valueOf` on the text of a decimal number literal (digits, an optional fraction and
/// an optional exponent); `None` where Java throws `NumberFormatException`.
///
/// Port of com.semmle.jcorn.Parser#parseFloat.
pub(crate) fn parse_float(s: &str) -> Option<f64> {
    // Both Java and Rust round correctly; Rust additionally needs a digit before an exponent.
    let fixed;
    let s = if let Some(rest) = s.strip_prefix('.') {
        fixed = format!("0.{rest}");
        fixed.as_str()
    } else {
        s
    };
    s.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        assert_eq!(parse_int("0123", 8), 83.0);
        assert_eq!(parse_int("9007199254740993", 10), 9_007_199_254_740_992.0);
        assert_eq!(
            parse_int("123456789012345678901", 10),
            123_456_789_012_345_678_901.0
        );
        // Ties round to even; anything above a tie rounds up.
        assert_eq!(parse_int("400000000000000003", 8), 9_007_199_254_740_996.0);
        assert_eq!(
            parse_int("1000000000000081", 16),
            1_152_921_504_606_847_232.0
        );
        assert_eq!(parse_float("1."), Some(1.0));
        assert_eq!(parse_float(".5e1"), Some(5.0));
        assert_eq!(parse_float("1e400"), Some(f64::INFINITY));
        assert_eq!(parse_float("1.5E-3"), Some(0.0015));
        assert!(parse_int("", 10).is_nan());
        let (z, inf, p53) = ("0".repeat(242), f64::INFINITY, 2f64.powi(53));
        assert_eq!(parse_int("0000", 16), 0.0);
        assert_eq!(parse_int("20000000000000", 16), p53);
        // A tie above an odd mantissa rounds up; 2^1024 (1,025 bits) overflows to infinity.
        assert_eq!(parse_int(&format!("{z}20000000000003"), 16), p53 + 4.0);
        assert_eq!(parse_int(&format!("fffffffffffff8{z}"), 16), f64::MAX);
        assert_eq!(parse_int(&format!("fffffffffffffc{z}"), 16), inf);
        assert_eq!(parse_int(&format!("1{}", "0".repeat(256)), 16), inf);
    }
}
