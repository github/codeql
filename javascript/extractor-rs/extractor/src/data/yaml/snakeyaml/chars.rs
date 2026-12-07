// Derived from SnakeYAML 2.6, org/yaml/snakeyaml/scanner/Constant.java and reader/StreamReader.java (isPrintable),
// Copyright (c) 2008, SnakeYAML, licensed under the Apache License, Version 2.0; see NOTICE.

//! Character classes (port of `org.yaml.snakeyaml.scanner.Constant`) and the few `java.lang`
//! character and number routines whose exact semantics the scanner depends on.

use codeql_js_java::number::parse_int;

use crate::text::charset::utf::malformed_utf8_len;

/// Port of `org.yaml.snakeyaml.scanner.Constant`: a set of characters.
#[derive(Clone, Copy)]
pub(super) struct Constant(&'static str);

const ALPHA_S: &str = "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-_";

pub(super) const LINEBR: Constant = Constant("\n\u{85}\u{2028}\u{2029}");
pub(super) const NULL_OR_LINEBR: Constant = Constant("\0\r\n\u{85}\u{2028}\u{2029}");
pub(super) const NULL_BL_LINEBR: Constant = Constant(" \0\r\n\u{85}\u{2028}\u{2029}");
pub(super) const NULL_BL_T_LINEBR: Constant = Constant("\t \0\r\n\u{85}\u{2028}\u{2029}");
pub(super) const ALPHA: Constant = Constant(ALPHA_S);
pub(super) const URI_CHARS: Constant = Constant(
    "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-_-;/?:@&=+$,_.!~*'()[]%",
);

impl Constant {
    pub(super) fn has(self, c: char) -> bool {
        self.0.contains(c)
    }

    pub(super) fn has_no(self, c: char) -> bool {
        !self.has(c)
    }

    pub(super) fn has_or(self, c: char, additional: &str) -> bool {
        self.has(c) || additional.contains(c)
    }

    pub(super) fn has_no_or(self, c: char, additional: &str) -> bool {
        !self.has_or(c, additional)
    }
}

/// Port of `org.yaml.snakeyaml.reader.StreamReader#isPrintable(int)`.
pub(super) fn is_printable(c: char) -> bool {
    matches!(c, '\u{20}'..='\u{7E}' | '\t' | '\n' | '\r' | '\u{85}' | '\u{A0}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}')
}

/// `Integer.parseInt(s, radix)`; `None` where Java throws `NumberFormatException`.
pub(super) fn java_parse_int(s: &str, radix: u32) -> Option<i32> {
    parse_int(&s.encode_utf16().collect::<Vec<_>>(), radix)
}

/// `NumberFormatException.forInputString(s, radix)`'s message.
pub(super) fn number_format_message(s: &str, radix: u32) -> String {
    if radix == 10 {
        format!("For input string: \"{s}\"")
    } else {
        format!("For input string: \"{s}\" under radix {radix}")
    }
}

/// Decodes UTF-8 like a `java.nio` UTF-8 decoder with `CodingErrorAction.REPORT`. On malformed
/// input, returns the length that its `MalformedInputException` reports.
pub(super) fn java_decode_utf8(bytes: &[u8]) -> Result<String, usize> {
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(|e| malformed_utf8_len(&bytes[e.valid_up_to()..], e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_malformed_lengths() {
        assert_eq!(java_decode_utf8(&[0xE2, 0x82]), Err(2));
        assert_eq!(java_decode_utf8(&[0xE2, 0x41]), Err(1));
        assert_eq!(java_decode_utf8(&[0xE2, 0x82, 0x41]), Err(2));
        assert_eq!(java_decode_utf8(&[0xED, 0xA0, 0x80]), Err(3));
        assert_eq!(java_decode_utf8(&[0xED, 0xA0, 0x41]), Err(2));
        assert_eq!(java_decode_utf8(&[0xED, 0xA0]), Err(2));
        assert_eq!(java_decode_utf8(&[0xC0, 0x80]), Err(1));
        assert_eq!(java_decode_utf8(&[0xF0, 0x9F, 0x98]), Err(3));
        assert_eq!(java_decode_utf8(&[0xF0, 0x9F, 0x98, 0x41]), Err(3));
        assert_eq!(
            java_decode_utf8(&[0xE2, 0x82, 0xAC]),
            Ok("\u{20AC}".to_owned())
        );
    }
}
