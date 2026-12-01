//! JSON facts. Port of `com.semmle.js.extractor.JSONExtractor`.
//!
//! Tuples go to a [`JsonSink`], which stands for the `TrapWriter`, `LocationManager` and
//! `TextualExtractor` the Java extractor writes through.

use codeql_js_ast::json::{JsonValue, LiteralValue, ParseError, SourceLocation};
use codeql_js_parser::json::{Crash, JsonError, parse_value};
use std::fmt::Write;

/// Receives the facts of a JSON file.
pub trait JsonSink {
    type Label: Copy;

    /// The label of the file (`LocationManager#getFileLabel`).
    fn file_label(&self) -> Self::Label;

    /// A new fresh label (`TrapWriter#freshLabel`).
    fn fresh_label(&mut self) -> Self::Label;

    /// `json(id, kind, parent, idx, tostring)`.
    fn json(
        &mut self,
        id: Self::Label,
        kind: i32,
        parent: Self::Label,
        idx: usize,
        to_string: &str,
    );

    /// `json_literals(value, raw, expr)`.
    fn json_literals(&mut self, value: &str, raw: &str, expr: Self::Label);

    /// `json_properties(obj, property, value)`.
    fn json_properties(&mut self, obj: Self::Label, property: &str, value: Self::Label);

    /// `json_errors(id, message)`.
    fn json_errors(&mut self, id: Self::Label, message: &str);

    /// `LocationManager#setHasLocationTable`: the relation subsequent locations are recorded in.
    fn set_has_location_table(&mut self, table: &'static str);

    /// `LocationManager#emitSnippetLocation`: a 1-based location with inclusive end column.
    fn emit_snippet_location(&mut self, label: Self::Label, sl: i64, sc: i64, el: i64, ec: i64);
}

/// Extracts the JSON file with contents `source`.
///
/// Port of `com.semmle.js.extractor.JSONExtractor#extract`. Syntax errors are recorded as
/// `json_errors`; an error is returned only where the Java extractor dies with an unchecked
/// exception, which the caller reports as an internal error for the file. On success the file has
/// no lines of code or comments.
pub fn extract<S: JsonSink>(source: &str, sink: &mut S) -> Result<(), Crash> {
    let src: Vec<u16> = source.encode_utf16().collect();
    // Java tolerates parse errors in all configurations, including the JSON fallback for `.js`
    // files, and its parser never reports recoverable errors.
    match parse_value(&src) {
        Ok(value) => {
            sink.set_has_location_table("json_locations");
            let parent = sink.file_label();
            Visitor { src: &src, sink }.visit(&value, parent);
            Ok(())
        }
        Err(JsonError::Syntax(e)) => {
            populate_error(&src, sink, &e);
            Ok(())
        }
        Err(JsonError::Crash(c)) => Err(c),
    }
}

struct Visitor<'a, S> {
    src: &'a [u16],
    sink: &'a mut S,
}

/// Pending work of [`Visitor::visit`].
enum Task<'v, L> {
    Visit {
        nd: &'v JsonValue,
        parent: L,
        idx: usize,
        /// The object and key if `nd` is a property value.
        property_of: Option<(L, &'v str)>,
    },
    Property {
        obj: L,
        name: &'v str,
        value: L,
    },
}

impl<S: JsonSink> Visitor<'_, S> {
    /// Port of the anonymous `Visitor` in `com.semmle.js.extractor.JSONExtractor#extract`.
    ///
    /// Java recurses into nested values; this keeps pending work on an explicit stack instead, in
    /// the same order, so that deep nesting cannot overflow the native stack.
    fn visit(&mut self, root: &JsonValue, parent: S::Label) {
        let mut tasks = vec![Task::Visit {
            nd: root,
            parent,
            idx: 0,
            property_of: None,
        }];
        while let Some(task) = tasks.pop() {
            let (nd, parent, idx, property_of) = match task {
                Task::Visit {
                    nd,
                    parent,
                    idx,
                    property_of,
                } => (nd, parent, idx, property_of),
                Task::Property { obj, name, value } => {
                    self.sink.json_properties(obj, name, value);
                    continue;
                }
            };
            let kind = match nd {
                JsonValue::Literal(l) => match l.value {
                    LiteralValue::Null => 0,
                    LiteralValue::Boolean(_) => 1,
                    LiteralValue::Long(_) | LiteralValue::Double(_) => 2,
                    LiteralValue::String(_) => 3,
                },
                JsonValue::Array(_) => 4,
                JsonValue::Object(_) => 5,
            };
            let label = self.emit(nd.loc(), kind, parent, idx);
            // The `json_properties` tuple follows the facts of the whole value.
            if let Some((obj, name)) = property_of {
                tasks.push(Task::Property {
                    obj,
                    name,
                    value: label,
                });
            }
            match nd {
                JsonValue::Literal(l) => {
                    let raw = String::from_utf16_lossy(self.source_of(&l.loc));
                    self.sink
                        .json_literals(&string_value(&l.value), &raw, label);
                }
                JsonValue::Array(a) => {
                    tasks.extend(
                        a.elements
                            .iter()
                            .enumerate()
                            .rev()
                            .map(|(i, nd)| Task::Visit {
                                nd,
                                parent: label,
                                idx: i,
                                property_of: None,
                            }),
                    );
                }
                JsonValue::Object(o) => {
                    tasks.extend(
                        o.properties
                            .iter()
                            .enumerate()
                            .rev()
                            .map(|(i, (name, nd))| Task::Visit {
                                nd,
                                parent: label,
                                idx: i,
                                property_of: Some((label, name.as_str())),
                            }),
                    );
                }
            }
        }
    }

    fn emit(&mut self, loc: &SourceLocation, kind: i32, parent: S::Label, idx: usize) -> S::Label {
        let label = self.sink.fresh_label();
        let to_string = sanitise_to_string(self.source_of(loc));
        self.sink.json(label, kind, parent, idx, &to_string);
        emit_node_location(self.sink, loc, label);
        label
    }

    fn source_of(&self, loc: &SourceLocation) -> &[u16] {
        &self.src[loc.start.offset..loc.end.offset]
    }
}

