//! Unit tests of the jcorn port; differential tests against Java dumps are in `tests/jcorn.rs`.

use std::sync::Arc;

use codeql_js_ast::dump::to_json;

use super::{Config, SourceType, parse};

fn dump(src: &str) -> String {
    let result = parse(
        &Config::new(true),
        SourceType::Script,
        ".js",
        Arc::from(src),
    )
    .expect("no crash");
    to_json(&result)
}

#[test]
fn parses_shorthand_property() {
    let d = dump("x = {a}\n");
    assert!(d.contains("\"rawValue\":{\"$ref\":0}"), "{d}");
}

#[test]
fn parses_decimal_literals() {
    let d = dump("x = [.2_5e2, .1e400, 1., 1.5E-3];\n");
    let want = [
        r#""Long":"25""#,
        r#""Long":"1""#,
        r#""Double":"7ff0000000000000""#,
        r#""Double":"3f589374bc6a7efa""#,
    ];
    assert!(want.iter().all(|v| d.contains(v)), "{d}");
}

#[test]
fn decodes_octal_escapes() {
    // Up to three digits in all (two if the first is 4-7); a template allows only `\0`.
    let d = dump("x = ['\\08\\0123\\1234\\2777\\3777\\4777\\5\\67\\777', `\\08${y}\\1`];\n");
    let want = [
        r#""value":{"String":"\u00008\u000a3S4\u00bf7\u00ff7'77\u00057?7"}"#,
        r#""cooked":{"String":"\u00008"}"#,
        r#""cooked":null"#,
    ];
    assert!(want.iter().all(|v| d.contains(v)), "{d}");
}

/// Parses `src` on a thread with the stack the parser needs; whether it has an AST.
pub(super) fn parse_deep(
    source_type: SourceType,
    extension: &'static str,
    src: String,
) -> Result<bool, super::StackOverflow> {
    std::thread::Builder::new()
        .stack_size(super::STACK_SIZE)
        .spawn(move || {
            parse(&Config::new(true), source_type, extension, Arc::from(src))
                .map(|r| r.root.is_some())
        })
        .expect("spawn")
        .join()
        .expect("join")
}

/// Nesting as deep as Java parses with `-Xss16m` and a warm JIT (the deepest it gets).
#[test]
fn nesting_at_java_depth_parses() {
    let nest = |open: &str, inner: &str, close: &str, n: usize| {
        format!("{}{inner}{}", open.repeat(n), close.repeat(n))
    };
    for (what, src) in [
        ("parentheses", nest("(", "x", ")", 28_217)),
        ("arrays", nest("[", "", "]", 150_075)),
        ("blocks", nest("{", "", "}", 61_026)),
        ("classes", nest("class A { m() {", "", "}}", 8_301)),
        (
            "object methods",
            nest("x = {m() { return ", "1", "}};", 11_669),
        ),
        ("functions", nest("function f() {", "", "}", 27_193)),
        ("unary operators", nest("!", "x", "", 147_731)),
        ("assignments", nest("a = ", "1", "", 132_499)),
        ("if statements", nest("if (x) ", ";", "", 84_460)),
        (
            "array patterns",
            format!("let {} = y;", nest("[", "x", "]", 68_056)),
        ),
        ("HTML comments", format!("x\n{}y;", "<!--\n".repeat(32_906))),
    ] {
        assert_eq!(
            parse_deep(SourceType::Script, ".js", src),
            Ok(true),
            "{what}"
        );
    }
}

#[test]
fn nesting_beyond_the_guard_fails_like_java() {
    let src = format!("{}x{}", "(".repeat(1_000_000), ")".repeat(1_000_000));
    assert_eq!(
        parse_deep(SourceType::Script, ".js", src),
        Err(super::StackOverflow)
    );
}

#[test]
fn regexp_flags_depend_on_the_ecmascript_version() {
    let parses = |experimental: bool, src: &str| {
        let config = Config::new(experimental);
        let result = parse(&config, SourceType::Script, ".js", Arc::from(src)).expect("no crash");
        result.root.is_some() && result.errors.is_empty()
    };
    assert!(parses(false, "/a/s"));
    assert!(parses(true, "/a/s"));
    for flag in ["/a/d", "/a/v"] {
        assert!(!parses(false, flag), "{flag}");
        assert!(parses(true, flag), "{flag}");
    }
}
