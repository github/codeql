//! Location types for yeast ASTs.
//!
//! These are plain owned structs (mirroring tree-sitter's `Point`/`Range`) so
//! that code building an AST programmatically can populate node locations
//! without depending on tree-sitter. Conversions from the tree-sitter types
//! live in the crate root, next to the `from_tree` construction path.

use serde::{Deserialize, Serialize};

/// A position in a source file: a 0-based `row` (line) and 0-based `column`
/// (UTF-8 byte offset within the line), matching tree-sitter's convention.
/// Points are ordered by row, then column.
#[derive(
    Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
pub struct Point {
    pub row: usize,
    pub column: usize,
}

impl Point {
    pub fn new(row: usize, column: usize) -> Self {
        Self { row, column }
    }
}

/// A half-open source range: byte offsets plus start/end [`Point`]s. The end is
/// exclusive, matching tree-sitter's convention.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Range {
    pub start_byte: usize,
    pub end_byte: usize,
    pub start_point: Point,
    pub end_point: Point,
}

impl IntoIterator for Range {
    type Item = Range;
    type IntoIter = std::iter::Once<Range>;

    fn into_iter(self) -> Self::IntoIter {
        std::iter::once(self)
    }
}

impl Range {
    /// Return the smallest range containing both ranges.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self {
            start_byte: self.start_byte.min(other.start_byte),
            end_byte: self.end_byte.max(other.end_byte),
            start_point: self.start_point.min(other.start_point),
            end_point: self.end_point.max(other.end_point),
        }
    }

    /// Return an empty range anchored at this range's start.
    #[must_use]
    pub fn empty_at_start(self) -> Self {
        Self {
            end_byte: self.start_byte,
            end_point: self.start_point,
            ..self
        }
    }

    /// Return an empty range anchored at this range's end.
    #[must_use]
    pub fn empty_at_end(self) -> Self {
        Self {
            start_byte: self.end_byte,
            start_point: self.end_point,
            ..self
        }
    }

    /// Return whether this range contains no source bytes.
    pub fn is_empty(self) -> bool {
        self.start_byte == self.end_byte
    }

    pub(crate) fn ignoring_boundary_ranges(
        mut self,
        ignored: impl IntoIterator<Item = Self>,
    ) -> Self {
        let ignored: Vec<_> = ignored
            .into_iter()
            .filter(|range| !range.is_empty())
            .collect();
        loop {
            let previous = self;
            for range in &ignored {
                if *range == self {
                    return self.empty_at_start();
                }
                if range.start_byte == self.start_byte {
                    self.start_byte = range.end_byte;
                    self.start_point = range.end_point;
                }
                if range.end_byte == self.end_byte {
                    self.end_byte = range.start_byte;
                    self.end_point = range.start_point;
                }
            }
            if self == previous {
                return self;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Point, Range};

    fn range(start_byte: usize, end_byte: usize) -> Range {
        Range {
            start_byte,
            end_byte,
            start_point: Point::new(0, start_byte),
            end_point: Point::new(0, end_byte),
        }
    }

    #[test]
    fn points_are_ordered_by_row_then_column() {
        assert!(Point::new(0, 100) < Point::new(1, 0));
        assert!(Point::new(1, 2) < Point::new(1, 3));
        assert_eq!(
            Point::new(1, 2).cmp(&Point::new(1, 2)),
            std::cmp::Ordering::Equal
        );
    }

    #[test]
    fn union_contains_both_ranges() {
        let first = Range {
            start_byte: 2,
            end_byte: 12,
            start_point: Point::new(0, 2),
            end_point: Point::new(1, 2),
        };
        let second = Range {
            start_byte: 8,
            end_byte: 15,
            start_point: Point::new(0, 8),
            end_point: Point::new(1, 5),
        };
        let expected = Range {
            start_byte: 2,
            end_byte: 15,
            start_point: Point::new(0, 2),
            end_point: Point::new(1, 5),
        };

        assert_eq!(first.union(second), expected);
        assert_eq!(second.union(first), expected);
        assert_eq!(expected.union(first), expected);
    }

    #[test]
    fn empty_ignored_ranges_do_not_change_boundaries() {
        let source = range(0, 5);

        assert_eq!(
            source.ignoring_boundary_ranges([range(0, 0), range(5, 5)]),
            source
        );
    }
}
