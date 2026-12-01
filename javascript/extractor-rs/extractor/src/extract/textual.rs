//! Purely textual facts about a file or snippet: its lines, line terminators and indentation, plus
//! the text helpers and source map shared by the other extractors.
//!
//! Port of `com.semmle.js.extractor.TextualExtractor`.

use std::path::Path;

use codeql_js_ast::{Ast, SourceLocation};
use codeql_js_trap::{Label, LocationManager, TrapWriter};

use crate::extract::metrics::ExtractionMetrics;
use crate::extract::source_map::{self, SourceMap};

/// The state for extracting one file or snippet, shared by the extractors that run on it.
///
/// `tw` and `lm` are the TRAP writer and location manager of the text; an extractor for an
/// embedded snippet gets a new `TextualExtractor` that reborrows the TRAP writer.
pub struct TextualExtractor<'a> {
    pub tw: &'a mut TrapWriter,
    pub lm: &'a mut LocationManager,
    pub metrics: &'a mut ExtractionMetrics,
    source: &'a str,
    extract_lines: bool,
    extracted_file: &'a Path,
    source_map: Option<SourceMap>,
}

impl<'a> TextualExtractor<'a> {
    /// `extracted_file` is the file whose contents are `source`; it differs from the location
    /// manager's file for snippets that are extracted as files of their own.
    pub fn new(
        tw: &'a mut TrapWriter,
        lm: &'a mut LocationManager,
        source: &'a str,
        extract_lines: bool,
        metrics: &'a mut ExtractionMetrics,
        extracted_file: &'a Path,
    ) -> Self {
        TextualExtractor {
            tw,
            lm,
            metrics,
            source,
            extract_lines,
            extracted_file,
            source_map: None,
        }
    }

    /// Uses `source_map` to map the characters of the source back to the original file
    /// (Java's seven-argument constructor).
    #[must_use]
    pub fn with_source_map(mut self, source_map: SourceMap) -> Self {
        self.source_map = Some(source_map);
        self
    }

    /// The source map from the characters of [`TextualExtractor::source`] to locations in the
    /// original file, created on first use. Only its lines and columns are meaningful.
    ///
    /// Port of `TextualExtractor#getSourceMap`.
    pub fn source_map(&mut self) -> &SourceMap {
        let (source, lm) = (self.source, &*self.lm);
        self.source_map.get_or_insert_with(|| {
            let units: Vec<u16> = source.encode_utf16().collect();
            adjust_source_map(lm, SourceMap::from_text(&units))
        })
    }

    /// Whether [`TextualExtractor::source_map`] might not map 1:1 to the original file.
    pub fn has_non_trivial_source_map(&self) -> bool {
        self.source_map.is_some() || self.lm.start_line() != 1 || self.lm.start_column() != 1
    }

    /// The file whose contents are extracted.
    pub fn extracted_file(&self) -> &'a Path {
        self.extracted_file
    }

    /// Whether the extracted file differs from the file that locations refer to.
    pub fn is_snippet(&self) -> bool {
        !java_file_equals(self.extracted_file, self.lm.source_file())
    }

    pub fn source(&self) -> &'a str {
        self.source
    }

    /// Emits the location of a syntax element.
    ///
    /// Port of `LocationManager#emitNodeLocation(SourceElement, Label)`; like Java, this fails if the
    /// location has no end.
    pub fn emit_node_location(&mut self, label: Label, loc: &SourceLocation) {
        let Some(end) = loc.end else {
            panic!("java.lang.NullPointerException")
        };
        self.lm.emit_node_location(
            self.tw,
            label,
            (loc.start.line, loc.start.column),
            (end.line, end.column),
        );
    }

    /// Emits a `lines` tuple (if lines are extracted) and, where applicable, an `indentation`
    /// tuple for line `i` with text `line` and terminator `term`.
    ///
    /// Port of `TextualExtractor#extractLine`.
    pub fn extract_line(&mut self, line: &str, term: &str, i: i32, toplevel: Label) {
        if self.extract_lines {
            let key = self.tw.fresh_label();
            self.tw.add_tuple(
                "lines",
                &[key.into(), toplevel.into(), line.into(), term.into()],
            );
            self.lm
                .emit_snippet_location(self.tw, key, i, 1, i, utf16_len(line));
        }
        if let Some((indent_char, depth)) = indentation(line) {
            let (lineno, _) = self.lm.translate_position(i, 1);
            let mut buf = [0; 4];
            let file = self.lm.file_label();
            self.tw.add_tuple(
                "indentation",
                &[
                    file.into(),
                    lineno.into(),
                    (&*indent_char.encode_utf8(&mut buf)).into(),
                    depth.into(),
                ],
            );
        }
    }

    /// Extracts the lines of `src`, returning the position after its last character (line number,
    /// length of the last line, length of `src`; UTF-16).
    ///
    /// Port of `TextualExtractor#extractLines`.
    pub fn extract_lines(&mut self, src: &str, toplevel: Label) -> codeql_js_ast::Position {
        let (mut i, mut start, mut last_length) = (1, 0, 0);
        for (term_start, term_end) in line_terminators(src) {
            let line = &src[start..term_start];
            last_length = utf16_len(line);
            self.extract_line(line, &src[term_start..term_end], i, toplevel);
            i += 1;
            start = term_end;
        }
        if start < src.len() {
            let line = &src[start..];
            self.extract_line(line, "", i, toplevel);
            last_length = utf16_len(line);
        } else {
            i -= 1;
        }
        codeql_js_ast::Position::new(i, last_length, utf16_len(src))
    }

    /// The number of lines of the source. Port of `TextualExtractor#getNumLines`.
    pub fn num_lines(&self) -> i32 {
        num_lines(self.source)
    }

    /// The text of the given 1-based line of the source, including its terminator; the last line
    /// for line numbers out of range.
    ///
    /// Port of `TextualExtractor#getLine`.
    pub fn line(&self, line_number: i32) -> &'a str {
        let src = self.source;
        let (mut n, mut end) = (1, 0);
        for (_, term_end) in line_terminators(src) {
            if n == line_number {
                return &src[end..term_end];
            }
            n += 1;
            end = term_end;
        }
        &src[end..]
    }
}

