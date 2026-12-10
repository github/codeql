//! The lenient JSON reading of Gson 2.9.1, for the files the extractor reads with
//! `new Gson().fromJson(...)`: `tsconfig.json` (for `compilerOptions.outDir`), `package.json`
//! (for `type`) and the overlay change list.
//!
//! Derived from Gson's `com.google.gson.stream.JsonReader` and the `fromJson` / type adapter
//! logic of `com.google.gson.Gson` (Gson 2.9.1, Copyright (C) 2010 Google Inc., Apache License
//! 2.0; see `NOTICE`). Gson reads in lenient mode: comments (`//`, `/* */`, `#`), unquoted and
//! single-quoted strings and names, `=`/`=>` after names, `;` as a separator, and empty array
//! elements are accepted. A trailing comma in an object, or anything but whitespace after the
//! top-level value, is still an error. Error messages omit Gson's location suffix.

use std::fmt;

/// A Gson parse or binding error (Java `JsonSyntaxException` / `MalformedJsonException` /
/// `IllegalStateException` / `NumberFormatException`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonError {
    eof: bool,
    /// Whether `Gson#fromJson` lets the exception through instead of wrapping it in a
    /// `JsonSyntaxException` (a `NumberFormatException` from a bad `\\u` escape).
    pub unwrapped: bool,
    message: String,
}

impl fmt::Display for JsonError {
    /// The `toString` of the exception that `Gson#fromJson` throws.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.unwrapped {
            f.write_str(&self.message)
        } else {
            write!(f, "com.google.gson.JsonSyntaxException: {}", self.message)
        }
    }
}

type Result<T> = std::result::Result<T, JsonError>;

fn syntax_error<T>(message: &str) -> Result<T> {
    Err(JsonError {
        eof: false,
        unwrapped: false,
        message: format!("com.google.gson.stream.MalformedJsonException: {message}"),
    })
}

fn state_error<T>(message: &str) -> Result<T> {
    Err(JsonError {
        eof: false,
        unwrapped: false,
        message: format!("java.lang.IllegalStateException: {message}"),
    })
}

/// The `compilerOptions.outDir` of a `tsconfig.json` text (Java: `new Gson().fromJson(txt,
/// TsConfigJson.class)`), or `None` if it is absent, `null` or the text cannot be read as a
/// `TsConfigJson` (whose `compilerOptions` is a `CompilerOptions` with a String `outDir`).
pub fn tsconfig_out_dir(text: &str) -> Option<String> {
    let config = from_json(text, |r| {
        object_field(r, "compilerOptions", |r| object_field(r, "outDir", string))
    });
    config.ok()??.flatten()
}

/// Reads a `package.json` text as `ScriptExtractor#getPackageType` does (Java: `new
/// Gson().fromJson(reader, PackageJSON.class)`): the `type` of the `ScriptExtractor.PackageJSON`,
/// or `None` for an empty document or `null`.
#[allow(clippy::option_option)]
pub fn package_json(text: &str) -> Result<Option<Option<String>>> {
    from_json(text, |r| object_field(r, "type", string))
}

/// Reads an overlay change list (Java: `new Gson().fromJson(reader, OverlayChanges.class)`): the
/// `changes` of the `OverlayChanges` (`None` elements for `null`), or `None` for an empty
/// document or `null`.
#[allow(clippy::option_option)]
pub fn overlay_changes(text: &str) -> Result<Option<Option<Vec<Option<String>>>>> {
    from_json(text, |r| {
        object_field(r, "changes", |r| {
            // Port of `CollectionTypeAdapterFactory.Adapter#read`.
            if r.peeked()? == Peeked::Null {
                return r.next_null().map(|()| None);
            }
            r.begin_array()?;
            let mut changes = Vec::new();
            while r.has_next()? {
                changes.push(string(r)?);
            }
            r.end_array()?;
            Ok(Some(changes))
        })
    })
}

