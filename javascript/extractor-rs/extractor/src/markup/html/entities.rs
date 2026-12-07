//! Character references in attribute values.
//!
//! Clean-room reimplementation of the attribute value decoding observed in the Java extractor's
//! HTML parser (derived only from black-box observations of its output).

use codeql_js_parser::html_entities::lookup;

/// Decodes the character references in a raw attribute value.
pub(super) fn decode_attribute_value(raw: &[u16]) -> Vec<u16> {
    decode(raw, true)
}

/// Decodes the character references in text. Unlike in attribute values, hexadecimal references
/// need a `;`.
pub(super) fn decode_text(raw: &[u16]) -> Vec<u16> {
    decode(raw, false)
}

fn decode(raw: &[u16], in_attribute: bool) -> Vec<u16> {
    let mut out = Vec::with_capacity(raw.len());
    let mut pos = 0;
    while pos < raw.len() {
        let reference = if raw[pos] != u16::from(b'&') {
            None
        } else if raw.get(pos + 1) == Some(&u16::from(b'#')) {
            numeric_reference(raw, pos + 2, in_attribute)
        } else {
            named_reference(raw, pos + 1)
        };
        if let Some((code_point, next)) = reference {
            push_code_point(&mut out, code_point);
            pos = next;
        } else {
            out.push(raw[pos]);
            pos += 1;
        }
    }
    out
}

/// The code point of `&#ddd;` or `&#xhhh;` whose digits start at `start`, and the offset after
/// the reference. The `;` is optional, except for hexadecimal references outside attributes.
fn numeric_reference(raw: &[u16], start: usize, in_attribute: bool) -> Option<(u32, usize)> {
    let hex = matches!(raw.get(start), Some(&x) if x == u16::from(b'x') || x == u16::from(b'X'));
    let digits_start = if hex { start + 1 } else { start };
    let radix = if hex { 16 } else { 10 };
    let mut end = digits_start;
    // Saturates just above the largest code point; larger values behave alike.
    let mut code_point: u32 = 0;
    while let Some(digit) = raw
        .get(end)
        .and_then(|&unit| char::from_u32(u32::from(unit)))
        .and_then(|ch| ch.to_digit(radix))
    {
        code_point = (code_point * radix + digit).min(0x11_0000);
        end += 1;
    }
    if end == digits_start {
        return None;
    }
    let semicolon = raw.get(end) == Some(&u16::from(b';'));
    if hex && !semicolon && !in_attribute {
        return None;
    }
    if code_point > 0x10_FFFF {
        if !semicolon {
            return None;
        }
        code_point = 0xFFFF;
    }
    Some((code_point, if semicolon { end + 1 } else { end }))
}

/// The code point of `&name;` (the `;` is optional for code points up to 255) whose name starts at
/// `start`, and the offset after the reference.
fn named_reference(raw: &[u16], start: usize) -> Option<(u32, usize)> {
    let len = raw[start..]
        .iter()
        .take_while(|&&unit| unit < 0x80 && (unit as u8).is_ascii_alphanumeric())
        .count();
    let end = start + len;
    let name: String = raw[start..end]
        .iter()
        .map(|&unit| char::from(unit as u8))
        .collect();
    let code_point = lookup(&name).or_else(|| lookup(&name.to_ascii_lowercase()))?;
    let semicolon = raw.get(end) == Some(&u16::from(b';'));
    if semicolon {
        Some((u32::from(code_point), end + 1))
    } else if code_point <= 255 {
        Some((u32::from(code_point), end))
    } else {
        None
    }
}

/// Appends a code point as UTF-16; U+00A0 becomes a space and surrogate code points are kept as
/// single units.
fn push_code_point(out: &mut Vec<u16>, cp: u32) {
    if cp == 0xA0 {
        out.push(u16::from(b' '));
    } else if let Some(ch) = char::from_u32(cp) {
        let mut buf = [0; 2];
        out.extend_from_slice(ch.encode_utf16(&mut buf));
    } else {
        // A surrogate code point (the only values <= 0x10FFFF that are not `char`s).
        out.push(cp as u16);
    }
}

#[cfg(test)]
mod tests {
    use super::{decode_attribute_value, decode_text};

    fn decode(s: &str) -> String {
        let units: Vec<u16> = s.encode_utf16().collect();
        String::from_utf16_lossy(&decode_attribute_value(&units))
    }

    #[test]
    fn numeric_references() {
        assert_eq!(decode("&#65;&#x42;&#X43&#065 ;"), "ABCA ;");
        assert_eq!(decode("&#;&#x;&#"), "&#;&#x;&#");
        assert_eq!(decode("&#160;&#x1F600;"), " \u{1F600}");
        assert_eq!(decode("&#1114112;&#99999999999"), "\u{FFFF}&#99999999999");
        // Surrogate code points stay single units.
        let units: Vec<u16> = "&#xD800;".encode_utf16().collect();
        assert_eq!(decode_attribute_value(&units), [0xD800]);
    }

    #[test]
    fn text_references() {
        let decode = |s: &str| {
            let units: Vec<u16> = s.encode_utf16().collect();
            String::from_utf16_lossy(&decode_text(&units))
        };
        assert_eq!(
            decode("&#x41;&#x41&#X41g&#65z&copy=4"),
            "A&#x41&#X41gAz\u{A9}=4"
        );
    }

    #[test]
    fn named_references() {
        assert_eq!(
            decode("&amp;&AMP;&Darr;&Prime;&apos"),
            "&&\u{2193}\u{2033}'"
        );
        assert_eq!(
            decode("&copy=4&lt=5&TRADE&trade;"),
            "\u{A9}=4<=5&TRADE\u{2122}"
        );
        assert_eq!(
            decode("&nbsp;&notit;&ampz&NewLine;&"),
            " &notit;&ampz&NewLine;&"
        );
    }
}
