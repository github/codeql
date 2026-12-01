// Derived from SnakeYAML 2.6, org/yaml/snakeyaml/reader/StreamReader.java,
// Copyright (c) 2008, SnakeYAML, licensed under the Apache License, Version 2.0; see NOTICE.

//! Port of `org.yaml.snakeyaml.reader.StreamReader` reading from a `java.io.StringReader`.

use super::chars::{LINEBR, is_printable};
use super::error::{Mark, YamlError};

type Result<T> = std::result::Result<T, YamlError>;

/// `StreamReader` reads 1023 UTF-16 units per `StringReader#read`, plus one more if the last one
/// is a high surrogate.
const CHUNK_UNITS: usize = 1023;

/// Port of `org.yaml.snakeyaml.reader.StreamReader`.
///
/// Java decodes the input lazily into a window of code points; this port keeps the whole input
/// and only simulates which prefix has been loaded, because loading is where unprintable
/// characters are reported.
pub(super) struct StreamReader<'a> {
    code_points: &'a [char],
    /// Number of code points loaded so far (Java's `dataLength`, as an absolute offset).
    loaded: usize,
    eof: bool,
    /// Code point offset of the current position (Java's `index`, equal to `pointer` as an
    /// absolute offset).
    index: usize,
    line: usize,
    column: usize,
}

impl<'a> StreamReader<'a> {
    pub(super) fn new(code_points: &'a [char]) -> Self {
        StreamReader {
            code_points,
            loaded: 0,
            eof: false,
            index: 0,
            line: 0,
            column: 0,
        }
    }

    pub(super) fn mark(&self) -> Mark {
        Mark {
            index: self.index,
            line: self.line,
            column: self.column,
        }
    }

    pub(super) fn forward(&mut self, length: usize) -> Result<()> {
        for _ in 0..length {
            if !self.ensure_enough_data(0)? {
                break;
            }
            let c = self.code_points[self.index];
            self.index += 1;
            if LINEBR.has(c)
                || (c == '\r'
                    && self.ensure_enough_data(0)?
                    && self.code_points[self.index] != '\n')
            {
                self.line += 1;
                self.column = 0;
            } else if c != '\u{FEFF}' {
                self.column += 1;
            }
        }
        Ok(())
    }

    /// The code point at the current position plus `index`, or `'\0'` past the loaded data.
    pub(super) fn peek(&mut self, index: usize) -> Result<char> {
        Ok(if self.ensure_enough_data(index)? {
            self.code_points[self.index + index]
        } else {
            '\0'
        })
    }

    pub(super) fn prefix(&mut self, length: usize) -> Result<&'a [char]> {
        if length == 0 {
            return Ok(&[]);
        }
        let end = if self.ensure_enough_data(length)? {
            self.index + length
        } else {
            (self.index + length).min(self.loaded)
        };
        // Java fails differently if `prefix_forward` ever moved past the loaded data; that does
        // not happen for the lengths the scanner peeks before.
        Ok(self.code_points.get(self.index..end).unwrap_or_default())
    }

    /// `prefix` as a `String`.
    pub(super) fn prefix_string(&mut self, length: usize) -> Result<String> {
        Ok(self.prefix(length)?.iter().collect())
    }

    /// Returns `prefix(length)` and moves past it; the prefix must not contain line breaks.
    pub(super) fn prefix_forward(&mut self, length: usize) -> Result<String> {
        let prefix = self.prefix_string(length)?;
        self.index += length;
        self.column += length;
        Ok(prefix)
    }

    fn ensure_enough_data(&mut self, size: usize) -> Result<bool> {
        if !self.eof && self.index + size >= self.loaded {
            self.update()?;
        }
        Ok(self.index + size < self.loaded)
    }

    /// Port of `StreamReader#update`: loads the next chunk, failing on its first unprintable
    /// code point.
    fn update(&mut self) -> Result<()> {
        if self.loaded == self.code_points.len() {
            self.eof = true;
            return Ok(());
        }
        let mut units = 0;
        let mut end = self.loaded;
        while end < self.code_points.len() && units < CHUNK_UNITS {
            units += self.code_points[end].len_utf16();
            end += 1;
        }
        if let Some(position) = (self.loaded..end).find(|&i| !is_printable(self.code_points[i])) {
            return Err(YamlError::Reader {
                position,
                code_point: self.code_points[position],
            });
        }
        self.loaded = end;
        Ok(())
    }

    pub(super) fn column(&self) -> usize {
        self.column
    }

    pub(super) fn index(&self) -> usize {
        self.index
    }

    pub(super) fn line(&self) -> usize {
        self.line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn line_breaks_and_bom() {
        let cps = chars("\u{FEFF}a\r\nb\rc\u{2028}d\r");
        let mut r = StreamReader::new(&cps);
        r.forward(3).unwrap();
        assert_eq!((r.line(), r.column()), (0, 2));
        r.forward(1).unwrap();
        assert_eq!((r.line(), r.column()), (1, 0));
        r.forward(2).unwrap();
        assert_eq!((r.line(), r.column()), (2, 0));
        r.forward(2).unwrap();
        assert_eq!((r.line(), r.column()), (3, 0));
        // A trailing '\r' does not end the line.
        r.forward(2).unwrap();
        assert_eq!((r.index(), r.line(), r.column()), (10, 3, 2));
        assert_eq!(r.peek(0).unwrap(), '\0');
    }

    #[test]
    fn unprintable_reported_when_its_chunk_loads() {
        let mut s = "a".repeat(1100);
        s.push('\u{1}');
        let cps = chars(&s);
        let mut r = StreamReader::new(&cps);
        assert_eq!(r.peek(1022).unwrap(), 'a');
        assert_eq!(
            r.peek(1023),
            Err(YamlError::Reader {
                position: 1100,
                code_point: '\u{1}'
            })
        );
    }
}
