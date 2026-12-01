//! JSON facts. Port of `com.semmle.js.extractor.JSONExtractor`.

use crate::extract::textual::{num_lines, sanitise_to_string_utf16};
use codeql_js_ast::json::{JsonValue, LiteralValue, SourceLocation};
use codeql_js_ast::{ParseError, Position};
use codeql_js_java::fmt::double_to_string;
use codeql_js_parser::json::{Crash, JsonError, parse_value};
use codeql_js_trap::{Label, LocationManager, TrapWriter};

/// Extracts the JSON file with contents `src` (UTF-16 code units).
///
/// Port of `com.semmle.js.extractor.JSONExtractor#extract`. Syntax errors are recorded as
/// `json_errors`; an error is returned only where the Java extractor dies with an unchecked
/// exception, which the caller reports as an internal error for the file. On success the file has
/// no lines of code or comments.
pub fn extract(src: &[u16], tw: &mut TrapWriter, lm: &mut LocationManager) -> Result<(), Crash> {
    // Java tolerates parse errors in all configurations, including the JSON fallback for `.js`
    // files, and its parser never reports recoverable errors.
    match parse_value(src) {
        Ok(value) => {
            lm.set_has_location_table("json_locations");
            let parent = lm.file_label();
            Visitor { src, tw, lm }.visit(&value, parent);
            Ok(())
        }
        Err(JsonError::Syntax(e)) => {
            populate_error(src, tw, lm, &e);
            Ok(())
        }
        Err(JsonError::Crash(c)) => Err(c),
    }
}

struct Visitor<'a> {
    src: &'a [u16],
    tw: &'a mut TrapWriter,
    lm: &'a mut LocationManager,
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

impl Visitor<'_> {
    /// Port of the anonymous `Visitor` in `com.semmle.js.extractor.JSONExtractor#extract`.
    ///
    /// Java recurses into nested values; this keeps pending work on an explicit stack instead, in
    /// the same order, so that deep nesting cannot overflow the native stack.
    fn visit(&mut self, root: &JsonValue, parent: Label) {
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
                    self.tw
                        .add_tuple("json_properties", &[obj.into(), name.into(), value.into()]);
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
                    let value = string_value(&l.value);
                    self.tw.add_tuple(
                        "json_literals",
                        &[value.as_str().into(), raw.as_str().into(), label.into()],
                    );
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

    fn emit(&mut self, loc: &SourceLocation, kind: i32, parent: Label, idx: usize) -> Label {
        let label = self.tw.fresh_label();
        let to_string = sanitise_to_string_utf16(self.source_of(loc));
        self.tw.add_tuple(
            "json",
            &[
                label.into(),
                kind.into(),
                parent.into(),
                idx.into(),
                to_string.as_str().into(),
            ],
        );
        self.lm.emit_node_location(
            self.tw,
            label,
            (loc.start.line, loc.start.column),
            (loc.end.line, loc.end.column),
        );
        label
    }

    fn source_of(&self, loc: &SourceLocation) -> &[u16] {
        let offset = |p: Position| usize::try_from(p.offset).unwrap_or_default();
        &self.src[offset(loc.start)..offset(loc.end)]
    }
}

// Port of com.semmle.js.extractor.JSONExtractor#populateError
fn populate_error(src: &[u16], tw: &mut TrapWriter, lm: &mut LocationManager, e: &ParseError) {
    let label = tw.fresh_label();
    tw.add_tuple(
        "json_errors",
        &[label.into(), format!("Error: {e}").as_str().into()],
    );
    let (line, column) = (e.position.line, e.position.column);
    // `src` comes from a string, so it has no unpaired surrogates.
    let lines = num_lines(&String::from_utf16_lossy(src));
    lm.emit_error_location(tw, label, line, column, lines);
}

/// Java's `String.valueOf(value)` of a literal value (`JSONLiteral#getStringValue`).
fn string_value(value: &LiteralValue) -> String {
    match value {
        LiteralValue::Null => "null".to_owned(),
        LiteralValue::Boolean(b) => b.to_string(),
        LiteralValue::Long(l) => l.to_string(),
        LiteralValue::Double(d) => double_to_string(*d),
        LiteralValue::String(s) => s.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::Arc;

    /// Extracts `source` as a file with label `#10000` and returns the TRAP text that follows.
    fn extract_str(source: &str) -> Result<String, Crash> {
        let mut tw = TrapWriter::in_memory(Arc::default());
        let file = tw.fresh_label();
        let mut lm = LocationManager::new(PathBuf::from("/a.json"), file);
        let src: Vec<u16> = source.encode_utf16().collect();
        extract(&src, &mut tw, &mut lm)?;
        let trap = String::from_utf8(tw.finish().unwrap()).unwrap();
        Ok(trap.strip_prefix("#10000=*\n").unwrap().to_owned())
    }

    #[test]
    fn extracts_values_and_errors() {
        assert_eq!(
            extract_str("{\"a\": 0.5}").unwrap(),
            "#10001=*\n\
             json(#10001,5,#10000,0,\"{\"\"a\"\": 0.5}\")\n\
             #10002=@\"loc,{#10000},1,1,1,10\"\n\
             locations_default(#10002,#10000,1,1,1,10)\n\
             json_locations(#10001,#10002)\n\
             #10003=*\n\
             json(#10003,2,#10001,0,\"0.5\")\n\
             #10004=@\"loc,{#10000},1,7,1,9\"\n\
             locations_default(#10004,#10000,1,7,1,9)\n\
             json_locations(#10003,#10004)\n\
             json_literals(\"0.5\",\"0.5\",#10003)\n\
             json_properties(#10001,\"a\",#10003)\n"
        );
        // Error locations use `hasLocation` and are clamped to the last line.
        assert_eq!(
            extract_str("[1\n").unwrap(),
            "#10001=*\n\
             json_errors(#10001,\"Error: Unterminated array literal\")\n\
             #10002=@\"loc,{#10000},1,1,1,1\"\n\
             locations_default(#10002,#10000,1,1,1,1)\n\
             hasLocation(#10001,#10002)\n"
        );
    }

    #[test]
    fn formats_doubles_like_java() {
        // 2^-44: the closest 16-digit decimal does not round-trip, so Java takes the next one up.
        let trap = extract_str("5.6843418860808015E-14").unwrap();
        assert!(
            trap.ends_with(
                "json_literals(\"5.684341886080802E-14\",\"5.6843418860808015E-14\",#10001)\n"
            ),
            "{trap}"
        );
    }

    #[test]
    fn extracts_deep_nesting_and_reports_crashes() {
        let depth = codeql_js_parser::json::MAX_DEPTH;
        let nested = format!(
            "{}1{}",
            "[{\"a\":".repeat(depth / 2),
            "}]".repeat(depth / 2)
        );
        let trap = extract_str(&nested).unwrap();
        assert_eq!(trap.matches("\njson(").count(), depth + 1);
        assert_eq!(extract_str("\"\\\t\""), Err(Crash::EscapeTableOverrun));
    }
}
