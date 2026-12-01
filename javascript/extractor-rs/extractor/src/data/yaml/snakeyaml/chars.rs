// Derived from SnakeYAML 2.6, org/yaml/snakeyaml/scanner/Constant.java and reader/StreamReader.java (isPrintable),
// Copyright (c) 2008, SnakeYAML, licensed under the Apache License, Version 2.0; see NOTICE.

//! Character classes (port of `org.yaml.snakeyaml.scanner.Constant`) and the few `java.lang`
//! character and number routines whose exact semantics the scanner depends on.

use codeql_js_java::number::parse_int;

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
/// input, returns the length that its `MalformedInputException` reports (verified black-box
/// against the JVM): that of the maximal subpart of the ill-formed sequence, like
/// `Utf8Error::error_len`, or the remaining bytes if the input ends within a sequence, except
/// that the JDK accepts any continuation byte after `0xED` and then rejects the encoded
/// surrogate as a whole.
pub(super) fn java_decode_utf8(bytes: &[u8]) -> Result<String, usize> {
    let error = match std::str::from_utf8(bytes) {
        Ok(s) => return Ok(s.to_owned()),
        Err(error) => error,
    };
    let rest = &bytes[error.valid_up_to()..];
    let continuation = |b: &u8| b & 0xC0 == 0x80;
    Err(match rest {
        [0xED, 0xA0..=0xBF, third, ..] => {
            if continuation(third) {
                3
            } else {
                2
            }
        }
        [0xED, 0xA0..=0xBF] => 2,
        _ => error.error_len().unwrap_or(rest.len()),
    })
}

/// Builds a string like `java.lang.StringBuilder#appendCodePoint`, which can create unpaired
/// surrogates; those become U+FFFD, which is what the TRAP writer's UTF-8 encoder emits for them.
#[derive(Default)]
pub(super) struct JavaStringBuilder {
    text: String,
    high_surrogate: Option<u32>,
}

impl JavaStringBuilder {
    fn flush(&mut self) {
        if self.high_surrogate.take().is_some() {
            self.text.push(char::REPLACEMENT_CHARACTER);
        }
    }

    pub(super) fn push(&mut self, c: char) {
        self.flush();
        self.text.push(c);
    }

    pub(super) fn push_str(&mut self, s: &str) {
        if !s.is_empty() {
            self.flush();
            self.text.push_str(s);
        }
    }

    /// `appendCodePoint` for a valid code point (`0..=0x10FFFF`).
    pub(super) fn push_code_point(&mut self, cp: u32) {
        match cp {
            0xD800..=0xDBFF => {
                self.flush();
                self.high_surrogate = Some(cp);
            }
            0xDC00..=0xDFFF => match self.high_surrogate.take() {
                Some(high) => {
                    let c = 0x10000 + ((high - 0xD800) << 10) + (cp - 0xDC00);
                    self.text
                        .push(char::from_u32(c).unwrap_or(char::REPLACEMENT_CHARACTER));
                }
                None => self.text.push(char::REPLACEMENT_CHARACTER),
            },
            _ => self.push(char::from_u32(cp).unwrap_or(char::REPLACEMENT_CHARACTER)),
        }
    }

    pub(super) fn finish(mut self) -> String {
        self.flush();
        self.text
    }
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

    #[test]
    fn string_builder_pairs_surrogates() {
        let mut b = JavaStringBuilder::default();
        b.push_code_point(0xD83D);
        b.push_code_point(0xDE00);
        b.push_code_point(0xD83D);
        b.push(' ');
        b.push_code_point(0xDE00);
        assert_eq!(b.finish(), "\u{1F600}\u{FFFD} \u{FFFD}");
    }
}
