//! Port of `com.semmle.js.parser.JSDocParser`, itself a Java port of
//! [doctrine](https://github.com/Constellation/doctrine): parses the text of a `/** ... */`
//! comment into a [`JSDocComment`].
//!
//! Derived from doctrine (BSD 2-Clause, later Apache-2.0); see `../../NOTICE`.
//!
//! Like the original, the parser works on UTF-16 code units, so that columns and the Java
//! `Character` predicates match. Strings are converted back with unpaired surrogates (which only
//! `\u` escapes in string literals can produce) replaced by U+FFFD, which is what Java's TRAP
//! writer does with them.

mod type_parser;

use std::fmt;

use codeql_js_ast::jsdoc::{
    JSDocComment, JSDocTag, JSDocTypeExpression, Position, SourceLocation, TypeExprKind,
};

use crate::java_chars::{is_java_identifier_part, is_java_identifier_start, is_java_whitespace};
use type_parser::{Failure, TypeExpressionParser};

/// An unchecked Java exception that escapes `JSDocParser#parse` for some comments.
///
/// `JSDocExtractor` does not catch it; the caller decides how to reproduce what the Java
/// extractor does with it. `Display` renders it like Java's `Throwable#toString`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// `java.lang.StringIndexOutOfBoundsException` with Java's message, e.g. for a comment ending
    /// in `@param [`.
    StringIndexOutOfBounds(String),
    /// `java.lang.StackOverflowError`: a type expression is nested too deeply.
    StackOverflow,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::StringIndexOutOfBounds(message) => {
                write!(f, "java.lang.StringIndexOutOfBoundsException: {message}")
            }
            Error::StackOverflow => f.write_str("java.lang.StackOverflowError"),
        }
    }
}

impl std::error::Error for Error {}

type Result<T> = std::result::Result<T, Error>;

/// How deeply type expressions may nest before parsing fails like Java's `StackOverflowError`.
///
/// Each nested type expression and each `.member` of a qualified name counts as a level. Java's
/// parser recurses on its 16 MiB stack (`-Xss16m`); with the bundled JDK 25 and a warm JIT it
/// handles at most about 148,800 levels, reached with nested parenthesised types, its cheapest
/// construct. Other constructs fail earlier, or exhaust the heap first because every node copies
/// its source text. This limit sits just above that (deviation D5).
///
/// This parser recurses too. Release builds use about 0.75 to 1.6 KiB of stack per level,
/// depending on the construct (debug builds 4 to 6 KiB), so a type expression at this limit needs
/// up to about 240 MiB of stack. See [`parse`].
pub const MAX_TYPE_NESTING: u32 = 150_000;

/// Parses a documentation comment.
///
/// `text` is the comment text without the `/*` and `*/` delimiters (so it starts with the second
/// `*` of `/**`), and `start` is the position of the comment's opening `/` (1-based line,
/// 0-based UTF-16 column).
///
/// Run this on a thread with at least 256 MiB of (lazily committed) stack, so that type expressions
/// nested up to [`MAX_TYPE_NESTING`] levels parse without overflowing it; unoptimised builds need
/// about 1 GiB.
///
/// Port of `com.semmle.js.parser.JSDocParser#parse`.
pub fn parse(text: &str, start: Position) -> Result<JSDocComment> {
    let source: Vec<u16> = text.encode_utf16().collect();
    // The start of the first line relative to `source`, which precedes `source` itself.
    let first_line_start = -(start.column as isize + "/**".len() as isize - 1);
    let mut parser = JSDocTagParser {
        source: &source,
        index: 1, // Skip initial "*"
        line_number: start.line - 1,
        line_start: first_line_start,
    };
    let description = parser.scan_jsdoc_description();
    let mut tags = Vec::new();
    while let Some(tag) = parser.parse_tag()? {
        tags.push(tag);
    }
    Ok(JSDocComment { description, tags })
}

const fn unit(c: u8) -> u16 {
    c as u16
}