/// Port of `Gson#fromJson(Reader, Type)`: reads one value leniently; an empty document gives
/// `None`; after a non-null value only whitespace may follow.
fn from_json<T>(
    text: &str,
    read: impl FnOnce(&mut JsonReader) -> Result<Option<T>>,
) -> Result<Option<T>> {
    let mut reader = JsonReader::new(text);
    if let Err(e) = reader.peeked() {
        return if e.eof { Ok(None) } else { Err(e) };
    }
    let value = read(&mut reader).map_err(|e| JsonError { eof: false, ..e })?;
    // Gson peeks for the end of the document in strict mode, which rejects anything but
    // whitespace (including a form feed, a comment or another value).
    let rest = &reader.buf[reader.pos..];
    if value.is_some() && !rest.iter().all(|c| matches!(c, ' ' | '\t' | '\r' | '\n')) {
        return syntax_error("Use JsonReader.setLenient(true) to accept malformed JSON");
    }
    Ok(value)
}

/// Port of `ReflectiveTypeAdapterFactory.Adapter#read` for a class whose only field is `name`:
/// `None` for `null`, otherwise an object with the field as `read` reads it (`None` if the member
/// is absent), skipping unknown names; a member that occurs twice overwrites the field.
#[allow(clippy::option_option)]
fn object_field<V>(
    r: &mut JsonReader,
    name: &str,
    mut read: impl FnMut(&mut JsonReader) -> Result<Option<V>>,
) -> Result<Option<Option<V>>> {
    if r.peeked()? == Peeked::Null {
        return r.next_null().map(|()| None);
    }
    r.begin_object()?;
    let mut value = None;
    while r.has_next()? {
        if r.next_name()? == name {
            value = read(r)?;
        } else {
            r.skip_value()?;
        }
    }
    r.end_object()?;
    Ok(Some(value))
}

/// Port of `TypeAdapters.STRING#read`.
fn string(r: &mut JsonReader) -> Result<Option<String>> {
    let value = match r.peeked()? {
        Peeked::Null => return r.next_null().map(|()| None),
        Peeked::True => "true",
        Peeked::False => "false",
        _ => return r.next_string().map(Some),
    };
    r.peeked = Peeked::None;
    Ok(Some(value.to_owned()))
}

/// Port of `com.google.gson.stream.JsonScope`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    EmptyArray,
    NonemptyArray,
    EmptyObject,
    DanglingName,
    NonemptyObject,
    /// Only the top-level value is read: `from_json` checks the rest of the document.
    Document,
}

/// The `PEEKED_*` states of `JsonReader`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Peeked {
    None,
    BeginObject,
    EndObject,
    BeginArray,
    EndArray,
    True,
    False,
    Null,
    SingleQuoted,
    DoubleQuoted,
    Unquoted,
    SingleQuotedName,
    DoubleQuotedName,
    UnquotedName,
    Number,
}

impl Peeked {
    /// The name of the `com.google.gson.stream.JsonToken` that `JsonReader#peek` returns.
    fn java_name(self) -> &'static str {
        match self {
            Peeked::BeginObject => "BEGIN_OBJECT",
            Peeked::EndObject => "END_OBJECT",
            Peeked::BeginArray => "BEGIN_ARRAY",
            Peeked::EndArray => "END_ARRAY",
            Peeked::SingleQuotedName | Peeked::DoubleQuotedName | Peeked::UnquotedName => "NAME",
            Peeked::True | Peeked::False => "BOOLEAN",
            Peeked::Null => "NULL",
            Peeked::SingleQuoted | Peeked::DoubleQuoted | Peeked::Unquoted => "STRING",
            Peeked::Number => "NUMBER",
            Peeked::None => unreachable!("peeked() never returns Peeked::None"),
        }
    }
}

/// Gson's read buffer size, which limits the length of a number token.
const BUFFER_SIZE: usize = 1024;

/// Port of `com.google.gson.stream.JsonReader`, reading from a string held in memory.
struct JsonReader {
    buf: Vec<char>,
    pos: usize,
    stack: Vec<Scope>,
    peeked: Peeked,
    peeked_number_length: usize,
}

impl JsonReader {
    fn new(text: &str) -> Self {
        let buf: Vec<char> = text.chars().collect();
        // `fillBuffer` skips a byte order mark at the start of the input.
        let pos = usize::from(buf.first() == Some(&'\u{FEFF}'));
        JsonReader {
            buf,
            pos,
            stack: vec![Scope::Document],
            peeked: Peeked::None,
            peeked_number_length: 0,
        }
    }