/// A source map adjusted for the start position of the location manager; only its lines and
/// columns are meaningful.
///
/// Port of `com.semmle.js.extractor.LocationManager#adjustSourceMap`.
pub fn adjust_source_map(lm: &LocationManager, map: SourceMap) -> SourceMap {
    map.with_start_pos(source_map::Position::new(
        lm.start_line(),
        lm.start_column(),
        0,
    ))
}

/// Port of `java.io.File#equals`: path strings are compared exactly, ignoring case on Windows.
fn java_file_equals(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a.as_os_str() == b.as_os_str()
    }
}

/// The length of `s` in UTF-16 code units, as an `int` like Java's `String#length`.
pub fn utf16_len(s: &str) -> i32 {
    // Every non-continuation byte starts a character; 4-byte characters need two units.
    let units: usize = s
        .bytes()
        .map(|b| usize::from(b & 0xC0 != 0x80) + usize::from(b >= 0xF0))
        .sum();
    units as i32
}

/// The byte ranges of the matches of Java's `\n|\r\n|\r|\u2028|\u2029` in `src`, in order.
fn line_terminators(src: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    let bytes = src.as_bytes();
    let mut pos = 0;
    std::iter::from_fn(move || {
        while pos < bytes.len() {
            let start = pos;
            let len = match bytes[pos] {
                b'\n' => 1,
                b'\r' if bytes.get(pos + 1) == Some(&b'\n') => 2,
                b'\r' => 1,
                // U+2028 and U+2029 are E2 80 A8 and E2 80 A9.
                0xE2 if matches!(bytes.get(pos + 1..pos + 3), Some([0x80, 0xA8 | 0xA9])) => 3,
                _ => 0,
            };
            if len > 0 {
                pos += len;
                return Some((start, pos));
            }
            pos += 1;
        }
        None
    })
}

/// The number of lines of `src`, where `\n`, `\r\n`, `\r`, U+2028 and U+2029 end lines and a
/// last line without terminator counts too.
///
/// Port of `com.semmle.js.extractor.TextualExtractor#getNumLines`.
pub fn num_lines(src: &str) -> i32 {
    let (mut n, mut end) = (0, 0);
    for (_, term_end) in line_terminators(src) {
        n += 1;
        end = term_end;
    }
    if end < src.len() {
        n += 1;
    }
    n
}

/// Java's `\s` (without `UNICODE_CHARACTER_CLASS`).
fn is_java_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\u{B}' | '\u{C}' | '\r')
}

/// The indentation character and depth of `line` if it fully matches Java's
/// `((\s)\2*)\S.*`: a run of one repeated whitespace character, then a non-whitespace character,
/// then no line terminator (as `.` matches none of `\n`, `\r`, U+0085, U+2028, U+2029).
fn indentation(line: &str) -> Option<(char, usize)> {
    let mut chars = line.chars();
    let indent_char = chars.next().filter(|&c| is_java_space(c))?;
    let mut depth = 1;
    loop {
        match chars.next() {
            Some(c) if c == indent_char => depth += 1,
            Some(c) if !is_java_space(c) => break,
            _ => return None,
        }
    }
    if chars.any(|c| matches!(c, '\n' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}')) {
        return None;
    }
    Some((indent_char, depth))
}

