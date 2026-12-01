//! Port of `com.semmle.extractor.yaml.YamlPopulator`.

use std::fmt::{self, Write as _};

use super::snakeyaml::{
    EventId, EventKind, JavaException, Mark, NodeKind, Parser, YamlError, reader_exception_string,
    resolve,
};

/// A column value of a TRAP tuple.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrapValue<'a, L> {
    Label(L),
    Int(i64),
    String(&'a str),
}

/// The part of `com.semmle.util.trap.TrapWriter` that YAML extraction uses, for the TRAP file of
/// the extracted file.
pub trait TrapSink {
    type Label: Copy;

    /// `TrapWriter#populateFile(extractedFile)`.
    fn populate_file(&mut self) -> Self::Label;

    /// `TrapWriter#freshLabel()`.
    fn fresh_label(&mut self) -> Self::Label;

    /// `TrapWriter#location(file, startLine, startColumn, endLine, endColumn)`.
    fn location(
        &mut self,
        file: Self::Label,
        start_line: i64,
        start_column: i64,
        end_line: i64,
        end_column: i64,
    ) -> Self::Label;

    /// `TrapWriter#addTuple(tableName, values...)`.
    fn add_tuple(&mut self, table: &str, values: &[TrapValue<'_, Self::Label>]);
}

/// An exception that `YamlPopulator#extract` throws; the tuples emitted before stay in the sink.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum YamlExtractError {
    /// The `UserError` for a parse error when parse errors are not tolerated; holds its message.
    Parse(String),
    /// Any other exception escaping the populator.
    Exception(JavaException),
}

impl fmt::Display for YamlExtractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            YamlExtractError::Parse(message) => f.write_str(message),
            YamlExtractError::Exception(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for YamlExtractError {}

/// Nesting depth of collections beyond which extraction fails like Java's `StackOverflowError`
/// in the recursive `YamlPopulator#extractNode` (deviation D5). With `-Xss16m` and a cold JIT,
/// Java extracted 85,500 nested sequences but failed at 86,000 and 87,000 (and with fewer
/// mappings), so the guard is the largest depth seen to fail. This port walks the nodes
/// iteratively and needs no stack per level.
const MAX_DEPTH: usize = 87_000;

/// `@yaml_node.kind`: the ordinals of `YamlPopulator.NodeKind`.
#[derive(Clone, Copy)]
enum YamlNodeKind {
    Scalar = 0,
    Mapping = 1,
    Sequence = 2,
    Alias = 3,
}

/// Extracts the YAML facts of a file with contents `source` into `sink`.
///
/// Port of `YamlPopulator#extract`: parse errors become a `yaml_errors` tuple if
/// `tolerate_parse_errors` holds (as in the autobuilder) and fail otherwise.
pub fn extract<S: TrapSink>(
    source: &str,
    sink: &mut S,
    tolerate_parse_errors: bool,
) -> Result<(), YamlExtractError> {
    let file = sink.populate_file();
    let code_points: Vec<char> = source.chars().collect();
    let mut populator = Populator {
        sink,
        source,
        code_points: &code_points,
        parser: Parser::new(&code_points),
        file,
        line_table: None,
    };
    match populator.extract_documents() {
        Ok(()) => Ok(()),
        Err(YamlError::Marked {
            problem,
            problem_mark,
        }) => {
            let line = problem_mark.line as i64 + 1;
            let column = problem_mark.column as i64 + 1;
            if !tolerate_parse_errors {
                return Err(YamlExtractError::Parse(format!(
                    "{problem}: {line}:{column}"
                )));
            }
            populator.emit_error(&problem, line, column);
            Ok(())
        }
        Err(YamlError::Reader {
            position,
            code_point,
        }) => {
            // SnakeYAML reports a code point offset, which the line table takes as a UTF-16 one.
            let (line, column) = populator
                .line_table()
                .end_position_from_offset(position as i64);
            if !tolerate_parse_errors {
                return Err(YamlExtractError::Parse(reader_exception_string(
                    position, code_point,
                )));
            }
            let message = format!(
                "Unexpected character {code_point}({})",
                u32::from(code_point)
            );
            populator.emit_error(&message, line, column);
            Ok(())
        }
        Err(YamlError::Other(e)) => Err(YamlExtractError::Exception(e)),
    }
}

/// A sequence or mapping whose children are being extracted.
struct Frame<L> {
    label: L,
    kind: YamlNodeKind,
    parent: L,
    idx: i64,
    tag: String,
    start_mark: Mark,
    /// The end mark of the start event, which ends the node if extraction fails within it.
    start_end_mark: Mark,
    /// The index of the next child (sequences), or of the next key-value pair (mappings).
    next_child: i64,
    /// Whether the value of the current key-value pair is next.
    value_pending: bool,
}

struct Populator<'a, S: TrapSink> {
    sink: &'a mut S,
    source: &'a str,
    code_points: &'a [char],
    parser: Parser<'a>,
    file: S::Label,
    line_table: Option<LineTable>,
}

impl<S: TrapSink> Populator<'_, S> {
    fn line_table(&mut self) -> &LineTable {
        self.line_table
            .get_or_insert_with(|| LineTable::new(self.source))
    }