    /// `fillBuffer(minimum)`: whether at least `minimum` characters remain from `pos`.
    fn available(&self, minimum: usize) -> bool {
        self.buf.len() - self.pos >= minimum
    }

    fn top(&mut self) -> &mut Scope {
        self.stack
            .last_mut()
            .expect("the scope stack is never empty")
    }

    fn peeked(&mut self) -> Result<Peeked> {
        if self.peeked == Peeked::None {
            self.do_peek()
        } else {
            Ok(self.peeked)
        }
    }

    fn expect(&mut self, wanted: Peeked, what: &str) -> Result<()> {
        if self.peeked()? == wanted {
            self.peeked = Peeked::None;
            Ok(())
        } else {
            self.unexpected(what)
        }
    }

    /// The `IllegalStateException` for an unexpected token; `peeked` has been set.
    fn unexpected<T>(&self, what: &str) -> Result<T> {
        let token = self.peeked.java_name();
        state_error(&format!("Expected {what} but was {token}"))
    }

    fn begin_array(&mut self) -> Result<()> {
        self.expect(Peeked::BeginArray, "BEGIN_ARRAY")?;
        self.stack.push(Scope::EmptyArray);
        Ok(())
    }

    fn end_array(&mut self) -> Result<()> {
        self.expect(Peeked::EndArray, "END_ARRAY")?;
        self.stack.pop();
        Ok(())
    }

    fn begin_object(&mut self) -> Result<()> {
        self.expect(Peeked::BeginObject, "BEGIN_OBJECT")?;
        self.stack.push(Scope::EmptyObject);
        Ok(())
    }

    fn end_object(&mut self) -> Result<()> {
        self.expect(Peeked::EndObject, "END_OBJECT")?;
        self.stack.pop();
        Ok(())
    }

    fn has_next(&mut self) -> Result<bool> {
        let p = self.peeked()?;
        Ok(!matches!(p, Peeked::EndObject | Peeked::EndArray))
    }

    fn set_peeked(&mut self, p: Peeked) -> Result<Peeked> {
        self.peeked = p;
        Ok(p)
    }

    fn do_peek(&mut self) -> Result<Peeked> {
        let peek_stack = *self.top();
        match peek_stack {
            Scope::EmptyArray => *self.top() = Scope::NonemptyArray,
            Scope::NonemptyArray => match self.next_non_whitespace()? {
                ']' => return self.set_peeked(Peeked::EndArray),
                ';' | ',' => {}
                _ => return syntax_error("Unterminated array"),
            },
            Scope::EmptyObject | Scope::NonemptyObject => return self.peek_name(peek_stack),
            Scope::DanglingName => {
                *self.top() = Scope::NonemptyObject;
                match self.next_non_whitespace()? {
                    '=' if self.buf.get(self.pos) == Some(&'>') => self.pos += 1,
                    ':' | '=' => {}
                    _ => return syntax_error("Expected ':'"),
                }
            }
            Scope::Document => self.consume_non_execute_prefix()?,
        }

        let in_array = matches!(peek_stack, Scope::EmptyArray | Scope::NonemptyArray);
        match self.next_non_whitespace()? {
            ']' if peek_stack == Scope::EmptyArray => {
                return self.set_peeked(Peeked::EndArray);
            }
            ']' | ';' | ',' => {
                // In lenient mode, a missing array element is read as `null`.
                if in_array {
                    self.pos -= 1;
                    return self.set_peeked(Peeked::Null);
                }
                return syntax_error("Unexpected value");
            }
            '\'' => return self.set_peeked(Peeked::SingleQuoted),
            '"' => return self.set_peeked(Peeked::DoubleQuoted),
            '[' => return self.set_peeked(Peeked::BeginArray),
            '{' => return self.set_peeked(Peeked::BeginObject),
            _ => self.pos -= 1,
        }

        if let Some(p) = self.peek_keyword().or_else(|| self.peek_number()) {
            return self.set_peeked(p);
        }
        if !is_literal(self.buf[self.pos]) {
            return syntax_error("Expected value");
        }
        self.set_peeked(Peeked::Unquoted)
    }

