//! Mapping offsets in a string derived from source text (e.g. the value of a string literal) back
//! to positions in the file.
//!
//! Port of `com.semmle.util.locations.{SourceMap, LineTable, OffsetTranslation, Position}` (the
//! CodeQL CLI's shared extractor library), plus `ASTExtractor#makeStringLiteralOffsets`, which builds the
//! translation for string literals. Offsets are UTF-16 code unit offsets, as in Java.

use std::sync::Arc;

/// A 1-based line and column with a 0-based offset.
///
/// Port of `com.semmle.util.locations.Position`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub line: i32,
    pub column: i32,
    pub offset: i32,
}

impl Position {
    pub fn new(line: i32, column: i32, offset: i32) -> Self {
        Position {
            line,
            column,
            offset,
        }
    }

    /// The position of `relative`, taken relative to this position.
    ///
    /// Port of `Position#append`.
    #[must_use]
    pub fn append(self, relative: Position) -> Position {
        let column_offset = if relative.line == 1 {
            self.column - 1
        } else {
            0
        };
        Position {
            line: self.line + relative.line - 1,
            column: column_offset + relative.column,
            offset: self.offset + relative.offset,
        }
    }
}

/// `java.util.Arrays#binarySearch(int[], int)`: `Ok` with the index of a match (which one, if
/// several, depends on the search order) or `Err` with the insertion point.
fn java_binary_search(values: &[i32], key: i32) -> Result<usize, usize> {
    // Java's exact probe sequence, which decides the match among equal anchors.
    let mut low = 0;
    let mut high = values.len();
    while low < high {
        let mid = (low + high - 1) >> 1;
        match values[mid].cmp(&key) {
            std::cmp::Ordering::Less => low = mid + 1,
            std::cmp::Ordering::Greater => high = mid,
            std::cmp::Ordering::Equal => return Ok(mid),
        }
    }
    Err(low)
}

/// The index of the entry `key` falls into: the last one at or before `key`, or the first one if
/// `key` precedes all.
fn floor_index(values: &[i32], key: i32) -> usize {
    match java_binary_search(values, key) {
        Ok(index) => index,
        Err(insertion) => insertion.saturating_sub(1),
    }
}

/// The start offsets of the lines of a text.
///
/// Port of `com.semmle.util.locations.LineTable`.
#[derive(Clone, Debug)]
pub struct LineTable {
    line_starts: Vec<i32>,
}

impl LineTable {
    /// Lines end at `\n`, `\r` and `\r\n`.
    pub fn new(text: &[u16]) -> Self {
        let mut line_starts = vec![0];
        let mut i = 0;
        while i < text.len() {
            match text[i] {
                0x0A => line_starts.push(i as i32 + 1),
                0x0D => {
                    if text.get(i + 1) == Some(&0x0A) {
                        i += 1;
                    }
                    line_starts.push(i as i32 + 1);
                }
                _ => {}
            }
            i += 1;
        }
        LineTable { line_starts }
    }

    /// Port of `LineTable#getPositionFromOffset`.
    pub fn position_from_offset(&self, offset: i32) -> Position {
        let line = floor_index(&self.line_starts, offset);
        let column = offset - self.line_starts[line];
        Position::new(line as i32 + 1, column + 1, offset)
    }

    /// The position just after the character at `offset`, on its line: unlike
    /// `position_from_offset(offset + 1)`, a line terminator ends its own line.
    ///
    /// Port of `LineTable#getEndPositionFromOffset`.
    pub fn end_position_from_offset(&self, offset: i32) -> Position {
        let line = floor_index(&self.line_starts, offset);
        let column = offset - self.line_starts[line];
        Position::new(line as i32 + 1, column + 2, offset)
    }

    /// The offset of the 0-based `line` and `column`; lines before the first map to 0 and lines
    /// after the last to the start of the last.
    ///
    /// Port of `LineTable#getOffsetFromPoint`.
    pub fn offset_from_point(&self, line: i32, column: i32) -> i32 {
        let Ok(line) = usize::try_from(line) else {
            return 0;
        };
        match self.line_starts.get(line) {
            Some(start) => start + column,
            None => self.line_starts.last().copied().unwrap_or(0),
        }
    }
}

/// A mapping from offsets in a derived string to offsets in the string it was derived from: the
/// identity, shifted by the delta of the closest preceding anchor.
///
/// Port of `com.semmle.util.locations.OffsetTranslation`.
#[derive(Clone, Debug, Default)]
pub struct OffsetTranslation {
    anchors: Vec<i32>,
    deltas: Vec<i32>,
}

