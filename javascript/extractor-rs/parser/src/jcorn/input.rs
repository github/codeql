//! The parser input as UTF-16 code units, and the scanning helpers of `com.semmle.jcorn.Whitespace`
//! and `com.semmle.jcorn.Locutil`.
//!
//! jcorn works on Java string indices, which count UTF-16 code units; working on the same units keeps
//! all positions, offsets and error messages identical. Source texts of locations are slices of the
//! UTF-8 source, so offsets are mapped back to bytes when they are recorded.

use std::sync::Arc;

use codeql_js_ast::{Position, Text};

pub(crate) struct Input {
    source: Arc<str>,
    units: Vec<u16>,
    /// For each non-ASCII character, the code unit offset after it and the number of UTF-8 bytes
    /// minus UTF-16 units up to there, to map offsets to bytes.
    non_ascii: Vec<(u32, u32)>,
    /// Whether the source has characters outside the BMP (so offsets can split a surrogate pair).
    astral: bool,
    /// The index into `non_ascii` found by the last lookup; lookups are mostly local.
    hint: std::cell::Cell<usize>,
}

impl Input {
    pub(crate) fn new(source: Arc<str>) -> Self {
        let units: Vec<u16> = if source.is_ascii() {
            source.bytes().map(u16::from).collect()
        } else {
            let mut units = Vec::with_capacity(source.len());
            units.extend(source.encode_utf16());
            units
        };
        let mut non_ascii = Vec::new();
        let mut astral = false;
        if !source.is_ascii() {
            let (mut unit, mut extra) = (0, 0);
            for c in source.chars() {
                unit += c.len_utf16() as u32;
                if !c.is_ascii() {
                    astral |= c.len_utf16() == 2;
                    extra += (c.len_utf8() - c.len_utf16()) as u32;
                    non_ascii.push((unit, extra));
                }
            }
        }
        Input {
            source,
            units,
            non_ascii,
            astral,
            hint: std::cell::Cell::new(0),
        }
    }

    pub(crate) fn units(&self) -> &[u16] {
        &self.units
    }

    /// Java `input.length()`.
    pub(crate) fn len(&self) -> usize {
        self.units.len()
    }

    /// The code unit at `i`, or -1 past the end (Port of com.semmle.jcorn.Parser#charAt).
    pub(crate) fn char_at(&self, i: usize) -> i32 {
        self.units.get(i).map_or(-1, |&u| i32::from(u))
    }

    /// Java `input.charAt(i)` for an index known to be in range.
    pub(crate) fn unit(&self, i: usize) -> u16 {
        self.units[i]
    }

    /// Java `String#codePointAt`.
    pub(crate) fn code_point_at(&self, i: usize) -> i32 {
        code_point_at(&self.units, i)
    }

    /// The byte offset in the source of a code unit offset (rounded down to a character boundary).
    pub(crate) fn byte_offset(&self, offset: usize) -> usize {
        let mut offset = offset.min(self.units.len());
        if self.non_ascii.is_empty() {
            return offset;
        }
        // Inside a surrogate pair: the start of the character.
        if self.astral
            && offset > 0
            && offset < self.units.len()
            && is_low_surrogate(self.units[offset])
        {
            offset -= 1;
        }
        // `i` is the number of non-ASCII characters ending at or before `offset`.
        let fits = |i: usize| {
            (i == 0 || self.non_ascii[i - 1].0 as usize <= offset)
                && self
                    .non_ascii
                    .get(i)
                    .is_none_or(|&(end, _)| end as usize > offset)
        };
        let hint = self.hint.get();
        let i = if fits(hint) {
            hint
        } else if hint < self.non_ascii.len() && fits(hint + 1) {
            hint + 1
        } else {
            self.non_ascii
                .partition_point(|&(end, _)| end as usize <= offset)
        };
        self.hint.set(i);
        let extra = if i == 0 { 0 } else { self.non_ascii[i - 1].1 };
        offset + extra as usize
    }

