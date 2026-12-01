//! Differential checks of the HTML extraction against the clean-room characterisation corpus of
//! the Java extractor's HTML handling (task M0: inputs with the Java extractor's parse dumps and
//! TRAP). The corpus contains third-party code and is not part of the repository; these tests
//! only run if `CODEQL_JS_HTML_CHAR` points at it (its `fixtures/` and, for the parse dumps,
//! `probes/`). Further variables:
//!
//! - `CODEQL_JS_HTML_CHAR_PROBES`: also check the TRAP of the probes.
//! - `CODEQL_JS_HTML_ALL_TRAP`: see [`html_trap_with_text_matches_java`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

use codeql_js_extractor::markup::html::{
    self, HtmlHandling, HtmlOptions, Snippet, SnippetExtractor, SnippetOutcome,
};
use codeql_js_trap::{Label, LocationManager, PathTransformer, TrapWriter, Value};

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

/// A TRAP statement: a label definition or a tuple.
#[derive(Debug, Clone, PartialEq)]
enum Stmt {
    /// `#n=*` (key `None`) or `#n=@"key"`.
    Def(u32, Option<String>),
    Tuple(String, Vec<Arg>),
}

#[derive(Debug, Clone, PartialEq)]
enum Arg {
    Label(u32),
    Str(String),
    Int(i64),
    Bool(bool),
}

/// Parses TRAP text (strings may contain newlines; `""` is an escaped quote).
fn parse_trap(text: &str) -> Vec<Stmt> {
    fn string(s: &[u8], pos: &mut usize) -> String {
        assert_eq!(s[*pos], b'"');
        *pos += 1;
        let mut out = Vec::new();
        loop {
            if s[*pos] == b'"' {
                if s.get(*pos + 1) == Some(&b'"') {
                    out.push(b'"');
                    *pos += 2;
                    continue;
                }
                *pos += 1;
                break;
            }
            out.push(s[*pos]);
            *pos += 1;
        }
        String::from_utf8(out).unwrap()
    }
    fn number(s: &[u8], pos: &mut usize) -> i64 {
        let start = *pos;
        while *pos < s.len() && (s[*pos] == b'-' || s[*pos].is_ascii_digit()) {
            *pos += 1;
        }
        std::str::from_utf8(&s[start..*pos])
            .unwrap()
            .parse()
            .unwrap()
    }
    let s = text.as_bytes();
    let mut pos = 0;
    let mut out = Vec::new();
    while pos < s.len() {
        if s[pos] == b'\n' {
            pos += 1;
            continue;
        }
        if s[pos] == b'#' {
            pos += 1;
            let label = number(s, &mut pos) as u32;
            assert_eq!(s[pos], b'=');
            pos += 1;
            if s[pos] == b'*' {
                pos += 1;
                out.push(Stmt::Def(label, None));
            } else {
                assert_eq!(s[pos], b'@');
                pos += 1;
                out.push(Stmt::Def(label, Some(string(s, &mut pos))));
            }
            continue;
        }
        let open = pos + s[pos..].iter().position(|&c| c == b'(').unwrap();
        let table = std::str::from_utf8(&s[pos..open]).unwrap().to_owned();
        pos = open + 1;
        let mut args = Vec::new();
        loop {
            match s[pos] {
                b')' => {
                    pos += 1;
                    break;
                }
                b',' => pos += 1,
                b'#' => {
                    pos += 1;
                    args.push(Arg::Label(number(s, &mut pos) as u32));
                }
                b'"' => args.push(Arg::Str(string(s, &mut pos))),
                b't' if s[pos..].starts_with(b"true") => {
                    pos += 4;
                    args.push(Arg::Bool(true));
                }
                b'f' if s[pos..].starts_with(b"false") => {
                    pos += 5;
                    args.push(Arg::Bool(false));
                }
                _ => args.push(Arg::Int(number(s, &mut pos))),
            }
        }
        out.push(Stmt::Tuple(table, args));
    }
    out
}

/// Stands in for the JavaScript extraction of snippets: replays the statements the Java
/// extractor wrote for each snippet (found in the expected TRAP) into the TRAP writer, so that the
/// HTML facts around them can be compared byte for byte.
struct Replay {
    stmts: Vec<Stmt>,
    cursor: usize,
    errors: Vec<String>,
    typescript: usize,
}