impl OffsetTranslation {
    pub fn new() -> Self {
        Self::default()
    }

    /// Port of `OffsetTranslation#get`. Offsets before the first anchor use that anchor.
    ///
    /// # Panics
    /// If no anchor has been set, like Java.
    pub fn get(&self, x: i32) -> i32 {
        x + self.deltas[floor_index(&self.anchors, x)]
    }

    /// Maps `from` to `to`; later offsets grow at a 1:1 rate until the next anchor. Anchors are
    /// expected in sorted order.
    ///
    /// Port of `OffsetTranslation#set`.
    pub fn set(&mut self, from: i32, to: i32) {
        self.anchors.push(from);
        self.deltas.push(to - from);
    }

    /// Appends the translation of a string that follows this one: `other`'s anchors are moved by
    /// `offset` and its deltas by `delta`.
    ///
    /// Port of `OffsetTranslation#append`, which modifies and returns `this`.
    #[must_use]
    pub fn append(mut self, other: &OffsetTranslation, offset: i32, delta: i32) -> Self {
        for (anchor, d) in other.anchors.iter().zip(&other.deltas) {
            self.set(anchor + offset, d + delta);
        }
        self
    }
}

/// A mapping from the offsets of a string to their positions in the file it was derived from.
///
/// For a nested language, such as HTML in a JavaScript string literal, one inner character may
/// stand for several outer ones, and line breaks need not match: an inner one may come from a `\n`
/// escape, an outer one may be a backslash continuation. So a source map should map all the way
/// out to the positions of its base map (a [`LineTable`] with translations layered on top), not
/// reason about line breaks in the inner text.
///
/// Port of `com.semmle.util.locations.SourceMap`, a Java interface whose implementations are the
/// variants here.
#[derive(Clone, Debug)]
pub enum SourceMap {
    /// `SourceMap#fromString` / `#fromLineTable`: offsets in the text itself.
    Text(Arc<LineTable>),
    /// `SourceMap#offsetBy(int, OffsetTranslation)`.
    OffsetBy {
        inner: Box<SourceMap>,
        start_offset: i32,
        offsets: OffsetTranslation,
    },
    /// `SourceMap#legacyWithStartPos`.
    WithStartPos {
        inner: Box<SourceMap>,
        start_pos: Position,
    },
}

impl SourceMap {
    /// Port of `SourceMap#fromString`.
    pub fn from_text(text: &[u16]) -> Self {
        SourceMap::Text(Arc::new(LineTable::new(text)))
    }

    /// The map for a string derived from the text starting at `start_offset`, with the given
    /// character-to-character mapping. Port of `SourceMap#offsetBy(int, OffsetTranslation)`.
    #[must_use]
    pub fn offset_by(self, start_offset: i32, offsets: OffsetTranslation) -> Self {
        SourceMap::OffsetBy {
            inner: Box::new(self),
            start_offset,
            offsets,
        }
    }

    /// The map whose results are relative to `start_pos`. Port of `SourceMap#legacyWithStartPos`.
    #[must_use]
    pub fn with_start_pos(self, start_pos: Position) -> Self {
        SourceMap::WithStartPos {
            inner: Box::new(self),
            start_pos,
        }
    }

    /// The start of the source range of the character at `offset`.
    ///
    /// Port of `SourceMap#getStart`.
    pub fn get_start(&self, offset: i32) -> Position {
        match self {
            SourceMap::Text(lines) => lines.position_from_offset(offset),
            SourceMap::OffsetBy {
                inner,
                start_offset,
                offsets,
            } => inner.get_start(start_offset + offsets.get(offset)),
            SourceMap::WithStartPos { inner, start_pos } => {
                start_pos.append(inner.get_start(offset))
            }
        }
    }

    /// The exclusive end of the source range of the character at `offset`.
    ///
    /// Port of `SourceMap#getEnd`.
    pub fn get_end(&self, offset: i32) -> Position {
        match self {
            SourceMap::Text(lines) => lines.position_from_offset(offset + 1),
            SourceMap::OffsetBy {
                inner,
                start_offset,
                offsets,
            } => inner.get_end(start_offset + offsets.get(offset + 1) - 1),
            SourceMap::WithStartPos { inner, start_pos } => start_pos.append(inner.get_end(offset)),
        }
    }
}

