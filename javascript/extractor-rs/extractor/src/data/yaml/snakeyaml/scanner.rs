// Derived from SnakeYAML 2.6, org/yaml/snakeyaml/scanner/{ScannerImpl,SimpleKey}.java,
// Copyright (c) 2008, SnakeYAML, licensed under the Apache License, Version 2.0; see NOTICE.

//! Port of `org.yaml.snakeyaml.scanner.ScannerImpl` (with `processComments` enabled).
//!
//! Every call that can read input (`peek`, `prefix`, `forward`) can fail with a reader error, so
//! conditions keep Java's evaluation order: it decides when an unprintable character is reported.

use std::collections::VecDeque;

use codeql_js_java::chars::is_digit;

use super::chars::{
    ALPHA, JavaStringBuilder, LINEBR, NULL_BL_LINEBR, NULL_BL_T_LINEBR, NULL_OR_LINEBR, URI_CHARS,
    java_decode_utf8, java_parse_int, number_format_message,
};
use super::error::{Mark, YamlError};
use super::events::{CommentType, ScalarStyle};
use super::reader::StreamReader;
use super::tokens::{DirectiveValue, Token, TokenId, TokenKind};

type Result<T> = std::result::Result<T, YamlError>;

/// `ScannerImpl.ESCAPE_REPLACEMENTS`.
fn escape_replacement(c: char) -> Option<char> {
    Some(match c {
        '0' => '\0',
        'a' => '\u{7}',
        'b' => '\u{8}',
        't' => '\t',
        'n' => '\n',
        'v' => '\u{B}',
        'f' => '\u{C}',
        'r' => '\r',
        'e' => '\u{1B}',
        ' ' => ' ',
        '"' => '"',
        '\\' => '\\',
        'N' => '\u{85}',
        '_' => '\u{A0}',
        'L' => '\u{2028}',
        'P' => '\u{2029}',
        _ => return None,
    })
}

/// `ScannerImpl.ESCAPE_CODES`.
fn escape_code_length(c: char) -> Option<usize> {
    match c {
        'x' => Some(2),
        'u' => Some(4),
        'U' => Some(8),
        _ => None,
    }
}

/// Port of `ScannerImpl#escapeChar`: the escape sequence for a character, if it has one.
fn escape_char(c: char) -> String {
    const ESCAPES: &str = "0abtnvfre \"\\N_LP";
    ESCAPES
        .chars()
        .find(|&e| escape_replacement(e) == Some(c))
        .map_or_else(|| c.to_string(), |e| format!("\\{e}"))
}

/// `String.valueOf(Character.toChars(c)) + "(" + c + ")"`, as used in error messages.
fn describe(c: char) -> String {
    format!("{c}({})", u32::from(c))
}

/// Port of `org.yaml.snakeyaml.scanner.SimpleKey`.
#[derive(Clone, Copy)]
struct SimpleKey {
    token_number: usize,
    required: bool,
    index: usize,
    line: usize,
    column: usize,
    mark: Mark,
}

/// Port of `ScannerImpl.Chomping`.
struct Chomping {
    value: Option<bool>,
    increment: isize,
}

pub(super) struct Scanner<'a> {
    reader: StreamReader<'a>,
    done: bool,
    /// Number of unclosed '{' and '['; can become negative on unbalanced closing brackets.
    flow_level: i32,
    tokens: VecDeque<Token>,
    last_token: Option<TokenId>,
    tokens_taken: usize,
    indent: isize,
    indents: Vec<isize>,
    allow_simple_key: bool,
    /// Possible simple keys per flow level, in insertion order (Java's `LinkedHashMap`).
    possible_simple_keys: Vec<(i32, SimpleKey)>,
}

impl<'a> Scanner<'a> {
    pub(super) fn new(reader: StreamReader<'a>) -> Self {
        let mut scanner = Scanner {
            reader,
            done: false,
            flow_level: 0,
            tokens: VecDeque::new(),
            last_token: None,
            tokens_taken: 0,
            indent: -1,
            indents: Vec::new(),
            allow_simple_key: true,
            possible_simple_keys: Vec::new(),
        };
        scanner.fetch_stream_start();
        scanner
    }

    /// Port of `ScannerImpl#checkToken(Token.ID...)`.
    pub(super) fn check_token(&mut self, choices: &[TokenId]) -> Result<bool> {
        while self.need_more_tokens()? {
            self.fetch_more_tokens()?;
        }
        Ok(self
            .tokens
            .front()
            .is_some_and(|t| choices.contains(&t.id())))
    }

    pub(super) fn peek_token(&mut self) -> Result<&Token> {
        while self.need_more_tokens()? {
            self.fetch_more_tokens()?;
        }
        self.tokens.front().ok_or_else(|| YamlError::empty_list(0))
    }

    pub(super) fn get_token(&mut self) -> Result<Token> {
        self.tokens_taken += 1;
        self.tokens
            .pop_front()
            .ok_or_else(|| YamlError::empty_list(0))
    }

    fn add_token(&mut self, token: Token) {
        self.last_token = Some(token.id());
        self.tokens.push_back(token);
    }

    fn insert_token(&mut self, index: usize, token: Token) -> Result<()> {
        if index > self.tokens.len() {
            return Err(YamlError::other(
                "java.lang.IndexOutOfBoundsException",
                format!("Index: {index}, Size: {}", self.tokens.len()),
            ));
        }
        if index == self.tokens.len() {
            self.last_token = Some(token.id());
        }
        self.tokens.insert(index, token);
        Ok(())
    }

    fn add_all_tokens(&mut self, tokens: Vec<Token>) {
        for token in tokens {
            self.add_token(token);
        }
    }