    fn emit_error(&mut self, message: &str, line: i64, column: i64) {
        let label = self.sink.fresh_label();
        self.sink.add_tuple(
            "yaml_errors",
            &[TrapValue::Label(label), TrapValue::String(message)],
        );
        self.emit_location(label, line, column, line, column);
    }

    fn extract_documents(&mut self) -> Result<(), YamlError> {
        let mut idx = 0;
        while !self.at_stream_end()? {
            self.extract_document(idx)?;
            idx += 1;
        }
        Ok(())
    }

    /// Port of `YamlPopulator#atStreamEnd`.
    fn at_stream_end(&mut self) -> Result<bool, YamlError> {
        if self.parser.check_event(EventId::StreamStart)? {
            self.parser.get_event()?;
        }
        self.consume_comments()?;
        self.parser.check_event(EventId::StreamEnd)
    }

    fn get_event_skipping_comments(&mut self) -> Result<super::snakeyaml::Event, YamlError> {
        self.consume_comments()?;
        self.get_event()
    }

    /// `parser.getEvent()` where Java dereferences the event. The parser only returns `null` after
    /// the end of the stream, which the populator never reads past, so the exception (whose
    /// message Java would fill in) cannot happen.
    fn get_event(&mut self) -> Result<super::snakeyaml::Event, YamlError> {
        self.parser
            .get_event()?
            .ok_or(YamlError::Other(JavaException {
                class: "java.lang.NullPointerException",
                message: None,
            }))
    }

    fn check_event_skipping_comments(&mut self, id: EventId) -> Result<bool, YamlError> {
        self.consume_comments()?;
        self.parser.check_event(id)
    }

    fn consume_comments(&mut self) -> Result<(), YamlError> {
        while self.parser.check_event(EventId::Comment)? {
            let event = self.get_event()?;
            if let EventKind::Comment {
                comment_type,
                value,
            } = &event.kind
                && *comment_type != super::snakeyaml::CommentType::BlankLine
            {
                let label = self.sink.fresh_label();
                let to_string = self.mk_to_string(event.start_mark, event.end_mark);
                self.sink.add_tuple(
                    "yaml_comments",
                    &[
                        TrapValue::Label(label),
                        TrapValue::String(value),
                        TrapValue::String(&to_string),
                    ],
                );
                self.extract_location(label, event.start_mark, event.end_mark);
            }
        }
        Ok(())
    }

    /// Port of `YamlPopulator#extractDocument`.
    fn extract_document(&mut self, idx: i64) -> Result<(), YamlError> {
        // Drop the DOCUMENT-START event.
        self.consume_comments()?;
        self.parser.get_event()?;
        self.extract_node(self.file, idx)?;
        // Drop the DOCUMENT-END event.
        self.consume_comments()?;
        self.parser.get_event()?;
        Ok(())
    }

    /// Port of `YamlPopulator#extractNode`, with an explicit stack instead of recursion. If
    /// extraction fails, Java's `finally` blocks still emit every open collection, innermost
    /// first, as if it ended with its start event.
    fn extract_node(&mut self, parent: S::Label, idx: i64) -> Result<(), YamlError> {
        let mut stack = Vec::new();
        let result = self.extract_nodes(parent, idx, &mut stack);
        if result.is_err() {
            while let Some(frame) = stack.pop() {
                let end_mark = frame.start_end_mark;
                self.emit_node(&frame, end_mark);
            }
        }
        result
    }