fn utf16_to_string(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

fn is_line_terminator(ch: u16) -> bool {
    ch == unit(b'\n') || ch == unit(b'\r') || ch == 0x2028 || ch == 0x2029
}

fn is_white_space(ch: u16) -> bool {
    is_java_whitespace(ch) && !is_line_terminator(ch) || ch == 0x00A0
}

fn is_white_space_or_line_terminator(ch: u16) -> bool {
    is_java_whitespace(ch) || ch == 0x00A0
}

fn is_decimal_digit(ch: u16) -> bool {
    (unit(b'0')..=unit(b'9')).contains(&ch)
}

fn is_hex_digit(ch: u16) -> bool {
    u8::try_from(ch).is_ok_and(|c| c.is_ascii_hexdigit())
}

fn is_octal_digit(ch: u16) -> bool {
    (unit(b'0')..=unit(b'7')).contains(&ch)
}

fn is_ascii_alphanumeric(ch: u16) -> bool {
    u8::try_from(ch).is_ok_and(|c| c.is_ascii_alphanumeric())
}

fn is_identifier_start(ch: u16) -> bool {
    ch == unit(b'\\') || is_java_identifier_start(ch)
}

fn is_identifier_part(ch: u16) -> bool {
    ch == unit(b'\\') || is_java_identifier_part(ch)
}

fn is_type_name(ch: u16) -> bool {
    !u8::try_from(ch).is_ok_and(|c| b"><(){}[],:*|?!=.".contains(&c))
        && !is_white_space(ch)
        && !is_line_terminator(ch)
}

fn is_param_title(title: &str) -> bool {
    matches!(title, "param" | "argument" | "arg")
}

fn is_property(title: &str) -> bool {
    matches!(title, "property" | "prop")
}

fn is_name_parameter_required(title: &str) -> bool {
    is_param_title(title)
        || is_property(title)
        || matches!(title, "alias" | "this" | "mixes" | "requires")
}

fn is_allowed_name(title: &str) -> bool {
    is_name_parameter_required(title) || matches!(title, "const" | "constant")
}

fn is_allowed_nested(title: &str) -> bool {
    is_property(title) || is_param_title(title)
}

fn is_type_parameter_required(title: &str) -> bool {
    is_param_title(title)
        || is_property(title)
        || matches!(
            title,
            "define" | "enum" | "implements" | "return" | "this" | "type" | "typedef" | "returns"
        )
}

fn is_allowed_type(title: &str) -> bool {
    is_type_parameter_required(title)
        || matches!(
            title,
            "throws"
                | "const"
                | "constant"
                | "namespace"
                | "member"
                | "var"
                | "module"
                | "constructor"
                | "class"
                | "extends"
                | "augments"
                | "public"
                | "private"
                | "protected"
        )
}

/// Skips the leading indentation and `*` at the beginning of a line.
// Port of com.semmle.js.parser.JSDocParser#skipStars
fn skip_stars(source: &[u16], mut index: usize, end: usize) -> usize {
    while index < end && is_white_space(source[index]) && !is_line_terminator(source[index]) {
        index += 1;
    }
    while index < end && source[index] == unit(b'*') {
        index += 1;
    }
    while index < end && is_white_space(source[index]) && !is_line_terminator(source[index]) {
        index += 1;
    }
    index
}

// Port of com.semmle.js.parser.JSDocParser#sliceSource
fn slice_source(source: &[u16], index: usize, last: usize) -> Result<&[u16]> {
    if index >= source.len() {
        return Ok(&[]);
    }
    let last = last.min(source.len());
    source.get(index..last).ok_or_else(|| {
        Error::StringIndexOutOfBounds(format!(
            "Range [{index}, {last}) out of bounds for length {}",
            source.len()
        ))
    })
}

/// Java's `String#trim`: strips code units up to U+0020 from both ends.
fn java_trim(s: &[u16]) -> &[u16] {
    let start = s.iter().position(|&c| c > 0x20).unwrap_or(s.len());
    let end = s.iter().rposition(|&c| c > 0x20).map_or(start, |i| i + 1);
    &s[start..end]
}

/// The `\s` character class of `java.util.regex`: `[ \t\n\x0B\f\r]`.
fn is_regex_space(c: u16) -> bool {
    matches!(c, 0x20 | 0x09 | 0x0A | 0x0B | 0x0C | 0x0D)
}

/// Java's `s.replaceAll("(?m)^\\s*\\*+\\s*", "")`.
fn strip_line_stars(s: &[u16]) -> Vec<u16> {
    let len = s.len();
    let mut out = Vec::with_capacity(len);
    let mut copied = 0;
    let mut i = 0;
    while i < len {
        // `^` in multiline mode: at the start, or after a line terminator other than between
        // `\r` and `\n` (and never at the very end).
        let at_line_start = i == 0
            || (matches!(s[i - 1], 0x0A | 0x0D | 0x85 | 0x2028 | 0x2029)
                && !(s[i - 1] == 0x0D && s[i] == 0x0A));
        if at_line_start {
            // `\s*` and `\*+` are disjoint, so greedy matching needs no backtracking.
            let mut j = i;
            while j < len && is_regex_space(s[j]) {
                j += 1;
            }
            if j < len && s[j] == unit(b'*') {
                while j < len && s[j] == unit(b'*') {
                    j += 1;
                }
                while j < len && is_regex_space(s[j]) {
                    j += 1;
                }
                out.extend_from_slice(&s[copied..i]);
                copied = j;
                i = j;
                continue;
            }
            // No line start within the inspected whitespace can match either.
            i = j.max(i + 1);
            continue;
        }
        i += 1;
    }
    out.extend_from_slice(&s[copied..]);
    out
}

/// Whether Java's `Double.parseDouble(text)` succeeds with a non-NaN result. `text` has already
/// been trimmed.
// Port of the syntax accepted by jdk.internal.math.FloatingDecimal#readJavaFormatString
fn is_java_double(text: &[u16]) -> bool {
    let Ok(text) = String::from_utf16(text) else {
        return false;
    };
    let s = text.strip_prefix(['+', '-']).unwrap_or(&text);
    if s == "NaN" {
        return false;
    }
    if s == "Infinity" {
        return true;
    }
    let b = s.as_bytes();
    let mut i = 0;
    let digits = |i: &mut usize, pred: fn(&u8) -> bool| {
        let start = *i;
        while *i < b.len() && pred(&b[*i]) {
            *i += 1;
        }
        *i - start
    };
    if b.len() >= 2 && b[0] == b'0' && (b[1] == b'x' || b[1] == b'X') {
        i = 2;
        let mut n = digits(&mut i, u8::is_ascii_hexdigit);
        if i < b.len() && b[i] == b'.' {
            i += 1;
            n += digits(&mut i, u8::is_ascii_hexdigit);
        }
        if n == 0 || i >= b.len() || !(b[i] == b'p' || b[i] == b'P') {
            return false;
        }
        i += 1;
    } else {
        let mut n = digits(&mut i, u8::is_ascii_digit);
        if i < b.len() && b[i] == b'.' {
            i += 1;
            n += digits(&mut i, u8::is_ascii_digit);
        }
        if n == 0 {
            return false;
        }
        if i >= b.len() || !(b[i] == b'e' || b[i] == b'E') {
            return i == b.len() || (i == b.len() - 1 && b"fFdD".contains(&b[i]));
        }
        i += 1;
    }
    // The exponent, mandatory for hexadecimal numbers.
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    if digits(&mut i, u8::is_ascii_digit) == 0 {
        return false;
    }
    i == b.len() || (i == b.len() - 1 && b"fFdD".contains(&b[i]))
}

/// Java's `Double.toString(d)` (JDK 19+): the shortest decimal that rounds to `d`, but with at
/// least two significant digits, rendered as plain decimal for 1e-3 <= |d| < 1e7 and in
/// computerised scientific notation otherwise.
#[allow(clippy::many_single_char_names)]
fn java_double_to_string(d: f64) -> String {
    if d.is_nan() {
        return "NaN".to_owned();
    }
    if d.is_infinite() {
        return if d > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    if d == 0.0 {
        return if d.is_sign_negative() { "-0.0" } else { "0.0" }.to_owned();
    }
    let a = d.abs();
    let shortest = format!("{a:e}");
    let mantissa = shortest.split_once('e').map_or("", |(m, _)| m);
    let n = mantissa.bytes().filter(u8::is_ascii_digit).count();
    // At powers of two the closer candidate can fall outside the rounding interval; then Java
    // keeps the shortest one.
    let candidate = format!("{:.*e}", n.max(2) - 1, a);
    let s = if candidate.parse() == Ok(a) {
        candidate
    } else {
        shortest
    };
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let e: i32 = e.parse().unwrap_or(0);
    let digits: String = m.chars().filter(|c| *c != '.').collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let sign = if d < 0.0 { "-" } else { "" };
    if (1e-3..1e7).contains(&a) {
        let point = e + 1; // digits before the decimal point
        if point <= 0 {
            format!("{sign}0.{}{digits}", "0".repeat((-point) as usize))
        } else if point as usize >= digits.len() {
            format!(
                "{sign}{digits}{}.0",
                "0".repeat(point as usize - digits.len())
            )
        } else {
            let (int, frac) = digits.split_at(point as usize);
            format!("{sign}{int}.{frac}")
        }
    } else {
        let (first, rest) = digits.split_at(1);
        let rest = if rest.is_empty() { "0" } else { rest };
        format!("{sign}{first}.{rest}E{e}")
    }
}

/// Why [`JSDocTagParser::parse_type`] failed.
enum TypeError {
    /// Java's "Braces are not balanced" `ParseError`, which becomes a tag error.
    Unbalanced,
    /// An exception that escapes the parser.
    Fatal(Error),
}

// Port of com.semmle.js.parser.JSDocParser.JSDocTagParser. Java's `recoverable` and `sloppy` flags
// are always true, so errors never abort a tag and `[name]` syntax is allowed for parameters.
struct JSDocTagParser<'a> {
    source: &'a [u16],
    index: usize,
    line_number: i32,
    /// Relative to `source`; negative on the first line.
    line_start: isize,
}

impl JSDocTagParser<'_> {
    fn advance(&mut self) -> u16 {
        let ch = self.source[self.index];
        self.index += 1;
        if is_line_terminator(ch)
            && !(ch == unit(b'\r')
                && self.index < self.source.len()
                && self.source[self.index] == unit(b'\n'))
        {
            self.line_number += 1;
            self.line_start = self.index as isize;
            self.index = skip_stars(self.source, self.index, self.source.len());
        }
        ch
    }

    fn scan_title(&mut self) -> String {
        // waste '@'
        self.advance();
        let start = self.index;
        while self.index < self.source.len() && is_ascii_alphanumeric(self.source[self.index]) {
            self.advance();
        }
        utf16_to_string(&self.source[start..self.index])
    }

    fn seek_content(&mut self) -> usize {
        let mut waiting = false;
        let mut last = self.index;
        while last < self.source.len() {
            let ch = self.source[last];
            if is_line_terminator(ch)
                && !(ch == unit(b'\r')
                    && last + 1 < self.source.len()
                    && self.source[last + 1] == unit(b'\n'))
            {
                self.line_number += 1;
                self.line_start = last as isize + 1;
                last = skip_stars(self.source, last + 1, self.source.len()) - 1;
                waiting = true;
            } else if waiting {
                if ch == unit(b'@') {
                    break;
                }
                if !is_white_space(ch) {
                    waiting = false;
                }
            }
            last += 1;
        }
        last
    }

    // Type expressions may have nested braces, such as `{ { ok: string } }`, so this scans the
    // type expression with balancing braces. Type expressions that fail to parse are dropped.
    //
    // Port of com.semmle.js.parser.JSDocParser.JSDocTagParser#parseType
    fn parse_type(
        &mut self,
        title: &str,
        last: usize,
    ) -> std::result::Result<Option<JSDocTypeExpression>, TypeError> {
        // search '{'
        let mut direct = false;
        while self.index < last {
            let ch = self.source[self.index];
            if is_white_space(ch) {
                self.advance();
            } else if ch == unit(b'{') {
                self.advance();
                break;
            } else {
                // this is direct pattern
                direct = true;
                break;
            }
        }
        if direct {
            return Ok(None);
        }

        // type expression { is found
        let mut brace = 1;
        let first_line_start = self.line_start;
        let first_line_number = self.line_number;
        let start_index = self.index;
        while self.index < last {
            let ch = self.source[self.index];
            if ch == unit(b'}') {
                brace -= 1;
                if brace == 0 {
                    self.advance();
                    break;
                }
            } else if ch == unit(b'{') {
                brace += 1;
            }
            self.advance();
        }

        if brace != 0 {
            return Err(TypeError::Unbalanced);
        }

        match TypeExpressionParser::parse(
            self.source,
            start_index,
            self.index - 1,
            first_line_start,
            first_line_number,
            is_param_title(title),
        ) {
            Ok(t) => Ok(Some(t)),
            Err(Failure::Syntax) => Ok(None),
            Err(Failure::TooDeep) => Err(TypeError::Fatal(Error::StackOverflow)),
        }
    }

    /// Appends an identifier to `out`; like Java's `StringBuilder.append(null)`, appends `"null"`
    /// if there is none.
    fn scan_identifier(&mut self, last: usize, out: &mut Vec<u16>) {
        if !(self.index < self.source.len() && is_identifier_start(self.source[self.index])) {
            out.extend("null".encode_utf16());
            return;
        }
        out.push(self.advance());
        while self.index < last && is_identifier_part(self.source[self.index]) {
            out.push(self.advance());
        }
    }

    fn skip_white_space(&mut self, last: usize) {
        while self.index < last
            && (is_white_space(self.source[self.index])
                || is_line_terminator(self.source[self.index]))
        {
            self.advance();
        }
    }

    fn parse_name(
        &mut self,
        last: usize,
        allow_brackets: bool,
        allow_nested_params: bool,
    ) -> Result<Option<String>> {
        let mut name = Vec::new();
        let mut use_brackets = false;

        self.skip_white_space(last);

        if self.index >= last {
            return Ok(None);
        }

        if allow_brackets && self.source[self.index] == unit(b'[') {
            use_brackets = true;
            name.push(self.advance());
        }

        // Java reads past the end of the comment if it ends in `[`.
        let ch = *self.source.get(self.index).ok_or_else(|| {
            Error::StringIndexOutOfBounds(format!(
                "Index {} out of bounds for length {}",
                self.index,
                self.source.len()
            ))
        })?;
        if !is_identifier_start(ch) {
            return Ok(None);
        }

        self.scan_identifier(last, &mut name);

        if allow_nested_params {
            while self.index < last && b".#~".map(unit).contains(&self.source[self.index]) {
                name.push(self.source[self.index]);
                self.index += 1;
                self.scan_identifier(last, &mut name);
            }
        }

        if use_brackets {
            // do we have a default value for this?
            if self.index < last && self.source[self.index] == unit(b'=') {
                // consume the '=' symbol
                name.push(self.advance());
                // scan in the default value
                while self.index < last && self.source[self.index] != unit(b']') {
                    name.push(self.advance());
                }
            }

            if self.index >= last || self.source[self.index] != unit(b']') {
                // we never found a closing ']'
                return Ok(None);
            }

            // collect the last ']'
            name.push(self.advance());
        }

        Ok(Some(utf16_to_string(&name)))
    }

    fn skip_to_tag(&mut self) -> bool {
        while self.index < self.source.len() && self.source[self.index] != unit(b'@') {
            self.advance();
        }
        self.index < self.source.len()
    }

    // Port of com.semmle.js.parser.JSDocParser.JSDocTagParser.TagParser#parseTag
    fn parse_tag(&mut self) -> Result<Option<JSDocTag>> {
        // skip to tag
        if !self.skip_to_tag() {
            return Ok(None);
        }

        let start_line = self.line_number;
        let start_column = (self.index as isize - self.line_start) as i32;

        // scan title
        let title = self.scan_title();

        // Port of com.semmle.js.parser.JSDocParser#parse: the location covers `@` and the title.
        let line_number = start_line + 1; // convert to 1-based
        let title_len = title.len() as i32; // titles are ASCII
        let loc = SourceLocation::new(
            Position::new(line_number, start_column),
            Position::new(line_number, start_column + 1 + title_len),
        );

        // construct tag parser
        TagParser::new(title, loc).parse(self).map(Some)
    }

    // Port of com.semmle.js.parser.JSDocParser.JSDocTagParser.TagParser#scanJSDocDescription
    fn scan_jsdoc_description(&mut self) -> String {
        let mut description = Vec::new();
        let mut at_allowed = true;
        while self.index < self.source.len() {
            let ch = self.source[self.index];

            if at_allowed && ch == unit(b'@') {
                break;
            }

            if is_line_terminator(ch) {
                at_allowed = true;
            } else if at_allowed && !is_white_space(ch) {
                at_allowed = false;
            }

            description.push(self.advance());
        }
        utf16_to_string(java_trim(&description))
    }
}

