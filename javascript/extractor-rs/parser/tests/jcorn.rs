//! Differential tests of the jcorn port: each line of `tests/jcorn/expected*.jsonl` holds the Java
//! extractor's AST dump of a source (frozen output of a Java dumper that is not in the repository,
//! see `ast/DUMP_SCHEMA.md`, with the default configuration of `AutoBuild`), and the Rust parse of
//! the source embedded in that dump must equal it.
//!
//! Two of them replace the Java extractor's parser unit tests:
//! - `expected-parser-tests.jsonl`: the inputs of the Java extractor's `parser-tests` (Babylon and
//!   acorn-jsx test suites, MIT, see `NOTICE`), which the Java tests matched against Acorn-style
//!   AST templates (`ASTMatchingTests` and its subclasses, `JSXTests`, `RobustnessTests`);
//! - `expected-java-unit.jsonl`: the inline sources of `RobustnessTests`, `NumericSeparatorTests`
//!   and `ObjectRestSpreadTests`.

mod common;

use std::path::Path;

use codeql_js_ast::dump::to_json;
use codeql_js_parser::jcorn::{Config, SourceType, parse};
use common::read_str;

/// The value of a string field at the start of an expected line or dump (`{"<key>":"..."`).
fn string_field(json: &str, key: &str) -> String {
    let (units, _) = json
        .strip_prefix(&format!("{{\"{key}\":"))
        .and_then(read_str)
        .unwrap_or_else(|| panic!("no {key} in {json:.100}"));
    String::from_utf16(&units).expect("well-formed")
}

#[test]
fn dumps_match_java() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/jcorn");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("tests/jcorn")
        .map(|e| e.expect("dir entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .collect();
    files.sort();
    let expected: String = files
        .iter()
        .map(|p| std::fs::read_to_string(p).expect("expected*.jsonl"))
        .collect();
    let config = Config::new(true);
    let mut failures = Vec::new();
    for line in expected.lines() {
        let file = string_field(line, "file");
        let source_type = line
            .split(",\"sourceType\":\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .and_then(SourceType::from_name)
            .expect("source type");
        let java =
            &line[line.find(",\"dump\":").expect("dump") + ",\"dump\":".len()..line.len() - 1];
        // The dump's source is the parsed text (after shebang removal).
        let source = string_field(java, "source");
        let ext = &file[file.rfind('.').expect("extension")..];
        let result = parse(&config, source_type, ext, source.into()).expect("no crash");
        let rust = to_json(&result);
        if rust != java {
            let at = rust
                .bytes()
                .zip(java.bytes())
                .position(|(a, b)| a != b)
                .unwrap_or_else(|| rust.len().min(java.len()));
            let ctx = |s: &str| {
                s.get(at.saturating_sub(60)..(at + 60).min(s.len()))
                    .unwrap_or("")
                    .to_owned()
            };
            failures.push(format!(
                "{file} at byte {at}:\n  java: {}\n  rust: {}",
                ctx(java),
                ctx(&rust)
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