// Port of com.semmle.js.extractor.JSONExtractor#populateError
fn populate_error<S: JsonSink>(src: &[u16], sink: &mut S, e: &ParseError) {
    let label = sink.fresh_label();
    sink.json_errors(label, &format!("Error: {e}"));
    // Port of com.semmle.js.extractor.LocationManager#emitErrorLocation
    let line = e.position.line.min(num_lines(src)).max(1);
    let column = (e.position.column + 1).max(1);
    sink.emit_snippet_location(label, line, column, line, column);
}

// Port of com.semmle.js.extractor.LocationManager#emitNodeLocation
fn emit_node_location<S: JsonSink>(sink: &mut S, loc: &SourceLocation, label: S::Label) {
    let sl = loc.start.line;
    // the parser uses 0-based start columns and exclusive end columns
    let sc = loc.start.column + 1;
    let (mut el, mut ec) = (loc.end.line, loc.end.column);
    // standardise empty locations
    if el < sl || el == sl && ec < sc {
        el = sl;
        ec = sc - 1;
    }
    sink.emit_snippet_location(label, sl, sc, el, ec);
}

/// Java's `String.valueOf(value)` of a literal value (`JSONLiteral#getStringValue`).
fn string_value(value: &LiteralValue) -> String {
    match value {
        LiteralValue::Null => "null".to_owned(),
        LiteralValue::Boolean(b) => b.to_string(),
        LiteralValue::Long(l) => l.to_string(),
        LiteralValue::Double(d) => java_double_to_string(*d),
        LiteralValue::String(s) => s.clone(),
    }
}