// Port of com.semmle.js.parser.JSDocParser.JSDocTagParser.TagParser
struct TagParser {
    tag: JSDocTag,
    last: usize,
    extra_name: Option<String>,
}

const KINDS: &[&str] = &[
    "class",
    "constant",
    "event",
    "external",
    "file",
    "function",
    "member",
    "mixin",
    "module",
    "namespace",
    "typedef",
];

impl TagParser {
    fn new(title: String, loc: SourceLocation) -> Self {
        TagParser {
            tag: JSDocTag {
                loc,
                title,
                description: None,
                name: None,
                type_: None,
                errors: Vec::new(),
            },
            last: 0,
            extra_name: None,
        }
    }

    fn add_error(&mut self, error: String) {
        self.tag.errors.push(error);
    }

    fn parse_type(&mut self, p: &mut JSDocTagParser<'_>) -> Result<()> {
        // type required titles
        if is_type_parameter_required(&self.tag.title) {
            match p.parse_type(&self.tag.title, self.last) {
                Ok(Some(t)) => self.tag.type_ = Some(t),
                Ok(None) => {
                    self.tag.type_ = None;
                    if !is_param_title(&self.tag.title) {
                        self.add_error("Missing or invalid tag type".to_owned());
                    }
                }
                Err(TypeError::Unbalanced) => {
                    self.tag.type_ = None;
                    self.add_error("Braces are not balanced".to_owned());
                }
                Err(TypeError::Fatal(e)) => return Err(e),
            }
        } else if is_allowed_type(&self.tag.title) {
            // optional types; Java drops the error (and keeps the previous, empty, type)
            match p.parse_type(&self.tag.title, self.last) {
                Ok(t) => self.tag.type_ = t,
                Err(TypeError::Unbalanced) => {}
                Err(TypeError::Fatal(e)) => return Err(e),
            }
        }
        Ok(())
    }