    /// The part of `doPeek` for the start of an object member.
    fn peek_name(&mut self, peek_stack: Scope) -> Result<Peeked> {
        *self.top() = Scope::DanglingName;
        if peek_stack == Scope::NonemptyObject {
            match self.next_non_whitespace()? {
                '}' => return self.set_peeked(Peeked::EndObject),
                ';' | ',' => {}
                _ => return syntax_error("Unterminated object"),
            }
        }
        match self.next_non_whitespace()? {
            '"' => self.set_peeked(Peeked::DoubleQuotedName),
            '\'' => self.set_peeked(Peeked::SingleQuotedName),
            '}' if peek_stack != Scope::NonemptyObject => self.set_peeked(Peeked::EndObject),
            '}' => syntax_error("Expected name"),
            c => {
                self.pos -= 1;
                if is_literal(c) {
                    self.set_peeked(Peeked::UnquotedName)
                } else {
                    syntax_error("Expected name")
                }
            }
        }
    }

    fn peek_keyword(&mut self) -> Option<Peeked> {
        let (keyword, peeking) = match self.buf[self.pos] {
            't' | 'T' => ("true", Peeked::True),
            'f' | 'F' => ("false", Peeked::False),
            'n' | 'N' => ("null", Peeked::Null),
            _ => return None,
        };
        let length = keyword.len();
        for (i, k) in keyword.chars().enumerate().skip(1) {
            if !self.available(i + 1) {
                return None;
            }
            let c = self.buf[self.pos + i];
            if c != k && c != k.to_ascii_uppercase() {
                return None;
            }
        }
        if self.available(length + 1) && is_literal(self.buf[self.pos + length]) {
            return None; // Don't match trues, falsey or nullsoft!
        }
        self.pos += length;
        Some(peeking)
    }

    fn peek_number(&mut self) -> Option<Peeked> {
        #[derive(PartialEq)]
        enum Last {
            None,
            Sign,
            Digit,
            Decimal,
            FractionDigit,
            ExpE,
            ExpSign,
            ExpDigit,
        }
        // Gson accumulates the value of an integer to read it as a `long`; only its check for a
        // leading '0' remains, which also rejects a digit after the value has wrapped to 0.
        let mut value: i64 = 0; // Negative to accommodate i64::MIN.
        let mut last = Last::None;
        let mut i = 0;
        loop {
            if i == BUFFER_SIZE {
                return None;
            }
            let Some(&c) = self.buf.get(self.pos + i) else {
                break;
            };
            match c {
                '-' if last == Last::None => last = Last::Sign,
                '-' | '+' if last == Last::ExpE => last = Last::ExpSign,
                '-' | '+' => return None,
                'e' | 'E' if matches!(last, Last::Digit | Last::FractionDigit) => {
                    last = Last::ExpE;
                }
                'e' | 'E' => return None,
                '.' if last == Last::Digit => last = Last::Decimal,
                '.' => return None,
                '0'..='9' => {
                    let digit = i64::from(c as u8 - b'0');
                    match last {
                        Last::Sign | Last::None => {
                            value = -digit;
                            last = Last::Digit;
                        }
                        Last::Digit => {
                            if value == 0 {
                                return None; // Leading '0' prefix is not allowed.
                            }
                            value = value.wrapping_mul(10).wrapping_sub(digit);
                        }
                        Last::Decimal => last = Last::FractionDigit,
                        Last::ExpE | Last::ExpSign => last = Last::ExpDigit,
                        Last::FractionDigit | Last::ExpDigit => {}
                    }
                }
                _ if is_literal(c) => return None,
                _ => break,
            }
            i += 1;
        }
        // A `PEEKED_LONG` reads as the same text as a `PEEKED_NUMBER`.
        matches!(last, Last::Digit | Last::FractionDigit | Last::ExpDigit).then(|| {
            self.peeked_number_length = i;
            Peeked::Number
        })
    }

    fn next_name(&mut self) -> Result<String> {
        let result = match self.peeked()? {
            Peeked::UnquotedName => self.next_unquoted_value(),
            Peeked::SingleQuotedName => self.next_quoted_value('\'')?,
            Peeked::DoubleQuotedName => self.next_quoted_value('"')?,
            _ => return self.unexpected("a name"),
        };
        self.peeked = Peeked::None;
        Ok(result)
    }

