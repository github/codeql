//! Checks the JSON extractor against the JSON parts of the Java extractor's TRAP goldens in
//! `javascript/extractor/tests`.

use codeql_js_extractor::data::json::{JsonSink, extract};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::path::Path;

/// Writes tuples as TRAP text the way the Java `TrapWriter` and `LocationManager` do, for a file
/// with label `#10000` and fresh labels counting up from `next`.
struct TrapText {
    out: String,
    next: u32,
    has_location: &'static str,
    keys: HashMap<String, u32>,
    locations_emitted: HashSet<u32>,
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

impl JsonSink for TrapText {
    type Label = u32;

    fn file_label(&self) -> u32 {
        10000
    }

    fn fresh_label(&mut self) -> u32 {
        let id = self.next;
        self.next += 1;
        writeln!(self.out, "#{id}=*").unwrap();
        id
    }

    fn json(&mut self, id: u32, kind: i32, parent: u32, idx: usize, to_string: &str) {
        let s = quote(to_string);
        writeln!(self.out, "json(#{id},{kind},#{parent},{idx},{s})").unwrap();
    }

    fn json_literals(&mut self, value: &str, raw: &str, expr: u32) {
        let (v, r) = (quote(value), quote(raw));
        writeln!(self.out, "json_literals({v},{r},#{expr})").unwrap();
    }

    fn json_properties(&mut self, obj: u32, property: &str, value: u32) {
        let p = quote(property);
        writeln!(self.out, "json_properties(#{obj},{p},#{value})").unwrap();
    }

    fn json_errors(&mut self, id: u32, message: &str) {
        writeln!(self.out, "json_errors(#{id},{})", quote(message)).unwrap();
    }

    fn set_has_location_table(&mut self, table: &'static str) {
        self.has_location = table;
    }

    fn emit_snippet_location(&mut self, label: u32, sl: i64, sc: i64, el: i64, ec: i64) {
        let key = format!("loc,{{#10000}},{sl},{sc},{el},{ec}");
        let next = &mut self.next;
        let out = &mut self.out;
        let loc = *self.keys.entry(key).or_insert_with_key(|key| {
            let loc = *next;
            *next += 1;
            writeln!(out, "#{loc}=@{}", quote(key)).unwrap();
            loc
        });
        if self.locations_emitted.insert(loc) {
            let t = "locations_default";
            writeln!(self.out, "{t}(#{loc},#10000,{sl},{sc},{el},{ec})").unwrap();
        }
        writeln!(self.out, "{}(#{label},#{loc})", self.has_location).unwrap();
    }
}

/// The TRAP the JSON extractor writes for `source` after the file prelude.
fn extract_to_trap(source: &str, first_label: u32) -> String {
    let mut trap = TrapText {
        out: String::new(),
        next: first_label,
        has_location: "hasLocation",
        keys: HashMap::new(),
        locations_emitted: HashSet::new(),
    };
    extract(source, &mut trap).expect("unexpected crash");
    trap.out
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
    let mut checked = Vec::new();
    for suite in std::fs::read_dir(&tests).unwrap() {
        let suite = suite.unwrap().path();
        let Ok(goldens) = std::fs::read_dir(suite.join("output/trap")) else {
            continue;
        };
        for golden in goldens {
            let golden = golden.unwrap().path();
            let trap = std::fs::read_to_string(&golden).unwrap();
            let is_json = trap.contains("filetype(#10000,\"json\")")
                || trap.contains("filetype(#10000,\"javascript\")")
                    && (trap.contains("\njson(") || trap.contains("\njson_errors("));
            if !is_json {
                continue;
            }
            // The first line is `#10000=@"/<path>;sourcefile"`.
            let input = trap
                .lines()
                .next()
                .and_then(|l| l.strip_prefix("#10000=@\"/"))
                .and_then(|l| l.strip_suffix(";sourcefile\""))
                .unwrap();
            let source = std::fs::read_to_string(suite.join("input").join(input)).unwrap();
            let (expected, first_label) = json_part(&trap);
            assert_eq!(
                extract_to_trap(&source, first_label),
                expected,
                "{}",
                golden.display()
            );
            checked.push(golden);
        }
    }
    // 13 in tests/json, 9 other JSON files and the JSON fallback in errors/json.js.
    assert_eq!(checked.len(), 23, "{checked:#?}");
}