    fn need_more_tokens(&mut self) -> Result<bool> {
        if self.done {
            return Ok(false);
        }
        if self.tokens.is_empty() {
            return Ok(true);
        }
        self.stale_possible_simple_keys()?;
        Ok(self.next_possible_simple_key() == Some(self.tokens_taken))
    }

    fn fetch_more_tokens(&mut self) -> Result<()> {
        self.scan_to_next_token()?;
        self.stale_possible_simple_keys()?;
        self.unwind_indent(self.reader.column() as isize);
        let c = self.reader.peek(0)?;
        match c {
            '\0' => return self.fetch_stream_end(),
            '%' if self.check_directive() => return self.fetch_directive(),
            '-' => {
                if self.check_document_start()? {
                    return self.fetch_document_indicator(true);
                } else if self.check_block_entry()? {
                    return self.fetch_block_entry();
                }
            }
            '.' if self.check_document_end()? => return self.fetch_document_indicator(false),
            '[' => return self.fetch_flow_collection_start(false),
            '{' => return self.fetch_flow_collection_start(true),
            ']' => return self.fetch_flow_collection_end(false),
            '}' => return self.fetch_flow_collection_end(true),
            ',' => return self.fetch_flow_entry(),
            '?' if self.check_key()? => return self.fetch_key(),
            ':' if self.check_value()? => return self.fetch_value(),
            '*' => return self.fetch_anchor_or_alias(false),
            '&' => return self.fetch_anchor_or_alias(true),
            '!' => return self.fetch_tag(),
            '|' | '>' if self.flow_level == 0 => return self.fetch_block_scalar(c),
            '\'' | '"' => return self.fetch_flow_scalar(c),
            _ => {}
        }
        if self.check_plain()? {
            return self.fetch_plain();
        }
        let mut representation = escape_char(c);
        if c == '\t' {
            representation.push_str("(TAB)");
        }
        Err(YamlError::marked(
            format!(
                "found character '{representation}' that cannot start any token. (Do not use {representation} for indentation)"
            ),
            self.reader.mark(),
        ))
    }

    // Simple keys treatment.

    fn next_possible_simple_key(&self) -> Option<usize> {
        self.possible_simple_keys
            .first()
            .map(|(_, key)| key.token_number)
    }

    fn stale_possible_simple_keys(&mut self) -> Result<()> {
        let (line, index) = (self.reader.line(), self.reader.index());
        let mut i = 0;
        while i < self.possible_simple_keys.len() {
            let key = self.possible_simple_keys[i].1;
            if key.line != line || index.saturating_sub(key.index) > 1024 {
                if key.required {
                    return Err(YamlError::marked(
                        "could not find expected ':'",
                        self.reader.mark(),
                    ));
                }
                self.possible_simple_keys.remove(i);
            } else {
                i += 1;
            }
        }
        Ok(())
    }

    fn save_possible_simple_key(&mut self) -> Result<()> {
        let required = self.flow_level == 0 && self.indent == self.reader.column() as isize;
        if !self.allow_simple_key && required {
            return Err(YamlError::yaml_exception(
                "A simple key is required only if it is the first token in the current line",
            ));
        }
        if self.allow_simple_key {
            self.remove_possible_simple_key()?;
            let key = SimpleKey {
                token_number: self.tokens_taken + self.tokens.len(),
                required,
                index: self.reader.index(),
                line: self.reader.line(),
                column: self.reader.column(),
                mark: self.reader.mark(),
            };
            self.possible_simple_keys.push((self.flow_level, key));
        }
        Ok(())
    }

    fn take_possible_simple_key(&mut self) -> Option<SimpleKey> {
        let i = self
            .possible_simple_keys
            .iter()
            .position(|(level, _)| *level == self.flow_level)?;
        Some(self.possible_simple_keys.remove(i).1)
    }

    fn remove_possible_simple_key(&mut self) -> Result<()> {
        match self.take_possible_simple_key() {
            Some(key) if key.required => Err(YamlError::marked(
                "could not find expected ':'",
                self.reader.mark(),
            )),
            _ => Ok(()),
        }
    }

    // Indentation functions.

    fn unwind_indent(&mut self, column: isize) {
        if self.flow_level != 0 {
            return;
        }
        while self.indent > column {
            let mark = self.reader.mark();
            self.indent = self.indents.pop().unwrap_or(-1);
            self.add_token(Token::new(TokenKind::BlockEnd, mark, mark));
        }
    }

    fn add_indent(&mut self, column: usize) -> bool {
        let column = column as isize;
        if self.indent < column {
            self.indents.push(self.indent);
            self.indent = column;
            true
        } else {
            false
        }
    }

    // Fetchers.

    fn fetch_stream_start(&mut self) {
        let mark = self.reader.mark();
        self.add_token(Token::new(TokenKind::StreamStart, mark, mark));
    }

    fn fetch_stream_end(&mut self) -> Result<()> {
        self.unwind_indent(-1);
        self.remove_possible_simple_key()?;
        self.allow_simple_key = false;
        self.possible_simple_keys.clear();
        let mark = self.reader.mark();
        self.add_token(Token::new(TokenKind::StreamEnd, mark, mark));
        self.done = true;
        Ok(())
    }

    fn fetch_directive(&mut self) -> Result<()> {
        self.unwind_indent(-1);
        self.remove_possible_simple_key()?;
        self.allow_simple_key = false;
        let tokens = self.scan_directive()?;
        self.add_all_tokens(tokens);
        Ok(())
    }

