//! Round trips of JDUMP output (the Java extractor's ASTs) through `load` and `dump`.

use std::path::{Path, PathBuf};

use codeql_js_ast::dump::to_json;
use codeql_js_ast::load::{JdumpOutcome, from_jdump_line, jdump_document};

#[derive(Default, Debug)]
struct Counts {
    same: usize,
    different: usize,
    load_errors: usize,
    not_parsed: usize,
}

/// Loads and re-dumps every line of a JDUMP JSONL file, reporting the first few failures.
fn round_trip(path: &Path, counts: &mut Counts) {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    for line in text.lines() {
        let loaded = from_jdump_line(line);
        let failures = counts.different + counts.load_errors;
        match loaded {
            Ok(l) => match l.outcome {
                JdumpOutcome::Parsed { result, .. } => {
                    let expected = jdump_document(line).expect("dump document");
                    let actual = to_json(&result);
                    if actual == expected {
                        counts.same += 1;
                    } else {
                        counts.different += 1;
                        if failures < 5 {
                            let at = actual
                                .bytes()
                                .zip(expected.bytes())
                                .take_while(|(a, b)| a == b)
                                .count();
                            let from = at.saturating_sub(200);
                            eprintln!(
                                "{}: differs at byte {at}\n  java: {}\n  rust: {}",
                                l.file,
                                expected
                                    .get(from..(at + 200).min(expected.len()))
                                    .unwrap_or(""),
                                actual.get(from..(at + 200).min(actual.len())).unwrap_or(""),
                            );
                        }
                    }
                }
                JdumpOutcome::Skipped(_) | JdumpOutcome::Exception(_) => counts.not_parsed += 1,
            },
            Err(e) => {
                counts.load_errors += 1;
                if failures < 5 {
                    eprintln!("{}: {e}", &line[..line.len().min(200)]);
                }
            }
        }
    }
}

#[test]
fn jdump_fixtures_round_trip() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/jdump");
    let mut counts = Counts::default();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "jsonl") {
            round_trip(&path, &mut counts);
        }
    }
    assert!(
        counts.same > 0 && counts.different + counts.load_errors == 0,
        "{counts:?}"
    );
}

/// Round-trips JDUMP corpus output: `JDUMP_JSONL=<file or directory>[:...] cargo test -p
/// codeql-js-ast --release --test load -- --ignored --nocapture`.
#[test]
#[ignore = "needs JDUMP output in JDUMP_JSONL"]
fn jdump_corpus_round_trip() {
    let paths = std::env::var("JDUMP_JSONL").expect("JDUMP_JSONL");
    let mut files: Vec<PathBuf> = Vec::new();
    for p in std::env::split_paths(&paths) {
        if p.is_dir() {
            let mut entries: Vec<_> = std::fs::read_dir(&p)
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
                .collect();
            entries.sort();
            files.extend(entries);
        } else {
            files.push(p);
        }
    }
    let mut counts = Counts::default();
    for f in &files {
        round_trip(f, &mut counts);
    }
    eprintln!("{counts:?}");
    assert!(counts.different + counts.load_errors == 0, "{counts:?}");
}