impl Replay {
    fn apply(&mut self, tw: &mut TrapWriter, from: usize, to: usize) {
        for stmt in &self.stmts[from..to] {
            match stmt {
                Stmt::Def(label, None) => {
                    let got = tw.fresh_label();
                    if got.id() != *label {
                        self.errors
                            .push(format!("fresh label #{} instead of #{label}", got.id()));
                    }
                }
                Stmt::Def(label, Some(key)) => {
                    let (got, new) = tw.global_id_is_new(key);
                    if got.id() != *label || !new {
                        self.errors
                            .push(format!("key {key}: #{} instead of #{label}", got.id()));
                    }
                }
                Stmt::Tuple(table, args) => {
                    let values: Vec<Value<'_>> = args
                        .iter()
                        .map(|a| match a {
                            Arg::Label(l) => Value::Label(label(*l)),
                            Arg::Str(s) => Value::Str(s),
                            Arg::Int(i) => Value::Int(*i),
                            Arg::Bool(b) => Value::Bool(*b),
                        })
                        .collect();
                    tw.add_tuple(table, &values);
                }
            }
        }
        self.cursor = to;
    }
}

/// A label with the given number (labels are only created by the writer; this makes one by
/// allocating from a scratch writer).
fn label(id: u32) -> Label {
    let mut tw = TrapWriter::in_memory(Arc::new(PathTransformer::new(None, false)));
    tw.bump_id_count(id);
    tw.fresh_label()
}

fn is_json_start(stmts: &[Stmt], i: usize) -> bool {
    matches!((&stmts[i], stmts.get(i + 1)),
        (Stmt::Def(l, None), Some(Stmt::Tuple(t, args))) if t == "json" && args[0] == Arg::Label(*l))
}

impl SnippetExtractor for Replay {
    type Error = ();

    fn start(&mut self, tw: &mut TrapWriter) -> Result<(), ()> {
        let mut end = self.cursor;
        while matches!(&self.stmts[end], Stmt::Def(_, Some(k)) if k == "global_scope")
            || matches!(&self.stmts[end], Stmt::Tuple(t, _) if t == "scopes")
        {
            end += 1;
        }
        self.apply(tw, self.cursor, end);
        Ok(())
    }