    fn extract_nodes(
        &mut self,
        parent: S::Label,
        idx: i64,
        stack: &mut Vec<Frame<S::Label>>,
    ) -> Result<(), YamlError> {
        self.start_node(parent, idx, stack)?;
        while let Some(top) = stack.last() {
            let (label, kind, value_pending, next_child) =
                (top.label, top.kind, top.value_pending, top.next_child);
            let child_idx = if value_pending {
                -next_child
            } else {
                let end = match kind {
                    YamlNodeKind::Sequence => EventId::SequenceEnd,
                    _ => EventId::MappingEnd,
                };
                if self.check_event_skipping_comments(end)? {
                    let end_mark = self.get_event()?.end_mark;
                    if let Some(frame) = stack.pop() {
                        self.emit_node(&frame, end_mark);
                    }
                    continue;
                }
                next_child
            };
            if let Some(top) = stack.last_mut() {
                match kind {
                    YamlNodeKind::Mapping if !value_pending => top.value_pending = true,
                    _ => {
                        top.value_pending = false;
                        top.next_child += 1;
                    }
                }
            }
            self.start_node(label, child_idx, stack)?;
        }
        Ok(())
    }

    /// Extracts a scalar or alias, or pushes a frame for a collection.
    fn start_node(
        &mut self,
        parent: S::Label,
        idx: i64,
        stack: &mut Vec<Frame<S::Label>>,
    ) -> Result<(), YamlError> {
        let label = self.sink.fresh_label();
        let start = self.get_event_skipping_comments()?;
        let (kind, tag) = match &start.kind {
            EventKind::Alias { anchor } => {
                self.sink.add_tuple(
                    "yaml_aliases",
                    &[TrapValue::Label(label), TrapValue::String(anchor)],
                );
                (YamlNodeKind::Alias, String::new())
            }
            EventKind::Scalar {
                anchor,
                tag,
                plain_implicit,
                value,
                style,
            } => {
                self.emit_anchor(label, anchor.as_deref());
                let tag = get_tag(tag.as_deref(), NodeKind::Scalar, value, *plain_implicit);
                let style = style.indicator().map_or(0, |c| i64::from(u32::from(c)));
                self.sink.add_tuple(
                    "yaml_scalars",
                    &[
                        TrapValue::Label(label),
                        TrapValue::Int(style),
                        TrapValue::String(value),
                    ],
                );
                (YamlNodeKind::Scalar, tag)
            }
            EventKind::SequenceStart {
                anchor,
                tag,
                implicit,
            } => {
                self.emit_anchor(label, anchor.as_deref());
                let tag = get_tag(tag.as_deref(), NodeKind::Sequence, "", *implicit);
                (YamlNodeKind::Sequence, tag)
            }
            EventKind::MappingStart {
                anchor,
                tag,
                implicit,
            } => {
                self.emit_anchor(label, anchor.as_deref());
                let tag = get_tag(tag.as_deref(), NodeKind::Mapping, "", *implicit);
                (YamlNodeKind::Mapping, tag)
            }
            // Unreachable: the parser only produces node events here.
            _ => {
                return Err(YamlError::Other(JavaException {
                    class: "com.semmle.util.exception.CatastrophicError",
                    message: Some(format!("Unexpected YAML parser event: {:?}", start.id())),
                }));
            }
        };
        let frame = Frame {
            label,
            kind,
            parent,
            idx,
            tag,
            start_mark: start.start_mark,
            start_end_mark: start.end_mark,
            next_child: i64::from(matches!(kind, YamlNodeKind::Mapping)),
            value_pending: false,
        };
        match kind {
            YamlNodeKind::Sequence | YamlNodeKind::Mapping => {
                if stack.len() >= MAX_DEPTH {
                    return Err(YamlError::stack_overflow());
                }
                stack.push(frame);
            }
            YamlNodeKind::Scalar | YamlNodeKind::Alias => self.emit_node(&frame, start.end_mark),
        }
        Ok(())
    }

    fn emit_anchor(&mut self, label: S::Label, anchor: Option<&str>) {
        if let Some(anchor) = anchor {
            self.sink.add_tuple(
                "yaml_anchors",
                &[TrapValue::Label(label), TrapValue::String(anchor)],
            );
        }
    }

