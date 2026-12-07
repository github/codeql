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
        return f64::NAN;
    }
    let sum = digits
        .bytes()
        .fold(0.0, |sum, c| sum * f64::from(radix) + f64::from(digit(c)));
    if sum < 9_007_199_254_740_992.0 {
        sum
    } else if radix == 10 {
        // If we're accumulating a decimal number and the number is >= 2^53, then the result from
        // the repeated multiply-add above may be inaccurate, so parse the digits as a decimal
        // number instead (Java's `Double.parseDouble`).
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
        let dropped: Vec<bool> = bits.collect();
        let round_up =
            dropped.first() == Some(&true) && (mantissa & 1 == 1 || dropped[1..].contains(&true));
        (mantissa + u64::from(round_up)) as f64 * 2f64.powi(dropped.len() as i32)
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
    }
}
