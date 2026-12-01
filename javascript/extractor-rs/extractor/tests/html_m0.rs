//! Differential checks of the HTML extraction against the clean-room characterisation corpus of
//! the Java extractor's HTML handling (task M0: inputs with the Java extractor's parse dumps and
//! TRAP). The corpus contains third-party code and is not part of the repository; these tests
//! only run if `CODEQL_JS_HTML_CHAR` points at it (its `fixtures/` and, for the parse dumps,
//! `probes/`).

use std::path::{Path, PathBuf};

use codeql_js_extractor::markup::html;

fn corpus() -> Option<PathBuf> {
    std::env::var_os("CODEQL_JS_HTML_CHAR").map(PathBuf::from)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// Decodes a file the way the characterisation tools do (UTF-8 with replacement, BOMs dropped).
fn read_units(path: &Path) -> Vec<u16> {
    let data = std::fs::read(path).unwrap();
    if let Some(rest) = data.strip_prefix(b"\xef\xbb\xbf") {
        return String::from_utf8_lossy(rest).encode_utf16().collect();
    }
    if data.len() >= 2 && (data[..2] == [0xFE, 0xFF] || data[..2] == [0xFF, 0xFE]) {
        let be = data[0] == 0xFE;
        let units: Vec<u16> = data[2..]
            .chunks(2)
            .map(|c| {
                let pair = [c[0], *c.get(1).unwrap_or(&0)];
                if be {
                    u16::from_be_bytes(pair)
                } else {
                    u16::from_le_bytes(pair)
                }
            })
            .collect();
        // Python decodes with replacement: lone surrogates become U+FFFD.
        return String::from_utf16_lossy(&units).encode_utf16().collect();
    }
    String::from_utf8_lossy(&data).encode_utf16().collect()
}

fn strip_header(s: &str) -> String {
    let (first, rest) = s.split_once('\n').unwrap_or((s, ""));
    let first = first.rsplit_once(" length=").map_or(first, |(_, l)| l);
    format!("{first}\n{rest}")
}

#[test]
fn parse_dumps_match_java() {
    let Some(root) = corpus() else {
        eprintln!("CODEQL_JS_HTML_CHAR not set; skipping");
        return;
    };
    let mut files = Vec::new();
    walk(&root.join("fixtures"), &mut files);
    walk(&root.join("probes"), &mut files);
    let mut total = 0;
    let mut bad = Vec::new();
    for f in &files {
        let expected_path = PathBuf::from(format!("{}.parse.txt", f.display()));
        if !expected_path.exists() {
            continue;
        }
        total += 1;
        let text = read_units(f);
        let doc = html::parse(&text);
        let got = strip_header(&html::dump::dump(&f.display().to_string(), &text, &doc));
        let expected = strip_header(&String::from_utf8_lossy(
            &std::fs::read(&expected_path).unwrap(),
        ));
        if got != expected {
            let line = got
                .lines()
                .zip(expected.lines())
                .position(|(a, b)| a != b)
                .unwrap_or(0);
            bad.push(format!(
                "{}:{}\n  exp: {}\n  got: {}",
                f.display(),
                line + 1,
                expected
                    .lines()
                    .nth(line)
                    .unwrap_or("")
                    .chars()
                    .take(300)
                    .collect::<String>(),
                got.lines()
                    .nth(line)
                    .unwrap_or("")
                    .chars()
                    .take(300)
                    .collect::<String>()
            ));
        }
    }
    for b in bad.iter().take(20) {
        eprintln!("{b}");
    }
    eprintln!("{}/{total} parse dumps differ", bad.len());
    assert!(total > 0);
    // The known misses: an attribute error-count quirk beyond 100 errors (SPEC section 3.5).
    let known: Vec<&str> = bad
        .iter()
        .filter(|b| b.contains("/probes/attr-errors/"))
        .map(String::as_str)
        .collect();
    assert_eq!(bad.len(), known.len(), "unexpected parse differences");
}
