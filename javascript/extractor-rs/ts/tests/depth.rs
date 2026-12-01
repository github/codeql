//! Deeply nested and very long TypeScript files: the parser's nesting guard only rejects files that
//! the parser would recurse on too deeply, and walks of deep trees fail cleanly at the depth guard
//! (deviation D5) instead of overflowing the stack.

use std::sync::Arc;

use codeql_js_ast::ParseResult;
use codeql_js_ts::convert::parse;
use codeql_js_ts::parse::{
    MAX_DEPTH, MAX_NESTING, NestingTooDeep, PARSER_STACK_SIZE, nesting_estimate, with_source_file,
};
use codeql_js_ts::wrapper::ast_response;

/// Runs `f` on a thread with the stack the extractor gives the parser.
fn on_parser_stack<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    std::thread::Builder::new()
        .stack_size(PARSER_STACK_SIZE)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap()
}

fn convert_text(name: &str, text: String) -> Result<ParseResult, NestingTooDeep> {
    let name = name.to_string();
    on_parser_stack(move || {
        let source: Arc<str> = text.as_str().into();
        parse(&name, text, source)
    })
}

fn wrapper_text(name: &str, text: String) -> Result<usize, NestingTooDeep> {
    let name = name.to_string();
    on_parser_stack(move || with_source_file(&name, text, |f| ast_response(f).map(|s| s.len()))?)
}

/// Chains of 300,000 terms (files of 2 to 4 MB), which the parser handles in loops.
fn long_chains() -> Vec<(&'static str, String)> {
    let n = 300_000;
    vec![
        ("plus", format!("x = {};\n", vec!["\"ab\""; n].join(" + "))),
        ("or", format!("x = {};\n", vec!["a1"; n].join(" ||\n  "))),
        (
            "union",
            format!(
                "type T =\n{};\n",
                (0..n)
                    .map(|i| format!("  | \"v{i}\""))
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
        ),
        ("methods", format!("x = a{};\n", ".method()".repeat(n))),
        (
            "generic-union",
            format!(
                "type T =\n{};\n",
                (0..n)
                    .map(|i| format!("|A<-{i}>"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
        ),
    ]
}

#[test]
fn long_chains_pass_the_nesting_guard() {
    for (name, text) in long_chains() {
        assert!((2 << 20..=4 << 20).contains(&text.len()), "{name}");
        // Binary operators count a level per 16.
        let estimate = nesting_estimate(text.as_bytes());
        assert!(estimate <= 300_000 / 16 + 10, "{name}: {estimate}");
        // Flat unions convert; the other chains are trees deeper than Java converted (its
        // `StackOverflowError`), which fail at the depth guard rather than overflowing the stack.
        let file = format!("/{name}.ts");
        let converted = convert_text(&file, text.clone());
        let wrapped = wrapper_text(&file, text);
        if name.ends_with("union") {
            let result = converted.unwrap();
            assert!(result.root.is_some() && result.errors.is_empty(), "{name}");
            assert!(wrapped.is_ok(), "{name}");
        } else {
            assert_eq!(converted.unwrap_err().limit, MAX_DEPTH, "{name}");
            assert_eq!(wrapped.unwrap_err().limit, MAX_DEPTH, "{name}");
        }
    }
}

/// The deepest trees Java converted (with `-Xss16m`, fed by the Rust parser wrapper, after warming
/// up its JIT) convert and are emitted: 74,335 parentheses, 69,452 `!` operators, 69,285 member
/// accesses and 65,067 comma operators.
#[test]
fn converts_trees_as_deep_as_java_could() {
    for (name, text) in [
        ("seq", format!("x = ({});\n", vec!["a"; 65_067].join(", "))),
        ("bang", format!("x = {}1;\n", "!".repeat(69_452))),
        (
            "paren",
            format!("x = {}1{};\n", "(".repeat(74_335), ")".repeat(74_335)),
        ),
        ("member", format!("x = a{};\n", ".b".repeat(69_285))),
    ] {
        let file = format!("/{name}.ts");
        let result = convert_text(&file, text.clone()).unwrap();
        assert!(result.root.is_some(), "{name}");
        assert!(wrapper_text(&file, text).is_ok(), "{name}");
    }
}

/// tsrs's search for `import.meta` recurses through left-deep binary trees after parsing.
#[test]
fn parses_long_chains_before_import_meta() {
    let text = format!("x = {} + import.meta;\n", vec!["a"; 1_000_000].join(" + "));
    assert!(nesting_estimate(text.as_bytes()) < MAX_NESTING);
    let parsed = on_parser_stack(move || with_source_file("/meta.ts", text, |_| ()));
    assert!(parsed.is_ok());
    let text = format!("x = {} + import.meta;\n", vec!["a"; 3_000_000].join(" + "));
    assert!(nesting_estimate(text.as_bytes()) > MAX_NESTING);
}

#[test]
fn rejects_files_nested_too_deeply_for_the_parser() {
    let depth = MAX_NESTING + 1;
    let text = format!("x = {}1{};", "(".repeat(depth), ")".repeat(depth));
    assert_eq!(
        wrapper_text("/deep.ts", text).unwrap_err().limit,
        MAX_NESTING
    );
}

/// Trees convert up to the depth guard and fail cleanly beyond it.
#[test]
fn converts_trees_up_to_the_guard() {
    // The source file, the statement and the assignment add three levels to the chain, and the
    // innermost `a` one more.
    let member = |n: usize| format!("x = a{};\n", ".b".repeat(n));
    let result = convert_text("/guard.ts", member(MAX_DEPTH - 4)).unwrap();
    assert!(result.root.is_some());
    assert!(wrapper_text("/guard.ts", member(MAX_DEPTH - 4)).is_ok());
    let converted = convert_text("/deep.ts", member(MAX_DEPTH - 3));
    assert_eq!(converted.unwrap_err().limit, MAX_DEPTH);
    // The wrapper's JSON emitter counts one level less.
    let wrapped = wrapper_text("/deep.ts", member(MAX_DEPTH - 2));
    assert_eq!(wrapped.unwrap_err().limit, MAX_DEPTH);
}
