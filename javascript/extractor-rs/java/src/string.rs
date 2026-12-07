//! `java.lang.String#trim` and the `\s` character class of `java.util.regex`.

/// `String#trim`: strips the characters up to and including U+0020 from both ends.
pub fn trim(s: &str) -> &str {
    s.trim_matches(|c| c <= ' ')
}

/// `String#trim` on the UTF-16 code units of a string, or on the bytes of UTF-8 text (whose bytes
/// up to 0x20 are exactly the characters up to U+0020).
pub fn trim_units<T: Copy + Into<u32>>(s: &[T]) -> &[T] {
    let keep = |c: &T| (*c).into() > 0x20;
    let start = s.iter().position(keep).unwrap_or(s.len());
    let end = s.iter().rposition(keep).map_or(start, |i| i + 1);
    &s[start..end]
}

/// A Java `String` as Java prints it (to a log, `System.err` or the source archive): unpaired
/// surrogates become `?` (TRAP strings have U+FFFD instead).
pub fn jstring(units: &[u16]) -> String {
    char::decode_utf16(units.iter().copied())
        .map(|c| c.unwrap_or('?'))
        .collect()
}

/// `\s` in a `java.util.regex` pattern without `UNICODE_CHARACTER_CLASS`: `[ \t\n\x0B\f\r]`.
pub fn is_regex_space(c: impl Into<u32>) -> bool {
    matches!(c.into(), 0x20 | 0x09..=0x0D)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_control_characters_but_not_unicode_spaces() {
        assert_eq!(trim("\0\u{1F} a b\x7F\u{A0} "), "a b\x7F\u{A0}");
        let units: Vec<u16> = "\u{2003}\t a \u{1}".encode_utf16().collect();
        assert_eq!(trim_units(&units), &units[..4]);
        assert_eq!(trim_units(b" \x01 "), b"");
    }

    #[test]
    fn regex_space_is_ascii_only() {
        assert!("\t\n\x0B\x0C\r ".chars().all(is_regex_space));
        assert!(
            !"\x08\x0E\u{1C}\u{85}\u{A0}\u{2028}"
                .chars()
                .any(is_regex_space)
        );
    }
}
