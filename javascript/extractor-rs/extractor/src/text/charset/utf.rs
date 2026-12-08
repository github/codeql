//! Hand-written decoders for the Unicode encodings, matching the JVM's replacement of malformed
//! input. Their behaviour is pinned by the differential tests in `tests/charset.rs`.

use super::{Bom, Endian, Sink};

const REPLACEMENT: char = char::REPLACEMENT_CHARACTER;

fn is_continuation(b: u8) -> bool {
    b & 0xC0 == 0x80
}

/// The length of the malformed prefix of a three-byte sequence (`b3` is a continuation byte if
/// the caller has not seen it yet).
fn malformed3(b1: u8, b2: u8, b3: u8) -> Option<usize> {
    if (b1 == 0xE0 && b2 & 0xE0 == 0x80) || !is_continuation(b2) {
        Some(1)
    } else if !is_continuation(b3) {
        Some(2)
    } else {
        None
    }
}

/// The length of the malformed sequence at the start of `rest`, where validation failed with `e`,
/// that the JDK's UTF-8 decoder reports (verified black-box against the JVM), and replaces with
/// one U+FFFD: that of the maximal subpart of the ill-formed sequence (`e.error_len()`), or the
/// remaining bytes if the input ends within a sequence, except that the JDK accepts any
/// continuation byte after `0xED` and then rejects the encoded surrogate as a whole.
pub(crate) fn malformed_utf8_len(rest: &[u8], e: std::str::Utf8Error) -> usize {
    match rest {
        [0xED, 0xA0..=0xBF, third, ..] => 2 + usize::from(is_continuation(*third)),
        [0xED, 0xA0..=0xBF] => 2,
        _ => e.error_len().unwrap_or(rest.len()),
    }
}

/// Decodes UTF-8 like a `java.nio` UTF-8 decoder with `CodingErrorAction.REPORT`. On malformed
/// input, returns the message of its `MalformedInputException`.
pub(crate) fn java_decode_utf8(bytes: &[u8]) -> Result<&str, String> {
    std::str::from_utf8(bytes).map_err(|e| {
        let len = malformed_utf8_len(&bytes[e.valid_up_to()..], e);
        format!("Input length = {len}")
    })
}

/// Port of the observable behaviour of `sun.nio.cs.UTF_8` as used by `new String(bytes, charset)`.
pub(super) fn decode_utf8(bytes: &[u8], out: &mut Vec<u16>) {
    let mut rest = bytes;
    loop {
        match std::str::from_utf8(rest) {
            Ok(s) => return out.extend(s.encode_utf16()),
            Err(e) => {
                let (valid, malformed) = rest.split_at(e.valid_up_to());
                // The prefix is valid by construction.
                out.extend(std::str::from_utf8(valid).unwrap_or("").encode_utf16());
                out.push_char(REPLACEMENT);
                rest = &malformed[malformed_utf8_len(malformed, e)..];
            }
        }
    }
}

/// Decodes CESU-8, which has no four-byte sequences and allows encoded surrogates.
///
/// Port of the observable behaviour of `sun.nio.cs.CESU_8` as used by `new String(bytes, charset)`.
pub(super) fn decode_cesu8(bytes: &[u8], out: &mut Vec<u16>) {
    let n = bytes.len();
    let mut i = 0;
    while i < n {
        let b1 = bytes[i];
        let rem = n - i;
        let at = |k: usize| bytes.get(i + k).copied().unwrap_or(0x80);
        match b1 {
            0x00..=0x7F => {
                out.push_char(char::from(b1));
                i += 1;
            }
            0xC2..=0xDF => {
                if rem < 2 {
                    out.push_char(REPLACEMENT);
                    i = n;
                } else if !is_continuation(bytes[i + 1]) {
                    out.push_char(REPLACEMENT);
                    i += 1;
                } else {
                    let c = (u32::from(b1 & 0x1F) << 6) | u32::from(bytes[i + 1] & 0x3F);
                    out.push(c as u16);
                    i += 2;
                }
            }
            0xE0..=0xEF => {
                // A truncated sequence at the end of input is one malformed sequence unless its
                // known bytes are already malformed.
                if let Some(len) = malformed3(b1, at(1), at(2)).filter(|&l| l < rem) {
                    out.push_char(REPLACEMENT);
                    i += len;
                } else if rem < 3 {
                    out.push_char(REPLACEMENT);
                    i = n;
                } else {
                    let c = (u32::from(b1 & 0x0F) << 12)
                        | (u32::from(bytes[i + 1] & 0x3F) << 6)
                        | u32::from(bytes[i + 2] & 0x3F);
                    out.push(c as u16);
                    i += 3;
                }
            }
            _ => {
                out.push_char(REPLACEMENT);
                i += 1;
            }
        }
    }
}

