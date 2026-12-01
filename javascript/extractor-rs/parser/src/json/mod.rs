/*
 * Port of com.semmle.js.parser.JSONParser, which is based on
 * org.mozilla.javascript.json.JsonParser from Rhino.
 *
 * Original licensing information:
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/.
 */

//! JSON parser of the JavaScript extractor.
//!
//! Port of `com.semmle.js.parser.JSONParser`, including its leniencies: comments, trailing commas,
//! duplicate keys and Java's number and `\u` escape parsing. It works on UTF-16 code units so that
//! positions, error messages and node source texts match Java exactly.

use codeql_js_ast::json::{
    JsonArray, JsonLiteral, JsonObject, JsonValue, LiteralValue, ParseError, Position,
    SourceLocation,
};
use std::fmt;

/// Nesting depth beyond which parsing fails like Java's `StackOverflowError` (deviation D5).
///
/// Java's limit depends on its stack size (`-Xss16m`) and JIT state. With a cold JIT it extracts
/// about 35,300 nested arrays or 33,100 nested objects; warmed up by a long extraction run, it
/// extracted up to 74,413 nested arrays and 84,375 nested objects (and then ran out of a 27 GiB
/// heap). The guard leaves a margin for the run-to-run variation of the JIT. Parsing and
/// extraction use explicit stacks, so this guard only needs to be at least Java's maximum.
pub const MAX_DEPTH: usize = 100_000;

/// Why [`parse_value`] failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JsonError {
    /// A syntax error, which the extractor records as a `json_errors` tuple.
    Syntax(ParseError),
    /// The Java parser fails with an unchecked exception here; the extractor reports it as an
    /// internal error for the file.
    Crash(Crash),
}

/// An unchecked Java exception thrown by `JSONParser`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crash {
    /// A backslash followed by a tab character in a string: Java's escape table lookup runs off
    /// the end of the table.
    EscapeTableOverrun,
    /// Nesting deeper than [`MAX_DEPTH`].
    StackOverflow,
}

impl fmt::Display for Crash {
    /// Formats the crash as Java's `Throwable#toString` of the corresponding exception.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::EscapeTableOverrun => {
                "java.lang.StringIndexOutOfBoundsException: Index 16 out of bounds for length 16"
            }
            Self::StackOverflow => "java.lang.StackOverflowError",
        })
    }
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(e) => e.fmt(f),
            Self::Crash(c) => c.fmt(f),
        }
    }
}

impl std::error::Error for JsonError {}

type Result<T> = std::result::Result<T, JsonError>;

/// Parses `src` (UTF-16 code units) as a single JSON value.
///
/// Port of `com.semmle.js.parser.JSONParser#parseValue`. Java also returns a list of recoverable
/// errors, which is always empty, so it is omitted.
pub fn parse_value(src: &[u16]) -> Result<JsonValue> {
    let mut parser = Parser {
        src,
        line: 1,
        column: 0,
        offset: 0,
    };
    let value = parser.read_value()?;
    parser.consume_whitespace()?;
    if parser.offset < src.len() {
        return parser.raise("Expected end of input");
    }
    Ok(value)
}

/// Java's `Character.MAX_VALUE`, which `peek` returns at the end of the input.
const EOF: u16 = 0xFFFF;

const fn unit(c: char) -> u16 {
    c as u16
}

/// Port of `JSONParser.ESCAPES`: pairs of an escape character and its replacement, looked up with
/// `indexOf`, so a replacement character itself also maps to the next character in the table.
const ESCAPES: [u16; 16] = [
    unit('"'),
    unit('"'),
    unit('\\'),
    unit('\\'),
    unit('/'),
    unit('/'),
    unit('b'),
    0x08,
    unit('n'),
    unit('\n'),
    unit('f'),
    0x0C,
    unit('r'),
    unit('\r'),
    unit('t'),
    unit('\t'),
];

/// An object or array whose closing bracket has not been read yet.
enum Container {
    Object {
        start: Position,
        properties: Vec<(String, JsonValue)>,
        /// The key of the property whose value is being read.
        key: String,
    },
    Array {
        start: Position,
        elements: Vec<JsonValue>,
    },
}

#[derive(PartialEq, Eq)]
enum ChunkEnd {
    Quote,
    Backslash,
    Eof,
}