/// The `toString` of a syntax element: its sanitised source text.
///
/// Port of `TextualExtractor#mkToString`; like Java, this fails if the location has no source.
pub fn mk_to_string(ast: &Ast, loc: &SourceLocation) -> String {
    let Some(source) = loc.source else {
        panic!("java.lang.NullPointerException")
    };
    sanitise_to_string(ast.text(source))
}

/// Shortens `s` to at most 19 characters and escapes it to printable ASCII.
///
/// Port of `com.semmle.js.extractor.TextualExtractor#sanitiseToString`.
pub fn sanitise_to_string(s: &str) -> String {
    // A UTF-16 code unit takes at most three bytes of UTF-8, so longer strings have more than 20
    // units; only short strings need counting, keeping this constant-time.
    let len = if s.len() > 60 {
        usize::MAX
    } else {
        utf16_len(s) as usize
    };
    if len <= 20 {
        let mut units = [0; 20];
        for (slot, unit) in units.iter_mut().zip(s.encode_utf16()) {
            *slot = unit;
        }
        return sanitise_units(&units[..len]);
    }
    // Java keeps the first and last seven code units, possibly splitting surrogate pairs.
    let mut units = [0; 19];
    for (slot, unit) in units[..7].iter_mut().zip(s.encode_utf16()) {
        *slot = unit;
    }
    units[7..12].copy_from_slice(&[0x20, 0x2E, 0x2E, 0x2E, 0x20]);
    let mut tail = [0; 8];
    let mut n = 0;
    for c in s.chars().rev() {
        let mut buf = [0; 2];
        for &unit in c.encode_utf16(&mut buf).iter().rev() {
            if n < tail.len() {
                tail[n] = unit;
                n += 1;
            }
        }
        if n >= 7 {
            break;
        }
    }
    for (slot, unit) in units[12..].iter_mut().zip(tail[..7].iter().rev()) {
        *slot = *unit;
    }
    sanitise_units(&units)
}

/// [`sanitise_to_string`] on UTF-16 code units, for text that may contain unpaired surrogates.
pub fn sanitise_to_string_utf16(s: &[u16]) -> String {
    if s.len() <= 20 {
        return sanitise_units(s);
    }
    let mut units = Vec::with_capacity(19);
    units.extend_from_slice(&s[..7]);
    units.extend_from_slice(&[0x20, 0x2E, 0x2E, 0x2E, 0x20]);
    units.extend_from_slice(&s[s.len() - 7..]);
    sanitise_units(&units)
}