    fn extract(
        &mut self,
        tw: &mut TrapWriter,
        location_manager: LocationManager,
        snippet: &Snippet,
    ) -> Result<SnippetOutcome, ()> {
        let key = format!(
            "script;{{#{}}},{},{}",
            location_manager.file_label().id(),
            location_manager.start_line(),
            location_manager.start_column()
        );
        // The toplevel's label, if an earlier snippet at the same position defined it (the same
        // text range can be scanned for template tags twice).
        let existing = self.stmts[..self.cursor].iter().find_map(|s| match s {
            Stmt::Def(l, Some(k)) if *k == key => Some(*l),
            _ => None,
        });
        let Some(mut start) =
            (self.cursor..self.stmts.len()).find(|&i| match (&self.stmts[i], existing) {
                (Stmt::Def(_, Some(k)), None) => *k == key,
                // The first statement that the HTML side does not write.
                (Stmt::Tuple(t, _), Some(_)) => ![
                    "xmlElements",
                    "xmlAttrs",
                    "xmlComments",
                    "xmlChars",
                    "xmllocations",
                    "locations_default",
                    "template_placeholder_tag_info",
                    "hasLocation",
                    "toplevel_parent_xml_node",
                ]
                .contains(&t.as_str()),
                _ => is_json_start(&self.stmts, i),
            })
        else {
            self.errors.push(format!("snippet {key} not found"));
            return Ok(SnippetOutcome::default());
        };
        let fresh_scope = snippet.scope == html::SnippetScope::FreshEcma2020;
        // A new toplevel is found by its key, after the fresh scope's `scopes` tuple; for an
        // existing one, the `scopes` tuple is the first statement found.
        if fresh_scope && existing.is_none() {
            if start > self.cursor
                && matches!(&self.stmts[start - 1], Stmt::Tuple(t, _) if t == "scopes")
            {
                start -= 1;
            } else {
                self.errors.push(format!("no fresh scope before {key}"));
            }
        }
        // Statements between the cursor and the snippet are HTML facts written by the code under
        // test, as is everything from the end of the snippet on.
        let first = &self.stmts[start + usize::from(fresh_scope && existing.is_none())];
        let toplevel = match (first, existing) {
            (Stmt::Def(l, Some(_)), _) => Some(*l),
            (Stmt::Tuple(..), Some(l)) => Some(l),
            _ => None,
        };
        if let Some(toplevel) = toplevel {
            let Some(end) = (start..self.stmts.len()).find(|&i| {
                matches!(&self.stmts[i], Stmt::Tuple(t, a) if t == "toplevel_parent_xml_node" && a[0] == Arg::Label(toplevel))
            }) else {
                self.errors.push(format!("no toplevel_parent_xml_node for {key}"));
                return Ok(SnippetOutcome::default());
            };
            let loc = self.stmts[start..end].iter().find_map(|s| match s {
                Stmt::Tuple(t, a) if t == "numlines" && a[0] == Arg::Label(toplevel) => {
                    match (&a[2], &a[3]) {
                        (Arg::Int(code), Arg::Int(comments)) => {
                            Some((*code as i32, *comments as i32))
                        }
                        _ => None,
                    }
                }
                _ => None,
            });
            let (lines_of_code, lines_of_comments) = loc.unwrap_or_default();
            self.apply(tw, start, end);
            Ok(SnippetOutcome {
                toplevel: Some(label(toplevel)),
                lines_of_code,
                lines_of_comments,
            })
        } else {
            // JSON: definitions followed by their `json` tuple, location definitions followed by
            // `locations_default` and `json_locations`, and the other `json_*` tuples.
            let stmts = &self.stmts;
            let mut end = start;
            loop {
                let is_json = match stmts.get(end) {
                    Some(Stmt::Def(_, None)) => is_json_start(stmts, end),
                    Some(Stmt::Def(l, Some(k))) => {
                        k.starts_with("loc,")
                            && matches!(stmts.get(end + 1), Some(Stmt::Tuple(t, a)) if t == "locations_default" && a[0] == Arg::Label(*l))
                            && matches!(stmts.get(end + 2), Some(Stmt::Tuple(t, _)) if t == "json_locations")
                    }
                    Some(Stmt::Tuple(t, _)) => {
                        t.starts_with("json")
                            || t == "locations_default"
                                && matches!(stmts.get(end + 1), Some(Stmt::Tuple(t, _)) if t == "json_locations")
                    }
                    None => false,
                };
                if !is_json {
                    break;
                }
                end += 1;
            }
            self.apply(tw, start, end);
            Ok(SnippetOutcome::default())
        }
    }

    fn record_typescript(&mut self, _snippet: &Snippet) -> Result<(), ()> {
        self.typescript += 1;
        Ok(())
    }
}