    fn fetch_document_indicator(&mut self, is_document_start: bool) -> Result<()> {
        self.unwind_indent(-1);
        self.remove_possible_simple_key()?;
        self.allow_simple_key = false;
        let start_mark = self.reader.mark();
        self.reader.forward(3)?;
        let end_mark = self.reader.mark();
        let kind = if is_document_start {
            TokenKind::DocumentStart
        } else {
            TokenKind::DocumentEnd
        };
        self.add_token(Token::new(kind, start_mark, end_mark));
        Ok(())
    }

    fn fetch_flow_collection_start(&mut self, is_mapping_start: bool) -> Result<()> {
        self.save_possible_simple_key()?;
        self.flow_level += 1;
        self.allow_simple_key = true;
        let start_mark = self.reader.mark();
        self.reader.forward(1)?;
        let end_mark = self.reader.mark();
        let kind = if is_mapping_start {
            TokenKind::FlowMappingStart
        } else {
            TokenKind::FlowSequenceStart
        };
        self.add_token(Token::new(kind, start_mark, end_mark));
        Ok(())
    }

    fn fetch_flow_collection_end(&mut self, is_mapping_end: bool) -> Result<()> {
        self.remove_possible_simple_key()?;
        self.flow_level -= 1;
        self.allow_simple_key = false;
        let start_mark = self.reader.mark();
        self.reader.forward(1)?;
        let end_mark = self.reader.mark();
        let kind = if is_mapping_end {
            TokenKind::FlowMappingEnd
        } else {
            TokenKind::FlowSequenceEnd
        };
        self.add_token(Token::new(kind, start_mark, end_mark));
        Ok(())
    }

    fn fetch_flow_entry(&mut self) -> Result<()> {
        self.allow_simple_key = true;
        self.remove_possible_simple_key()?;
        self.add_indicator_token(TokenKind::FlowEntry)
    }

    /// Adds a token for the one-character indicator at the current position.
    fn add_indicator_token(&mut self, kind: TokenKind) -> Result<()> {
        let start_mark = self.reader.mark();
        self.reader.forward(1)?;
        let end_mark = self.reader.mark();
        self.add_token(Token::new(kind, start_mark, end_mark));
        Ok(())
    }

    fn fetch_block_entry(&mut self) -> Result<()> {
        if self.flow_level == 0 {
            if !self.allow_simple_key {
                return Err(YamlError::marked(
                    "sequence entries are not allowed here",
                    self.reader.mark(),
                ));
            }
            if self.add_indent(self.reader.column()) {
                let mark = self.reader.mark();
                self.add_token(Token::new(TokenKind::BlockSequenceStart, mark, mark));
            }
        }
        self.allow_simple_key = true;
        self.remove_possible_simple_key()?;
        self.add_indicator_token(TokenKind::BlockEntry)
    }

    fn fetch_key(&mut self) -> Result<()> {
        if self.flow_level == 0 {
            if !self.allow_simple_key {
                return Err(YamlError::marked(
                    "mapping keys are not allowed here",
                    self.reader.mark(),
                ));
            }
            if self.add_indent(self.reader.column()) {
                let mark = self.reader.mark();
                self.add_token(Token::new(TokenKind::BlockMappingStart, mark, mark));
            }
        }
        self.allow_simple_key = self.flow_level == 0;
        self.remove_possible_simple_key()?;
        self.add_indicator_token(TokenKind::Key)
    }

    fn fetch_value(&mut self) -> Result<()> {
        if let Some(key) = self.take_possible_simple_key() {
            // The parser never takes a token while it may still become a simple key.
            let index = key.token_number.saturating_sub(self.tokens_taken);
            self.insert_token(index, Token::new(TokenKind::Key, key.mark, key.mark))?;
            if self.flow_level == 0 && self.add_indent(key.column) {
                self.insert_token(
                    index,
                    Token::new(TokenKind::BlockMappingStart, key.mark, key.mark),
                )?;
            }
            self.allow_simple_key = false;
        } else {
            if self.flow_level == 0 && !self.allow_simple_key {
                return Err(YamlError::marked(
                    "mapping values are not allowed here",
                    self.reader.mark(),
                ));
            }
            if self.flow_level == 0 && self.add_indent(self.reader.column()) {
                let mark = self.reader.mark();
                self.add_token(Token::new(TokenKind::BlockMappingStart, mark, mark));
            }
            self.allow_simple_key = self.flow_level == 0;
            self.remove_possible_simple_key()?;
        }
        self.add_indicator_token(TokenKind::Value)
    }

    /// Port of `fetchAlias` and `fetchAnchor`.
    fn fetch_anchor_or_alias(&mut self, is_anchor: bool) -> Result<()> {
        self.save_possible_simple_key()?;
        self.allow_simple_key = false;
        let token = self.scan_anchor(is_anchor)?;
        self.add_token(token);
        Ok(())
    }

    fn fetch_tag(&mut self) -> Result<()> {
        self.save_possible_simple_key()?;
        self.allow_simple_key = false;
        let token = self.scan_tag()?;
        self.add_token(token);
        Ok(())
    }

    fn fetch_block_scalar(&mut self, style: char) -> Result<()> {
        self.allow_simple_key = true;
        self.remove_possible_simple_key()?;
        let tokens = self.scan_block_scalar(style)?;
        self.add_all_tokens(tokens);
        Ok(())
    }

    fn fetch_flow_scalar(&mut self, style: char) -> Result<()> {
        self.save_possible_simple_key()?;
        self.allow_simple_key = false;
        let token = self.scan_flow_scalar(style)?;
        self.add_token(token);
        Ok(())
    }

    fn fetch_plain(&mut self) -> Result<()> {
        self.save_possible_simple_key()?;
        self.allow_simple_key = false;
        let token = self.scan_plain()?;
        self.add_token(token);
        Ok(())
    }

    // Checkers.

    fn check_directive(&self) -> bool {
        self.reader.column() == 0
    }