    fn parse_name_path(&mut self, p: &mut JSDocTagParser<'_>, optional: bool) -> Result<()> {
        let name = p.parse_name(self.last, is_param_title(&self.tag.title), true)?;
        if name.is_none() && !optional {
            self.add_error("Missing or invalid tag name".to_owned());
        }
        self.tag.name = name;
        Ok(())
    }

    fn parse_name(&mut self, p: &mut JSDocTagParser<'_>) -> Result<()> {
        // param, property requires name
        if !is_allowed_name(&self.tag.title) {
            return Ok(());
        }
        self.tag.name = p.parse_name(
            self.last,
            is_param_title(&self.tag.title),
            is_allowed_nested(&self.tag.title),
        )?;
        match &self.tag.name {
            None => {
                if !is_name_parameter_required(&self.tag.title) {
                    return Ok(());
                }

                // it's possible the name has already been parsed but interpreted as a type
                // it's also possible this is a sloppy declaration, in which case it will be
                // fixed at the end
                if let Some(JSDocTypeExpression {
                    kind: TypeExprKind::Identifier { name },
                    ..
                }) = &self.tag.type_
                    && is_param_title(&self.tag.title)
                {
                    self.extra_name = Some(name.clone());
                    self.tag.name = Some(name.clone());
                    self.tag.type_ = None;
                } else {
                    self.add_error("Missing or invalid tag name".to_owned());
                }
            }
            Some(name) => {
                if let Some(inner) = name.strip_prefix('[').and_then(|n| n.strip_suffix(']')) {
                    // extract the default value if there is one
                    // example: @param {string} [somebody=John Doe] description
                    // (Java's `split("=")[0]`; `inner` starts with an identifier character)
                    let assign = inner.split('=').next().unwrap_or_default().to_owned();
                    self.tag.name = Some(assign);

                    // convert to an optional type
                    if let Some(t) = self.tag.type_.take() {
                        self.tag.type_ =
                            Some(if matches!(t.kind, TypeExprKind::OptionalType { .. }) {
                                t
                            } else {
                                // Java uses the tag's start position here, which is not set yet.
                                JSDocTypeExpression::new(
                                    SourceLocation::default(),
                                    TypeExprKind::OptionalType {
                                        expression: Box::new(t),
                                    },
                                )
                            });
                    }
                }
            }
        }
        Ok(())
    }