/// The escaping loop of `sanitiseToString`: Java steps through code units but reads code points,
/// so a surrogate pair is written as its code point followed by its low surrogate.
fn sanitise_units(units: &[u16]) -> String {
    let mut res = String::with_capacity(units.len());
    for (i, &unit) in units.iter().enumerate() {
        let c = match (unit, units.get(i + 1)) {
            (0xD800..=0xDBFF, Some(&low @ 0xDC00..=0xDFFF)) => {
                0x10000 + ((u32::from(unit) - 0xD800) << 10) + (u32::from(low) - 0xDC00)
            }
            _ => u32::from(unit),
        };
        match c {
            0x0A => res.push_str("\\n"),
            0x0D => res.push_str("\\r"),
            0x09 => res.push_str("\\t"),
            0x20..=0x7E => res.push(char::from(c as u8)),
            _ => {
                use std::fmt::Write;
                let _ = write!(res, "\\u{c:04x}");
            }
        }
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use codeql_js_ast::Position;
    use std::path::PathBuf;
    use std::sync::Arc;

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn sanitise_to_string_matches_java() {
        for (input, expected) in [
            ("\"a\"\n\t\u{1}é\r", "\"a\"\\n\\t\\u0001\\u00e9\\r"),
            ("😀", "\\u1f600\\ude00"),
            ("12345678901234567890", "12345678901234567890"),
            ("123456789012345678901", "1234567 ... 5678901"),
            // Seven units end in the middle of the first emoji and start in the middle of the
            // last one.
            (
                "abcdef😀xxxxxxxxxxxx😀zzzzzz",
                "abcdef\\ud83d ... \\ude00zzzzzz",
            ),
            (
                "abcde😀xxxxxxxxxxxxxx😀",
                "abcde\\u1f600\\ude00 ... xxxxx\\u1f600\\ude00",
            ),
        ] {
            assert_eq!(sanitise_to_string(input), expected, "{input:?}");
            assert_eq!(sanitise_to_string_utf16(&utf16(input)), expected);
        }
        assert_eq!(sanitise_to_string_utf16(&[0xD800, 0x61]), "\\ud800a");
        // 20 three-byte characters are 60 bytes and not abbreviated; 21 are.
        assert_eq!(sanitise_to_string(&"€".repeat(20)), "\\u20ac".repeat(20));
        assert_eq!(
            sanitise_to_string(&"€".repeat(21)),
            format!("{} ... {}", "\\u20ac".repeat(7), "\\u20ac".repeat(7))
        );
    }

    #[test]
    fn num_lines_and_line_match_java() {
        assert_eq!(num_lines(""), 0);
        assert_eq!(num_lines("a"), 1);
        assert_eq!(num_lines("a\r\nb\rc\n"), 3);
        assert_eq!(num_lines("a\u{2028}b\u{2029}\u{85}"), 3);
        assert_eq!(num_lines("\n\r\r\n"), 3);
    }

    #[test]
    fn indentation_matches_java_regex() {
        assert_eq!(indentation("  x"), Some((' ', 2)));
        assert_eq!(indentation("\t\tx y\u{1F600}"), Some(('\t', 2)));
        assert_eq!(indentation("\u{B}\u{85}"), Some(('\u{B}', 1)));
        for no_match in ["x", "", "   ", " \tx", "\u{A0}x", " x\u{85}", " x\u{2028}"] {
            assert_eq!(indentation(no_match), None, "{no_match:?}");
        }
    }

    struct Fixture {
        tw: TrapWriter,
        lm: LocationManager,
        metrics: ExtractionMetrics,
        file: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let mut tw = TrapWriter::in_memory(Arc::default());
            let file_label = tw.fresh_label();
            let file = PathBuf::from("/src/a.js");
            Fixture {
                tw,
                lm: LocationManager::new(file.clone(), file_label),
                metrics: ExtractionMetrics::new(),
                file,
            }
        }

        fn textual<'a>(&'a mut self, source: &'a str) -> TextualExtractor<'a> {
            TextualExtractor::new(
                &mut self.tw,
                &mut self.lm,
                source,
                true,
                &mut self.metrics,
                &self.file,
            )
        }

        fn trap(self) -> String {
            String::from_utf8(self.tw.finish().unwrap()).unwrap()
        }
    }

    #[test]
    fn extracts_lines_and_indentation() {
        let mut f = Fixture::new();
        let src = "a\r\n\t\u{1F600}b\n";
        let toplevel = f.tw.fresh_label();
        let mut tx = f.textual(src);
        assert_eq!(tx.extract_lines(src, toplevel), Position::new(2, 4, 8));
        assert_eq!(tx.num_lines(), 2);
        assert_eq!(tx.line(1), "a\r\n");
        assert_eq!(tx.line(7), "");
        assert!(!tx.is_snippet());
        assert!(!tx.has_non_trivial_source_map());
        assert_eq!(
            f.trap(),
            "#10000=*\n\
             #10001=*\n\
             lines(#10002,#10001,\"a\",\"\r\n\")\n\
             #10003=@\"loc,{#10000},1,1,1,1\"\n\
             locations_default(#10003,#10000,1,1,1,1)\n\
             hasLocation(#10002,#10003)\n\
             lines(#10004,#10001,\"\t\u{1F600}b\",\"\n\")\n\
             #10005=@\"loc,{#10000},2,1,2,4\"\n\
             locations_default(#10005,#10000,2,1,2,4)\n\
             hasLocation(#10004,#10005)\n\
             indentation(#10000,2,\"\t\",1)\n"
                .replace("lines(#10002", "#10002=*\nlines(#10002")
                .replace("lines(#10004", "#10004=*\nlines(#10004")
        );
    }

    #[test]
    fn snippet_lines_are_translated() {
        let mut f = Fixture::new();
        let toplevel = f.tw.fresh_label();
        f.lm.set_start(3, 5);
        let mut tx = f.textual(" x\n  y");
        tx.extract_lines(" x\n  y", toplevel);
        assert_eq!(
            tx.source_map().get_start(4),
            source_map::Position::new(4, 2, 4)
        );
        assert!(tx.has_non_trivial_source_map());
        let trap = f.trap();
        assert!(trap.contains("locations_default(#10003,#10000,3,5,3,6)\n"));
        assert!(trap.contains("indentation(#10000,3,\" \",1)\n"));
        assert!(trap.contains("locations_default(#10005,#10000,4,1,4,3)\n"));
        assert!(trap.contains("indentation(#10000,4,\" \",2)\n"));
    }

    #[test]
    fn last_line_without_terminator_and_empty_source() {
        let mut f = Fixture::new();
        let toplevel = f.tw.fresh_label();
        let mut tx = f.textual("");
        assert_eq!(tx.extract_lines("", toplevel), Position::new(0, 0, 0));
        assert_eq!(
            tx.extract_lines("\u{2028}", toplevel),
            Position::new(1, 0, 1)
        );
        assert_eq!(tx.extract_lines("ab", toplevel), Position::new(1, 2, 2));
    }
}
