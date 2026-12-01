//! Line/column positions of UTF-16 offsets.

/// Line starts of a text, with `\r\n`, `\r` and `\n` as line breaks.
///
/// Port of `com.semmle.util.locations.LineTable`. The HTML parser's own row/column numbering
/// (used for the locations of HTML nodes in plain HTML files) follows the same rules.
#[derive(Debug, Clone)]
pub struct LineTable {
    line_starts: Vec<usize>,
}

impl LineTable {
    pub fn new(text: &[u16]) -> Self {
        let mut line_starts = vec![0];
        let mut i = 0;
        while i < text.len() {
            match text[i] {
                0x0A => line_starts.push(i + 1),
                0x0D => {
                    if text.get(i + 1) == Some(&0x0A) {
                        i += 1;
                    }
                    line_starts.push(i + 1);
                }
                _ => {}
            }
            i += 1;
        }
        LineTable { line_starts }
    }

    /// The 1-based line and column of an offset. Port of `LineTable#getPositionFromOffset`.
    pub fn position(&self, offset: usize) -> (i32, i32) {
        let line = self.line_starts.partition_point(|&s| s <= offset).max(1) - 1;
        let column = offset as i64 - self.line_starts[line] as i64;
        (to_i32(line as i64 + 1), to_i32(column + 1))
    }
}

/// Maps offsets in the text handed to the HTML extractor back to 1-based file positions.
///
/// Port of `com.semmle.util.locations.SourceMap`; embedded HTML (string literals in JavaScript)
/// uses a map through the literal's escapes.
pub trait SourceMap {
    /// The position of the character at `offset`.
    fn start(&self, offset: usize) -> (i32, i32);

    /// The position just after the character at `offset` (by default the start of the next
    /// character).
    fn end(&self, offset: usize) -> (i32, i32) {
        self.start(offset + 1)
    }
}

impl SourceMap for LineTable {
    fn start(&self, offset: usize) -> (i32, i32) {
        self.position(offset)
    }
}

fn to_i32(v: i64) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use super::LineTable;

    #[test]
    fn line_breaks() {
        let text: Vec<u16> = "a\r\nb\rc\nd\u{2028}e".encode_utf16().collect();
        let lt = LineTable::new(&text);
        let positions: Vec<_> = (0..=text.len()).map(|o| lt.position(o)).collect();
        assert_eq!(
            positions,
            [
                (1, 1),
                (1, 2),
                (1, 3),
                (2, 1),
                (2, 2),
                (3, 1),
                (3, 2),
                (4, 1),
                (4, 2),
                (4, 3),
                (4, 4)
            ]
        );
    }
}