fn read_u16(b: &[u8], endian: Endian) -> u16 {
    match endian {
        Endian::Big => u16::from_be_bytes([b[0], b[1]]),
        Endian::Little => u16::from_le_bytes([b[0], b[1]]),
    }
}

fn read_u32(b: &[u8], endian: Endian) -> u32 {
    match endian {
        Endian::Big => u32::from_be_bytes([b[0], b[1], b[2], b[3]]),
        Endian::Little => u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
    }
}

/// Port of the observable behaviour of `sun.nio.cs.UnicodeDecoder` (UTF-16 variants).
pub(super) fn decode_utf16(bytes: &[u8], bom: Bom, mut endian: Endian, out: &mut Vec<u16>) {
    let mut rest = bytes;
    if bom == Bom::Detect {
        match rest {
            [0xFE, 0xFF, tail @ ..] => {
                endian = Endian::Big;
                rest = tail;
            }
            [0xFF, 0xFE, tail @ ..] => {
                endian = Endian::Little;
                rest = tail;
            }
            _ => {}
        }
    }
    loop {
        match rest.len() {
            0 => return,
            1 => {
                out.push_char(REPLACEMENT);
                return;
            }
            _ => {}
        }
        let c = read_u16(rest, endian);
        match c {
            0xD800..=0xDBFF => {
                if rest.len() < 4 {
                    out.push_char(REPLACEMENT);
                    return;
                }
                let c2 = read_u16(&rest[2..], endian);
                if (0xDC00..=0xDFFF).contains(&c2) {
                    out.push(c);
                    out.push(c2);
                } else {
                    // The JVM skips the unit after an unpaired high surrogate, too.
                    out.push_char(REPLACEMENT);
                }
                rest = &rest[4..];
            }
            0xDC00..=0xDFFF => {
                out.push_char(REPLACEMENT);
                rest = &rest[2..];
            }
            _ => {
                out.push(c);
                rest = &rest[2..];
            }
        }
    }
}

/// Port of the observable behaviour of `sun.nio.cs.UTF_32Coder`. Surrogate code points decode to
/// (possibly unpaired) surrogate code units.
pub(super) fn decode_utf32(bytes: &[u8], bom: Bom, mut endian: Endian, out: &mut Vec<u16>) {
    let mut rest = bytes;
    let (be, le) = ([0, 0, 0xFE, 0xFF], [0xFF, 0xFE, 0, 0]);
    if rest.len() >= 4 {
        let head = &rest[..4];
        let detected = match bom {
            Bom::Detect if head == be => Some(Endian::Big),
            Bom::Detect if head == le => Some(Endian::Little),
            Bom::Skip if head == be && endian == Endian::Big => Some(Endian::Big),
            Bom::Skip if head == le && endian == Endian::Little => Some(Endian::Little),
            _ => None,
        };
        if let Some(e) = detected {
            endian = e;
            rest = &rest[4..];
        }
    }
    while !rest.is_empty() {
        if rest.len() < 4 {
            out.push_char(REPLACEMENT);
            return;
        }
        let c = read_u32(rest, endian);
        match c {
            0..=0xFFFF => out.push(c as u16),
            _ => out.push_char(char::from_u32(c).unwrap_or(REPLACEMENT)),
        }
        rest = &rest[4..];
    }
}

