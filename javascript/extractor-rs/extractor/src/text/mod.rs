//! Reading source text from bytes.

pub mod charset;

pub use charset::Charset;

/// Decodes the contents of a source file: a UTF-8 or UTF-16 byte-order mark selects that encoding
/// (and is dropped), otherwise `default` is used.
///
/// Port of `com.semmle.util.io.WholeIO#readString` (with `#determineCharset`), as used by
/// `com.semmle.js.extractor.FileExtractor` with the configured default encoding. Unlike the Java
/// string, the result cannot hold unpaired surrogates (which only a CESU-8 or UTF-32 default can
/// produce); they become U+FFFD, see `Charset::decode`. `decode_source_utf16` keeps them.
pub fn decode_source(bytes: &[u8], default: Charset) -> String {
    let (charset, rest) = source_charset(bytes, default);
    charset.decode(rest)
}

/// Like `decode_source`, but returns UTF-16 code units exactly like Java's string.
pub fn decode_source_utf16(bytes: &[u8], default: Charset) -> Vec<u16> {
    let (charset, rest) = source_charset(bytes, default);
    charset.decode_utf16(rest)
}

/// Port of `com.semmle.util.io.WholeIO#determineCharset`.
fn source_charset(bytes: &[u8], default: Charset) -> (Charset, &[u8]) {
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => (Charset::UTF_8, rest),
        [0xFE, 0xFF, rest @ ..] => (Charset::UTF_16BE, rest),
        [0xFF, 0xFE, rest @ ..] => (Charset::UTF_16LE, rest),
        _ => (default, bytes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_order_marks_override_the_default() {
        let latin1 = Charset::for_name("latin1").unwrap();
        assert_eq!(decode_source(b"\xEF\xBB\xBFa\xC3\xA9", latin1), "a\u{E9}");
        assert_eq!(decode_source(b"\xFE\xFF\x00a\xFE\xFF", latin1), "a\u{FEFF}");
        assert_eq!(decode_source(b"\xFF\xFEa\x00", latin1), "a");
        assert_eq!(decode_source(b"a\xC3\xA9", latin1), "a\u{C3}\u{A9}");
        // A UTF-32LE byte-order mark is taken for a UTF-16LE one, as in Java.
        let utf32 = Charset::for_name("UTF-32").unwrap();
        assert_eq!(
            decode_source(b"\xFF\xFE\x00\x00a\x00\x00\x00", utf32),
            "\0a\0"
        );
    }

    #[test]
    fn short_inputs_use_the_default() {
        let utf16 = Charset::for_name("UTF-16").unwrap();
        assert_eq!(decode_source(b"", utf16), "");
        assert_eq!(decode_source(b"\xFE", utf16), "\u{FFFD}");
        assert_eq!(decode_source(b"\xEF\xBB", Charset::UTF_8), "\u{FFFD}");
    }

    #[test]
    fn utf16_source_keeps_unpaired_surrogates() {
        let cesu8 = Charset::for_name("CESU-8").unwrap();
        assert_eq!(decode_source(b"\xED\xA0\x80", cesu8), "\u{FFFD}");
        assert_eq!(decode_source_utf16(b"\xED\xA0\x80", cesu8), [0xD800]);
        assert_eq!(decode_source_utf16(b"\xFF\xFEa\x00", cesu8), [0x61]);
    }
}