    fn remaining_text<'a>(&self, p: &JSDocTagParser<'a>) -> Result<&'a [u16]> {
        Ok(java_trim(slice_source(p.source, p.index, self.last)?))
    }

    fn parse_description(&mut self, p: &JSDocTagParser<'_>) -> Result<()> {
        let mut description = self.remaining_text(p)?;
        if !description.is_empty() {
            // Java: description.matches("(?s)^-\\s+.*")
            if description.len() >= 2
                && description[0] == unit(b'-')
                && is_regex_space(description[1])
            {
                description = &description[2..];
            }
            self.tag.description = Some(utf16_to_string(&strip_line_stars(description)));
        }
        Ok(())
    }

    fn parse_kind(&mut self, p: &JSDocTagParser<'_>) -> Result<()> {
        let kind = utf16_to_string(self.remaining_text(p)?);
        if !KINDS.contains(&kind.as_str()) {
            self.add_error(format!("Invalid kind name '{kind}'"));
        }
        Ok(())
    }

    fn parse_access(&mut self, p: &JSDocTagParser<'_>) -> Result<()> {
        let access = utf16_to_string(self.remaining_text(p)?);
        if !matches!(access.as_str(), "private" | "protected" | "public") {
            self.add_error(format!("Invalid access name '{access}'"));
        }
        Ok(())
    }

    fn parse_variation(&mut self, p: &JSDocTagParser<'_>) -> Result<()> {
        let text = self.remaining_text(p)?;
        if !is_java_double(text) {
            self.add_error(format!("Invalid variation '{}'", utf16_to_string(text)));
        }
        Ok(())
    }

    fn ensure_end(&mut self, p: &JSDocTagParser<'_>) -> Result<()> {
        let should_be_empty = self.remaining_text(p)?;
        // Java: shouldBeEmpty.matches("^[\\s*]*$")
        if !should_be_empty
            .iter()
            .all(|&c| is_regex_space(c) || c == unit(b'*'))
        {
            self.add_error(format!(
                "Unknown content '{}'",
                utf16_to_string(should_be_empty)
            ));
        }
        Ok(())
    }

    fn epilogue(&mut self) {
        // un-fix potentially sloppy declaration
        if is_param_title(&self.tag.title)
            && self.tag.type_.is_none()
            && self
                .tag
                .description
                .as_deref()
                .is_some_and(|d| d.starts_with('['))
        {
            if let Some(extra_name) = &self.extra_name {
                // Java uses the tag's start position here, which is not set yet.
                self.tag.type_ = Some(JSDocTypeExpression::new(
                    SourceLocation::default(),
                    TypeExprKind::Identifier {
                        name: extra_name.clone(),
                    },
                ));
            }
            self.tag.name = None;
        }
    }

    fn parse(mut self, p: &mut JSDocTagParser<'_>) -> Result<JSDocTag> {
        // empty title
        if self.tag.title.is_empty() {
            self.add_error("Missing or invalid title".to_owned());
        }

        // Seek to content last index.
        let old_line_number = p.line_number;
        let old_line_start = p.line_start;
        self.last = p.seek_content();
        let new_line_number = p.line_number;
        let new_line_start = p.line_start;
        p.line_number = old_line_number;
        p.line_start = old_line_start;

        match self.tag.title.as_str() {
            "access" => self.parse_access(p)?,
            "alias" | "mixes" | "name" | "requires" | "this" => {
                self.parse_name_path(p, false)?;
                self.ensure_end(p)?;
            }
            "augments" | "constructor" | "class" | "extends" | "member" | "module" | "var"
            | "namespace" => {
                self.parse_type(p)?;
                self.parse_name_path(p, true)?;
                self.ensure_end(p)?;
            }
            "deprecated" | "since" | "summary" | "todo" | "version" => {
                self.parse_description(p)?;
            }
            "global" | "inner" | "instance" | "readonly" | "static" => self.ensure_end(p)?,
            "kind" => self.parse_kind(p)?,
            "mixin" | "method" | "func" | "function" => {
                self.parse_name_path(p, true)?;
                self.ensure_end(p)?;
            }
            "private" | "protected" | "public" => {
                self.parse_type(p)?;
                self.parse_description(p)?;
            }
            "variation" => self.parse_variation(p)?,
            // default sequences
            _ => {
                self.parse_type(p)?;
                self.parse_name(p)?;
                self.parse_description(p)?;
                self.epilogue();
            }
        }

        // Seek global index to end of this tag.
        p.index = self.last;
        p.line_number = new_line_number;
        p.line_start = new_line_start;
        Ok(self.tag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn strip_line_stars_matches_java_regex() {
        let cases = [
            ("a\n * b\n *c", "a\nb\nc"),
            ("a\r\n * b", "a\r\nb"),
            ("a\n\n * b", "a\nb"),
            ("x\n*\n*y", "x\ny"),
            ("* a", "a"),
            ("a * b", "a * b"),
            ("a\u{2028}  ** b", "a\u{2028}b"),
            ("a\n \n  \n b\n * c", "a\n \n  \n b\nc"),
        ];
        for (input, expected) in cases {
            assert_eq!(
                String::from_utf16_lossy(&strip_line_stars(&units(input))),
                expected,
                "{input:?}"
            );
        }
    }

    #[test]
    fn java_double_syntax() {
        for ok in [
            "1", "1.", ".5", "-1e5", "1d", "2F", "0x1p3", "0x.8P-1", "Infinity", "+0",
        ] {
            assert!(is_java_double(&units(ok)), "{ok}");
        }
        for bad in [
            "", ".", "NaN", "1e", "inf", "0x1", "1dd", "1.2.3", "abc", "1 2",
        ] {
            assert!(!is_java_double(&units(bad)), "{bad}");
        }
    }

    #[test]
    fn java_double_formatting() {
        let cases = [
            (1.0, "1.0"),
            (100.0, "100.0"),
            (1.5, "1.5"),
            (0.001, "0.001"),
            (1e7, "1.0E7"),
            (1.25e-5, "1.25E-5"),
            (1e21, "1.0E21"),
            (f64::from_bits(1), "4.9E-324"),
            (2e23, "2.0E23"),
            (6.189_700_196_426_902e26, "6.189700196426902E26"),
        ];
        for (d, expected) in cases {
            assert_eq!(java_double_to_string(d), expected);
        }
    }
}