/// Port of `TextualExtractor#getNumLines`.
fn num_lines(text: &[u16]) -> i32 {
    let mut n = 0;
    let mut end = 0;
    let mut i = 0;
    while i < text.len() {
        match text[i] {
            0x0D if text.get(i + 1) == Some(&0x0A) => {
                n += 1;
                i += 2;
                end = i;
                continue;
            }
            0x0A | 0x0D | 0x2028 | 0x2029 => {
                n += 1;
                end = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if end < text.len() {
        n += 1;
    }
    n
}

const HTML_EXTENSIONS: &[&str] = &[
    ".htm",
    ".html",
    ".xhtm",
    ".xhtml",
    ".vue",
    ".hbs",
    ".ejs",
    ".njk",
    ".jsp",
    ".html.erb",
    ".html.dot",
];

/// Extracts an HTML file like the Java extractor's `FileExtractor` (prelude, HTML, `numlines`,
/// `filetype`), replaying the snippets' JavaScript facts from `expected`.
fn extract_html_file(
    path: &Path,
    expected: &str,
    handling: HtmlHandling,
) -> (Vec<u8>, Vec<String>) {
    let data = std::fs::read(path).unwrap();
    let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data);
    let source = String::from_utf8_lossy(data);
    let text: Vec<u16> = source.encode_utf16().collect();
    let mut tw = TrapWriter::in_memory(Arc::new(PathTransformer::new(None, false)));
    let file = tw.populate_file(path);
    let mut lm = LocationManager::new(path.to_owned(), file);
    lm.emit_file_location(&mut tw, file, 0, 0, 0, 0);
    tw.add_tuple(
        "extraction_data",
        &[file.into(), "".into(), false.into(), text.len().into()],
    );
    tw.bump_id_count(20_000);
    let stmts = parse_trap(expected);
    let cursor = stmts
        .iter()
        .position(|s| matches!(s, Stmt::Tuple(t, _) if t == "extraction_data"))
        .unwrap()
        + 1;
    let mut replay = Replay {
        stmts,
        cursor,
        errors: Vec::new(),
        typescript: 0,
    };
    let options = HtmlOptions {
        vue_file: path.to_string_lossy().ends_with(".vue"),
        handling,
        ..HtmlOptions::default()
    };
    let outcome = html::extract(&mut tw, &mut lm, &text, None, options, &mut replay).unwrap();
    tw.add_tuple(
        "numlines",
        &[
            file.into(),
            num_lines(&text).into(),
            outcome.lines_of_code.into(),
            outcome.lines_of_comments.into(),
        ],
    );
    tw.add_tuple("filetype", &[file.into(), "html".into()]);
    (tw.finish().unwrap(), replay.errors)
}

/// Compares the TRAP of every HTML input under `fixtures` (and `probes`) with the expected TRAP
/// `expected(input)`.
fn check_html_traps(
    root: &Path,
    probes: bool,
    handling: HtmlHandling,
    expected: impl Fn(&str) -> PathBuf,
) {
    let mut files = Vec::new();
    walk(&root.join("fixtures"), &mut files);
    if probes {
        walk(&root.join("probes"), &mut files);
    }
    let mut total = 0;
    let mut bad = Vec::new();
    for f in &files {
        let name = f.to_string_lossy();
        if !HTML_EXTENSIONS.iter().any(|e| name.ends_with(e))
            || name.contains("/embedded/")
            || name.contains("/corpus-embedded/")
        {
            continue;
        }
        let Ok(expected) = std::fs::read_to_string(expected(&name)) else {
            continue;
        };
        total += 1;
        let (got, errors) = extract_html_file(f, &expected, handling);
        let got = String::from_utf8_lossy(&got);
        // The known misses of the parser: an attribute error-count quirk beyond 100 errors
        // (SPEC section 3.5).
        if name.contains("/probes/attr-errors/") {
            continue;
        }
        if got != expected || !errors.is_empty() {
            let line = got
                .lines()
                .zip(expected.lines())
                .position(|(a, b)| a != b)
                .unwrap_or(0);
            bad.push(format!(
                "{name}:{}\n  exp: {}\n  got: {}\n  replay errors: {:?}",
                line + 1,
                expected
                    .lines()
                    .nth(line)
                    .unwrap_or("")
                    .chars()
                    .take(200)
                    .collect::<String>(),
                got.lines()
                    .nth(line)
                    .unwrap_or("")
                    .chars()
                    .take(200)
                    .collect::<String>(),
                errors.iter().take(3).collect::<Vec<_>>()
            ));
        }
    }
    for b in bad.iter().take(30) {
        eprintln!("{b}");
    }
    eprintln!("{}/{total} HTML TRAP files differ", bad.len());
    assert!(total > 0);
    assert_eq!(bad.len(), 0);
}

#[test]
fn html_trap_matches_java() {
    let Some(root) = corpus() else {
        eprintln!("CODEQL_JS_HTML_CHAR not set; skipping");
        return;
    };
    let probes = std::env::var_os("CODEQL_JS_HTML_CHAR_PROBES").is_some();
    check_html_traps(&root, probes, HtmlHandling::Elements, |name| {
        PathBuf::from(format!("{name}.trap"))
    });
}

/// With `--html all` (text nodes): `CODEQL_JS_HTML_ALL_TRAP` is a directory with the TRAP the Java
/// extractor's `Main --html all` wrote for the corpus inputs (uncompressed, without
/// `extraction_time`), at `<dir>/<absolute input path>.trap`.
#[test]
fn html_trap_with_text_matches_java() {
    let (Some(root), Some(all)) = (corpus(), std::env::var_os("CODEQL_JS_HTML_ALL_TRAP")) else {
        eprintln!("CODEQL_JS_HTML_CHAR or CODEQL_JS_HTML_ALL_TRAP not set; skipping");
        return;
    };
    let all = PathBuf::from(all);
    check_html_traps(&root, false, HtmlHandling::All, |name| {
        PathBuf::from(format!("{}{name}.trap", all.display()))
    });
}

/// Port of `com.semmle.util.locations.OffsetTranslation` (test-only stand-in for the JavaScript
/// side of embedded HTML).
struct OffsetTranslation(Vec<(usize, i64)>);

impl OffsetTranslation {
    fn get(&self, x: usize) -> usize {
        let i = self.0.partition_point(|&(a, _)| a <= x).max(1) - 1;
        (x as i64 + self.0[i].1) as usize
    }
}

/// The cooked value of a string or template literal (`raw` includes the quotes) and the offset
/// translation of `ASTExtractor#makeStringLiteralOffsets`. Test-only, for simple literals.
fn cook(raw: &[u16]) -> (Vec<u16>, OffsetTranslation) {
    let mut offsets = vec![(0usize, 1i64)];
    let mut out = Vec::new();
    let mut pos = 1;
    let mut delta: i64 = 1;
    let template = raw[0] == u16::from(b'`');
    while pos < raw.len() - 1 {
        let c = raw[pos];
        if c != u16::from(b'\\') {
            if template && c == 0x0D && raw.get(pos + 1) == Some(&0x0A) {
                // Cooked template strings normalise CRLF (the offsets do not know about it).
                out.push(0x0A);
                pos += 2;
                continue;
            }
            out.push(c);
            pos += 1;
            continue;
        }
        let ch = raw[pos + 1];
        let hex = |s: &[u16]| u32::from_str_radix(&String::from_utf16_lossy(s), 16).unwrap_or(0);
        let mut output_length = 1;
        let length = match char::from_u32(u32::from(ch)).unwrap_or('?') {
            '0'..='7' => {
                let first = pos + 1;
                let max = (first + if ch <= u16::from(b'3') { 3 } else { 2 }).min(raw.len());
                let mut end = first;
                while end < max && (u16::from(b'0')..=u16::from(b'7')).contains(&raw[end]) {
                    end += 1;
                }
                let v =
                    u32::from_str_radix(&String::from_utf16_lossy(&raw[first..end]), 8).unwrap();
                out.push(v as u16);
                end - pos
            }
            'x' => {
                out.push(hex(&raw[pos + 2..pos + 4]) as u16);
                4
            }
            'u' if raw[pos + 2] == u16::from(b'{') => {
                let close = pos
                    + 3
                    + raw[pos + 3..]
                        .iter()
                        .position(|&c| c == u16::from(b'}'))
                        .unwrap();
                let v = hex(&raw[pos + 3..close]);
                let mut buf = [0; 2];
                let units = char::from_u32(v).unwrap().encode_utf16(&mut buf);
                output_length = units.len();
                out.extend_from_slice(units);
                close + 1 - pos
            }
            'u' => {
                out.push(hex(&raw[pos + 2..pos + 6]) as u16);
                6
            }
            '\n' | '\r' | '\u{2028}' | '\u{2029}' => {
                // Line continuation: nothing in the value, but the offsets (like Java's) count it
                // as a simple escape.
                2
            }
            other => {
                out.push(match other {
                    'n' => 0x0A,
                    't' => 0x09,
                    'r' => 0x0D,
                    'b' => 0x08,
                    'f' => 0x0C,
                    'v' => 0x0B,
                    _ => ch,
                });
                2
            }
        };
        let end = (pos + length).min(raw.len());
        let output_pos = pos as i64 - delta;
        offsets.push((
            (output_pos + output_length as i64) as usize,
            end as i64 - (output_pos + output_length as i64),
        ));
        delta += length as i64 - output_length as i64;
        pos = end;
    }
    (out, OffsetTranslation(offsets))
}

/// `SourceMap#offsetBy(start, offsets)` over a file's line table.
struct LiteralMap<'a> {
    lines: &'a html::LineTable,
    start: usize,
    offsets: OffsetTranslation,
}

impl html::SourceMap for LiteralMap<'_> {
    fn start(&self, offset: usize) -> (i32, i32) {
        self.lines.position(self.start + self.offsets.get(offset))
    }

    fn end(&self, offset: usize) -> (i32, i32) {
        self.lines
            .position(self.start + self.offsets.get(offset + 1))
    }
}