/// The translation from offsets in the value of a string literal to offsets in its raw text
/// (including the quotes), accounting for escape sequences.
///
/// Port of `com.semmle.js.extractor.ASTExtractor.V#makeStringLiteralOffsets`.
pub fn make_string_literal_offsets(raw: &[u16]) -> OffsetTranslation {
    let is_octal_digit = |c: u16| (u16::from(b'0')..=u16::from(b'7')).contains(&c);
    let len = raw.len();
    let mut offsets = OffsetTranslation::new();
    offsets.set(0, 1); // Skip the initial quote.
    // Invariant: the raw character at `pos` corresponds to the value character at `pos - delta`.
    let mut pos = 1;
    let mut delta = 1;
    while pos + 1 < len {
        if raw[pos] != u16::from(b'\\') {
            pos += 1;
            continue;
        }
        // The length of the escape sequence, including the backslash, and the number of
        // characters it expands to.
        let length;
        let mut output_length = 1;
        let ch = raw[pos + 1];
        if is_octal_digit(ch) {
            // \N, \NN or \NNN
            let first_digit = pos + 1;
            let max_end = (first_digit + if ch <= u16::from(b'3') { 3 } else { 2 }).min(len);
            let mut end = first_digit;
            while end < max_end && is_octal_digit(raw[end]) {
                end += 1;
            }
            length = end - pos;
        } else if ch == u16::from(b'x') {
            length = 4;
        } else if ch == u16::from(b'u') && pos + 2 < len {
            if raw[pos + 2] == u16::from(b'{') {
                // \u{N...}: scan for the closing brace.
                let first_digit = pos + 3;
                let mut end = first_digit;
                let mut leading_zeros = 0;
                while end < len && raw[end] == u16::from(b'0') {
                    end += 1;
                    leading_zeros += 1;
                }
                while end < len && raw[end] != u16::from(b'}') {
                    end += 1;
                }
                if end - first_digit - leading_zeros > 4 {
                    output_length = 2; // A surrogate pair.
                }
                end += 1; // Include the brace.
                length = end - pos;
            } else {
                length = 6;
            }
        } else {
            // A simple escape such as \n, including line continuations.
            length = 2;
        }
        let end = (pos + length).min(len);
        let output_pos = pos as i32 - delta;
        // Map the next character to the adjusted offset.
        offsets.set(output_pos + output_length, end as i32);
        delta += length as i32 - output_length;
        pos = end;
    }
    offsets
}

#[cfg(test)]
mod tests {
    use super::{LineTable, OffsetTranslation, Position, SourceMap, make_string_literal_offsets};

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn string_literal_offsets_skip_escapes() {
        // 'x\.y\u{1F600}z': the value is "x.y😀z" (with the emoji as a surrogate pair).
        let offsets = make_string_literal_offsets(&utf16(r"'x\.y\u{1F600}z'"));
        let raw_offsets: Vec<i32> = (0..7).map(|i| offsets.get(i)).collect();
        assert_eq!(raw_offsets, [1, 2, 4, 5, 6, 14, 15]);
    }

    #[test]
    fn source_map_through_literal_on_later_line() {
        let raw = utf16("'a\\\nb'");
        let map = SourceMap::from_text(&raw)
            .offset_by(0, make_string_literal_offsets(&raw))
            .with_start_pos(Position::new(3, 5, 40));
        // `b` is on the next line of the raw literal.
        assert_eq!(map.get_start(2), Position::new(4, 1, 44));
        assert_eq!(map.get_start(0), Position::new(3, 6, 41));
    }

    #[test]
    fn lookups_before_the_first_entry_use_it() {
        let mut offsets = OffsetTranslation::new();
        offsets.set(2, 5);
        assert_eq!(offsets.get(0), 3);
        assert_eq!(
            LineTable::new(&utf16("a\r\nb"))
                .position_from_offset(-1)
                .line,
            1
        );
    }

    #[test]
    fn line_table_points_and_end_positions() {
        let table = LineTable::new(&utf16("a\r\nb\rc\n"));
        assert_eq!(table.offset_from_point(1, 1), 4);
        assert_eq!(table.offset_from_point(9, 0), 7);
        assert_eq!(table.offset_from_point(-1, 5), 0);
        assert_eq!(table.end_position_from_offset(2), Position::new(1, 4, 2));
        assert_eq!(table.end_position_from_offset(-1), Position::new(1, 1, -1));
    }
}