    fn check_document_indicator(&mut self, indicator: &str) -> Result<bool> {
        Ok(self.reader.column() == 0
            && prefix_is(self.reader.prefix(3)?, indicator)
            && NULL_BL_T_LINEBR.has(self.reader.peek(3)?))
    }

    fn check_document_start(&mut self) -> Result<bool> {
        self.check_document_indicator("---")
    }

    fn check_document_end(&mut self) -> Result<bool> {
        self.check_document_indicator("...")
    }

    fn check_block_entry(&mut self) -> Result<bool> {
        Ok(NULL_BL_T_LINEBR.has(self.reader.peek(1)?))
    }

    /// Port of `checkKey` and `checkValue`.
    fn check_key(&mut self) -> Result<bool> {
        Ok(self.flow_level != 0 || NULL_BL_T_LINEBR.has(self.reader.peek(1)?))
    }

    fn check_value(&mut self) -> Result<bool> {
        self.check_key()
    }

    fn check_plain(&mut self) -> Result<bool> {
        let c = self.reader.peek(0)?;
        Ok(NULL_BL_T_LINEBR.has_no_or(c, "-?:,[]{}#&*!|>'\"%@`")
            || (NULL_BL_T_LINEBR.has_no(self.reader.peek(1)?)
                && (c == '-' || (self.flow_level == 0 && "?:".contains(c)))))
    }

    // Scanners.

    fn scan_to_next_token(&mut self) -> Result<()> {
        if self.reader.index() == 0 && self.reader.peek(0)? == '\u{FEFF}' {
            self.reader.forward(1)?;
        }
        let mut inline_start_column: isize = -1;
        loop {
            let start_mark = self.reader.mark();
            let column_before_comment = self.reader.column();
            let mut comment_seen = false;
            let mut ff = 0;
            while self.reader.peek(ff)? == ' ' {
                ff += 1;
            }
            while self.reader.peek(ff)? == '\t' && self.flow_level > 0 {
                ff += 1;
            }
            if ff > 0 {
                self.reader.forward(ff)?;
            }
            if self.reader.peek(0)? == '#' {
                comment_seen = true;
                let column = self.reader.column() as isize;
                let comment_type =
                    if column_before_comment != 0 && self.last_token != Some(TokenId::BlockEntry) {
                        inline_start_column = column;
                        CommentType::InLine
                    } else if inline_start_column == column {
                        CommentType::InLine
                    } else {
                        inline_start_column = -1;
                        CommentType::Block
                    };
                let token = self.scan_comment(comment_type)?;
                self.add_token(token);
            }
            let Some(line_break) = self.scan_line_break()? else {
                return Ok(());
            };
            if !comment_seen && column_before_comment == 0 {
                let end_mark = self.reader.mark();
                let kind = TokenKind::Comment {
                    comment_type: CommentType::BlankLine,
                    value: line_break.to_string(),
                };
                self.add_token(Token::new(kind, start_mark, end_mark));
            }
            if self.flow_level == 0 {
                self.allow_simple_key = true;
            }
        }
    }

    fn scan_comment(&mut self, comment_type: CommentType) -> Result<Token> {
        let start_mark = self.reader.mark();
        self.reader.forward(1)?;
        let mut length = 0;
        while NULL_OR_LINEBR.has_no(self.reader.peek(length)?) {
            length += 1;
        }
        let value = self.reader.prefix_forward(length)?;
        let end_mark = self.reader.mark();
        Ok(Token::new(
            TokenKind::Comment {
                comment_type,
                value,
            },
            start_mark,
            end_mark,
        ))
    }

    fn scan_directive(&mut self) -> Result<Vec<Token>> {
        let start_mark = self.reader.mark();
        self.reader.forward(1)?;
        let name = self.scan_directive_name()?;
        let value;
        let end_mark;
        if name == "YAML" {
            value = self.scan_yaml_directive_value()?;
            end_mark = self.reader.mark();
        } else if name == "TAG" {
            value = self.scan_tag_directive_value()?;
            end_mark = self.reader.mark();
        } else {
            value = DirectiveValue::None;
            end_mark = self.reader.mark();
            let mut ff = 0;
            while NULL_OR_LINEBR.has_no(self.reader.peek(ff)?) {
                ff += 1;
            }
            if ff > 0 {
                self.reader.forward(ff)?;
            }
        }
        let comment = self.scan_directive_ignored_line()?;
        let token = Token::new(TokenKind::Directive(value), start_mark, end_mark);
        Ok(std::iter::once(token).chain(comment).collect())
    }

    fn scan_directive_name(&mut self) -> Result<String> {
        let mut length = 0;
        let mut c = self.reader.peek(length)?;
        while ALPHA.has(c) {
            length += 1;
            c = self.reader.peek(length)?;
        }
        if length == 0 {
            return Err(self.error_found("expected alphabetic or numeric character", c));
        }
        let value = self.reader.prefix_forward(length)?;
        let c = self.reader.peek(0)?;
        if NULL_BL_LINEBR.has_no(c) {
            return Err(self.error_found("expected alphabetic or numeric character", c));
        }
        Ok(value)
    }

    /// An error "`expected`, but found `c`(`code`)" at the current position.
    fn error_found(&self, expected: &str, c: char) -> YamlError {
        YamlError::marked(
            format!("{expected}, but found {}", describe(c)),
            self.reader.mark(),
        )
    }

    fn skip_spaces(&mut self) -> Result<()> {
        while self.reader.peek(0)? == ' ' {
            self.reader.forward(1)?;
        }
        Ok(())
    }