    fn next_string(&mut self) -> Result<String> {
        let result = match self.peeked()? {
            Peeked::Unquoted => self.next_unquoted_value(),
            Peeked::SingleQuoted => self.next_quoted_value('\'')?,
            Peeked::DoubleQuoted => self.next_quoted_value('"')?,
            Peeked::Number => {
                let end = self.pos + self.peeked_number_length;
                let s = self.buf[self.pos..end].iter().collect();
                self.pos = end;
                s
            }
            _ => return self.unexpected("a string"),
        };
        self.peeked = Peeked::None;
        Ok(result)
    }

    fn next_null(&mut self) -> Result<()> {
        self.expect(Peeked::Null, "null")
    }

    fn next_quoted_value(&mut self, quote: char) -> Result<String> {
        // Java builds the string from UTF-16 units, so escaped surrogate pairs combine. A lone
        // surrogate cannot be represented in a Rust string.
        let mut result = Vec::new();
        while let Some(&c) = self.buf.get(self.pos) {
            self.pos += 1;
            if c == quote {
                return Ok(String::from_utf16_lossy(&result));
            } else if c == '\\' {
                result.push(self.read_escape_character()?);
            } else {
                result.extend_from_slice(c.encode_utf16(&mut [0; 2]));
            }
        }
        syntax_error("Unterminated string")
    }

    /// The length of the unquoted literal at `pos` (Java: up to the first non-literal character).
    fn unquoted_length(&self) -> usize {
        let rest = &self.buf[self.pos..];
        rest.iter()
            .position(|&c| !is_literal(c))
            .unwrap_or(rest.len())
    }

    fn next_unquoted_value(&mut self) -> String {
        let len = self.unquoted_length();
        let result = self.buf[self.pos..self.pos + len].iter().collect();
        self.pos += len;
        result
    }

    fn skip_quoted_value(&mut self, quote: char) -> Result<()> {
        self.next_quoted_value(quote).map(drop)
    }

    fn skip_value(&mut self) -> Result<()> {
        let mut count = 0i32;
        loop {
            match self.peeked()? {
                Peeked::BeginArray => {
                    self.stack.push(Scope::EmptyArray);
                    count += 1;
                }
                Peeked::BeginObject => {
                    self.stack.push(Scope::EmptyObject);
                    count += 1;
                }
                Peeked::EndArray | Peeked::EndObject => {
                    self.stack.pop();
                    count -= 1;
                }
                Peeked::UnquotedName | Peeked::Unquoted => self.pos += self.unquoted_length(),
                Peeked::SingleQuoted | Peeked::SingleQuotedName => self.skip_quoted_value('\'')?,
                Peeked::DoubleQuoted | Peeked::DoubleQuotedName => self.skip_quoted_value('"')?,
                Peeked::Number => self.pos += self.peeked_number_length,
                _ => {}
            }
            self.peeked = Peeked::None;
            if count == 0 {
                return Ok(());
            }
            if self.stack.is_empty() {
                // Java would fail on the unbalanced stack (`ArrayIndexOutOfBoundsException`).
                return state_error("JsonReader stack underflow");
            }
        }
    }

    /// Port of `nextNonWhitespace(true)`: the next character that is not whitespace or part of a
    /// comment, consumed; an error at the end.
    fn next_non_whitespace(&mut self) -> Result<char> {
        while let Some(&c) = self.buf.get(self.pos) {
            self.pos += 1;
            match c {
                ' ' | '\n' | '\r' | '\t' => {}
                '/' if self.buf.get(self.pos) == Some(&'*') => {
                    self.pos += 1;
                    match find(&self.buf[self.pos..], &['*', '/']) {
                        Some(i) => self.pos += i + 2,
                        None => return syntax_error("Unterminated comment"),
                    }
                }
                '/' if self.buf.get(self.pos) == Some(&'/') => {
                    self.pos += 1;
                    self.skip_to_end_of_line();
                }
                '#' => self.skip_to_end_of_line(),
                _ => return Ok(c),
            }
        }
        Err(JsonError {
            eof: true,
            unwrapped: false,
            message: "java.io.EOFException: End of input".to_owned(),
        })
    }

    fn skip_to_end_of_line(&mut self) {
        while let Some(&c) = self.buf.get(self.pos) {
            self.pos += 1;
            if c == '\n' || c == '\r' {
                break;
            }
        }
    }

