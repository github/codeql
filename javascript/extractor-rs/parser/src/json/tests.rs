use super::*;

fn parse(src: &str) -> Result<JsonValue> {
    parse_value(&src.encode_utf16().collect::<Vec<_>>())
}

fn literal(src: &str) -> LiteralValue {
    match parse(src) {
        Ok(JsonValue::Literal(l)) => l.value,
        Ok(_) => panic!("expected a literal for {src:?}"),
        Err(e) => panic!("expected a literal for {src:?}, got {e:?}"),
    }
}

/// The message and `line:column` of a syntax error.
fn error(src: &str) -> (String, String) {
    match parse(src) {
        Err(JsonError::Syntax(e)) => (e.message().to_owned(), e.position.to_string()),
        Err(e) => panic!("expected a syntax error for {src:?}, got {e:?}"),
        Ok(_) => panic!("expected a syntax error for {src:?}"),
    }
}

/// The crash of a parse, if any.
fn crash(src: &str) -> Option<Crash> {
    match parse(src) {
        Err(JsonError::Crash(c)) => Some(c),
        _ => None,
    }
}

fn err(msg: &str, pos: &str) -> (String, String) {
    (msg.to_owned(), pos.to_owned())
}

#[test]
fn locations_count_utf16_units_and_crlf_once() {
    let Ok(JsonValue::Array(a)) = parse("[\"😀\",\r\n 1]") else {
        panic!()
    };
    let s = a.elements[0].loc();
    assert_eq!((s.start.column, s.end.column, s.end.offset), (1, 5, 5));
    let n = a.elements[1].loc();
    assert_eq!((n.start.line, n.start.column, n.start.offset), (2, 1, 9));
    // A lone CR is a line break; the CR of a CRLF only advances the column.
    let Ok(JsonValue::Array(a)) = parse("[\r1]") else {
        panic!()
    };
    assert_eq!(a.elements[0].loc().start.line, 2);
}

#[test]
fn accepts_comments_trailing_commas_and_duplicate_keys() {
    let Ok(JsonValue::Object(o)) = parse("/* c */ {\"a\": [1,], // x\n \"a\": 2,}") else {
        panic!()
    };
    assert_eq!(o.properties.len(), 2);
    assert_eq!(o.loc.start.offset, 8);
}

#[test]
fn numbers_follow_java() {
    assert_eq!(literal("-0"), LiteralValue::Long(0));
    assert_eq!(literal("1.0"), LiteralValue::Long(1));
    assert_eq!(literal("1e2"), LiteralValue::Long(100));
    assert_eq!(literal("0.5"), LiteralValue::Double(0.5));
    assert_eq!(literal("1e19"), LiteralValue::Double(1e19));
    assert_eq!(literal("1e400"), LiteralValue::Double(f64::INFINITY));
    // 2^63 saturates to Long.MAX_VALUE, which compares equal as a double.
    assert_eq!(literal("9223372036854775808"), LiteralValue::Long(i64::MAX));
}

#[test]
fn number_match_may_start_later() {
    // `Matcher#find` skips to the first `5`; the literal keeps the source text `-`.
    let Ok(JsonValue::Array(a)) = parse("[-,5]") else {
        panic!()
    };
    let JsonValue::Literal(l) = &a.elements[0] else {
        panic!()
    };
    assert_eq!(l.value, LiteralValue::Long(5));
    assert_eq!((l.loc.start.offset, l.loc.end.offset), (1, 2));
    assert_eq!(error("[-]"), err("Invalid number literal", "1:1"));
    assert_eq!(error("01"), err("Expected end of input", "1:0"));
}

#[test]
fn string_escapes_follow_java() {
    let s = |src: &str| match literal(src) {
        LiteralValue::String(s) => s,
        other => panic!("{other:?}"),
    };
    assert_eq!(s(r#""a\"\\\/\b\f\n\r\t""#), "a\"\\/\u{8}\u{c}\n\r\t");
    // `Integer.parseInt` accepts a sign and non-ASCII digits.
    assert_eq!(s("\"\\u+041\\u-000\\u\u{FF11}\u{FF21}BC\""), "A\0\u{1ABC}");
    // A replacement character after a backslash maps to the next table entry.
    assert_eq!(s("\"\\\u{8}\""), "n");
    assert_eq!(s("\"\\\u{c}\""), "r");
    // Unpaired surrogates become U+FFFD; escaped pairs combine.
    assert_eq!(s(r#""\ud83d\ude00\ud800""#), "😀\u{FFFD}");
    assert_eq!(crash("\"\\\t\""), Some(Crash::EscapeTableOverrun));
    assert_eq!(error(r#""\u-001""#), err("Invalid character escape", "1:2"));
    assert_eq!(error(r#""\u12"#), err("Invalid character escape", "1:2"));
    assert_eq!(
        error(r#""\x""#),
        err("Unexpected character in string literal", "1:2")
    );
    assert_eq!(
        error("\"a\nb\""),
        err("String contains control character", "2:-1")
    );
    assert_eq!(error(r#""ab"#), err("Unterminated string literal", "1:2"));
}

#[test]
fn errors_match_java() {
    assert_eq!(error(""), err("Unexpected token", "1:-1"));
    assert_eq!(error("{"), err("Unexpected token", "1:1"));
    assert_eq!(error("{\"a\" 1}"), err("Expected : found 1", "1:5"));
    assert_eq!(error("tru("), err("Expected e found", "1:3"));
    assert_eq!(error("[1 2]"), err("Missing comma in array literal", "1:2"));
    assert_eq!(
        error("[1,,2]"),
        err("Omitted elements are not allowed in JSON.", "1:3")
    );
    assert_eq!(error("[1"), err("Unterminated array literal", "1:1"));
    assert_eq!(
        error("{,}"),
        err("Unexpected comma in object literal", "1:1")
    );
    assert_eq!(
        error("{\"a\":1 \"b\":2}"),
        err("Missing comma in object literal", "1:7")
    );
    assert_eq!(error("/* x"), err("Unterminated comment", "1:3"));
    // `peek` cannot tell U+FFFF from the end of the input.
    assert_eq!(error("/*\u{FFFF}*/1"), err("Unterminated comment", "1:1"));
    assert_eq!(error("1 // \u{FFFF}"), err("Expected end of input", "1:4"));
}

#[test]
fn nesting_beyond_max_depth_crashes_like_java() {
    let nested = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
    // Java's observed maxima with a warm JIT.
    assert!(parse(&nested(74_413)).is_ok());
    let objects = |n: usize| format!("{}1{}", "{\"a\":".repeat(n), "}".repeat(n));
    assert!(parse(&objects(84_375)).is_ok());
    assert!(parse(&nested(MAX_DEPTH)).is_ok());
    assert_eq!(crash(&nested(MAX_DEPTH + 1)), Some(Crash::StackOverflow));
}