    fn scan_yaml_directive_value(&mut self) -> Result<DirectiveValue> {
        self.skip_spaces()?;
        let major = self.scan_yaml_directive_number()?;
        let c = self.reader.peek(0)?;
        if c != '.' {
            return Err(self.error_found("expected a digit or '.'", c));
        }
        self.reader.forward(1)?;
        self.scan_yaml_directive_number()?;
        let c = self.reader.peek(0)?;
        if NULL_BL_LINEBR.has_no(c) {
            return Err(self.error_found("expected a digit or ' '", c));
        }
        Ok(DirectiveValue::Yaml { major })
    }

    fn scan_yaml_directive_number(&mut self) -> Result<i32> {
        let c = self.reader.peek(0)?;
        if !is_digit(c.into()) {
            return Err(self.error_found("expected a digit", c));
        }
        let mut length = 0;
        while is_digit(self.reader.peek(length)?.into()) {
            length += 1;
        }
        let number = self.reader.prefix_forward(length)?;
        if length > 3 {
            return Err(YamlError::marked(
                format!("found a number which cannot represent a valid version: {number}"),
                self.reader.mark(),
            ));
        }
        java_parse_int(&number, 10).ok_or_else(|| {
            YamlError::other(
                "java.lang.NumberFormatException",
                number_format_message(&number, 10),
            )
        })
    }

    fn scan_tag_directive_value(&mut self) -> Result<DirectiveValue> {
        self.skip_spaces()?;
        let handle = self.scan_tag_handle()?;
        let c = self.reader.peek(0)?;
        if c != ' ' {
            return Err(self.error_found("expected ' '", c));
        }
        self.skip_spaces()?;
        let prefix = self.scan_tag_uri()?;
        let c = self.reader.peek(0)?;
        if NULL_BL_LINEBR.has_no(c) {
            return Err(self.error_found("expected ' '", c));
        }
        Ok(DirectiveValue::Tag { handle, prefix })
    }

    /// Port of `scanDirectiveIgnoredLine` and `scanBlockScalarIgnoredLine`.
    fn scan_ignored_line(&mut self) -> Result<Option<Token>> {
        self.skip_spaces()?;
        let comment = if self.reader.peek(0)? == '#' {
            Some(self.scan_comment(CommentType::InLine)?)
        } else {
            None
        };
        let c = self.reader.peek(0)?;
        if self.scan_line_break()?.is_none() && c != '\0' {
            return Err(self.error_found("expected a comment or a line break", c));
        }
        Ok(comment)
    }

    fn scan_directive_ignored_line(&mut self) -> Result<Option<Token>> {
        self.scan_ignored_line()
    }

    fn scan_anchor(&mut self, is_anchor: bool) -> Result<Token> {
        let start_mark = self.reader.mark();
        self.reader.forward(1)?;
        let mut length = 0;
        let mut c = self.reader.peek(length)?;
        while NULL_BL_T_LINEBR.has_no_or(c, ":,[]{}/.*&") {
            length += 1;
            c = self.reader.peek(length)?;
        }
        if length == 0 {
            return Err(self.error_unexpected_character(c));
        }
        let value = self.reader.prefix_forward(length)?;
        let c = self.reader.peek(0)?;
        if NULL_BL_T_LINEBR.has_no_or(c, "?:,]}%@`") {
            return Err(self.error_unexpected_character(c));
        }
        let end_mark = self.reader.mark();
        let kind = if is_anchor {
            TokenKind::Anchor(value)
        } else {
            TokenKind::Alias(value)
        };
        Ok(Token::new(kind, start_mark, end_mark))
    }

    fn error_unexpected_character(&self, c: char) -> YamlError {
        YamlError::marked(
            format!("unexpected character found {}", describe(c)),
            self.reader.mark(),
        )
    }

    fn scan_tag(&mut self) -> Result<Token> {
        let start_mark = self.reader.mark();
        let mut c = self.reader.peek(1)?;
        let handle;
        let suffix;
        if c == '<' {
            handle = None;
            self.reader.forward(2)?;
            suffix = self.scan_tag_uri()?;
            let c = self.reader.peek(0)?;
            if c != '>' {
                return Err(YamlError::marked(
                    format!("expected '>', but found '{c}' ({})", u32::from(c)),
                    self.reader.mark(),
                ));
            }
            self.reader.forward(1)?;
        } else if NULL_BL_T_LINEBR.has(c) {
            handle = None;
            suffix = "!".to_owned();
            self.reader.forward(1)?;
        } else {
            let mut length = 1;
            let mut use_handle = false;
            while NULL_BL_LINEBR.has_no(c) {
                if c == '!' {
                    use_handle = true;
                    break;
                }
                length += 1;
                c = self.reader.peek(length)?;
            }
            if use_handle {
                handle = Some(self.scan_tag_handle()?);
            } else {
                handle = Some("!".to_owned());
                self.reader.forward(1)?;
            }
            suffix = self.scan_tag_uri()?;
        }
        let c = self.reader.peek(0)?;
        if NULL_BL_LINEBR.has_no(c) {
            return Err(YamlError::marked(
                format!("expected ' ', but found '{c}' ({})", u32::from(c)),
                self.reader.mark(),
            ));
        }
        let end_mark = self.reader.mark();
        Ok(Token::new(
            TokenKind::Tag { handle, suffix },
            start_mark,
            end_mark,
        ))
    }

