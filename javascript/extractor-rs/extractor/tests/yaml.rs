//! YAML extraction tests against the Java extractor (`YamlPopulator` on `SnakeYAML` 2.6).
//!
//! Each `tests/yaml/<name>` input has a `<name>.trap` file with the TRAP that the Java populator
//! wrote for it (after the file prelude, with the file label `#10000` and fresh labels from
//! `#20000`), followed by a `// EXCEPTION` line if extraction threw.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use codeql_js_extractor::data::yaml::{TrapSink, TrapValue, YamlExtractError, extract};

/// Renders tuples as `com.semmle.util.trap.TrapWriter` does, including its LRU cache of global
/// labels.
struct TrapText {
    out: String,
    next_label: u64,
    global_labels: HashMap<String, (u64, u64)>,
    access_order: BTreeMap<u64, String>,
    clock: u64,
}

impl TrapText {
    const MAX_GLOBAL_LABELS: usize = 20000;
    const MAX_STRLEN: usize = 1 << 20;

    fn new() -> Self {
        TrapText {
            out: String::new(),
            next_label: 20000,
            global_labels: HashMap::new(),
            access_order: BTreeMap::new(),
            clock: 0,
        }
    }

    fn next_label(&mut self) -> u64 {
        let label = self.next_label;
        self.next_label += 1;
        label
    }

    fn global_id(&mut self, key: String) -> u64 {
        self.clock += 1;
        if let Some((label, stamp)) = self.global_labels.get_mut(&key) {
            self.access_order.remove(stamp);
            *stamp = self.clock;
            self.access_order.insert(self.clock, key);
            return *label;
        }
        let label = self.next_label();
        writeln!(self.out, "#{label}=@\"{}\"", key.replace('"', "\"\"")).unwrap();
        self.access_order.insert(self.clock, key.clone());
        self.global_labels.insert(key, (label, self.clock));
        if self.global_labels.len() > Self::MAX_GLOBAL_LABELS
            && let Some((_, eldest)) = self.access_order.pop_first()
        {
            self.global_labels.remove(&eldest);
        }
        label
    }
}

impl TrapSink for TrapText {
    type Label = u64;

    fn populate_file(&mut self) -> u64 {
        10000
    }

    fn fresh_label(&mut self) -> u64 {
        let label = self.next_label();
        writeln!(self.out, "#{label}=*").unwrap();
        label
    }

    fn location(
        &mut self,
        file: u64,
        start_line: i64,
        start_column: i64,
        end_line: i64,
        end_column: i64,
    ) -> u64 {
        self.global_id(format!(
            "loc,{{#{file}}},{start_line},{start_column},{end_line},{end_column}"
        ))
    }

    fn add_tuple(&mut self, table: &str, values: &[TrapValue<'_, u64>]) {
        let values: Vec<String> = values
            .iter()
            .map(|value| match value {
                TrapValue::Label(label) => format!("#{label}"),
                TrapValue::Int(i) => i.to_string(),
                TrapValue::String(s) => {
                    let mut end = 0;
                    for (i, c) in s.char_indices() {
                        if i + c.len_utf8() > Self::MAX_STRLEN {
                            break;
                        }
                        end = i + c.len_utf8();
                    }
                    format!("\"{}\"", s[..end].replace('"', "\"\""))
                }
            })
            .collect();
        writeln!(self.out, "{table}({})", values.join(",")).unwrap();
    }
}

/// The TRAP for `source` in the format of the `.trap` files.
fn extract_to_text(source: &str) -> String {
    let mut sink = TrapText::new();
    let result = extract(source, &mut sink, true);
    let mut out = sink.out;
    match result {
        Ok(()) => {}
        Err(YamlExtractError::Exception(e)) => writeln!(out, "// EXCEPTION {e}").unwrap(),
        Err(YamlExtractError::Parse(message)) => {
            writeln!(
                out,
                "// EXCEPTION com.semmle.util.exception.UserError: {message}"
            )
            .unwrap();
        }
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

/// The YAML part of the Java extractor's goldens in `javascript/extractor/tests/yaml`: the lines
/// between the file prelude (ending with the file's `hasLocation`) and `numlines`.
#[test]
fn java_extractor_goldens() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extractor/tests/yaml");
    let mut inputs = Vec::new();
    files(&dir.join("input"), &|_| true, &mut inputs);
    inputs.sort();
    assert_ne!(inputs, Vec::<PathBuf>::new());
    for input in &inputs {
        let name = input.file_name().unwrap().to_str().unwrap();
        let golden =
            fs::read_to_string(dir.join("output/trap").join(format!("{name}.trap"))).unwrap();
        let start = golden.find("hasLocation(#10000,").unwrap();
        let start = start + golden[start..].find('\n').unwrap() + 1;
        let end = golden.find("numlines(").unwrap();
        let source = fs::read_to_string(input).unwrap();
        let source = source.strip_prefix('\u{FEFF}').unwrap_or(&source);
        assert_eq!(extract_to_text(source), golden[start..end], "{name}");
    }
}

/// Extraction succeeds at the depths Java handles and fails like its `StackOverflowError` just
/// beyond (deviation D5).
#[test]
fn deep_nesting_fails_like_java_beyond_its_depth() {
    let stack_overflow = |source: &str| {
        let result = extract(source, &mut TrapText::new(), true);
        match result {
            Ok(()) => false,
            Err(YamlExtractError::Exception(e)) => {
                assert_eq!(e.to_string(), "java.lang.StackOverflowError");
                true
            }
            Err(e) => panic!("{e}"),
        }
    };
    let nested = |depth: usize| "[\n".repeat(depth) + &"]\n".repeat(depth);
    assert!(!stack_overflow(&nested(87_000)));
    assert!(stack_overflow(&nested(87_001)));
    // `a:` followed by `n` line breaks gives `n - 1` blank-line comments.
    let comments = |n: usize| format!("a:{}b: c\n", "\n".repeat(n + 1));
    assert!(!stack_overflow(&comments(325_000)));
    assert!(stack_overflow(&comments(325_001)));
}

#[test]
fn parse_errors_are_user_errors_when_not_tolerated() {
    let mut sink = TrapText::new();
    assert_eq!(
        extract("a: [b\n", &mut sink, false),
        Err(YamlExtractError::Parse(
            "expected ',' or ']', but got <stream end>: 2:1".to_owned()
        ))
    );
    let mut sink = TrapText::new();
    assert_eq!(
        extract("a: \u{1}", &mut sink, false),
        Err(YamlExtractError::Parse(
            "unacceptable code point '\u{1}' (0x1) special characters are not allowed\nin \"'string'\", position 3".to_owned()
        ))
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
