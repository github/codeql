/// Interprets the text of a string literal segment: resolves escape sequences
/// (whose delimiter is a backslash followed by `pounds` `#` characters, for raw
/// strings) and normalises line endings to `\n`.
///
/// swift-syntax already excludes the quotes, the indentation of multi-line
/// literals, and escaped newlines (line continuations) from segment text.
/// Malformed escape sequences are kept verbatim.
pub(super) fn interpret_string_segment(raw: &str, pounds: usize) -> String {
    let delimiter = format!("\\{}", "#".repeat(pounds));
    let mut result = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        if let Some(escape) = rest.strip_prefix(delimiter.as_str())
            && let Some((value, len)) = interpret_escape(escape)
        {
            result.push_str(&value);
            rest = &escape[len..];
            continue;
        } else if c == '\r' {
            result.push('\n');
            let after = &rest[1..];
            rest = after.strip_prefix('\n').unwrap_or(after);
            continue;
        }
        result.push(c);
        rest = &rest[c.len_utf8()..];
    }
    result
}

/// Interprets the escape sequence at the start of `text` (just after the escape
/// delimiter), returning its value and the number of bytes consumed.
fn interpret_escape(text: &str) -> Option<(String, usize)> {
    let simple = match text.chars().next()? {
        '0' => '\0',
        '\\' => '\\',
        't' => '\t',
        'n' => '\n',
        'r' => '\r',
        '"' => '"',
        '\'' => '\'',
        'u' => {
            let body = text.strip_prefix("u{")?;
            let end = body.as_bytes().iter().take(9).position(|&b| b == b'}')?;
            let digits = &body[..end];
            if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return None;
            }
            let value = char::from_u32(u32::from_str_radix(digits, 16).ok()?)?;
            return Some((value.to_string(), "u{".len() + end + 1));
        }
        _ => return None,
    };
    Some((simple.to_string(), 1))
}

#[cfg(test)]
mod tests {
    use super::interpret_string_segment;

    #[test]
    fn interprets_escape_sequences() {
        assert_eq!(
            interpret_string_segment(r#"a\tb\n\r\"\'\\\0\u{00000041}\u{1F600}"#, 0),
            "a\tb\n\r\"'\\\0A\u{1F600}"
        );
    }

    #[test]
    fn keeps_malformed_escapes() {
        let malformed = r"\q\u{}\u{+41}\u{110000}\u{000000041}\u{41";
        assert_eq!(interpret_string_segment(malformed, 0), malformed);
    }

    #[test]
    fn handles_many_unclosed_unicode_escapes() {
        let malformed = r"\u{".repeat(10_000);
        assert_eq!(interpret_string_segment(&malformed, 0), malformed);
    }

    #[test]
    fn interprets_raw_string_escapes() {
        assert_eq!(
            interpret_string_segment(r"\n \#n \#t \##n \#u{41}", 1),
            "\\n \n \t \\##n A"
        );
        assert_eq!(interpret_string_segment(r"\#n \##n", 2), "\\#n \n");
    }

    #[test]
    fn normalises_line_endings() {
        assert_eq!(interpret_string_segment("a\r\nb\rc\n", 0), "a\nb\nc\n");
    }
}