    fn scan_block_scalar(&mut self, style: char) -> Result<Vec<Token>> {
        let folded = style == '>';
        let mut chunks = String::new();
        let start_mark = self.reader.mark();
        self.reader.forward(1)?;
        let chomping = self.scan_block_scalar_indicators()?;
        let comment = self.scan_block_scalar_ignored_line()?;

        let min_indent = (self.indent + 1).max(1);
        let mut breaks;
        let indent;
        let mut end_mark;
        if chomping.increment == -1 {
            let max_indent;
            (breaks, max_indent, end_mark) = self.scan_block_scalar_indentation()?;
            indent = min_indent.max(max_indent);
        } else {
            indent = min_indent + chomping.increment - 1;
            (breaks, end_mark) = self.scan_block_scalar_breaks(indent)?;
        }

        let mut line_break = None;
        while self.reader.column() as isize == indent && self.reader.peek(0)? != '\0' {
            chunks.push_str(&breaks);
            let leading_non_space = !" \t".contains(self.reader.peek(0)?);
            let mut length = 0;
            while NULL_OR_LINEBR.has_no(self.reader.peek(length)?) {
                length += 1;
            }
            chunks.push_str(&self.reader.prefix_forward(length)?);
            line_break = self.scan_line_break()?;
            (breaks, end_mark) = self.scan_block_scalar_breaks(indent)?;
            if self.reader.column() as isize == indent && self.reader.peek(0)? != '\0' {
                if folded
                    && line_break == Some('\n')
                    && leading_non_space
                    && !" \t".contains(self.reader.peek(0)?)
                {
                    if breaks.is_empty() {
                        chunks.push(' ');
                    }
                } else {
                    chunks.extend(line_break);
                }
            } else {
                break;
            }
        }
        if chomping.value != Some(false) {
            chunks.extend(line_break);
        }
        if chomping.value == Some(true) {
            chunks.push_str(&breaks);
        }
        let scalar = Token::new(
            TokenKind::Scalar {
                value: chunks,
                plain: false,
                style: ScalarStyle::from_indicator(style),
            },
            start_mark,
            end_mark,
        );
        Ok(comment.into_iter().chain(std::iter::once(scalar)).collect())
    }

    fn scan_block_scalar_indicators(&mut self) -> Result<Chomping> {
        let mut value = None;
        let mut increment = -1;
        let c = self.reader.peek(0)?;
        if c == '-' || c == '+' {
            value = Some(c == '+');
            self.reader.forward(1)?;
            let c = self.reader.peek(0)?;
            if is_digit(c.into()) {
                increment = self.indentation_indicator(c)?;
                self.reader.forward(1)?;
            }
        } else if is_digit(c.into()) {
            increment = self.indentation_indicator(c)?;
            self.reader.forward(1)?;
            let c = self.reader.peek(0)?;
            if c == '-' || c == '+' {
                value = Some(c == '+');
                self.reader.forward(1)?;
            }
        }
        let c = self.reader.peek(0)?;
        if NULL_BL_LINEBR.has_no(c) {
            return Err(self.error_found("expected chomping or indentation indicators", c));
        }
        Ok(Chomping { value, increment })
    }

    /// The value of the digit `c` as a block scalar indentation indicator.
    fn indentation_indicator(&self, c: char) -> Result<isize> {
        let digit = c.to_string();
        match java_parse_int(&digit, 10) {
            Some(0) => Err(YamlError::marked(
                "expected indentation indicator in the range 1-9, but found 0",
                self.reader.mark(),
            )),
            Some(increment) => Ok(increment as isize),
            // `Integer.parseInt` rejects digits outside the BMP.
            None => Err(YamlError::other(
                "java.lang.NumberFormatException",
                number_format_message(&digit, 10),
            )),
        }
    }

    fn scan_block_scalar_ignored_line(&mut self) -> Result<Option<Token>> {
        self.scan_ignored_line()
    }

    fn scan_block_scalar_indentation(&mut self) -> Result<(String, isize, Mark)> {
        let mut chunks = String::new();
        let mut max_indent = 0;
        let mut end_mark = self.reader.mark();
        while LINEBR.has_or(self.reader.peek(0)?, " \r") {
            if self.reader.peek(0)? != ' ' {
                chunks.extend(self.scan_line_break()?);
                end_mark = self.reader.mark();
            } else {
                self.reader.forward(1)?;
                let column = self.reader.column() as isize;
                if column > max_indent {
                    max_indent = column;
                }
            }
        }
        Ok((chunks, max_indent, end_mark))
    }

    fn scan_block_scalar_breaks(&mut self, indent: isize) -> Result<(String, Mark)> {
        let mut chunks = String::new();
        let mut end_mark = self.reader.mark();
        self.skip_indentation(indent)?;
        while let Some(line_break) = self.scan_line_break()? {
            chunks.push(line_break);
            end_mark = self.reader.mark();
            self.skip_indentation(indent)?;
        }
        Ok((chunks, end_mark))
    }

    /// Skips spaces up to column `indent`.
    fn skip_indentation(&mut self, indent: isize) -> Result<()> {
        let mut column = self.reader.column() as isize;
        while column < indent && self.reader.peek(0)? == ' ' {
            self.reader.forward(1)?;
            column += 1;
        }
        Ok(())
    }

    fn scan_flow_scalar(&mut self, style: char) -> Result<Token> {
        let double_quoted = style == '"';
        let mut chunks = JavaStringBuilder::default();
        let start_mark = self.reader.mark();
        let quote = self.reader.peek(0)?;
        self.reader.forward(1)?;
        self.scan_flow_scalar_non_spaces(double_quoted, &mut chunks)?;
        while self.reader.peek(0)? != quote {
            self.scan_flow_scalar_spaces(&mut chunks)?;
            self.scan_flow_scalar_non_spaces(double_quoted, &mut chunks)?;
        }
        self.reader.forward(1)?;
        let end_mark = self.reader.mark();
        Ok(Token::new(
            TokenKind::Scalar {
                value: chunks.finish(),
                plain: false,
                style: ScalarStyle::from_indicator(style),
            },
            start_mark,
            end_mark,
        ))
    }