    fn read_escape_character(&mut self) -> Result<u16> {
        let Some(&escaped) = self.buf.get(self.pos) else {
            return syntax_error("Unterminated escape sequence");
        };
        self.pos += 1;
        match escaped {
            'u' => {
                if !self.available(4) {
                    return syntax_error("Unterminated escape sequence");
                }
                let hex: String = self.buf[self.pos..self.pos + 4].iter().collect();
                let Some(unit) = hex
                    .chars()
                    .all(|c| c.is_ascii_hexdigit())
                    .then(|| u16::from_str_radix(&hex, 16).ok())
                    .flatten()
                else {
                    return Err(JsonError {
                        eof: false,
                        unwrapped: true,
                        message: format!("java.lang.NumberFormatException: \\u{hex}"),
                    });
                };
                self.pos += 4;
                Ok(unit)
            }
            't' => Ok(b'\t'.into()),
            'b' => Ok(b'\x08'.into()),
            'n' => Ok(b'\n'.into()),
            'r' => Ok(b'\r'.into()),
            'f' => Ok(b'\x0C'.into()),
            '\n' | '\'' | '"' | '\\' | '/' => Ok(escaped as u16),
            _ => syntax_error("Invalid escape sequence"),
        }
    }

    /// Skips the anti-XSSI prefix `)]}'\n`.
    fn consume_non_execute_prefix(&mut self) -> Result<()> {
        self.next_non_whitespace()?;
        self.pos -= 1;
        if self.buf[self.pos..].starts_with(&[')', ']', '}', '\'', '\n']) {
            self.pos += 5;
        }
        Ok(())
    }
}

fn is_literal(c: char) -> bool {
    !matches!(
        c,
        '/' | '\\'
            | ';'
            | '#'
            | '='
            | '{'
            | '}'
            | '['
            | ']'
            | ':'
            | ','
            | ' '
            | '\t'
            | '\x0C'
            | '\r'
            | '\n'
    )
}

