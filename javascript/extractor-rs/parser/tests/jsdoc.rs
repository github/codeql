//! Differential tests of the `JSDoc` parser against the Java extractor's `JSDocParser`.
//!
//! `jsdoc/fixtures.jsonl` holds comment texts with their start positions, `jsdoc/expected.jsonl`
//! the corresponding output of the Java parser (frozen baseline extractor), dumped in the format
//! of `jsdoc/dump.rs`. The comments are synthetic: hand-written edge cases, random comments from a
//! grammar of tags and types, realistic-looking comments made of generated prose, and mutations of
//! these, chosen to cover the tags, type kinds, errors and character classes the parser handles.

#[path = "jsdoc/dump.rs"]
mod dump;

use codeql_js_ast::Position;
use codeql_js_parser::jsdoc::{Error, MAX_TYPE_NESTING, parse};

#[test]
fn matches_java_parser() {
    let fixtures = include_str!("jsdoc/fixtures.jsonl");
    let expected = include_str!("jsdoc/expected.jsonl");
    assert_eq!(fixtures.lines().count(), expected.lines().count());
    let mut mismatches = Vec::new();
    for (i, (input, expected)) in fixtures.lines().zip(expected.lines()).enumerate() {
        let input: serde_json::Value = serde_json::from_str(input).expect("fixture");
        let text = input["text"].as_str().expect("text");
        let int = |key: &str| input[key].as_i64().expect(key) as i32;
        let actual = dump::dump(&parse(text, Position::new(int("line"), int("col"), -1)));
        let expected: serde_json::Value = serde_json::from_str(expected).expect("expected");
        if actual != expected {
            mismatches.push(format!(
                "fixture line {}: {text:?}\n  expected: {expected}\n  actual:   {actual}",
                i + 1,
            ));
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} of {} fixtures differ:\n{}",
        mismatches.len(),
        fixtures.lines().count(),
        mismatches.join("\n")
    );
}

/// The deepest nesting the Java parser handles: `(((x)))` nested this many times (one level per
/// parenthesis plus one for `x`), measured with the bundled JDK 25 at `-Xss16m`.
const JAVA_MAX_PARENS: u32 = 148_800;

/// The most links of `a.a.a` the Java parser handled with its default heap, as measured (see
/// `MAX_QUALIFIED_NAME_TEXT`).
const JAVA_MAX_LINKS: usize = 169_579;

/// The links of `a.a.a` that `MAX_QUALIFIED_NAME_TEXT` allows.
const MAX_LINKS: usize = 170_000;

#[test]
fn deep_nesting_and_long_names_fail_like_java() {
    let parse_parens = |parens: u32| {
        let text = format!(
            "* @type {{{}x{}}}",
            "(".repeat(parens as usize),
            ")".repeat(parens as usize)
        );
        // See `parse`: deep nesting needs a large stack, about 4 times as much in unoptimised
        // builds. The result is also dropped on this thread.
        let stack = if cfg!(debug_assertions) {
            1 << 30
        } else {
            256 << 20
        };
        std::thread::Builder::new()
            .stack_size(stack)
            .spawn(move || parse(&text, Position::new(1, 0, 0)).map(|_| ()))
            .expect("spawn")
            .join()
            .expect("join")
    };
    assert_eq!(parse_parens(JAVA_MAX_PARENS), Ok(()));
    assert_eq!(parse_parens(MAX_TYPE_NESTING - 1), Ok(()));
    assert_eq!(parse_parens(MAX_TYPE_NESTING), Err(Error::StackOverflow));

    // Qualified names are parsed and dropped without recursion; very long ones fail like Java's
    // out-of-memory error.
    let parse_name = |segment: &str, links: usize| {
        let text = format!(
            "* @type {{{segment}{}}}",
            format!(".{segment}").repeat(links)
        );
        let small_stack = std::thread::Builder::new().stack_size(256 << 10);
        let parse = move || parse(&text, Position::new(1, 0, 0)).map(|_| ());
        small_stack
            .spawn(parse)
            .expect("spawn")
            .join()
            .expect("join")
    };
    assert_eq!(parse_name("a", JAVA_MAX_LINKS), Ok(()));
    assert_eq!(parse_name("a", MAX_LINKS), Ok(()));
    assert_eq!(parse_name("a", MAX_LINKS + 1), Err(Error::OutOfMemory));
    // The limit is on the copied text: with 63-character segments, about 32 * links².
    let segment = "a".repeat(63);
    assert_eq!(parse_name(&segment, 29_000), Ok(()));
    assert_eq!(parse_name(&segment, 31_000), Err(Error::OutOfMemory));
}
