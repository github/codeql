//! Differential tests of the `JSDoc` parser against the Java extractor's `JSDocParser`.
//!
//! `jsdoc/fixtures.jsonl` holds comment texts with their start positions, `jsdoc/expected.jsonl`
//! the corresponding output of the Java parser (frozen baseline extractor), dumped in the format
//! of `jsdoc/dump.rs`.

#[path = "jsdoc/dump.rs"]
mod dump;

use codeql_js_ast::jsdoc::Position;
use codeql_js_parser::jsdoc::{Error, MAX_TYPE_NESTING, parse};

#[test]
fn matches_java_parser() {
    let fixtures = include_str!("jsdoc/fixtures.jsonl");
    let expected = include_str!("jsdoc/expected.jsonl");
    assert_eq!(fixtures.lines().count(), expected.lines().count());
    let mut mismatches = Vec::new();
    for (i, (input, expected)) in fixtures.lines().zip(expected.lines()).enumerate() {
        let input = dump::read_input(input);
        let actual = dump::dump(&parse(&input.text, input.start));
        if actual != expected {
            mismatches.push(format!(
                "fixture line {}: {:?}\n  expected: {expected}\n  actual:   {actual}",
                i + 1,
                input.text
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

#[test]
fn deep_nesting_is_a_stack_overflow() {
    // `{a:{a:x}}` nests three type expressions: each record type and the innermost name.
    let parse_records = |records: u32| {
        let text = format!(
            "* @type {{{}x{}}}",
            "{a:".repeat(records as usize),
            "}".repeat(records as usize)
        );
        // Unoptimised builds use far more stack per level than release builds.
        std::thread::Builder::new()
            .stack_size(256 << 20)
            .spawn(move || parse(&text, Position::new(1, 0)).map(|_| ()))
            .expect("spawn")
            .join()
            .expect("join")
    };
    assert_eq!(parse_records(MAX_TYPE_NESTING - 1), Ok(()));
    assert_eq!(parse_records(MAX_TYPE_NESTING), Err(Error::StackOverflow));

    // `a.a.a` nests the type expression and each `.a` link.
    let parse_links = |links: u32| {
        let text = format!("* @type {{a{}}}", ".a".repeat(links as usize));
        parse(&text, Position::new(1, 0)).map(|_| ())
    };
    assert_eq!(parse_links(MAX_TYPE_NESTING - 1), Ok(()));
    assert_eq!(parse_links(MAX_TYPE_NESTING), Err(Error::StackOverflow));
}