enum Start {
    Value(JsonValue),
    Container(Container),
}

struct Parser<'a> {
    src: &'a [u16],
    line: i32,
    column: i32,
    offset: usize,
}

impl Parser<'_> {
    // Port of com.semmle.js.parser.JSONParser#raise
    fn raise<T>(&self, msg: &str) -> Result<T> {
        Err(JsonError::Syntax(ParseError::new(
            msg,
            Position {
                line: self.line,
                column: self.column - 1,
                offset: self.offset,
            },
        )))
    }

    // Port of com.semmle.js.parser.JSONParser#next
    fn next(&mut self) -> Result<u16> {
        let Some(&c) = self.src.get(self.offset) else {
            return self.raise("Unexpected end of input");
        };
        self.offset += 1;
        if c == unit('\r') {
            if self.src.get(self.offset) == Some(&unit('\n')) {
                self.column += 1;
            } else {
                self.line += 1;
                self.column = 0;
            }
        } else if c == unit('\n') {
            self.line += 1;
            self.column = 0;
        } else {
            self.column += 1;
        }
        Ok(c)
    }

    // Port of com.semmle.js.parser.JSONParser#peek
    fn peek(&self) -> u16 {
        self.src.get(self.offset).copied().unwrap_or(EOF)
    }

    // Port of com.semmle.js.parser.JSONParser#getCurPos
    fn cur_pos(&self) -> Position {
        Position {
            line: self.line,
            column: self.column,
            offset: self.offset,
        }
    }

    fn loc_from(&self, start: Position) -> SourceLocation {
        SourceLocation {
            start,
            end: self.cur_pos(),
        }
    }

    /// Port of `com.semmle.js.parser.JSONParser#readValue`, `#readObject` and `#readArray`.
    ///
    /// Java recurses into nested values. This keeps the enclosing objects and arrays on an
    /// explicit stack instead, so that deep nesting cannot overflow the native stack.
    fn read_value(&mut self) -> Result<JsonValue> {
        let mut open: Vec<Container> = Vec::new();
        loop {
            let mut value = match self.read_value_start()? {
                Start::Value(value) => value,
                Start::Container(mut container) => {
                    if open.len() >= MAX_DEPTH {
                        return Err(JsonError::Crash(Crash::StackOverflow));
                    }
                    self.consume_whitespace()?;
                    if !self.advance(&mut container, false)? {
                        open.push(container);
                        continue;
                    }
                    self.close(container)
                }
            };
            // Add the complete value to the innermost open container, closing those that end.
            loop {
                let Some(mut container) = open.pop() else {
                    return Ok(value);
                };
                match &mut container {
                    Container::Object {
                        properties, key, ..
                    } => properties.push((std::mem::take(key), value)),
                    Container::Array { elements, .. } => elements.push(value),
                }
                self.consume_whitespace()?;
                if !self.advance(&mut container, true)? {
                    open.push(container);
                    break;
                }
                value = self.close(container);
            }
        }
    }

    /// Reads a literal, or the opening bracket of an object or array (the start of Java's
    /// `readValue`).
    fn read_value_start(&mut self) -> Result<Start> {
        self.consume_whitespace()?;
        if self.offset >= self.src.len() {
            return self.raise("Unexpected token");
        }
        let start = self.cur_pos();
        let value = match char::from_u32(u32::from(self.next()?)) {
            Some('{') => {
                return Ok(Start::Container(Container::Object {
                    start,
                    properties: Vec::new(),
                    key: String::new(),
                }));
            }
            Some('[') => {
                return Ok(Start::Container(Container::Array {
                    start,
                    elements: Vec::new(),
                }));
            }
            Some('t') => {
                self.consume_str("rue")?;
                LiteralValue::Boolean(true)
            }
            Some('f') => {
                self.consume_str("alse")?;
                LiteralValue::Boolean(false)
            }
            Some('"') => LiteralValue::String(self.read_string()?),
            Some('n') => {
                self.consume_str("ull")?;
                LiteralValue::Null
            }
            Some('0'..='9' | '-') => self.read_number()?,
            _ => return self.raise("Unexpected token"),
        };
        Ok(Start::Value(JsonValue::Literal(JsonLiteral {
            loc: self.loc_from(start),
            value,
        })))
    }

    /// Continues reading `container` after its opening bracket (or, if `needs_comma`, after an
    /// element). Returns whether its closing bracket was consumed; otherwise an element follows,
    /// and for an object its key has been read into `key`.
    ///
    /// Java checks for an empty object or array before its loop; the loop handles that case the
    /// same way, so that check is folded into it.
    fn advance(&mut self, container: &mut Container, needs_comma: bool) -> Result<bool> {
        match container {
            Container::Object { key, .. } => match self.object_loop(needs_comma)? {
                Some(next_key) => {
                    *key = next_key;
                    Ok(false)
                }
                None => Ok(true),
            },
            Container::Array { .. } => self.array_loop(needs_comma),
        }
    }

    // Port of the loop in com.semmle.js.parser.JSONParser#readObject, up to the next property
    // value. Returns the property key, or `None` at the closing brace.
    fn object_loop(&mut self, mut needs_comma: bool) -> Result<Option<String>> {
        loop {
            if self.offset >= self.src.len() {
                self.column += 1;
                return self.raise("Unexpected token");
            }
            let c = self.next()?;
            if c == unit('}') {
                return Ok(None);
            } else if c == unit(',') {
                if !needs_comma {
                    return self.raise("Unexpected comma in object literal");
                }
                needs_comma = false;
            } else if c == unit('"') {
                if needs_comma {
                    return self.raise("Missing comma in object literal");
                }
                let id = self.read_string()?;
                self.consume_whitespace()?;
                self.consume(unit(':'))?;
                return Ok(Some(id));
            } else {
                return self.raise("JSON object property keys must be string literals.");
            }
            self.consume_whitespace()?;
        }
    }

    // Port of the loop in com.semmle.js.parser.JSONParser#readArray, up to the next element.
    // Returns whether the closing bracket was consumed.
    fn array_loop(&mut self, mut needs_comma: bool) -> Result<bool> {
        loop {
            if self.offset >= self.src.len() {
                return self.raise("Unterminated array literal");
            }
            let c = self.peek();
            if c == unit(']') {
                self.next()?;
                return Ok(true);
            } else if c == unit(',') {
                self.next()?;
                if !needs_comma {
                    return self.raise("Omitted elements are not allowed in JSON.");
                }
                needs_comma = false;
            } else {
                if needs_comma {
                    return self.raise("Missing comma in array literal");
                }
                return Ok(false);
            }
            self.consume_whitespace()?;
        }
    }

    fn close(&self, container: Container) -> JsonValue {
        match container {
            Container::Object {
                start, properties, ..
            } => JsonValue::Object(JsonObject {
                loc: self.loc_from(start),
                properties,
            }),
            Container::Array { start, elements } => JsonValue::Array(JsonArray {
                loc: self.loc_from(start),
                elements,
            }),
        }
    }

    /// Reads string literal characters up to and including the next quote or backslash.
    fn scan_string_chunk(&mut self) -> Result<ChunkEnd> {
        while self.offset < self.src.len() {
            let c = self.next()?;
            if c <= 0x1F {
                return self.raise("String contains control character");
            } else if c == unit('\\') {
                return Ok(ChunkEnd::Backslash);
            } else if c == unit('"') {
                return Ok(ChunkEnd::Quote);
            }
        }
        Ok(ChunkEnd::Eof)
    }

    // Port of com.semmle.js.parser.JSONParser#readString
    fn read_string(&mut self) -> Result<String> {
        let mut string_start = self.offset;
        let mut buf: Vec<u16> = Vec::new();
        let mut chunk_end = self.scan_string_chunk()?;
        while chunk_end == ChunkEnd::Backslash && self.offset < self.src.len() {
            buf.extend_from_slice(&self.src[string_start..self.offset - 1]);
            let c = self.next()?;
            if let Some(i) = ESCAPES.iter().position(|&e| e == c) {
                let Some(&replacement) = ESCAPES.get(i + 1) else {
                    return Err(JsonError::Crash(Crash::EscapeTableOverrun));
                };
                buf.push(replacement);
            } else if c == unit('u') {
                let code = self
                    .src
                    .get(self.offset..self.offset + 4)
                    .and_then(java_parse_hex)
                    .filter(|&code| code >= 0);
                let Some(code) = code else {
                    return self.raise("Invalid character escape");
                };
                buf.push(code as u16);
                self.offset += 4;
                self.column += 4;
            } else {
                return self.raise("Unexpected character in string literal");
            }
            string_start = self.offset;
            chunk_end = self.scan_string_chunk()?;
        }
        if chunk_end != ChunkEnd::Quote {
            return self.raise("Unterminated string literal");
        }
        buf.extend_from_slice(&self.src[string_start..self.offset - 1]);
        Ok(String::from_utf16_lossy(&buf))
    }

    // Port of com.semmle.js.parser.JSONParser#readNumber
    fn read_number(&mut self) -> Result<LiteralValue> {
        // Like Java's `Matcher#find`, the match need not start at the current character.
        let Some((start, end)) = find_number(self.src, self.offset - 1) else {
            return self.raise("Invalid number literal");
        };
        let matched: String = self.src[start..end]
            .iter()
            .map(|&c| char::from(c as u8))
            .collect();
        let Ok(d) = matched.parse::<f64>() else {
            return self.raise("Invalid number literal");
        };
        // -1 because offset is already one past the start of the number
        let l = matched.len() - 1;
        self.offset += l;
        self.column += l as i32;
        // Java's `d.longValue() == d`: a saturating conversion, compared as doubles.
        let long = d as i64;
        #[allow(clippy::float_cmp, clippy::cast_precision_loss)]
        Ok(if long as f64 == d {
            LiteralValue::Long(long)
        } else {
            LiteralValue::Double(d)
        })
    }

    // Port of com.semmle.js.parser.JSONParser#consumeWhitespace
    fn consume_whitespace(&mut self) -> Result<()> {
        while self.offset < self.src.len() {
            let c = self.peek();
            if c == unit(' ') || c == unit('\t') || c == unit('\r') || c == unit('\n') {
                self.next()?;
            } else if c == unit('/') && self.src.get(self.offset + 1) == Some(&unit('*')) {
                self.skip_block_comment()?;
            } else if c == unit('/') && self.src.get(self.offset + 1) == Some(&unit('/')) {
                self.skip_line_comment()?;
            } else {
                break;
            }
        }
        Ok(())
    }

    // Port of com.semmle.js.parser.JSONParser#skipLineComment
    fn skip_line_comment(&mut self) -> Result<()> {
        self.next()?;
        self.next()?;
        loop {
            let c = self.peek();
            if c == unit('\r') || c == unit('\n') || c == EOF {
                return Ok(());
            }
            self.next()?;
        }
    }

    // Port of com.semmle.js.parser.JSONParser#skipBlockComment
    fn skip_block_comment(&mut self) -> Result<()> {
        self.next()?;
        self.next()?;
        loop {
            let c = self.peek();
            if c == EOF {
                return self.raise("Unterminated comment");
            }
            self.next()?;
            if c == unit('*') && self.peek() == unit('/') {
                self.next()?;
                return Ok(());
            }
        }
    }

    // Port of com.semmle.js.parser.JSONParser#consume(char)
    fn consume(&mut self, token: u16) -> Result<()> {
        let c = self.next()?;
        if c != token {
            let msg = format!(
                "Expected {} found {}",
                String::from_utf16_lossy(&[token]),
                String::from_utf16_lossy(&[c])
            );
            return self.raise(&msg);
        }
        Ok(())
    }

    // Port of com.semmle.js.parser.JSONParser#consume(String)
    fn consume_str(&mut self, chars: &str) -> Result<()> {
        chars.encode_utf16().try_for_each(|c| self.consume(c))
    }
}

