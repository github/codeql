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
    unwrapped: bool,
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

impl std::error::Error for JsonError {}

impl JsonError {
    /// Whether Java's `Gson#fromJson` throws a `JsonSyntaxException` (rather than an unchecked
    /// `NumberFormatException`).
    pub fn is_syntax_exception(&self) -> bool {
        !self.unwrapped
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

/// Port of `com.semmle.js.extractor.tsconfig.TsConfigJson`.
#[derive(Debug, Default)]
struct TsConfigJson {
    compiler_options: Option<CompilerOptions>,
}

/// Port of `com.semmle.js.extractor.tsconfig.CompilerOptions`.
#[derive(Debug, Default)]
struct CompilerOptions {
    out_dir: Option<String>,
}

/// Port of `com.semmle.js.extractor.OverlayChanges`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct OverlayChanges {
    /// `None` for `null` elements.
    pub changes: Option<Vec<Option<String>>>,
}

/// The `compilerOptions.outDir` of a `tsconfig.json` text (Java: `new Gson().fromJson(txt,
/// TsConfigJson.class)`), or `None` if it is absent, `null` or the text cannot be read as a
/// `TsConfigJson`.
pub fn tsconfig_out_dir(text: &str) -> Option<String> {
    let config = from_json(text, |r| {
        object(r, |r, name, config: &mut TsConfigJson| {
            if name != "compilerOptions" {
                return r.skip_value();
            }
            config.compiler_options = object(r, |r, name, options: &mut CompilerOptions| {
                if name != "outDir" {
                    return r.skip_value();
                }
                options.out_dir = string(r)?;
                Ok(())
            })?;
            Ok(())
        })
    });
    config.ok()??.compiler_options?.out_dir
}

/// Port of `com.semmle.js.extractor.ScriptExtractor.PackageJSON`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PackageJson {
    pub r#type: Option<String>,
}

/// Reads a `package.json` text as `ScriptExtractor#getPackageType` does (Java: `new
/// Gson().fromJson(reader, PackageJSON.class)`); `None` for an empty document or `null`.
pub fn package_json(text: &str) -> Result<Option<PackageJson>> {
    from_json(text, |r| {
        object(r, |r, name, package: &mut PackageJson| {
            if name != "type" {
                return r.skip_value();
            }
            package.r#type = string(r)?;
            Ok(())
        })
    })
}

/// Reads an overlay change list (Java: `new Gson().fromJson(reader, OverlayChanges.class)`);
/// `None` for an empty document or `null`.
pub fn overlay_changes(text: &str) -> Result<Option<OverlayChanges>> {
    from_json(text, |r| {
        object(r, |r, name, overlay: &mut OverlayChanges| {
            if name != "changes" {
                return r.skip_value();
            }
            // Port of `CollectionTypeAdapterFactory.Adapter#read`.
            if r.peek()? == Token::Null {
                overlay.changes = None;
                return r.next_null();
            }
            r.begin_array()?;
            let mut changes = Vec::new();
            while r.has_next()? {
                changes.push(string(r)?);
            }
            overlay.changes = Some(changes);
            r.end_array()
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
    reader.lenient = true;
    if let Err(e) = reader.peek() {
        return if e.eof { Ok(None) } else { Err(e) };
    }
    let value = read(&mut reader).map_err(|e| JsonError { eof: false, ..e })?;
    reader.lenient = false;
    if value.is_some() && reader.peek()? != Token::EndDocument {
        return Err(JsonError {
            eof: false,
            unwrapped: false,
            message: "JSON document was not fully consumed.".to_owned(),
        });
    }
    Ok(value)
}

/// Port of `ReflectiveTypeAdapterFactory.Adapter#read`: `None` for `null`, otherwise an object
/// whose fields `field` reads by name (skipping unknown names); a member that occurs twice
/// overwrites the field.
fn object<T: Default>(
    r: &mut JsonReader,
    mut field: impl FnMut(&mut JsonReader, &str, &mut T) -> Result<()>,
) -> Result<Option<T>> {
    if r.peek()? == Token::Null {
        r.next_null()?;
        return Ok(None);
    }
    r.begin_object()?;
    let mut value = T::default();
    while r.has_next()? {
        let name = r.next_name()?;
        field(r, &name, &mut value)?;
    }
    r.end_object()?;
    Ok(Some(value))
}

/// Port of `TypeAdapters.STRING#read`.
fn string(r: &mut JsonReader) -> Result<Option<String>> {
    match r.peek()? {
        Token::Null => r.next_null().map(|()| None),
        Token::Boolean => r.next_boolean().map(|b| Some(b.to_string())),
        _ => r.next_string().map(Some),
    }
}

/// Port of `com.google.gson.stream.JsonToken`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    BeginArray,
    EndArray,
    BeginObject,
    EndObject,
    Name,
    String,
    Number,
    Boolean,
    Null,
    EndDocument,
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Token::BeginArray => "BEGIN_ARRAY",
            Token::EndArray => "END_ARRAY",
            Token::BeginObject => "BEGIN_OBJECT",
            Token::EndObject => "END_OBJECT",
            Token::Name => "NAME",
            Token::String => "STRING",
            Token::Number => "NUMBER",
            Token::Boolean => "BOOLEAN",
            Token::Null => "NULL",
            Token::EndDocument => "END_DOCUMENT",
        })
    }
}