    fn scan_flow_scalar_non_spaces(
        &mut self,
        double_quoted: bool,
        chunks: &mut JavaStringBuilder,
    ) -> Result<()> {
        loop {
            let mut length = 0;
            while NULL_BL_T_LINEBR.has_no_or(self.reader.peek(length)?, "'\"\\") {
                length += 1;
            }
            if length != 0 {
                chunks.push_str(&self.reader.prefix_forward(length)?);
            }
            let c = self.reader.peek(0)?;
            if !double_quoted && c == '\'' && self.reader.peek(1)? == '\'' {
                chunks.push('\'');
                self.reader.forward(2)?;
            } else if (double_quoted && c == '\'') || (!double_quoted && "\"\\".contains(c)) {
                chunks.push(c);
                self.reader.forward(1)?;
            } else if double_quoted && c == '\\' {
                self.reader.forward(1)?;
                let c = self.reader.peek(0)?;
                if let Some(replacement) = escape_replacement(c) {
                    chunks.push(replacement);
                    self.reader.forward(1)?;
                } else if let Some(length) = escape_code_length(c) {
                    self.reader.forward(1)?;
                    let hex = self.reader.prefix_string(length)?;
                    if !hex.chars().all(|h| h.is_ascii_hexdigit()) {
                        return Err(YamlError::marked(
                            format!(
                                "expected escape sequence of {length} hexadecimal numbers, but found: {hex}"
                            ),
                            self.reader.mark(),
                        ));
                    }
                    let decimal = java_parse_int(&hex, 16).ok_or_else(|| {
                        YamlError::other(
                            "java.lang.NumberFormatException",
                            number_format_message(&hex, 16),
                        )
                    })?;
                    if !(0..=0x10_FFFF).contains(&decimal) {
                        return Err(YamlError::marked(
                            format!("found unknown escape character {hex}"),
                            self.reader.mark(),
                        ));
                    }
                    chunks.push_code_point(decimal as u32);
                    self.reader.forward(length)?;
                } else if self.scan_line_break()?.is_some() {
                    let breaks = self.scan_flow_scalar_breaks()?;
                    chunks.push_str(&breaks);
                } else {
                    return Err(YamlError::marked(
                        format!("found unknown escape character {}", describe(c)),
                        self.reader.mark(),
                    ));
                }
            } else {
                return Ok(());
            }
        }
    }

    fn scan_flow_scalar_spaces(&mut self, chunks: &mut JavaStringBuilder) -> Result<()> {
        let mut length = 0;
        while " \t".contains(self.reader.peek(length)?) {
            length += 1;
        }
        let whitespaces = self.reader.prefix_forward(length)?;
        if self.reader.peek(0)? == '\0' {
            return Err(YamlError::marked(
                "found unexpected end of stream",
                self.reader.mark(),
            ));
        }
        if let Some(line_break) = self.scan_line_break()? {
            let breaks = self.scan_flow_scalar_breaks()?;
            if line_break != '\n' {
                chunks.push(line_break);
            } else if breaks.is_empty() {
                chunks.push(' ');
            }
            chunks.push_str(&breaks);
        } else {
            chunks.push_str(&whitespaces);
        }
        Ok(())
    }

    fn scan_flow_scalar_breaks(&mut self) -> Result<String> {
        let mut chunks = String::new();
        loop {
            let prefix = self.reader.prefix(3)?;
            if (prefix_is(prefix, "---") || prefix_is(prefix, "..."))
                && NULL_BL_T_LINEBR.has(self.reader.peek(3)?)
            {
                return Err(YamlError::marked(
                    "found unexpected document separator",
                    self.reader.mark(),
                ));
            }
            while " \t".contains(self.reader.peek(0)?) {
                self.reader.forward(1)?;
            }
            match self.scan_line_break()? {
                Some(line_break) => chunks.push(line_break),
                None => return Ok(chunks),
            }
        }
    }

    fn scan_plain(&mut self) -> Result<Token> {
        let mut chunks = String::new();
        let start_mark = self.reader.mark();
        let mut end_mark = start_mark;
        let indent = self.indent + 1;
        let mut spaces = String::new();
        let flow_indicators = if self.flow_level != 0 { ",[]{}" } else { "" };
        loop {
            let mut length = 0;
            if self.reader.peek(0)? == '#' {
                break;
            }
            loop {
                let c = self.reader.peek(length)?;
                if NULL_BL_T_LINEBR.has(c)
                    || (c == ':'
                        && NULL_BL_T_LINEBR.has_or(self.reader.peek(length + 1)?, flow_indicators))
                    || (self.flow_level != 0 && ",?[]{}".contains(c))
                {
                    break;
                }
                length += 1;
            }
            if length == 0 {
                break;
            }
            self.allow_simple_key = false;
            chunks.push_str(&spaces);
            chunks.push_str(&self.reader.prefix_forward(length)?);
            end_mark = self.reader.mark();
            spaces = self.scan_plain_spaces()?;
            if spaces.is_empty()
                || self.reader.peek(0)? == '#'
                || (self.flow_level == 0 && (self.reader.column() as isize) < indent)
            {
                break;
            }
        }
        Ok(Token::new(
            TokenKind::Scalar {
                value: chunks,
                plain: true,
                style: ScalarStyle::Plain,
            },
            start_mark,
            end_mark,
        ))
    }