/// Finds the first match of Java's `JSONParser.NUMBER` pattern
/// `-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][-+]?[0-9]+)?` starting at or after `from`, as
/// `Matcher#find(from)` does. Returns the matched range.
fn find_number(src: &[u16], from: usize) -> Option<(usize, usize)> {
    (from..src.len()).find_map(|start| match_number_at(src, start).map(|end| (start, end)))
}

fn match_number_at(src: &[u16], start: usize) -> Option<usize> {
    let at = |i: usize| src.get(i).copied().unwrap_or(0);
    let is_digit = |i: usize| (unit('0')..=unit('9')).contains(&at(i));
    let skip_digits = |mut i: usize| {
        while is_digit(i) {
            i += 1;
        }
        i
    };
    let mut i = start;
    if at(i) == unit('-') {
        i += 1;
    }
    if at(i) == unit('0') {
        i += 1;
    } else if (unit('1')..=unit('9')).contains(&at(i)) {
        i = skip_digits(i + 1);
    } else {
        return None;
    }
    if at(i) == unit('.') && is_digit(i + 1) {
        i = skip_digits(i + 1);
    }
    if at(i) == unit('e') || at(i) == unit('E') {
        let mut j = i + 1;
        if at(j) == unit('+') || at(j) == unit('-') {
            j += 1;
        }
        if is_digit(j) {
            i = skip_digits(j);
        }
    }
    Some(i)
}