    /// The text between two code unit offsets, clamped like jcorn's `inputSubstring`: empty if
    /// `start` is past the end, `end` cut to the length. Java throws if `start > end`.
    ///
    /// Port of com.semmle.jcorn.Parser#inputSubstring.
    pub(crate) fn text(&self, start: usize, end: usize) -> Text {
        if start >= self.len() {
            return Text::in_source(0, 0);
        }
        let end = end.min(self.len());
        assert!(
            start <= end,
            "java.lang.StringIndexOutOfBoundsException: Range [{start}, {end}) out of bounds for length {}",
            self.len()
        );
        Text::in_source(self.byte_offset(start), self.byte_offset(end))
    }

    /// The code units between two offsets, clamped like [`Self::text`].
    pub(crate) fn slice(&self, start: usize, end: usize) -> &[u16] {
        if start >= self.len() {
            return &[];
        }
        let end = end.min(self.len());
        assert!(
            start <= end,
            "java.lang.StringIndexOutOfBoundsException: Range [{start}, {end}) out of bounds for length {}",
            self.len()
        );
        &self.units[start..end]
    }

    /// The source text between two offsets, as a string (lossy for split surrogate pairs).
    pub(crate) fn str(&self, start: usize, end: usize) -> &str {
        let range = self.text(start, end).source_range().unwrap_or(0..0);
        &self.source[range]
    }

    /// Whether `slice(start, end)` equals the ASCII string `s`.
    pub(crate) fn slice_eq(&self, start: usize, end: usize, s: &str) -> bool {
        units_eq(self.slice(start, end), s)
    }

    /// Java `input.indexOf(s, from)`; `s` is ASCII.
    pub(crate) fn index_of(&self, s: &str, from: usize) -> Option<usize> {
        let needle: Vec<u16> = s.encode_utf16().collect();
        if needle.is_empty() {
            return Some(from.min(self.len()));
        }
        self.units
            .get(from..)?
            .windows(needle.len())
            .position(|w| w == needle.as_slice())
            .map(|i| i + from)
    }

    /// The end of the match of `Whitespace.skipWhiteSpace` (or `skipWhiteSpaceNoNewline`) at `pos`:
    /// `(?:\s|//.*|/\*([^*]|\*(?!/))*\*/)*`, where `\s` is `[ \t\n\x0B\f\r]` (respectively
    /// `[ \t\x0B\f]`) and `.` is any character but a line terminator.
    ///
    /// Port of `Whitespace.skipWhiteSpace.matcher(input).find(pos)` / `m.end()`.
    pub(crate) fn skip_white_space(&self, mut pos: usize, allow_newline: bool) -> usize {
        loop {
            match self.char_at(pos) {
                0x20 | 0x09 | 0x0B | 0x0C => pos += 1,
                0x0A | 0x0D if allow_newline => pos += 1,
                0x2F => match self.char_at(pos + 1) {
                    0x2F => {
                        pos += 2;
                        while pos < self.len() && !is_regex_line_terminator(self.units[pos]) {
                            pos += 1;
                        }
                    }
                    0x2A => match self.index_of("*/", pos + 2) {
                        Some(end) => pos = end + 2,
                        None => return pos,
                    },
                    _ => return pos,
                },
                _ => return pos,
            }
        }
    }
}

/// Whether `c` is a line terminator for Java's regex `.`, which does not match
/// `\n`, `\r`, `\u0085`, `\u2028` or `\u2029`.
fn is_regex_line_terminator(c: u16) -> bool {
    matches!(c, 0x0A | 0x0D | 0x85 | 0x2028 | 0x2029)
}

pub(crate) fn is_low_surrogate(c: u16) -> bool {
    (0xDC00..=0xDFFF).contains(&c)
}

pub(crate) fn is_high_surrogate(c: u16) -> bool {
    (0xD800..=0xDBFF).contains(&c)
}

/// Java `String#codePointAt` on code units.
pub(crate) fn code_point_at(units: &[u16], i: usize) -> i32 {
    let c = units[i];
    if is_high_surrogate(c)
        && let Some(&d) = units.get(i + 1)
        && is_low_surrogate(d)
    {
        return ((i32::from(c) - 0xD800) << 10) + (i32::from(d) - 0xDC00) + 0x10000;
    }
    i32::from(c)
}