/// Port of `com.google.gson.stream.JsonScope`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    EmptyArray,
    NonemptyArray,
    EmptyObject,
    DanglingName,
    NonemptyObject,
    EmptyDocument,
    NonemptyDocument,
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
    Long,
    Number,
    Eof,
}

/// Gson's read buffer size, which limits the length of a number token.
const BUFFER_SIZE: usize = 1024;

/// Port of `com.google.gson.stream.JsonReader`, reading from a string held in memory.
struct JsonReader {
    buf: Vec<char>,
    pos: usize,
    lenient: bool,
    stack: Vec<Scope>,
    peeked: Peeked,
    peeked_long: i64,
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
            lenient: false,
            stack: vec![Scope::EmptyDocument],
            peeked: Peeked::None,
            peeked_long: 0,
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
            state_error(&format!("Expected {what} but was {}", self.peek()?))
        }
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
        Ok(!matches!(
            p,
            Peeked::EndObject | Peeked::EndArray | Peeked::Eof
        ))
    }

    fn peek(&mut self) -> Result<Token> {
        Ok(match self.peeked()? {
            Peeked::BeginObject => Token::BeginObject,
            Peeked::EndObject => Token::EndObject,
            Peeked::BeginArray => Token::BeginArray,
            Peeked::EndArray => Token::EndArray,
            Peeked::SingleQuotedName | Peeked::DoubleQuotedName | Peeked::UnquotedName => {
                Token::Name
            }
            Peeked::True | Peeked::False => Token::Boolean,
            Peeked::Null => Token::Null,
            Peeked::SingleQuoted | Peeked::DoubleQuoted | Peeked::Unquoted => Token::String,
            Peeked::Long | Peeked::Number => Token::Number,
            Peeked::Eof => Token::EndDocument,
            Peeked::None => unreachable!("peeked() never returns Peeked::None"),
        })
    }

    fn set_peeked(&mut self, p: Peeked) -> Result<Peeked> {
        self.peeked = p;
        Ok(p)
    }

    fn do_peek(&mut self) -> Result<Peeked> {
        let peek_stack = *self.top();
        match peek_stack {
            Scope::EmptyArray => *self.top() = Scope::NonemptyArray,
            Scope::NonemptyArray => match self.next_non_whitespace(true)? {
                Some(']') => return self.set_peeked(Peeked::EndArray),
                Some(';') => self.check_lenient()?,
                Some(',') => {}
                _ => return syntax_error("Unterminated array"),
            },
            Scope::EmptyObject | Scope::NonemptyObject => return self.peek_name(peek_stack),
            Scope::DanglingName => {
                *self.top() = Scope::NonemptyObject;
                match self.next_non_whitespace(true)? {
                    Some(':') => {}
                    Some('=') => {
                        self.check_lenient()?;
                        if self.available(1) && self.buf[self.pos] == '>' {
                            self.pos += 1;
                        }
                    }
                    _ => return syntax_error("Expected ':'"),
                }
            }
            Scope::EmptyDocument => {
                if self.lenient {
                    self.consume_non_execute_prefix()?;
                }
                *self.top() = Scope::NonemptyDocument;
            }
            Scope::NonemptyDocument => {
                if self.next_non_whitespace(false)?.is_none() {
                    return self.set_peeked(Peeked::Eof);
                }
                self.check_lenient()?;
                self.pos -= 1;
            }
        }

        let in_array = matches!(peek_stack, Scope::EmptyArray | Scope::NonemptyArray);
        match self.next_non_whitespace(true)? {
            Some(']') if peek_stack == Scope::EmptyArray => {
                return self.set_peeked(Peeked::EndArray);
            }
            Some(']' | ';' | ',') => {
                // In lenient mode, a missing array element is read as `null`.
                if in_array {
                    self.check_lenient()?;
                    self.pos -= 1;
                    return self.set_peeked(Peeked::Null);
                }
                return syntax_error("Unexpected value");
            }
            Some('\'') => {
                self.check_lenient()?;
                return self.set_peeked(Peeked::SingleQuoted);
            }
            Some('"') => return self.set_peeked(Peeked::DoubleQuoted),
            Some('[') => return self.set_peeked(Peeked::BeginArray),
            Some('{') => return self.set_peeked(Peeked::BeginObject),
            _ => self.pos -= 1,
        }

        if let Some(p) = self.peek_keyword()? {
            return self.set_peeked(p);
        }
        if let Some(p) = self.peek_number()? {
            return self.set_peeked(p);
        }
        if !self.is_literal(self.buf[self.pos])? {
            return syntax_error("Expected value");
        }
        self.check_lenient()?;
        self.set_peeked(Peeked::Unquoted)
    }

    /// The part of `doPeek` for the start of an object member.
    fn peek_name(&mut self, peek_stack: Scope) -> Result<Peeked> {
        *self.top() = Scope::DanglingName;
        if peek_stack == Scope::NonemptyObject {
            match self.next_non_whitespace(true)? {
                Some('}') => return self.set_peeked(Peeked::EndObject),
                Some(';') => self.check_lenient()?,
                Some(',') => {}
                _ => return syntax_error("Unterminated object"),
            }
        }
        match self.next_non_whitespace(true)? {
            Some('"') => self.set_peeked(Peeked::DoubleQuotedName),
            Some('\'') => {
                self.check_lenient()?;
                self.set_peeked(Peeked::SingleQuotedName)
            }
            Some('}') if peek_stack != Scope::NonemptyObject => self.set_peeked(Peeked::EndObject),
            Some('}') => syntax_error("Expected name"),
            Some(c) => {
                self.check_lenient()?;
                self.pos -= 1;
                if self.is_literal(c)? {
                    self.set_peeked(Peeked::UnquotedName)
                } else {
                    syntax_error("Expected name")
                }
            }
            None => unreachable!("next_non_whitespace(true) fails at the end"),
        }
    }

    fn peek_keyword(&mut self) -> Result<Option<Peeked>> {
        let (keyword, peeking) = match self.buf[self.pos] {
            't' | 'T' => ("true", Peeked::True),
            'f' | 'F' => ("false", Peeked::False),
            'n' | 'N' => ("null", Peeked::Null),
            _ => return Ok(None),
        };
        let length = keyword.len();
        for (i, k) in keyword.chars().enumerate().skip(1) {
            if !self.available(i + 1) {
                return Ok(None);
            }
            let c = self.buf[self.pos + i];
            if c != k && c != k.to_ascii_uppercase() {
                return Ok(None);
            }
        }
        if self.available(length + 1) && self.is_literal(self.buf[self.pos + length])? {
            return Ok(None); // Don't match trues, falsey or nullsoft!
        }
        self.pos += length;
        Ok(Some(peeking))
    }

    fn peek_number(&mut self) -> Result<Option<Peeked>> {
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
        const MIN_INCOMPLETE_INTEGER: i64 = i64::MIN / 10;
        let mut value: i64 = 0; // Negative to accommodate i64::MIN.
        let mut negative = false;
        let mut fits_in_long = true;
        let mut last = Last::None;
        let mut i = 0;
        loop {
            if self.pos + i == self.buf.len() {
                if i == BUFFER_SIZE {
                    return Ok(None);
                }
                break;
            }
            if i == BUFFER_SIZE {
                return Ok(None);
            }
            let c = self.buf[self.pos + i];
            match c {
                '-' if last == Last::None => {
                    negative = true;
                    last = Last::Sign;
                }
                '-' | '+' if last == Last::ExpE => last = Last::ExpSign,
                '-' | '+' => return Ok(None),
                'e' | 'E' if matches!(last, Last::Digit | Last::FractionDigit) => {
                    last = Last::ExpE;
                }
                'e' | 'E' => return Ok(None),
                '.' if last == Last::Digit => last = Last::Decimal,
                '.' => return Ok(None),
                '0'..='9' => {
                    let digit = i64::from(c as u8 - b'0');
                    match last {
                        Last::Sign | Last::None => {
                            value = -digit;
                            last = Last::Digit;
                        }
                        Last::Digit => {
                            if value == 0 {
                                return Ok(None); // Leading '0' prefix is not allowed.
                            }
                            let new_value = value.wrapping_mul(10).wrapping_sub(digit);
                            fits_in_long &= value > MIN_INCOMPLETE_INTEGER
                                || (value == MIN_INCOMPLETE_INTEGER && new_value < value);
                            value = new_value;
                        }
                        Last::Decimal => last = Last::FractionDigit,
                        Last::ExpE | Last::ExpSign => last = Last::ExpDigit,
                        Last::FractionDigit | Last::ExpDigit => {}
                    }
                }
                _ => {
                    if !self.is_literal(c)? {
                        break;
                    }
                    return Ok(None);
                }
            }
            i += 1;
        }
        if last == Last::Digit
            && fits_in_long
            && (value != i64::MIN || negative)
            && (value != 0 || !negative)
        {
            self.peeked_long = if negative { value } else { -value };
            self.pos += i;
            Ok(Some(Peeked::Long))
        } else if matches!(last, Last::Digit | Last::FractionDigit | Last::ExpDigit) {
            self.peeked_number_length = i;
            Ok(Some(Peeked::Number))
        } else {
            Ok(None)
        }
    }

    fn is_literal(&self, c: char) -> Result<bool> {
        match c {
            '/' | '\\' | ';' | '#' | '=' => {
                self.check_lenient()?;
                Ok(false)
            }
            '{' | '}' | '[' | ']' | ':' | ',' | ' ' | '\t' | '\x0C' | '\r' | '\n' => Ok(false),
            _ => Ok(true),
        }
    }

    fn next_name(&mut self) -> Result<String> {
        let result = match self.peeked()? {
            Peeked::UnquotedName => self.next_unquoted_value()?,
            Peeked::SingleQuotedName => self.next_quoted_value('\'')?,
            Peeked::DoubleQuotedName => self.next_quoted_value('"')?,
            _ => return state_error(&format!("Expected a name but was {}", self.peek()?)),
        };
        self.peeked = Peeked::None;
        Ok(result)
    }

    fn next_string(&mut self) -> Result<String> {
        let result = match self.peeked()? {
            Peeked::Unquoted => self.next_unquoted_value()?,
            Peeked::SingleQuoted => self.next_quoted_value('\'')?,
            Peeked::DoubleQuoted => self.next_quoted_value('"')?,
            Peeked::Long => self.peeked_long.to_string(),
            Peeked::Number => {
                let end = self.pos + self.peeked_number_length;
                let s = self.buf[self.pos..end].iter().collect();
                self.pos = end;
                s
            }
            _ => return state_error(&format!("Expected a string but was {}", self.peek()?)),
        };
        self.peeked = Peeked::None;
        Ok(result)
    }

    fn next_boolean(&mut self) -> Result<bool> {
        let result = match self.peeked()? {
            Peeked::True => true,
            Peeked::False => false,
            _ => return state_error(&format!("Expected a boolean but was {}", self.peek()?)),
        };
        self.peeked = Peeked::None;
        Ok(result)
    }

    fn next_null(&mut self) -> Result<()> {
        self.expect(Peeked::Null, "null")
    }

    fn next_quoted_value(&mut self, quote: char) -> Result<String> {
        let mut result = String::new();
        while let Some(&c) = self.buf.get(self.pos) {
            self.pos += 1;
            if c == quote {
                return Ok(result);
            } else if c == '\\' {
                result.push(self.read_escape_character()?);
            } else {
                result.push(c);
            }
        }
        syntax_error("Unterminated string")
    }

    /// The length of the unquoted literal at `pos` (Java: up to the first non-literal character).
    fn unquoted_length(&self) -> Result<usize> {
        let mut i = 0;
        while let Some(&c) = self.buf.get(self.pos + i) {
            if !self.is_literal(c)? {
                break;
            }
            i += 1;
        }
        Ok(i)
    }

    fn next_unquoted_value(&mut self) -> Result<String> {
        let len = self.unquoted_length()?;
        let result = self.buf[self.pos..self.pos + len].iter().collect();
        self.pos += len;
        Ok(result)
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
                Peeked::UnquotedName | Peeked::Unquoted => self.pos += self.unquoted_length()?,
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

    /// Port of `nextNonWhitespace`: the next character that is not whitespace or part of a
    /// comment, consumed; `None` at the end (an error if `throw_on_eof`).
    fn next_non_whitespace(&mut self, throw_on_eof: bool) -> Result<Option<char>> {
        while let Some(&c) = self.buf.get(self.pos) {
            self.pos += 1;
            match c {
                ' ' | '\n' | '\r' | '\t' => {}
                '/' => {
                    if self.pos == self.buf.len() {
                        return Ok(Some(c));
                    }
                    self.check_lenient()?;
                    match self.buf[self.pos] {
                        '*' => {
                            self.pos += 1;
                            match find(&self.buf[self.pos..], &['*', '/']) {
                                Some(i) => self.pos += i + 2,
                                None => return syntax_error("Unterminated comment"),
                            }
                        }
                        '/' => {
                            self.pos += 1;
                            self.skip_to_end_of_line();
                        }
                        _ => return Ok(Some(c)),
                    }
                }
                '#' => {
                    self.check_lenient()?;
                    self.skip_to_end_of_line();
                }
                _ => return Ok(Some(c)),
            }
        }
        if throw_on_eof {
            Err(JsonError {
                eof: true,
                unwrapped: false,
                message: "java.io.EOFException: End of input".to_owned(),
            })
        } else {
            Ok(None)
        }
    }

    fn check_lenient(&self) -> Result<()> {
        if self.lenient {
            Ok(())
        } else {
            syntax_error("Use JsonReader.setLenient(true) to accept malformed JSON")
        }
    }

    fn skip_to_end_of_line(&mut self) {
        while let Some(&c) = self.buf.get(self.pos) {
            self.pos += 1;
            if c == '\n' || c == '\r' {
                break;
            }
        }
    }

    fn read_escape_character(&mut self) -> Result<char> {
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
                // A lone surrogate cannot be represented in a Rust string.
                Ok(char::from_u32(u32::from(unit)).unwrap_or(char::REPLACEMENT_CHARACTER))
            }
            't' => Ok('\t'),
            'b' => Ok('\x08'),
            'n' => Ok('\n'),
            'r' => Ok('\r'),
            'f' => Ok('\x0C'),
            '\n' | '\'' | '"' | '\\' | '/' => Ok(escaped),
            _ => syntax_error("Invalid escape sequence"),
        }
    }

    /// Skips the anti-XSSI prefix `)]}'\n`.
    fn consume_non_execute_prefix(&mut self) -> Result<()> {
        self.next_non_whitespace(true)?;
        self.pos -= 1;
        if self.buf[self.pos..].starts_with(&[')', ']', '}', '\'', '\n']) {
            self.pos += 5;
        }
        Ok(())
    }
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
        // Trailing data or a comment after the document (checked in strict mode).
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
    fn reads_overlay_changes() {
        assert_eq!(overlay_changes(""), Ok(None));
        assert_eq!(overlay_changes("null"), Ok(None));
        let changes = |changes| Ok(Some(OverlayChanges { changes }));
        assert_eq!(overlay_changes("{}"), changes(None));
        assert_eq!(
            overlay_changes(r#"{"changes": ["x"], "changes": null}"#),
            changes(None)
        );
        assert_eq!(
            overlay_changes(r#"{"changes": ["a.js", null, 'b.ts']}"#),
            changes(Some(vec![Some("a.js".into()), None, Some("b.ts".into())]))
        );
        assert!(overlay_changes(r#"{"changes": "a"}"#).is_err());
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
}
