//! Checks the JSON extractor against the Java extractor's TRAP goldens in
//! `javascript/extractor/tests`: whole files for JSON files, and the JSON part for the JSON
//! fallback of JavaScript files.

use codeql_js_extractor::data::json;
use codeql_js_extractor::file_extractor::{FileType, write_trap};
use codeql_js_trap::paths::load_layout;
use codeql_js_trap::{LocationManager, PathTransformer, TrapWriter};
use std::path::Path;
use std::sync::Arc;

/// TRAP text without the non-deterministic tuples the Java tests ignore.
fn deterministic(trap: &[u8]) -> String {
    String::from_utf8_lossy(trap)
        .lines()
        .filter(|l| !l.starts_with("extraction_data(") && !l.starts_with("extraction_time("))
        .flat_map(|l| [l, "\n"])
        .collect()
}

/// The TRAP of the JSON fallback of the JavaScript extractor for `input` after the file prelude,
/// with fresh labels counting up from `first_label`.
fn fallback_trap(
    paths: &Arc<PathTransformer>,
    input: &Path,
    source: &str,
    first_label: u32,
) -> String {
    let mut tw = TrapWriter::in_memory(Arc::clone(paths));
    let file = tw.populate_file(input);
    let mut lm = LocationManager::new(input.to_owned(), file);
    lm.emit_file_location(&mut tw, file, 0, 0, 0, 0);
    tw.bump_id_count(first_label);
    let src: Vec<u16> = source.encode_utf16().collect();
    json::extract(&src, &mut tw, &mut lm).expect("unexpected crash");
    let trap = String::from_utf8(tw.finish().unwrap()).unwrap();
    let prelude_end = trap.find("\nhasLocation(#10000,").unwrap() + 1;
    let body = &trap[prelude_end..];
    body[body.find('\n').unwrap() + 1..].to_owned()
}

/// The JSON part of a golden TRAP file: the tuples between the file prelude and `numlines`,
/// without the global scope the JavaScript extractor creates before trying JSON. Also returns the
/// first fresh label of that part.
fn json_part(golden: &str) -> (String, u32) {
    let lines: Vec<&str> = golden.lines().collect();
    let prelude_end = lines
        .iter()
        .position(|l| l.starts_with("hasLocation(#10000,"))
        .expect("no file prelude");
    let mut body = &lines[prelude_end + 1..];
    let mut first_label = 20000;
    if body.first() == Some(&"#20000=@\"global_scope\"") {
        body = &body[2..];
        first_label = 20001;
    }
    let end = body
        .iter()
        .position(|l| l.starts_with("numlines("))
        .expect("no numlines");
    (
        body[..end].iter().flat_map(|l| [*l, "\n"]).collect(),
        first_label,
    )
}

#[test]
fn matches_java_goldens() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extractor/tests");
    let layout = load_layout(&tests.join("project-layout")).unwrap();
    let paths = Arc::new(PathTransformer::new(Some(layout), false));
    let mut checked = Vec::new();
    for suite in std::fs::read_dir(&tests).unwrap() {
        let suite = suite.unwrap().path();
        let Ok(goldens) = std::fs::read_dir(suite.join("output/trap")) else {
            continue;
        };
        for golden in goldens {
            let golden = golden.unwrap().path();
            let trap = std::fs::read_to_string(&golden).unwrap();
            let is_json = trap.contains("filetype(#10000,\"json\")");
            let is_fallback = trap.contains("filetype(#10000,\"javascript\")")
                && (trap.contains("\njson(") || trap.contains("\njson_errors("));
            if !is_json && !is_fallback {
                continue;
            }
            // The first line is `#10000=@"/<path>;sourcefile"`.
            let name = trap
                .lines()
                .next()
                .and_then(|l| l.strip_prefix("#10000=@\"/"))
                .and_then(|l| l.strip_suffix(";sourcefile\""))
                .unwrap();
            let input = suite.join("input").join(name);
            let source = std::fs::read_to_string(&input).unwrap();
            if is_json {
                // The whole file, as written by `FileExtractor`.
                let mut tw = TrapWriter::in_memory(Arc::clone(&paths));
                write_trap(&mut tw, &input, &source, FileType::Json).expect("unexpected crash");
                let actual = deterministic(&tw.finish().unwrap());
                assert_eq!(actual, trap, "{}", golden.display());
            } else {
                let (expected, first_label) = json_part(&trap);
                assert_eq!(
                    fallback_trap(&paths, &input, &source, first_label),
                    expected,
                    "{}",
                    golden.display()
                );
            }
            checked.push(golden);
        }
    }
    // 13 in tests/json, 9 other JSON files and the JSON fallback in errors/json.js.
    assert_eq!(checked.len(), 23, "{checked:#?}");
}
