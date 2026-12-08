//! Source positions and locations.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};

use crate::Text;

/// A source position identifying a single character.
///
/// Columns and offsets count UTF-16 code units, like the Java `String` indices they are ported from.
/// As in Java, some producers fill in dummy offsets, so equality, hashing and ordering only consider
/// the line and column.
///
/// Port of `com.semmle.js.ast.Position`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Position {
    /// The line number (1-based).
    pub line: i32,
    /// The column number (0-based).
    pub column: i32,
    /// The offset (0-based) from the start of the parsed text; may be a dummy value such as -1.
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
}

// Port of com.semmle.js.ast.Position#equals/hashCode/compareTo: the offset is ignored.
impl PartialEq for Position {
    fn eq(&self, other: &Self) -> bool {
        (self.line, self.column) == (other.line, other.column)
    }
}

impl Eq for Position {}

impl Hash for Position {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.line, self.column).hash(state);
    }
}

impl PartialOrd for Position {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Position {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.line, self.column).cmp(&(other.line, other.column))
    }
}

// Port of com.semmle.js.ast.Position#toString.
impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

/// The byte ranges of the line terminators of `src` in order: the matches of Java's
/// `\n|\r\n|\r|\u2028|\u2029`, which are also the line breaks of `ts.computeLineStarts`.
pub fn line_terminators(src: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    src.match_indices(['\n', '\r', '\u{2028}', '\u{2029}'])
        .filter(move |&(i, m)| !(m == "\n" && src[..i].ends_with('\r')))
        .map(move |(i, m)| match m {
            "\r" if src[i + 1..].starts_with('\n') => (i, i + 2),
            _ => (i, i + m.len()),
        })
}

/// A range of characters without its source text: a start position and an exclusive end position.
///
/// Port of `com.semmle.js.ast.SourceLocation` for the models without an [`crate::Ast`], which slice
/// the source text from their input by offset or never read it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: Position,
    pub end: Position,
}

impl Span {
    pub fn new(start: Position, end: Position) -> Self {
        Span { start, end }
    }
}

/// A source location: a range of characters and the source text it covers.
///
/// Nodes refer to locations through a [`crate::LocId`], so that two nodes can share one location
/// object as in Java. `source` is resolved with [`crate::Ast::text`] and is usually, but not always,
/// the text between the two positions (producers adjust positions and text independently). As in
/// Java, `source` and `end` are absent until a producer sets them (jcorn's `finishNode`); a few
/// reachable nodes are never finished, such as the `import` identifier of `import.meta`.
///
/// Port of `com.semmle.js.ast.SourceLocation`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SourceLocation {
    pub source: Option<Text>,
    pub start: Position,
    pub end: Option<Position>,
}

impl SourceLocation {
    pub fn new(source: Text, start: Position, end: Position) -> Self {
        SourceLocation {
            source: Some(source),
            start,
            end: Some(end),
        }
    }

    /// A location with only a start position (Java `new SourceLocation(start)`).
    pub fn at(start: Position) -> Self {
        SourceLocation {
            source: None,
            start,
            end: None,
        }
    }
}

// Port of com.semmle.js.ast.SourceLocation#equals/hashCode: only the positions are compared.
impl PartialEq for SourceLocation {
    fn eq(&self, other: &Self) -> bool {
        (self.start, self.end) == (other.start, other.end)
    }
}

impl Eq for SourceLocation {}

impl Hash for SourceLocation {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.start, self.end).hash(state);
    }
}
