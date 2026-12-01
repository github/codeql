//! Differential test of the TypeScript converter against the Java one: compares the AST dumps of
//! TypeScript files with JDUMP output (see `ast/DUMP_SCHEMA.md`) taken with an extractor whose Java
//! `TypeScriptASTConverter` reads the former Rust parser wrapper's JSON.
//!
//! `JDUMP_JSONL=<jsonl file or dir>[:...] cargo test -p codeql-js-ts --release --test jdump --
//! --ignored --nocapture`; `JDUMP_DIFF_OUT=<dir>` writes one report per differing file there.

mod support;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use codeql_js_ast::dump::to_json;
use codeql_js_ts::convert::parse;
use codeql_js_ts::parse::PARSER_STACK_SIZE;
use support::read_source;

#[derive(Default, Debug)]
struct Counts {
    same: usize,
    different: usize,
    rust_too_deep: usize,
    rust_panic: usize,
    java_exception: usize,
    not_typescript: usize,
}

/// The dump document of a JDUMP line, as written by JDUMP: the text after the first `,"dump":`
/// without the line's final `}`.
fn jdump_document(line: &str) -> Option<&str> {
    let start = line.find(",\"dump\":")? + ",\"dump\":".len();
    line.strip_suffix('}')?.get(start..)
}

/// The value of the leading `"file"` key of a JDUMP line.
fn file_of(line: &str) -> Option<String> {
    let rest = line.strip_prefix("{\"file\":\"")?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                'n' => out.push('\n'),
                't' => out.push('\t'),
                c => out.push(c),
            },
            c => out.push(c),
        }
    }
    None
}

fn check(line: &str, counts: &Mutex<Counts>, diff_out: Option<&Path>) {
    let Some(file) = file_of(line) else {
        return;
    };
    if line.contains(",\"exception\":") {
        counts.lock().unwrap().java_exception += 1;
        return;
    }
    if !line.contains(",\"parser\":\"typescript\",") {
        counts.lock().unwrap().not_typescript += 1;
        return;
    }
    let expected = jdump_document(line).expect("dump document");
    let source = Arc::from(read_source(Path::new(&file)).unwrap_or_else(|e| panic!("{file}: {e}")));
    let result = std::panic::catch_unwind(|| parse(&file, source));
    let actual = match result {
        Ok(Ok(r)) => to_json(&r),
        Ok(Err(_)) => {
            counts.lock().unwrap().rust_too_deep += 1;
            return;
        }
        Err(e) => {
            let msg = e
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_string()))
                .unwrap_or_default();
            eprintln!("{file}: panic: {msg}");
            counts.lock().unwrap().rust_panic += 1;
            return;
        }
    };
    if actual == expected {
        counts.lock().unwrap().same += 1;
        return;
    }
    let n = {
        let mut c = counts.lock().unwrap();
        c.different += 1;
        c.different
    };
    let at = actual
        .bytes()
        .zip(expected.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let context = |s: &str| {
        let mut from = at.saturating_sub(300).min(s.len());
        while !s.is_char_boundary(from) {
            from -= 1;
        }
        let mut to = (at + 300).min(s.len());
        while !s.is_char_boundary(to) {
            to += 1;
        }
        s[from..to].to_string()
    };
    let report = format!(
        "{file}\ndiffers at byte {at}\njava: {}\nrust: {}\n",
        context(expected),
        context(&actual)
    );
    match diff_out {
        Some(dir) => std::fs::write(dir.join(format!("{n:06}.txt")), report).unwrap(),
        None if n <= 5 => eprintln!("{report}"),
        None => {}
    }
}

fn jsonl_files(spec: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for p in spec.split(':').filter(|p| !p.is_empty()) {
        let p = PathBuf::from(p);
        if p.is_dir() {
            let mut entries: Vec<_> = std::fs::read_dir(&p)
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|e| e.extension().is_some_and(|x| x == "jsonl"))
                .collect();
            entries.sort();
            files.extend(entries);
        } else {
            files.push(p);
        }
    }
    files
}

#[test]
#[ignore = "needs JDUMP output (JDUMP_JSONL)"]
fn converter_matches_java() {
    let Ok(spec) = std::env::var("JDUMP_JSONL") else {
        eprintln!("JDUMP_JSONL not set");
        return;
    };
    let diff_out = std::env::var_os("JDUMP_DIFF_OUT").map(PathBuf::from);
    if let Some(d) = &diff_out {
        std::fs::create_dir_all(d).unwrap();
    }
    let threads: usize = std::env::var("JDUMP_THREADS")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(8);
    let files = Mutex::new(jsonl_files(&spec).into_iter());
    let counts = Mutex::new(Counts::default());
    std::thread::scope(|s| {
        for _ in 0..threads {
            std::thread::Builder::new()
                .stack_size(PARSER_STACK_SIZE)
                .spawn_scoped(s, || {
                    loop {
                        let Some(path) = files.lock().unwrap().next() else {
                            return;
                        };
                        let text = std::fs::read_to_string(&path).unwrap();
                        for line in text.lines() {
                            check(line, &counts, diff_out.as_deref());
                        }
                    }
                })
                .unwrap();
        }
    });
    let counts = counts.into_inner().unwrap();
    eprintln!("{counts:?}");
    assert_eq!(counts.different + counts.rust_panic, 0, "{counts:?}");
}
