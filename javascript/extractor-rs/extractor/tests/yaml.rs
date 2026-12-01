//! YAML extraction tests against the Java extractor (`YamlPopulator` on `SnakeYAML` 2.6).
//!
//! Each `tests/yaml/<name>` input has a `<name>.trap` file with the TRAP that the Java populator
//! wrote for it (after the file prelude, with the file label `#10000` and fresh labels from
//! `#20000`), followed by a `// EXCEPTION` line if extraction threw.

mod common;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use codeql_js_extractor::data::yaml::{JavaException, USER_ERROR, extract};
use codeql_js_extractor::file_extractor::{FileType, write_trap};
use codeql_js_trap::{PathTransformer, TrapWriter};

/// Extracts `source` with an in-memory TRAP writer set up like the Java harness's: file label
/// `#10000`, fresh labels from `#20000`. Returns the TRAP after the file prelude and the result.
fn extract_with_writer(
    source: &str,
    tolerate_parse_errors: bool,
) -> (String, Result<(), JavaException>) {
    let mut tw = TrapWriter::in_memory(Arc::new(PathTransformer::new(None, false)));
    let file = Path::new("/test.yml");
    tw.populate_file(file);
    tw.bump_id_count(20_000);
    let result = extract(source, &mut tw, file, tolerate_parse_errors);
    let trap = String::from_utf8(tw.finish().unwrap()).unwrap();
    // Everything the populator writes starts with its first fresh label.
    let yaml = trap.find("#20000=").map_or("", |i| &trap[i..]);
    (yaml.to_owned(), result)
}

/// The TRAP for `source` in the format of the `.trap` files.
fn extract_to_text(source: &str) -> String {
    let (mut out, result) = extract_with_writer(source, true);
    if let Err(e) = result {
        writeln!(out, "// EXCEPTION {e}").unwrap();
    }
    out
}

fn with_extension(path: &Path, extension: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(extension);
    PathBuf::from(name)
}

fn files(dir: &Path, keep: &dyn Fn(&Path) -> bool, result: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, keep, result);
        } else if keep(&path) {
            result.push(path);
        }
    }
}

#[test]
fn golden() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/yaml");
    let mut inputs = Vec::new();
    files(
        &dir,
        &|p| p.extension().is_some_and(|e| e != "trap"),
        &mut inputs,
    );
    inputs.sort();
    assert_ne!(inputs, Vec::<PathBuf>::new());
    let mut failures = Vec::new();
    for input in &inputs {
        let source = fs::read_to_string(input).unwrap();
        // The Java harness reads inputs like the extractor, dropping a byte order mark.
        let source = source.strip_prefix('\u{FEFF}').unwrap_or(&source);
        let expected = fs::read_to_string(with_extension(input, ".trap")).unwrap();
        let actual = extract_to_text(source);
        if actual != expected {
            failures.push(format!(
                "{}:\n--- expected\n{expected}--- actual\n{actual}",
                input.display()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The Java extractor's goldens in `javascript/extractor/tests/yaml`: the whole TRAP file as
/// `FileExtractor` writes it, without the non-deterministic tuples the Java tests ignore.
#[test]
fn java_extractor_goldens() {
    let tests = common::golden_tests_dir();
    let layout = common::golden_layout();
    let paths = Arc::new(PathTransformer::new(Some(layout), false));
    let mut inputs = Vec::new();
    files(&tests.join("yaml/input"), &|_| true, &mut inputs);
    inputs.sort();
    assert_ne!(inputs, Vec::<PathBuf>::new());
    for input in &inputs {
        let name = input.file_name().unwrap().to_str().unwrap();
        let golden =
            fs::read_to_string(tests.join("yaml/output/trap").join(format!("{name}.trap")))
                .unwrap();
        let source = fs::read_to_string(input).unwrap();
        let source = source.strip_prefix('\u{FEFF}').unwrap_or(&source);
        let mut tw = TrapWriter::in_memory(Arc::clone(&paths));
        write_trap(&mut tw, input, source, FileType::Yaml).unwrap();
        let trap = String::from_utf8(tw.finish().unwrap()).unwrap();
        let actual: String = trap
            .lines()
            .filter(|l| !l.starts_with("extraction_data(") && !l.starts_with("extraction_time("))
            .flat_map(|l| [l, "\n"])
            .collect();
        assert_eq!(actual, golden, "{name}");
    }
}

/// Extraction succeeds at the depths Java handles and fails like its `StackOverflowError` just
/// beyond (deviation D5).
#[test]
fn deep_nesting_fails_like_java_beyond_its_depth() {
    let stack_overflow = |source: &str| match extract_with_writer(source, true).1 {
        Ok(()) => false,
        Err(e) => {
            assert_eq!(e.to_string(), "java.lang.StackOverflowError");
            true
        }
    };
    // The guards are more than twice Java's deepest warm-JIT runs (94,515 nested block sequences,
    // whose extraction is quadratic in both implementations, and 415,643 comments).
    let nested = |depth: usize| "[\n".repeat(depth) + &"]\n".repeat(depth);
    assert!(!stack_overflow(&nested(200_000)));
    assert!(stack_overflow(&nested(200_001)));
    // `a:` followed by `n` line breaks gives `n - 1` blank-line comments.
    let comments = |n: usize| format!("a:{}b: c\n", "\n".repeat(n + 1));
    assert!(!stack_overflow(&comments(850_000)));
    assert!(stack_overflow(&comments(850_001)));
}

#[test]
fn parse_errors_are_user_errors_when_not_tolerated() {
    let user_error = |source| {
        let e = extract_with_writer(source, false).1.unwrap_err();
        assert_eq!(e.class, USER_ERROR);
        e.to_string()
    };
    assert_eq!(
        user_error("a: [b\n"),
        "expected ',' or ']', but got <stream end>: 2:1"
    );
    assert_eq!(
        user_error("a: \u{1}"),
        "unacceptable code point '\u{1}' (0x1) special characters are not allowed\nin \"'string'\", position 3"
    );
}

/// Compares against the output of the Java harness for a corpus: `YAML_DIFF_DIR` holds the
/// decoded sources as `<path>.src` next to the Java populator's `<path>.trap`.
#[test]
#[ignore = "needs YAML_DIFF_DIR"]
fn differential() {
    let dir = PathBuf::from(std::env::var("YAML_DIFF_DIR").expect("YAML_DIFF_DIR"));
    let mut sources = Vec::new();
    files(
        &dir,
        &|p| p.extension().is_some_and(|e| e == "src"),
        &mut sources,
    );
    sources.sort();
    let mut mismatches = Vec::new();
    for source_path in &sources {
        let source = fs::read_to_string(source_path).unwrap();
        let expected = fs::read_to_string(source_path.with_extension("trap")).unwrap();
        if extract_to_text(&source) != expected {
            mismatches.push(source_path.display().to_string());
        }
    }
    println!(
        "{} files, {} identical, {} different",
        sources.len(),
        sources.len() - mismatches.len(),
        mismatches.len()
    );
    for m in &mismatches {
        println!("DIFF {m}");
    }
    assert_eq!(mismatches, Vec::<String>::new());
}