/// Gives every JavaScript snippet a toplevel keyed by its position, like the JavaScript extractor.
struct KeyedToplevels;

impl SnippetExtractor for KeyedToplevels {
    type Error = ();

    fn start(&mut self, _tw: &mut TrapWriter) -> Result<(), ()> {
        Ok(())
    }

    fn extract(
        &mut self,
        tw: &mut TrapWriter,
        location_manager: LocationManager,
        _: &Snippet,
    ) -> Result<SnippetOutcome, ()> {
        let toplevel = tw.global_id(&format!(
            "script;{{#{}}},{},{}",
            location_manager.file_label().id(),
            location_manager.start_line(),
            location_manager.start_column()
        ));
        Ok(SnippetOutcome {
            toplevel: Some(toplevel),
            ..SnippetOutcome::default()
        })
    }

    fn record_typescript(&mut self, _: &Snippet) -> Result<(), ()> {
        Ok(())
    }
}

/// The HTML facts of a TRAP file as a sorted list of label-independent lines: elements,
/// attributes and comments with their locations and their parents' locations, and the positions of
/// the toplevels attached to HTML nodes.
fn xml_facts(trap: &str) -> Vec<String> {
    use std::collections::HashMap;
    let stmts = parse_trap(trap);
    let mut keys = HashMap::new();
    let mut locs = HashMap::new();
    for s in &stmts {
        match s {
            Stmt::Def(l, Some(k)) => {
                keys.insert(*l, k.clone());
            }
            Stmt::Tuple(t, a) if t == "xmllocations" => {
                if let (Arg::Label(n), Arg::Label(l)) = (&a[0], &a[1]) {
                    locs.insert(*n, keys.get(l).cloned().unwrap_or_default());
                }
            }
            _ => {}
        }
    }
    let loc = |a: &Arg| match a {
        Arg::Label(10000) => "file".to_owned(),
        Arg::Label(l) => locs.get(l).cloned().unwrap_or_else(|| "?".to_owned()),
        _ => "?".to_owned(),
    };
    let mut out = Vec::new();
    for s in &stmts {
        let Stmt::Tuple(t, a) = s else { continue };
        match t.as_str() {
            "xmlElements" => out.push(format!(
                "E {:?} {:?} {} parent={}",
                a[1],
                a[3],
                loc(&a[0]),
                loc(&a[2])
            )),
            "xmlAttrs" => out.push(format!(
                "A {:?} {:?} {:?} {} elem={}",
                a[2],
                a[3],
                a[4],
                loc(&a[0]),
                loc(&a[1])
            )),
            "xmlComments" => out.push(format!("C {:?} {} parent={}", a[1], loc(&a[0]), loc(&a[2]))),
            "toplevel_parent_xml_node" => {
                let Arg::Label(top) = &a[0] else { continue };
                out.push(format!(
                    "T {} parent={}",
                    keys.get(top).cloned().unwrap_or_default(),
                    loc(&a[1])
                ));
            }
            _ => {}
        }
    }
    out.sort();
    out
}