/// Whether the code units equal the ASCII string `s`.
pub(crate) fn units_eq(units: &[u16], s: &str) -> bool {
    units.len() == s.len() && units.iter().zip(s.bytes()).all(|(&u, b)| u == u16::from(b))
}

/// Java `(char) code` for a code point, or a surrogate pair (Port of
/// com.semmle.jcorn.Parser#codePointToString).
pub(crate) fn push_code_point(out: &mut Vec<u16>, code: i32) {
    if code <= 0xFFFF {
        out.push(code as u16);
    } else {
        let code = code - 0x10000;
        out.push(((code >> 10) + 0xD800) as u16);
        out.push(((code & 1023) + 0xDC00) as u16);
    }
}

/// Port of com.semmle.jcorn.Whitespace#isNewLine.
pub(crate) fn is_new_line(code: i32) -> bool {
    code == 10 || code == 13 || code == 0x2028 || code == 0x2029
}

/// Whether the code units contain a line break (`Whitespace.lineBreak`).
pub(crate) fn contains_line_break(units: &[u16]) -> bool {
    units
        .iter()
        .any(|&c| matches!(c, 0x0A | 0x0D | 0x2028 | 0x2029))
}

/// Whether the code units are exactly one line break: `lineBreakG.matcher(s).matches()`.
pub(crate) fn is_line_break(units: &[u16]) -> bool {
    matches!(units, [0x0D, 0x0A] | [0x0D | 0x0A | 0x2028 | 0x2029])
}

/// Port of com.semmle.jcorn.Whitespace#nonASCIIwhitespace.
pub(crate) fn is_non_ascii_whitespace(c: u16) -> bool {
    matches!(
        c,
        0x1680 | 0x180e | 0x2000..=0x200a | 0x202f | 0x205f | 0x3000 | 0xfeff
    )
}

/// The end of each line break (`\r\n?|\n|\u2028|\u2029`) that starts in `i..to`; the `\n` of a
/// `\r\n` may lie at `to`.
pub(crate) fn line_ends(units: &[u16], mut i: usize, to: usize) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        while i < to.min(units.len()) {
            i += 1;
            match units[i - 1] {
                0x0D if units.get(i) == Some(&0x0A) => i += 1,
                0x0A | 0x0D | 0x2028 | 0x2029 => {}
                _ => continue,
            }
            return Some(i);
        }
        None
    })
}

/// Port of com.semmle.jcorn.Locutil#getLineInfo.
pub(crate) fn get_line_info(input: &[u16], offset: usize) -> Position {
    let (line, cur) = line_ends(input, 0, offset).fold((1, 0), |(line, _), end| (line + 1, end));
    Position::new(line, offset as i32 - cur as i32, offset as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_offsets_of_non_ascii_input() {
        let src = "é😀x".repeat(100);
        let input = Input::new(src.clone().into());
        let mut unit = 0;
        for (byte, c) in src.char_indices() {
            assert_eq!(input.byte_offset(unit), byte, "unit {unit}");
            if c.len_utf16() == 2 {
                // Inside the pair: the start of the character.
                assert_eq!(input.byte_offset(unit + 1), byte);
            }
            unit += c.len_utf16();
        }
        assert_eq!(input.byte_offset(unit), src.len());
        assert_eq!(input.str(1, 3), "😀");
    }

    #[test]
    fn skip_white_space() {
        let input = Input::new(" /* a */ // b\n  x /* y".into());
        assert_eq!(input.skip_white_space(0, true), 16);
        assert_eq!(input.skip_white_space(0, false), 13);
        assert_eq!(input.skip_white_space(17, true), 18);
    }

    #[test]
    fn line_info() {
        let input: Vec<u16> = "a\r\nb\rc\nd".encode_utf16().collect();
        assert_eq!(get_line_info(&input, 0), Position::new(1, 0, 0));
        assert_eq!(get_line_info(&input, 3), Position::new(2, 0, 3));
        assert_eq!(get_line_info(&input, 7).line, 4);
        // A `\r\n` straddling the offset counts, leaving the offset before the line start.
        assert_eq!(get_line_info(&input, 2), Position::new(2, -1, 2));
    }
}