/// Java's `Integer.parseInt(s, 16)`, which accepts a leading sign and any character for which
/// `Character.digit(c, 16)` is non-negative. Returns `None` where Java throws
/// `NumberFormatException`.
fn java_parse_hex(s: &[u16]) -> Option<i32> {
    let (negative, digits) = match s.first() {
        Some(&c) if c == unit('-') => (true, &s[1..]),
        Some(&c) if c == unit('+') => (false, &s[1..]),
        Some(&c) if c < unit('0') => return None,
        _ => (false, s),
    };
    if digits.is_empty() {
        return None;
    }
    let mut value: i32 = 0;
    for &c in digits {
        value = value.checked_mul(16)?.checked_add(java_hex_digit(c)?)?;
    }
    Some(if negative { -value } else { value })
}

/// Ranges of UTF-16 code units for which Java's `Character.digit(c, 16)` is non-negative, with the
/// digit value of the first unit in the range: ASCII and fullwidth hex digits and the decimal
/// digits (`Nd`) of the Basic Multilingual Plane, as of the JDK 25 Unicode tables.
const JAVA_HEX_DIGITS: [(u16, u16, i32); 41] = [
    (0x0030, 0x0039, 0),
    (0x0041, 0x0046, 10),
    (0x0061, 0x0066, 10),
    (0x0660, 0x0669, 0),
    (0x06F0, 0x06F9, 0),
    (0x07C0, 0x07C9, 0),
    (0x0966, 0x096F, 0),
    (0x09E6, 0x09EF, 0),
    (0x0A66, 0x0A6F, 0),
    (0x0AE6, 0x0AEF, 0),
    (0x0B66, 0x0B6F, 0),
    (0x0BE6, 0x0BEF, 0),
    (0x0C66, 0x0C6F, 0),
    (0x0CE6, 0x0CEF, 0),
    (0x0D66, 0x0D6F, 0),
    (0x0DE6, 0x0DEF, 0),
    (0x0E50, 0x0E59, 0),
    (0x0ED0, 0x0ED9, 0),
    (0x0F20, 0x0F29, 0),
    (0x1040, 0x1049, 0),
    (0x1090, 0x1099, 0),
    (0x17E0, 0x17E9, 0),
    (0x1810, 0x1819, 0),
    (0x1946, 0x194F, 0),
    (0x19D0, 0x19D9, 0),
    (0x1A80, 0x1A89, 0),
    (0x1A90, 0x1A99, 0),
    (0x1B50, 0x1B59, 0),
    (0x1BB0, 0x1BB9, 0),
    (0x1C40, 0x1C49, 0),
    (0x1C50, 0x1C59, 0),
    (0xA620, 0xA629, 0),
    (0xA8D0, 0xA8D9, 0),
    (0xA900, 0xA909, 0),
    (0xA9D0, 0xA9D9, 0),
    (0xA9F0, 0xA9F9, 0),
    (0xAA50, 0xAA59, 0),
    (0xABF0, 0xABF9, 0),
    (0xFF10, 0xFF19, 0),
    (0xFF21, 0xFF26, 10),
    (0xFF41, 0xFF46, 10),
];

fn java_hex_digit(c: u16) -> Option<i32> {
    JAVA_HEX_DIGITS
        .iter()
        .find(|&&(lo, hi, _)| (lo..=hi).contains(&c))
        .map(|&(lo, _, base)| base + i32::from(c - lo))
}

#[cfg(test)]
mod tests;
