//! `java.lang.Character#digit` and `java.lang.Integer#parseInt`.

use crate::chars::decimal_digit;

/// Port of `java.lang.Character#digit(int, int)` (and of its `char` overload, for a UTF-16 code
/// unit): the value of a decimal digit or a Latin letter, ASCII or fullwidth, if it is below
/// `radix`.
pub fn digit(c: u32, radix: u32) -> Option<u32> {
    let value = decimal_digit(c).or(match c {
        0x41..=0x5A => Some(c - 0x41 + 10),
        0x61..=0x7A => Some(c - 0x61 + 10),
        0xFF21..=0xFF3A => Some(c - 0xFF21 + 10),
        0xFF41..=0xFF5A => Some(c - 0xFF41 + 10),
        _ => None,
    })?;
    (value < radix).then_some(value)
}

/// Port of `java.lang.Integer#parseInt(String, int)` on the UTF-16 code units of a string; `None`
/// where Java throws `NumberFormatException`.
pub fn parse_int(units: &[u16], radix: u32) -> Option<i32> {
    let (negative, digits) = match units.first() {
        Some(&u) if u == u16::from(b'-') => (true, &units[1..]),
        Some(&u) if u == u16::from(b'+') => (false, &units[1..]),
        _ => (false, units),
    };
    if digits.is_empty() {
        return None;
    }
    let mut value: i64 = 0;
    for &unit in digits {
        value = value * i64::from(radix) + i64::from(digit(u32::from(unit), radix)?);
        if value > i64::from(i32::MAX) + 1 {
            return None;
        }
    }
    let value = if negative { -value } else { value };
    i32::try_from(value).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chars::is_digit;

    fn parse(s: &str, radix: u32) -> Option<i32> {
        parse_int(&s.encode_utf16().collect::<Vec<_>>(), radix)
    }

    #[test]
    fn parses_like_java() {
        assert_eq!(parse("+1", 16), Some(1));
        assert_eq!(parse("-f", 16), Some(-15));
        assert_eq!(parse("\u{FF21}\u{FF11}", 16), Some(161));
        assert_eq!(parse("\u{663}", 10), Some(3));
        assert_eq!(parse("7FFFFFFF", 16), Some(i32::MAX));
        assert_eq!(parse("-80000000", 16), Some(i32::MIN));
        assert_eq!(parse("80000000", 16), None);
        assert_eq!(parse("FFFFFFFF", 16), None);
        assert_eq!(parse("-", 16), None);
        assert_eq!(parse("", 16), None);
        assert_eq!(parse("g", 16), None);
        // Supplementary digits are surrogate pairs, which are not digits.
        assert_eq!(parse("\u{1D7CF}", 10), None);
    }

    #[test]
    fn digits() {
        assert!(is_digit('7'.into()));
        assert!(is_digit(0x1D7FF));
        assert!(!is_digit('a'.into()));
        assert!(!is_digit(0x2F));
        assert_eq!(digit(0x1D7FF, 10), Some(9));
        assert_eq!(digit('z'.into(), 36), Some(35));
        assert_eq!(digit('z'.into(), 16), None);
    }
}