fn find(haystack: &[char], needle: &[char]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_out_dir() {
        let out = |s: &str| tsconfig_out_dir(s);
        assert_eq!(
            out(r#"{"compilerOptions": {"outDir": "dist"}}"#).as_deref(),
            Some("dist")
        );
        assert_eq!(
            out("// c\n{compilerOptions: {'outDir': out, /* x */ target: [1,,2]}}").as_deref(),
            Some("out")
        );
        assert_eq!(
            out("{\"compilerOptions\" => {outDir = lib; x: 1}}").as_deref(),
            Some("lib")
        );
        // Like a trailing comma.
        assert_eq!(out("{\"compilerOptions\" => {outDir = lib;}}"), None);
        assert_eq!(
            out(r#"{"compilerOptions": {"outDir": 12}}"#).as_deref(),
            Some("12")
        );
        assert_eq!(
            out(r#"{"compilerOptions": {"outDir": true}}"#).as_deref(),
            Some("true")
        );
        assert_eq!(
            out(r#"{"compilerOptions": {"outDir": "a", "outDir": null}}"#),
            None
        );
        assert_eq!(
            out(r#"{"compilerOptions": {"outDir": "a"}, "compilerOptions": {}}"#),
            None
        );
        assert_eq!(
            out(r#"{"x": {"y": [{"outDir": 1}]}, "compilerOptions": {"outDir": "b"}}"#).as_deref(),
            Some("b")
        );
        assert_eq!(
            out("\u{FEFF}{\"compilerOptions\":{\"outDir\":\"x\"}}").as_deref(),
            Some("x")
        );
        assert_eq!(
            out(r#")]}'
{"compilerOptions":{"outDir":"x"}}"#)
            .as_deref(),
            Some("x")
        );
    }

    #[test]
    fn rejects_what_gson_rejects() {
        let out = |s: &str| tsconfig_out_dir(s);
        // A trailing comma in an object.
        assert_eq!(out(r#"{"compilerOptions": {"outDir": "dist",}}"#), None);
        // Trailing data or a comment after the document.
        assert_eq!(out(r#"{"compilerOptions": {"outDir": "dist"}} // x"#), None);
        assert_eq!(out(r#"{"compilerOptions": {"outDir": "dist"}} {}"#), None);
        assert_eq!(
            out(r#"{"compilerOptions": {"outDir": "dist"}}"#.to_owned().as_str()).as_deref(),
            Some("dist")
        );
        assert_eq!(out(r#"{"compilerOptions": {"outDir": {}}}"#), None);
        assert_eq!(out(r#"{"compilerOptions": "x"}"#), None);
        assert_eq!(out("[]"), None);
        assert_eq!(out(r#"{"compilerOptions": {"outDir": "a\q"}}"#), None);
        assert_eq!(out(r#"{"compilerOptions": {"outDir": "a"#), None);
        assert_eq!(out(""), None);
    }

    #[test]
    fn checks_the_end_of_the_document() {
        let strict = "com.google.gson.JsonSyntaxException: com.google.gson.stream.\
                      MalformedJsonException: Use JsonReader.setLenient(true) to accept malformed JSON";
        for rest in ["// x", "/* x */", "/", "#", "{}", "\x0C"] {
            assert_eq!(
                package_json(&format!("{{}}{rest}"))
                    .unwrap_err()
                    .to_string(),
                strict
            );
        }
        assert_eq!(package_json("{} \t\r\n"), Ok(Some(None)));
        assert_eq!(package_json("null {"), Ok(None));
    }

    #[test]
    fn reads_overlay_changes() {
        assert_eq!(overlay_changes(""), Ok(None));
        assert_eq!(overlay_changes("null"), Ok(None));
        assert_eq!(overlay_changes("{}"), Ok(Some(None)));
        assert_eq!(
            overlay_changes(r#"{"changes": ["x"], "changes": null}"#),
            Ok(Some(None))
        );
        assert_eq!(
            overlay_changes(r#"{"changes": ["a.js", null, 'b.ts']}"#),
            Ok(Some(Some(vec![
                Some("a.js".into()),
                None,
                Some("b.ts".into())
            ])))
        );
        assert!(overlay_changes(r#"{"changes": "a"}"#).is_err());
        // A digit after the integer value wraps to 0 makes the number an unquoted string.
        let error = |s| overlay_changes(s).unwrap_err().to_string();
        assert!(error(r#"{"changes": 18446744073709551615}"#).ends_with("but was NUMBER"));
        assert!(error(r#"{"changes": 184467440737095516160}"#).ends_with("but was STRING"));
        assert_eq!(
            overlay_changes("{").unwrap_err().to_string(),
            "com.google.gson.JsonSyntaxException: java.io.EOFException: End of input"
        );
        // Gson lets this exception through.
        assert_eq!(
            overlay_changes(r#"{"changes": ["\u00zz"]}"#)
                .unwrap_err()
                .to_string(),
            "java.lang.NumberFormatException: \\u00zz"
        );
    }

    /// Escapes are UTF-16 units, as in Java; a lone surrogate becomes U+FFFD.
    #[test]
    fn combines_escaped_surrogate_pairs() {
        let changes = |s: &str| overlay_changes(&format!(r#"{{"changes": [{s}]}}"#));
        let strings = |s: &[&str]| Ok(Some(Some(s.iter().map(|s| Some(s.to_string())).collect())));
        assert_eq!(
            changes(r#""\uD83D\uDE00", "\uD83D\uD83D\uDE00", "\uD83D\u0041", "\uDE00x""#),
            strings(&["\u{1F600}", "\u{FFFD}\u{1F600}", "\u{FFFD}A", "\u{FFFD}x"])
        );
        assert_eq!(
            changes(r#""\uD83D\\uDE00", '\uD83D\uDE00'"#),
            strings(&["\u{FFFD}\\uDE00", "\u{1F600}"])
        );
        assert_eq!(
            package_json(r#"{"\u0074ype": "\uD83D\uDE00"}"#),
            Ok(Some(Some("\u{1F600}".into())))
        );
        let error = |s| changes(s).unwrap_err().to_string();
        assert_eq!(
            error(r#""\uD83D\u00zz""#),
            "java.lang.NumberFormatException: \\u00zz"
        );
        let unterminated = |s: &str| {
            let error = overlay_changes(&format!(r#"{{"changes": ["{s}"#)).unwrap_err();
            error.to_string()
        };
        assert_eq!(unterminated(r"\uD83D\uDE0"), unterminated(r"\uDE0"));
        assert!(unterminated(r"\uDE0").contains("Unterminated escape sequence"));
    }
}