    /// The `finally` block of `YamlPopulator#extractNode`.
    fn emit_node(&mut self, frame: &Frame<S::Label>, end_mark: Mark) {
        let to_string = self.mk_to_string(frame.start_mark, end_mark);
        self.sink.add_tuple(
            "yaml",
            &[
                TrapValue::Label(frame.label),
                TrapValue::Int(frame.kind as i64),
                TrapValue::Label(frame.parent),
                TrapValue::Int(frame.idx),
                TrapValue::String(&frame.tag),
                TrapValue::String(&to_string),
            ],
        );
        self.extract_location(frame.label, frame.start_mark, end_mark);
    }

    /// Port of `YamlPopulator#mkToString`: the source text from `start` to `end`, up to the first
    /// line break, abbreviated and escaped.
    fn mk_to_string(&self, start: Mark, end: Mark) -> String {
        let text = self
            .code_points
            .get(start.index..end.index)
            .unwrap_or_default();
        let line = text
            .iter()
            .position(|&c| is_new_line(u32::from(c)))
            .map_or(text, |n| &text[..n]);
        let utf16 = |chars: &[char]| -> Vec<u16> {
            let mut units = Vec::new();
            for c in chars {
                units.extend_from_slice(c.encode_utf16(&mut [0; 2]));
            }
            units
        };
        if line.len() <= 20 {
            return sanitise_to_string(&utf16(line));
        }
        // More than 20 code points, so more than 20 UTF-16 units: only the first and last seven
        // units are shown.
        let head = utf16(&line[..7]);
        let tail = utf16(&line[line.len() - 7..]);
        let abbreviated: Vec<u16> = (head[..7].iter().copied())
            .chain(" ... ".encode_utf16())
            .chain(tail[tail.len() - 7..].iter().copied())
            .collect();
        sanitise_to_string(&abbreviated)
    }

    /// Port of `YamlPopulator#extractLocation`.
    fn extract_location(&mut self, label: S::Label, start: Mark, end: Mark) {
        // SnakeYAML's lines and columns are 0-based and its end positions exclusive.
        let start_line = start.line as i64 + 1;
        let start_column = start.column as i64 + 1;
        let mut end_line = end.line as i64 + 1;
        let mut end_column = end.column as i64;
        // Avoid emitting column zero for non-empty locations.
        if end_column == 0 && !(start_line == end_line && start_column == end_column) {
            let line_table = self.line_table();
            let mut offset = line_table.offset_from_point(end.line, end.column) - 1;
            while offset > 0 && is_new_line(u32::from(line_table.char_at(offset))) {
                offset -= 1;
            }
            (end_line, end_column) = line_table.end_position_from_offset(offset);
        }
        self.emit_location(label, start_line, start_column, end_line, end_column);
    }

    fn emit_location(
        &mut self,
        label: S::Label,
        start_line: i64,
        start_column: i64,
        end_line: i64,
        end_column: i64,
    ) {
        let file = self.file;
        let location = self
            .sink
            .location(file, start_line, start_column, end_line, end_column);
        self.sink.add_tuple(
            "locations_default",
            &[
                TrapValue::Label(location),
                TrapValue::Label(file),
                TrapValue::Int(start_line),
                TrapValue::Int(start_column),
                TrapValue::Int(end_line),
                TrapValue::Int(end_column),
            ],
        );
        self.sink.add_tuple(
            "yaml_locations",
            &[TrapValue::Label(label), TrapValue::Label(location)],
        );
    }
}

/// Port of `YamlPopulator#getTag`.
fn get_tag(explicit_tag: Option<&str>, kind: NodeKind, value: &str, implicit: bool) -> String {
    match explicit_tag {
        None | Some("!") => resolve(kind, value, implicit).to_owned(),
        Some(tag) => tag.to_owned(),
    }
}

/// Port of `YamlPopulator#isNewLine`.
fn is_new_line(c: u32) -> bool {
    matches!(c, 0x0A | 0x0D | 0x85 | 0x2028 | 0x2029)
}