#[cfg(test)]
mod tests {
    use super::super::Charset;
    use super::java_decode_utf8;

    fn units(name: &str, bytes: &[u8]) -> Vec<u16> {
        Charset::for_name(name).unwrap().decode_utf16(bytes)
    }

    // Expected values observed with the JVM's `new String(bytes, charset)`.
    #[test]
    fn utf8_replacement() {
        assert_eq!(units("UTF-8", b"\xED\xA0\x80"), [0xFFFD]);
        assert_eq!(units("UTF-8", b"\xC0\x80"), [0xFFFD, 0xFFFD]);
        assert_eq!(units("UTF-8", b"\xE0\x80\x80"), [0xFFFD; 3]);
        assert_eq!(units("UTF-8", b"\xF0\x90\x80"), [0xFFFD]);
        assert_eq!(units("UTF-8", b"\xF4\x90\x80\x80"), [0xFFFD; 4]);
        assert_eq!(units("UTF-8", b"\xF0\x90\x80\x80"), [0xD800, 0xDC00]);
        assert_eq!(units("CESU-8", b"\xF0\x90\x80\x80"), [0xFFFD; 4]);
        assert_eq!(units("CESU-8", b"\xED\xB0\x80"), [0xDC00]);
    }

    #[test]
    fn java_utf8_malformed_lengths() {
        let len = |bytes: &[u8]| java_decode_utf8(bytes).unwrap_err();
        assert_eq!(len(&[0xE2, 0x82]), "Input length = 2");
        assert_eq!(len(&[0xE2, 0x41]), "Input length = 1");
        assert_eq!(len(&[0xE2, 0x82, 0x41]), "Input length = 2");
        assert_eq!(len(&[0xED, 0xA0, 0x80]), "Input length = 3");
        assert_eq!(len(&[0xED, 0xA0, 0x41]), "Input length = 2");
        assert_eq!(len(&[0xED, 0xA0]), "Input length = 2");
        assert_eq!(len(&[0xC0, 0x80]), "Input length = 1");
        assert_eq!(len(&[0xF0, 0x9F, 0x98]), "Input length = 3");
        assert_eq!(len(&[0xF0, 0x9F, 0x98, 0x41]), "Input length = 3");
        assert_eq!(java_decode_utf8(&[0xE2, 0x82, 0xAC]), Ok("\u{20AC}"));
    }

    #[test]
    fn utf16_replacement_and_byte_order_marks() {
        assert_eq!(units("UTF-16", b"\xFF\xFEA\0"), [0x41]);
        assert_eq!(units("UTF-16", b"\0A\xFE\xFF"), [0x41, 0xFEFF]);
        assert_eq!(units("UTF-16BE", b"\xFE\xFF"), [0xFEFF]);
        assert_eq!(units("x-UTF-16LE-BOM", b"\xFE\xFF\0A"), [0x41]);
        assert_eq!(units("UTF-16", b"\xD8\0\0A"), [0xFFFD]);
        assert_eq!(units("UTF-16", b"\xDC\0\0A"), [0xFFFD, 0x41]);
        assert_eq!(units("UTF-16", b"\xD8\0\xDC"), [0xFFFD]);
    }

    #[test]
    fn utf32_replacement_and_byte_order_marks() {
        assert_eq!(units("UTF-32", b"\xFF\xFE\0\0A\0\0\0"), [0x41]);
        assert_eq!(units("UTF-32BE", b"\xFF\xFE\0\0A\0\0\0"), [0xFFFD, 0xFFFD]);
        assert_eq!(units("UTF-32LE", b"\xFF\xFE\0\0A\0\0\0"), [0x41]);
        assert_eq!(units("UTF-32", b"\0\0\xD8\0"), [0xD800]);
        assert_eq!(units("UTF-32", b"\0\0\0A\0"), [0x41, 0xFFFD]);
    }
}
