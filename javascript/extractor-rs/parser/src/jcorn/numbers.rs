//! Number conversions of `com.semmle.jcorn.Parser`.
//!
//! `string_to_number` is derived from Mozilla Rhino's `ScriptRuntime.stringToNumber` (Mozilla Public
//! License 2.0), via the Java port; see `../../NOTICE`.

/// Port of com.semmle.jcorn.Parser#parseInt.
pub(crate) fn parse_int(s: &str, radix: u32) -> f64 {
    string_to_number(s.as_bytes(), 0, radix)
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

/// Port of com.semmle.jcorn.Parser#stringToNumber (copied from Rhino in Java).
#[allow(clippy::too_many_lines)] // kept close to the Java
fn string_to_number(s: &[u8], mut start: usize, radix: u32) -> f64 {
    let mut digit_max = b'9';
    let mut lower_case_bound = b'a';
    let mut upper_case_bound = b'A';
    let len = s.len();
    if radix < 10 {
        digit_max = b'0' + radix as u8 - 1;
    }
    if radix > 10 {
        lower_case_bound = b'a' + radix as u8 - 10;
        upper_case_bound = b'A' + radix as u8 - 10;
    }
    let mut end = start;
    let mut sum = 0.0;
    let radix_f = f64::from(radix);
    while end < len {
        let c = s[end];
        let new_digit = if (b'0'..=digit_max).contains(&c) {
            c - b'0'
        } else if (b'a'..lower_case_bound).contains(&c) {
            c - b'a' + 10
        } else if (b'A'..upper_case_bound).contains(&c) {
            c - b'A' + 10
        } else {
            break;
        };
        sum = sum * radix_f + f64::from(new_digit);
        end += 1;
    }
    if start == end {
        return f64::NAN;
    }
    if sum >= 9_007_199_254_740_992.0 {
        if radix == 10 {
            // If we're accumulating a decimal number and the number is >= 2^53, then the result from
            // the repeated multiply-add above may be inaccurate, so parse the digits as a decimal
            // number instead (Java's `Double.parseDouble`).
            return std::str::from_utf8(&s[start..end])
                .ok()
                .and_then(|d| d.parse().ok())
                .unwrap_or(f64::NAN);
        } else if matches!(radix, 2 | 4 | 8 | 16 | 32) {
            // The number may also be inaccurate for one of these bases. This happens if the addition
            // in value*radix + digit causes a round-down to an even least significant mantissa bit
            // when the first dropped bit is a one. If any of the following digits in the number
            // (which haven't been added in yet) are nonzero then the correct action would have been
            // to round up instead of down. An example of this occurs when reading the number
            // 0x1000000000000081, which rounds to 0x1000000000000000 instead of 0x1000000000000100.
            #[derive(PartialEq)]
            enum State {
                SkipLeadingZeros,
                FirstExact53Bits,
                AfterBit53,
                ZerosAfter54,
                MixedAfter54,
            }
            let mut bit_shift_in_char = 1;
            let mut digit: i32 = 0;
            let mut state = State::SkipLeadingZeros;
            let mut exact_bits_limit = 53;
            let mut factor = 0.0;
            let mut bit53 = false;
            // bit54 is the 54th bit (the first dropped from the mantissa)
            let mut bit54 = false;
            loop {
                if bit_shift_in_char == 1 {
                    if start == end {
                        break;
                    }
                    digit = i32::from(s[start]);
                    start += 1;
                    if (i32::from(b'0')..=i32::from(b'9')).contains(&digit) {
                        digit -= i32::from(b'0');
                    } else if (i32::from(b'a')..=i32::from(b'z')).contains(&digit) {
                        digit -= i32::from(b'a') - 10;
                    } else {
                        digit -= i32::from(b'A') - 10;
                    }
                    bit_shift_in_char = radix as i32;
                }
                bit_shift_in_char >>= 1;
                let bit = (digit & bit_shift_in_char) != 0;
                match state {
                    State::SkipLeadingZeros => {
                        if bit {
                            exact_bits_limit -= 1;
                            sum = 1.0;
                            state = State::FirstExact53Bits;
                        }
                    }
                    State::FirstExact53Bits => {
                        sum *= 2.0;
                        if bit {
                            sum += 1.0;
                        }
                        exact_bits_limit -= 1;
                        if exact_bits_limit == 0 {
                            bit53 = bit;
                            state = State::AfterBit53;
                        }
                    }
                    State::AfterBit53 => {
                        bit54 = bit;
                        factor = 2.0;
                        state = State::ZerosAfter54;
                    }
                    State::ZerosAfter54 | State::MixedAfter54 => {
                        if state == State::ZerosAfter54 && bit {
                            state = State::MixedAfter54;
                        }
                        factor *= 2.0;
                    }
                }
            }
            match state {
                State::SkipLeadingZeros => sum = 0.0,
                State::FirstExact53Bits | State::AfterBit53 => {
                    // do nothing
                }
                State::ZerosAfter54 => {
                    // x1.1 -> x1 + 1 (round up)
                    // x0.1 -> x0 (round down)
                    if bit54 & bit53 {
                        sum += 1.0;
                    }
                    sum *= factor;
                }
                State::MixedAfter54 => {
                    // x.100...1.. -> x + 1 (round up)
                    // x.0anything -> x (round down)
                    if bit54 {
                        sum += 1.0;
                    }
                    sum *= factor;
                }
            }
        }
        // We don't worry about inaccurate numbers for any other base.
    }
    sum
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
        assert_eq!(parse_float("1."), Some(1.0));
        assert_eq!(parse_float(".5e1"), Some(5.0));
        assert_eq!(parse_float("1e400"), Some(f64::INFINITY));
        assert_eq!(parse_float("1.5E-3"), Some(0.0015));
        assert!(parse_int("", 10).is_nan());
    }
}