    fn at_end_of_plain(&mut self) -> Result<bool> {
        let mut ws_length = 0;
        let mut ws_column = self.reader.column() as isize;
        loop {
            let c = self.reader.peek(ws_length)?;
            if c == '\0' || !NULL_BL_T_LINEBR.has(c) {
                break;
            }
            ws_length += 1;
            // SnakeYAML looks two characters past a '\r' here.
            if !LINEBR.has(c)
                && (c != '\r' || self.reader.peek(ws_length + 1)? != '\n')
                && c != '\u{FEFF}'
            {
                ws_column += 1;
            } else {
                ws_column = 0;
            }
        }
        if self.reader.peek(ws_length)? == '#'
            || self.reader.peek(ws_length + 1)? == '\0'
            || (self.flow_level == 0 && ws_column < self.indent)
        {
            return Ok(true);
        }
        if self.flow_level == 0 {
            let mut extra = 1;
            loop {
                let c = self.reader.peek(ws_length + extra)?;
                if c == '\0' || NULL_BL_T_LINEBR.has(c) {
                    break;
                }
                if c == ':' && NULL_BL_T_LINEBR.has(self.reader.peek(ws_length + extra + 1)?) {
                    return Ok(true);
                }
                extra += 1;
            }
        }
        Ok(false)
    }

    /// Whether the input continues with a document start, or a document end followed by a
    /// separator (`"---".equals(prefix) || "...".equals(prefix) && ...` in Java).
    fn at_document_separator(&mut self) -> Result<bool> {
        let prefix = self.reader.prefix(3)?;
        Ok(prefix_is(prefix, "---")
            || (prefix_is(prefix, "...") && NULL_BL_T_LINEBR.has(self.reader.peek(3)?)))
    }

    fn scan_plain_spaces(&mut self) -> Result<String> {
        let mut length = 0;
        while self.reader.peek(length)? == ' ' || self.reader.peek(length)? == '\t' {
            length += 1;
        }
        let whitespaces = self.reader.prefix_forward(length)?;
        let Some(line_break) = self.scan_line_break()? else {
            return Ok(whitespaces);
        };
        self.allow_simple_key = true;
        if self.at_document_separator()? || self.at_end_of_plain()? {
            return Ok(String::new());
        }
        let mut breaks = String::new();
        loop {
            if self.reader.peek(0)? == ' ' {
                self.reader.forward(1)?;
            } else if let Some(line_break) = self.scan_line_break()? {
                breaks.push(line_break);
                if self.at_document_separator()? {
                    return Ok(String::new());
                }
            } else {
                break;
            }
        }
        if line_break != '\n' {
            breaks.insert(0, line_break);
            Ok(breaks)
        } else if breaks.is_empty() {
            Ok(" ".to_owned())
        } else {
            Ok(breaks)
        }
    }

    fn scan_tag_handle(&mut self) -> Result<String> {
        let c = self.reader.peek(0)?;
        if c != '!' {
            return Err(self.error_found("expected '!'", c));
        }
        let mut length = 1;
        let mut c = self.reader.peek(length)?;
        if c != ' ' {
            while ALPHA.has(c) {
                length += 1;
                c = self.reader.peek(length)?;
            }
            if c != '!' {
                self.reader.forward(length)?;
                return Err(self.error_found("expected '!'", c));
            }
            length += 1;
        }
        self.reader.prefix_forward(length)
    }

    fn scan_tag_uri(&mut self) -> Result<String> {
        let mut chunks = String::new();
        let mut length = 0;
        let mut c = self.reader.peek(length)?;
        while URI_CHARS.has(c) {
            if c == '%' {
                chunks.push_str(&self.reader.prefix_forward(length)?);
                length = 0;
                chunks.push_str(&self.scan_uri_escapes()?);
            } else {
                length += 1;
            }
            c = self.reader.peek(length)?;
        }
        if length != 0 {
            chunks.push_str(&self.reader.prefix_forward(length)?);
        }
        if chunks.is_empty() {
            return Err(self.error_found("expected URI", c));
        }
        Ok(chunks)
    }

    fn scan_uri_escapes(&mut self) -> Result<String> {
        // Java sizes its byte buffer by looking ahead; the lookahead can load input.
        let mut length = 1;
        while self.reader.peek(length * 3)? == '%' {
            length += 1;
        }
        let beginning_mark = self.reader.mark();
        let mut bytes = Vec::new();
        while self.reader.peek(0)? == '%' {
            self.reader.forward(1)?;
            let hex = self.reader.prefix_string(2)?;
            let Some(code) = java_parse_int(&hex, 16) else {
                let c1 = self.reader.peek(0)?;
                let c2 = self.reader.peek(1)?;
                return Err(YamlError::marked(
                    format!(
                        "expected URI escape sequence of 2 hexadecimal numbers, but found {} and {}",
                        describe(c1),
                        describe(c2)
                    ),
                    self.reader.mark(),
                ));
            };
            bytes.push(code as u8);
            self.reader.forward(2)?;
        }
        java_decode_utf8(&bytes).map_err(|length| {
            YamlError::marked(
                format!("expected URI in UTF-8: Input length = {length}"),
                beginning_mark,
            )
        })
    }

    /// Scans a line break, returning `'\n'` for `"\r\n"`, `'\r'`, `'\n'` and U+0085, U+2028 or
    /// U+2029 for themselves, and `None` if there is no line break.
    fn scan_line_break(&mut self) -> Result<Option<char>> {
        let c = self.reader.peek(0)?;
        match c {
            '\r' | '\n' | '\u{85}' => {
                if c == '\r' && self.reader.peek(1)? == '\n' {
                    self.reader.forward(2)?;
                } else {
                    self.reader.forward(1)?;
                }
                Ok(Some('\n'))
            }
            '\u{2028}' | '\u{2029}' => {
                self.reader.forward(1)?;
                Ok(Some(c))
            }
            _ => Ok(None),
        }
    }
}

fn prefix_is(prefix: &[char], s: &str) -> bool {
    prefix.iter().copied().eq(s.chars())
}