// TODO(P0b): use the trap crate's `Double.toString` port once it lands.
/// Port of `java.lang.Double#toString(double)` (JDK 19+): the shortest round-tripping decimal with
/// at least two significant digits, in plain notation for `1e-3 <= |d| < 1e7` and as `d.dddEn`
/// otherwise.
fn java_double_to_string(d: f64) -> String {
    if d.is_nan() {
        return "NaN".to_owned();
    }
    if d.is_infinite() {
        return if d < 0.0 { "-Infinity" } else { "Infinity" }.to_owned();
    }
    if d == 0.0 {
        return if d.is_sign_negative() { "-0.0" } else { "0.0" }.to_owned();
    }
    // Java picks the closest decimal with max(shortest, 2) significant digits.
    let shortest = format!("{:e}", d.abs());
    let digits = shortest
        .split_once('e')
        .map_or(shortest.as_str(), |(m, _)| m)
        .bytes()
        .filter(u8::is_ascii_digit)
        .count();
    let sci = format!("{:.*e}", digits.max(2) - 1, d.abs());
    let (mantissa, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let mut out = String::new();
    if d < 0.0 {
        out.push('-');
    }
    if (-3..7).contains(&exp) {
        let point = exp + 1;
        if point <= 0 {
            out.push_str("0.");
            out.extend(std::iter::repeat_n('0', point.unsigned_abs() as usize));
            out.push_str(digits);
        } else {
            let point = point as usize;
            if digits.len() <= point {
                out.push_str(digits);
                out.extend(std::iter::repeat_n('0', point - digits.len()));
                out.push_str(".0");
            } else {
                out.push_str(&digits[..point]);
                out.push('.');
                out.push_str(&digits[point..]);
            }
        }
    } else {
        out.push_str(&digits[..1]);
        out.push('.');
        out.push_str(if digits.len() > 1 { &digits[1..] } else { "0" });
        let _ = write!(out, "E{exp}");
    }
    out
}

// TODO(X3): share with the port of TextualExtractor.
/// Port of `com.semmle.js.extractor.TextualExtractor#sanitiseToString` on UTF-16 code units:
/// abbreviates text longer than 20 units and escapes characters outside printable ASCII.
fn sanitise_to_string(text: &[u16]) -> String {
    let abbreviated: Vec<u16>;
    let text = if text.len() > 20 {
        let ellipsis: Vec<u16> = " ... ".encode_utf16().collect();
        abbreviated = [&text[..7], &ellipsis, &text[text.len() - 7..]].concat();
        &abbreviated
    } else {
        text
    };
    let mut res = String::new();
    for i in 0..text.len() {
        // Java's `codePointAt(i)`; the loop still advances by one unit after a surrogate pair.
        let c = match char::decode_utf16(text[i..].iter().copied()).next() {
            Some(Ok(c)) => u32::from(c),
            _ => u32::from(text[i]),
        };
        match c {
            0x0A => res.push_str("\\n"),
            0x0D => res.push_str("\\r"),
            0x09 => res.push_str("\\t"),
            0x20..=0x7E => res.push(char::from(c as u8)),
            _ => {
                let _ = write!(res, "\\u{c:04x}");
            }
        }
    }
    res
}

// TODO(X3): share with the port of TextualExtractor.
/// Port of `com.semmle.js.extractor.TextualExtractor#getNumLines`: the number of lines, where
/// `\n`, `\r\n`, `\r`, U+2028 and U+2029 end a line.
fn num_lines(src: &[u16]) -> i64 {
    let mut n = 0;
    let mut end = 0;
    let mut i = 0;
    while i < src.len() {
        match src[i] {
            0x0D if src.get(i + 1) == Some(&0x0A) => {
                i += 2;
                n += 1;
                end = i;
            }
            0x0A | 0x0D | 0x2028 | 0x2029 => {
                i += 1;
                n += 1;
                end = i;
            }
            _ => i += 1,
        }
    }
    if end < src.len() {
        n += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    /// Counts `json` tuples.
    struct Count(u32);

    impl JsonSink for Count {
        type Label = ();
        fn file_label(&self) {}
        fn fresh_label(&mut self) {}
        fn json(&mut self, (): (), _: i32, (): (), _: usize, _: &str) {
            self.0 += 1;
        }
        fn json_literals(&mut self, _: &str, _: &str, (): ()) {}
        fn json_properties(&mut self, (): (), _: &str, (): ()) {}
        fn json_errors(&mut self, (): (), _: &str) {}
        fn set_has_location_table(&mut self, _: &'static str) {}
        fn emit_snippet_location(&mut self, (): (), _: i64, _: i64, _: i64, _: i64) {}
    }

    #[test]
    fn extracts_deep_nesting_and_reports_crashes() {
        let depth = codeql_js_parser::json::MAX_DEPTH;
        let nested = format!(
            "{}1{}",
            "[{\"a\":".repeat(depth / 2),
            "}]".repeat(depth / 2)
        );
        let mut count = Count(0);
        assert_eq!(extract(&nested, &mut count), Ok(()));
        assert_eq!(count.0 as usize, depth + 1);
        assert_eq!(
            extract("\"\\\t\"", &mut count),
            Err(Crash::EscapeTableOverrun)
        );
    }

    #[test]
    fn sanitise_to_string_matches_java() {
        assert_eq!(
            sanitise_to_string(&utf16("\"a\"\n\t\u{1}é")),
            "\"a\"\\n\\t\\u0001\\u00e9"
        );
        // A surrogate pair prints as its code point and then its low surrogate.
        assert_eq!(sanitise_to_string(&utf16("😀")), "\\u1f600\\ude00");
        // Abbreviation can split a surrogate pair.
        assert_eq!(
            sanitise_to_string(&utf16("\"abcde😀xxxxxxxxxxxxxxxxx\"")),
            "\"abcde\\ud83d ... xxxxxx\""
        );
    }

    #[test]
    fn num_lines_matches_java() {
        assert_eq!(num_lines(&utf16("")), 0);
        assert_eq!(num_lines(&utf16("a")), 1);
        assert_eq!(num_lines(&utf16("a\r\nb\rc\n")), 3);
        assert_eq!(num_lines(&utf16("a\u{2028}b\u{2029}")), 2);
    }

    #[test]
    fn java_double_to_string_matches_java() {
        let cases = [
            (0.5, "0.5"),
            (1e19, "1.0E19"),
            (1.5e-7, "1.5E-7"),
            (0.001, "0.001"),
            (1_234_567.0, "1234567.0"),
            (12_345_678.9, "1.23456789E7"),
            (2e-3, "0.002"),
            (-2.5, "-2.5"),
            (f64::INFINITY, "Infinity"),
            (5e-324, "4.9E-324"),
            (1.0e23, "1.0E23"),
        ];
        for (d, expected) in cases {
            assert_eq!(java_double_to_string(d), expected, "{d:e}");
        }
    }
}