/// Port of `YamlPopulator#sanitiseToString`, on UTF-16 code units like Java.
fn sanitise_to_string(units: &[u16]) -> String {
    let abbreviated: Vec<u16>;
    let units = if units.len() > 20 {
        abbreviated = (units[..7].iter().copied())
            .chain(" ... ".encode_utf16())
            .chain(units[units.len() - 7..].iter().copied())
            .collect();
        &abbreviated
    } else {
        units
    };
    let mut result = String::new();
    for i in 0..units.len() {
        // `String#codePointAt`: a surrogate pair starting at `i`, or the unit itself.
        let c = match (units[i], units.get(i + 1)) {
            (high @ 0xD800..=0xDBFF, Some(&low @ 0xDC00..=0xDFFF)) => {
                0x10000 + ((u32::from(high) - 0xD800) << 10) + (u32::from(low) - 0xDC00)
            }
            (unit, _) => u32::from(unit),
        };
        match c {
            0x20..=0x7E => result.push(char::from(c as u8)),
            0x0A => result.push_str("\\n"),
            0x0D => result.push_str("\\r"),
            0x09 => result.push_str("\\t"),
            _ => {
                let _ = write!(result, "\\u{c:04x}");
            }
        }
    }
    result
}

/// Port of `com.semmle.util.locations.LineTable`, which works on UTF-16 offsets and only breaks
/// lines at `\n`, `\r\n` and `\r`.
struct LineTable {
    utf16: Vec<u16>,
    line_starts: Vec<i64>,
}

impl LineTable {
    fn new(text: &str) -> Self {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let mut line_starts = vec![0];
        let mut i = 0;
        while i < utf16.len() {
            if utf16[i] == u16::from(b'\n') {
                line_starts.push(i as i64 + 1);
            } else if utf16[i] == u16::from(b'\r') {
                if utf16.get(i + 1) == Some(&u16::from(b'\n')) {
                    i += 1;
                }
                line_starts.push(i as i64 + 1);
            }
            i += 1;
        }
        LineTable { utf16, line_starts }
    }

    /// `source.charAt(offset)` for an offset within the text.
    fn char_at(&self, offset: i64) -> u16 {
        usize::try_from(offset)
            .ok()
            .and_then(|i| self.utf16.get(i))
            .copied()
            .unwrap_or(0)
    }

    /// `LineTable#getOffsetFromPoint` (0-based line and column).
    fn offset_from_point(&self, line: usize, column: usize) -> i64 {
        match self.line_starts.get(line) {
            Some(start) => start + column as i64,
            None => self.line_starts.last().copied().unwrap_or(0),
        }
    }

    /// `LineTable#getEndPositionFromOffset`: the 1-based line and column just after `offset`.
    fn end_position_from_offset(&self, offset: i64) -> (i64, i64) {
        let line = match self.line_starts.binary_search(&offset) {
            Ok(line) => line,
            Err(insertion_point) => insertion_point.saturating_sub(1),
        };
        let column = offset - self.line_starts[line];
        (line as i64 + 1, column + 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string_abbreviates_and_escapes_like_java() {
        let units = |s: &str| s.encode_utf16().collect::<Vec<_>>();
        assert_eq!(sanitise_to_string(&units("a: \"x\"")), "a: \"x\"");
        assert_eq!(
            sanitise_to_string(&units("0123456789abcdefghijk")),
            "0123456 ... efghijk"
        );
        assert_eq!(sanitise_to_string(&units("\t\u{e9}")), "\\t\\u00e9");
        // An astral character prints its code point, then its low surrogate again.
        assert_eq!(sanitise_to_string(&units("\u{1F600}")), "\\u1f600\\ude00");
        // Abbreviation can split a surrogate pair.
        assert_eq!(
            sanitise_to_string(&units("abcdef\u{1F600}xxxxxxxxxxxxxxxxx")),
            "abcdef\\ud83d ... xxxxxxx"
        );
    }

    #[test]
    fn line_table() {
        let table = LineTable::new("a\r\nb\rc\n");
        assert_eq!(table.line_starts, [0, 3, 5, 7]);
        assert_eq!(table.offset_from_point(1, 1), 4);
        assert_eq!(table.offset_from_point(9, 0), 7);
        assert_eq!(table.end_position_from_offset(2), (1, 4));
        assert_eq!(table.end_position_from_offset(-1), (1, 1));
    }
}