/// The string literals (with quotes) that are the value of a `template:` property and not part of a
/// concatenation, or template literals without substitutions. A simple scanner: it also finds
/// such text in strings and comments.
fn template_literals(text: &[u16]) -> Vec<(usize, usize)> {
    let is_ws = |c: u16| matches!(c, 0x20 | 0x09 | 0x0A | 0x0D);
    let skip_ws = |mut j: usize| {
        while j < text.len() && is_ws(text[j]) {
            j += 1;
        }
        j
    };
    let template: Vec<u16> = "template".encode_utf16().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + template.len() < text.len() {
        let preceded_by_name = i > 0
            && text[i - 1] < 0x80
            && matches!(text[i - 1] as u8, b'.' | b'_' | b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9');
        let colon = skip_ws(i + template.len());
        if !text[i..].starts_with(&template)
            || preceded_by_name
            || text.get(colon) != Some(&u16::from(b':'))
        {
            i += 1;
            continue;
        }
        let start = skip_ws(colon + 1);
        let Some(&quote) = text
            .get(start)
            .filter(|&&q| b"'\"`".iter().any(|&b| u16::from(b) == q))
        else {
            i += 1;
            continue;
        };
        let mut close = start + 1;
        while close < text.len() && text[close] != quote {
            close += if text[close] == u16::from(b'\\') {
                2
            } else {
                1
            };
        }
        if close >= text.len() {
            break;
        }
        i = close + 1;
        let substitution = quote == u16::from(b'`')
            && text[start..close]
                .windows(2)
                .any(|w| w == [u16::from(b'$'), u16::from(b'{')]);
        if text.get(skip_ws(i)) != Some(&u16::from(b'+')) && !substitution {
            out.push((start, i));
        }
    }
    out
}

/// Embedded HTML (`template: '...'` in JavaScript/TypeScript): the HTML facts, compared as sets
/// since they interleave with the file's JavaScript facts. The literals are found and cooked by a
/// simple test-only scanner, standing in for the JavaScript extractor.
#[test]
fn embedded_html_matches_java() {
    let Some(root) = corpus() else {
        eprintln!("CODEQL_JS_HTML_CHAR not set; skipping");
        return;
    };
    let mut files = Vec::new();
    walk(&root.join("fixtures/targeted/embedded"), &mut files);
    walk(&root.join("fixtures/corpus-embedded"), &mut files);
    let mut total = 0;
    let mut skipped = 0;
    let mut bad = Vec::new();
    for f in &files {
        let name = f.to_string_lossy();
        if !(name.ends_with(".js") || name.ends_with(".ts")) {
            continue;
        }
        let Ok(expected) = std::fs::read_to_string(format!("{name}.trap")) else {
            continue;
        };
        total += 1;
        let source = std::fs::read_to_string(f).unwrap();
        let text: Vec<u16> = source.encode_utf16().collect();
        let lines = html::LineTable::new(&text);
        let mut tw = TrapWriter::in_memory(Arc::new(PathTransformer::new(None, false)));
        tw.bump_id_count(10_000);
        let file = tw.fresh_label();
        tw.bump_id_count(20_000);
        let mut lm = LocationManager::new(f.clone(), file);
        for (start, end) in template_literals(&text) {
            let (cooked, offsets) = cook(&text[start..end]);
            let map = LiteralMap {
                lines: &lines,
                start,
                offsets,
            };
            let options = HtmlOptions {
                embedded: true,
                ..HtmlOptions::default()
            };
            html::extract(
                &mut tw,
                &mut lm,
                &cooked,
                Some(&map),
                options,
                &mut KeyedToplevels,
            )
            .unwrap();
        }
        let got = String::from_utf8(tw.finish().unwrap()).unwrap();
        let (exp, got) = (xml_facts(&expected), xml_facts(&got));
        if exp.is_empty() {
            // The scanner found `template:` in a string or comment only.
            skipped += 1;
            continue;
        }
        if exp != got {
            let missing: Vec<_> = exp.iter().filter(|e| !got.contains(e)).take(3).collect();
            let extra: Vec<_> = got.iter().filter(|e| !exp.contains(e)).take(3).collect();
            bad.push(format!(
                "{name}: {} vs {} facts\n  missing: {missing:?}\n  extra: {extra:?}",
                exp.len(),
                got.len()
            ));
        }
    }
    for b in &bad {
        eprintln!("{b}");
    }
    eprintln!(
        "{}/{total} embedded files differ ({skipped} without HTML)",
        bad.len()
    );
    assert!(total > 0);
    assert_eq!(bad.len(), 0);
}
