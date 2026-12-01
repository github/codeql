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

/// The deepest nesting the Java parser handles: `(((x)))` nested this many times (one level per
/// parenthesis plus one for `x`), measured with the bundled JDK 25 at `-Xss16m`.
const JAVA_MAX_PARENS: u32 = 148_800;

#[test]
fn deep_nesting_is_a_stack_overflow() {
    let parse_parens = |parens: u32| {
        let text = format!(
            "* @type {{{}x{}}}",
            "(".repeat(parens as usize),
            ")".repeat(parens as usize)
        );
        // See `parse`: deep nesting needs a large stack, more so in unoptimised builds. The result
        // is also dropped on this thread.
        std::thread::Builder::new()
            .stack_size(1 << 30)
            .spawn(move || parse(&text, Position::new(1, 0)).map(|_| ()))
            .expect("spawn")
            .join()
            .expect("join")
    };
    assert_eq!(parse_parens(JAVA_MAX_PARENS), Ok(()));
    assert_eq!(parse_parens(MAX_TYPE_NESTING - 1), Ok(()));
    assert_eq!(parse_parens(MAX_TYPE_NESTING), Err(Error::StackOverflow));

    // Qualified names are parsed and dropped without recursion: `a.a.a` nests the type
    // expression and each `.a` link.
    let parse_links = |links: u32| {
        let text = format!("* @type {{a{}}}", ".a".repeat(links as usize));
        parse(&text, Position::new(1, 0)).map(|_| ())
    };
    assert_eq!(parse_links(MAX_TYPE_NESTING - 1), Ok(()));
    assert_eq!(parse_links(MAX_TYPE_NESTING), Err(Error::StackOverflow));
}
