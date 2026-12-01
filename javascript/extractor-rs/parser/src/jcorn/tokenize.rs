//! The tokenizer.
//!
//! Port of the `tokenize.js` part of `com.semmle.jcorn.Parser`.

use std::rc::Rc;

use codeql_js_ast::{Comment, JavaString, SourceLocation, Token, TokenKind};

use super::context::TokContext;
use super::identifiers::{is_identifier_char, is_identifier_start};
use super::input::{self, is_new_line, push_code_point};
use super::token_type::TokenType;
use super::{Error, PResult, Parser, TokVal};

impl Parser {
    /// Moves to the next token, recording the current one.
    ///
    /// Port of com.semmle.jcorn.Parser#next.
    pub(crate) fn next(&mut self) -> PResult<()> {
        let token = self.make_token();
        self.tokens.push(token);
        self.last_tok_end = self.end;
        self.last_tok_start = self.start;
        self.last_tok_end_loc = Some(self.end_loc);
        self.last_tok_start_loc = Some(self.start_loc);
        self.next_token()
    }

    /// Reads a single token, updating the parser's token-related fields.
    ///
    /// Port of com.semmle.jcorn.Parser#nextToken.
    pub(crate) fn next_token(&mut self) -> PResult<()> {
        let cur_context = self.cur_context();
        if !cur_context.is_some_and(TokContext::preserve_space) {
            self.skip_space()?;
        }
        self.start = self.pos;
        self.start_loc = self.cur_position();
        if self.pos >= self.input.len() {
            self.finish_token(TokenType::Eof);
            return Ok(());
        }
        if cur_context == Some(TokContext::QTmpl) {
            self.try_read_template_token()
        } else {
            let code = self.full_char_code_at_pos();
            self.read_token(code)
        }
    }

    /// Port of com.semmle.jcorn.Parser#readToken.
    pub(crate) fn base_read_token(&mut self, code: i32) -> PResult<()> {
        // Identifier or keyword. '\uXXXX' sequences are allowed in identifiers, so '\' also
        // dispatches to that.
        if is_identifier_start(code, self.options.ecma_version >= 6) || code == 92 {
            return self.read_word();
        }
        self.get_token_from_code(code)
    }

    /// Port of com.semmle.jcorn.Parser#fullCharCodeAtPos.
    pub(crate) fn full_char_code_at_pos(&self) -> i32 {
        let code = self.input.char_at(self.pos);
        if code <= 0xd7ff || code >= 0xe000 {
            return code;
        }
        let next = self.input.char_at(self.pos + 1);
        (code << 10) + next - 0x035f_dc00
    }

    /// Port of com.semmle.jcorn.Parser#skipBlockComment.
    fn skip_block_comment(&mut self) -> PResult<()> {
        let start_loc = self.cur_position();
        let start = self.pos;
        self.pos += 2;
        let Some(end) = self.input.index_of("*/", self.pos) else {
            return self.raise(self.pos - 2, "Unterminated comment");
        };
        self.pos = end + 2;
        let mut i = start;
        while i < self.pos {
            match self.input.unit(i) {
                0x0D => {
                    i += if self.input.char_at(i + 1) == 0x0A {
                        2
                    } else {
                        1
                    };
                }
                0x0A | 0x2028 | 0x2029 => i += 1,
                _ => {
                    i += 1;
                    continue;
                }
            }
            self.cur_line += 1;
            self.line_start = i;
        }
        let end_loc = self.cur_position();
        self.on_comment(start + 2, end, start, self.pos, start_loc, end_loc);
        Ok(())
    }

    /// Port of com.semmle.jcorn.Parser#skipLineComment.
    pub(crate) fn skip_line_comment(&mut self, start_skip: usize) {
        let start = self.pos;
        let start_loc = self.cur_position();
        self.pos += start_skip;
        let mut ch = self.input.char_at(self.pos);
        while self.pos < self.input.len() && ch != 10 && ch != 13 && ch != 8232 && ch != 8233 {
            self.pos += 1;
            ch = self.input.char_at(self.pos);
        }
        let end_loc = self.cur_position();
        self.on_comment(
            start + start_skip,
            self.pos,
            start,
            self.pos,
            start_loc,
            end_loc,
        );
    }

    /// Port of com.semmle.jcorn.Options#onComment(List).
    fn on_comment(
        &mut self,
        text_start: usize,
        text_end: usize,
        start: usize,
        end: usize,
        start_loc: codeql_js_ast::Position,
        end_loc: codeql_js_ast::Position,
    ) {
        let src = self.input.text(start, end);
        let text = self.input.text(text_start, text_end);
        let comment = Comment::new(
            &self.ast,
            SourceLocation::new(src, start_loc, end_loc),
            text,
        );
        self.comments.push(comment);
    }

    /// Skips whitespace and comments.
    ///
    /// Port of com.semmle.jcorn.Parser#skipSpace.
    pub(crate) fn skip_space(&mut self) -> PResult<()> {
        while self.pos < self.input.len() {
            let ch = self.input.unit(self.pos);
            match ch {
                32 | 160 => self.pos += 1,
                13 | 10 | 8232 | 8233 => {
                    if ch == 13 && self.input.char_at(self.pos + 1) == 10 {
                        self.pos += 1;
                    }
                    self.pos += 1;
                    self.cur_line += 1;
                    self.line_start = self.pos;
                }
                47 => match self.input.char_at(self.pos + 1) {
                    42 => self.skip_block_comment()?,
                    47 => self.skip_line_comment(2),
                    _ => break,
                },
                _ => {
                    if ch > 8 && ch < 14 || ch >= 5760 && input::is_non_ascii_whitespace(ch) {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    /// Port of com.semmle.jcorn.Parser#finishToken(TokenType, Object).
    pub(crate) fn finish_token_val(&mut self, ty: TokenType, val: TokVal) {
        self.end = self.pos;
        self.end_loc = self.cur_position();
        let prev_type = self.ty;
        self.ty = ty;
        self.value = val;
        self.update_context(prev_type);
    }

    /// Port of com.semmle.jcorn.Parser#finishToken(TokenType).
    pub(crate) fn finish_token(&mut self, ty: TokenType) {
        self.finish_token_val(ty, TokVal::None);
    }

    /// The current token.
    ///
    /// Port of com.semmle.jcorn.Parser#mkToken.
    pub(crate) fn make_token(&self) -> Token {
        let src = self.input.text(self.start, self.end);
        let loc = SourceLocation::new(src, self.start_loc, self.end_loc);
        let units = self.input.slice(self.start, self.end);
        // Port of com.semmle.js.ast.Token#getType for the label and keyword `mkToken` chooses.
        let kind = if self.is_keyword(units) {
            if input::units_eq(units, "true") {
                TokenKind::True
            } else if input::units_eq(units, "false") {
                TokenKind::False
            } else if input::units_eq(units, "null") {
                TokenKind::Null
            } else {
                TokenKind::Keyword
            }
        } else {
            match self.ty {
                TokenType::Eof => TokenKind::Eof,
                TokenType::Num => TokenKind::Num,
                TokenType::Name | TokenType::JsxName => TokenKind::Name,
                TokenType::String | TokenType::Template | TokenType::JsxText => TokenKind::String,
                TokenType::Regexp => TokenKind::Regexp,
                // A keyword token type, e.g. `void` read outside a Flow type but consumed inside
                // one, where `isKeyword("void")` is false.
                _ if self.ty.keyword().is_some() => {
                    TokenKind::from_jcorn(self.ty.label(), self.ty.keyword())
                }
                _ => TokenKind::Punctuator,
            }
        };
        debug_assert_eq!(
            kind,
            if self.is_keyword(units) {
                let s = self.input.str(self.start, self.end);
                TokenKind::from_jcorn(s, Some(s))
            } else {
                TokenKind::from_jcorn(self.ty.label(), self.ty.keyword())
            }
        );
        Token { loc, kind }
    }

    /// Port of com.semmle.jcorn.Parser#isKeyword.
    pub(crate) fn base_is_keyword(&self, src: &[u16]) -> bool {
        if self.ty.keyword().is_some() {
            return true;
        }
        if self.ty == TokenType::Name {
            if self.keywords.contains_units(src) {
                return true;
            }
            if self.options.ecma_version >= 6
                && (input::units_eq(src, "let") || input::units_eq(src, "yield"))
            {
                return true;
            }
        }
        false
    }

    // ### Token reading

    // Port of com.semmle.jcorn.Parser#readToken_dot.
    fn read_token_dot(&mut self) -> PResult<()> {
        let next = self.input.char_at(self.pos + 1);
        if (48..=57).contains(&next) {
            return self.read_number(true);
        }
        let next2 = self.input.char_at(self.pos + 2);
        if self.options.ecma_version >= 6 && next == 46 && next2 == 46 {
            self.pos += 3;
            self.finish_token(TokenType::Ellipsis);
        } else {
            self.pos += 1;
            self.finish_token(TokenType::Dot);
        }
        Ok(())
    }

    // Port of com.semmle.jcorn.Parser#readToken_question.
    fn read_token_question(&mut self) {
        let next = self.input.char_at(self.pos + 1);
        let next2 = self.input.char_at(self.pos + 2);
        if self.options.esnext {
            // '?.', but not '?.X' where X is a digit
            if next == '.' as i32 && !('0' as i32 <= next2 && next2 <= '9' as i32) {
                return self.finish_op(TokenType::QuestionDot, 2);
            }
            if next == '?' as i32 {
                if next2 == '=' as i32 {
                    return self.finish_op(TokenType::Assign, 3);
                }
                return self.finish_op(TokenType::QuestionQuestion, 2);
            }
        }
        self.finish_op(TokenType::Question, 1);
    }

    // Port of com.semmle.jcorn.Parser#readToken_slash.
    fn read_token_slash(&mut self) -> PResult<()> {
        let next = self.input.char_at(self.pos + 1);
        if self.expr_allowed {
            self.pos += 1;
            return self.read_regexp();
        }
        if next == 61 {
            self.finish_op(TokenType::Assign, 2);
        } else {
            self.finish_op(TokenType::Slash, 1);
        }
        Ok(())
    }

    // Port of com.semmle.jcorn.Parser#readToken_mult_modulo_exp.
    fn read_token_mult_modulo_exp(&mut self, code: i32) {
        let mut next = self.input.char_at(self.pos + 1);
        let mut size = 1;
        let mut tokentype = if code == 42 {
            TokenType::Star
        } else {
            TokenType::Modulo
        };
        // exponentiation operator ** and **=
        if self.options.ecma_version >= 7 && code == 42 && next == 42 {
            size += 1;
            tokentype = TokenType::Starstar;
            next = self.input.char_at(self.pos + 2);
        }
        if next == 61 {
            return self.finish_op(TokenType::Assign, size + 1);
        }
        self.finish_op(tokentype, size);
    }

    // Port of com.semmle.jcorn.Parser#readToken_pipe_amp.
    fn read_token_pipe_amp(&mut self, code: i32) {
        let next = self.input.char_at(self.pos + 1);
        let next2 = self.input.char_at(self.pos + 2);
        if next == code {
            if next2 == 61 {
                return self.finish_op(TokenType::Assign, 3);
            }
            return self.finish_op(
                if code == 124 {
                    TokenType::LogicalOr
                } else {
                    TokenType::LogicalAnd
                },
                2,
            );
        }
        if next == 61 {
            return self.finish_op(TokenType::Assign, 2);
        }
        self.finish_op(
            if code == 124 {
                TokenType::BitwiseOr
            } else {
                TokenType::BitwiseAnd
            },
            1,
        );
    }

    // Port of com.semmle.jcorn.Parser#readToken_caret.
    fn read_token_caret(&mut self) {
        let next = self.input.char_at(self.pos + 1);
        if next == 61 {
            return self.finish_op(TokenType::Assign, 2);
        }
        self.finish_op(TokenType::BitwiseXor, 1);
    }

    // Port of com.semmle.jcorn.Parser#readToken_plus_min.
    fn read_token_plus_min(&mut self, code: i32) -> PResult<()> {
        let next = self.input.char_at(self.pos + 1);
        if next == code {
            if next == 45
                && self.input.char_at(self.pos + 2) == 62
                && input::contains_line_break(self.input.slice(self.last_tok_end, self.pos))
            {
                // A `-->` line comment
                self.skip_line_comment(3);
                self.skip_space()?;
                // Java recurses for every such comment.
                return self.guarded(Self::next_token);
            }
            self.finish_op(TokenType::IncDec, 2);
            return Ok(());
        }
        if next == 61 {
            self.finish_op(TokenType::Assign, 2);
        } else {
            self.finish_op(TokenType::PlusMin, 1);
        }
        Ok(())
    }

    // Port of com.semmle.jcorn.Parser#readToken_lt_gt.
    fn read_token_lt_gt(&mut self, code: i32) -> PResult<()> {
        let next = self.input.char_at(self.pos + 1);
        let mut size = 1;
        if next == code {
            size = if code == 62 && self.input.char_at(self.pos + 2) == 62 {
                3
            } else {
                2
            };
            if self.input.char_at(self.pos + size) == 61 {
                self.finish_op(TokenType::Assign, size + 1);
            } else {
                self.finish_op(TokenType::BitShift, size);
            }
            return Ok(());
        }
        if next == 33
            && code == 60
            && self.input.char_at(self.pos + 2) == 45
            && self.input.char_at(self.pos + 3) == 45
        {
            if self.in_module {
                self.unexpected()?;
            }
            // `<!--`, an XML-style comment that should be interpreted as a line comment
            self.skip_line_comment(4);
            self.skip_space()?;
            // Java recurses for every such comment.
            return self.guarded(Self::next_token);
        }
        if next == '%' as i32 && code == '<' as i32 && self.options.allow_generated_code_exprs {
            // `<%`, the beginning of an EJS-style template tag
            size = 2;
            let next_next = self.input.char_at(self.pos + 2);
            if next_next == '=' as i32 || next_next == '-' as i32 {
                size += 1;
            }
            self.finish_op(TokenType::GeneratedCodeDelimiterEjs, size);
            return Ok(());
        }
        if next == 61 {
            size = 2;
        }
        self.finish_op(TokenType::Relational, size);
        Ok(())
    }

    // Port of com.semmle.jcorn.Parser#readToken_eq_excl.
    fn read_token_eq_excl(&mut self, code: i32) {
        let next = self.input.char_at(self.pos + 1);
        if next == 61 {
            let size = if self.input.char_at(self.pos + 2) == 61 {
                3
            } else {
                2
            };
            return self.finish_op(TokenType::Equality, size);
        }
        if code == 61 && next == 62 && self.options.ecma_version >= 6 {
            // '=>'
            self.pos += 2;
            return self.finish_token(TokenType::Arrow);
        }
        self.finish_op(
            if code == 61 {
                TokenType::Eq
            } else {
                TokenType::Prefix
            },
            1,
        );
    }

    /// Port of com.semmle.jcorn.Parser#getTokenFromCode.
    pub(crate) fn base_get_token_from_code(&mut self, code: i32) -> PResult<()> {
        use TokenType as T;
        let punct = |p: &mut Self, ty| {
            p.pos += 1;
            p.finish_token(ty);
            Ok(())
        };
        match code {
            // The interpretation of a dot depends on whether it is followed by a digit or another
            // two dots.
            46 => return self.read_token_dot(),
            // Punctuation tokens.
            40 => return punct(self, T::ParenL),
            41 => return punct(self, T::ParenR),
            59 => return punct(self, T::Semi),
            44 => return punct(self, T::Comma),
            91 => return punct(self, T::BracketL),
            93 => return punct(self, T::BracketR),
            123 => return punct(self, T::BraceL),
            125 => return punct(self, T::BraceR),
            58 => return punct(self, T::Colon),
            35 => return punct(self, T::Pound),
            63 => {
                self.read_token_question();
                return Ok(());
            }
            96 => {
                if self.options.ecma_version >= 6 {
                    return punct(self, T::BackQuote);
                }
            }
            48..=57 => {
                if code == 48 {
                    let next = self.input.char_at(self.pos + 1);
                    if next == 120 || next == 88 {
                        return self.read_radix_number(16);
                    }
                    if self.options.ecma_version >= 6 {
                        if next == 111 || next == 79 {
                            return self.read_radix_number(8);
                        }
                        if next == 98 || next == 66 {
                            return self.read_radix_number(2);
                        }
                    }
                }
                // Anything else beginning with a digit is an integer, octal number, or float.
                return self.read_number(false);
            }
            // Quotes produce strings.
            34 | 39 => return self.read_string(code as u16),
            47 => return self.read_token_slash(),
            37 | 42 => {
                self.read_token_mult_modulo_exp(code);
                return Ok(());
            }
            124 | 38 => {
                self.read_token_pipe_amp(code);
                return Ok(());
            }
            94 => {
                self.read_token_caret();
                return Ok(());
            }
            43 | 45 => return self.read_token_plus_min(code),
            60 | 62 => return self.read_token_lt_gt(code),
            61 | 33 => {
                self.read_token_eq_excl(code);
                return Ok(());
            }
            126 => {
                self.finish_op(T::Prefix, 1);
                return Ok(());
            }
            _ => {}
        }
        let mut msg: Vec<u16> = "Unexpected character '".encode_utf16().collect();
        push_code_point(&mut msg, code);
        msg.extend(format!("' (U+{code:04X})").encode_utf16());
        self.raise(self.pos, JavaString::from_utf16(&msg))
    }

    /// Port of com.semmle.jcorn.Parser#finishOp.
    pub(crate) fn finish_op(&mut self, ty: TokenType, size: usize) {
        let start = self.pos;
        let end = (start + size).min(self.input.len());
        self.pos += size;
        self.finish_token_val(ty, TokVal::Src(start, end));
    }

    // Port of com.semmle.jcorn.Parser#readRegexp.
    fn read_regexp(&mut self) -> PResult<()> {
        let mut escaped = false;
        let mut in_class = false;
        let start = self.pos;
        loop {
            if self.pos >= self.input.len() {
                return self.raise(start, "Unterminated regular expression");
            }
            let ch = self.input.unit(self.pos);
            if is_new_line(i32::from(ch)) {
                return self.raise(start, "Unterminated regular expression");
            }
            if !escaped {
                if ch == u16::from(b'[') {
                    in_class = true;
                } else if ch == u16::from(b']') && in_class {
                    in_class = false;
                } else if ch == u16::from(b'/') && !in_class {
                    break;
                }
                escaped = ch == u16::from(b'\\');
            } else {
                escaped = false;
            }
            self.pos += 1;
        }
        let content_end = self.pos;
        self.pos += 1;
        // Need to use `readWord1` because '\uXXXX' sequences are allowed here (don't ask).
        let mods = self.read_word1()?;
        let mods = self.tok_val_slice(&mods).into_owned();
        let ev = self.options.ecma_version;
        let valid_flags = if ev >= 15 {
            "dgimsuyv"
        } else if ev >= 13 {
            "dgimsuy"
        } else if ev >= 9 {
            "gimsuy"
        } else if ev >= 6 {
            "gimuy"
        } else {
            "gim"
        };
        if !mods
            .iter()
            .all(|&c| valid_flags.encode_utf16().any(|f| f == c))
        {
            return self.raise(start, "Invalid regular expression flag");
        }
        if mods.contains(&u16::from(b'u')) {
            self.check_regexp_code_points(start, content_end)?;
        }
        self.finish_token_val(TokenType::Regexp, TokVal::Src(start, content_end));
        Ok(())
    }

    /// Reports `\u{...}` escapes beyond U+10FFFF in a regular expression with the `u` flag.
    ///
    /// Port of the `\\u\{([0-9a-fA-F]+)\}` loop of com.semmle.jcorn.Parser#readRegexp.
    fn check_regexp_code_points(&mut self, start: usize, end: usize) -> PResult<()> {
        let mut i = start;
        while i + 3 < end {
            let u = self.input.units();
            if !(u[i] == u16::from(b'\\')
                && u[i + 1] == u16::from(b'u')
                && u[i + 2] == u16::from(b'{'))
            {
                i += 1;
                continue;
            }
            let digits_start = i + 3;
            let mut j = digits_start;
            while j < end && (u[j] as u8 as char).is_ascii_hexdigit() && u[j] < 0x80 {
                j += 1;
            }
            if j == digits_start || j >= end || u[j] != u16::from(b'}') {
                i += 1;
                continue;
            }
            // Integer.parseInt fails beyond Integer.MAX_VALUE; Java ignores such escapes.
            let hex = String::from_utf16_lossy(&u[digits_start..j]);
            if let Ok(code) = i32::from_str_radix(&hex, 16)
                && code > 0x0010_FFFF
            {
                self.raise_recoverable(digits_start, "Code point out of bounds")?;
            }
            i = j + 1;
        }
        Ok(())
    }

    // Port of com.semmle.jcorn.Parser#readRadixNumber.
    fn read_radix_number(&mut self, radix: i32) -> PResult<()> {
        self.pos += 2; // 0x
        let Some(val) = self.read_int(radix, None) else {
            return self.raise(self.start + 2, format!("Expected number in radix {radix}"));
        };
        // check for bigint literal
        if self.options.esnext && self.full_char_code_at_pos() == 'n' as i32 {
            self.pos += 1;
            self.finish_token_val(TokenType::Bigint, TokVal::Num(val));
            return Ok(());
        }
        if is_identifier_start(self.full_char_code_at_pos(), false) {
            return self.raise(self.pos, "Identifier directly after number");
        }
        self.finish_token_val(TokenType::Num, TokVal::Num(val));
        Ok(())
    }

    /// Reads an integer, octal integer, or floating-point number.
    ///
    /// Port of com.semmle.jcorn.Parser#readNumber.
    pub(crate) fn read_number(&mut self, starts_with_dot: bool) -> PResult<()> {
        let start = self.pos;
        let mut is_float = false;
        let mut octal = self.input.char_at(self.pos) == 48;
        let mut is_big_int = false;
        if !starts_with_dot && self.read_int(10, None).is_none() {
            return self.raise(start, "Invalid number");
        }
        if octal && self.pos == start + 1 {
            octal = false;
        }
        if self.pos < self.input.len() {
            let mut next = self.input.char_at(self.pos);
            if next == 46 && !octal {
                self.pos += 1;
                self.read_int(10, None);
                is_float = true;
                next = self.input.char_at(self.pos);
            }
            if (next == 69 || next == 101) && !octal {
                self.pos += 1;
                next = self.input.char_at(self.pos);
                if next == 43 || next == 45 {
                    self.pos += 1;
                }
                if self.read_int(10, None).is_none() {
                    return self.raise(start, "Invalid number");
                }
                is_float = true;
            }
            if !is_float && self.options.esnext && self.full_char_code_at_pos() == 'n' as i32 {
                is_big_int = true;
            } else if is_identifier_start(self.full_char_code_at_pos(), false) {
                return self.raise(self.pos, "Identifier directly after number");
            }
        }
        let mut s: String = self.input.str(start, self.pos).to_owned();
        if self.seen_underscore_numeric_separator {
            s = s.replace('_', "");
            self.seen_underscore_numeric_separator = false;
        }
        let val = if is_float {
            match super::numbers::parse_float(&s) {
                Some(v) => v,
                None => return self.raise(self.start, "Invalid number"),
            }
        } else if !octal || s.len() == 1 {
            super::numbers::parse_int(&s, 10)
        } else if s.contains(['8', '9']) || self.strict {
            return self.raise(start, "Invalid number");
        } else {
            super::numbers::parse_int(&s, 8)
        };
        // handle bigints
        if is_big_int {
            self.pos += 1;
            self.finish_token_val(TokenType::Bigint, TokVal::Num(val));
            return Ok(());
        }
        self.finish_token_val(TokenType::Num, TokVal::Num(val));
        Ok(())
    }

    /// Reads a `\u` escape's code point (`XXXX` or `{X...}`).
    ///
    /// Port of com.semmle.jcorn.Parser#readCodePoint.
    pub(crate) fn read_code_point(&mut self) -> PResult<i32> {
        let ch = self.input.char_at(self.pos);
        if ch == 123 {
            if self.options.ecma_version < 6 {
                self.unexpected()?;
            }
            self.pos += 1;
            let code_pos = self.pos;
            let len = match self.input.index_of("}", self.pos) {
                Some(i) => i as i64 - self.pos as i64,
                None => -1 - self.pos as i64,
            };
            let code = self.read_hex_char(len)?;
            self.pos += 1;
            if code > 0x0010_FFFF {
                self.invalid_string_token(code_pos, "Code point out of bounds")?;
            }
            Ok(code)
        } else {
            self.read_hex_char(4)
        }
    }

    // Port of com.semmle.jcorn.Parser#readString.
    fn read_string(&mut self, quote: u16) -> PResult<()> {
        let mut out: Option<Vec<u16>> = None;
        self.pos += 1;
        let mut chunk_start = self.pos;
        loop {
            if self.pos >= self.input.len() {
                return self.raise(self.start, "Unterminated string constant");
            }
            let ch = self.input.unit(self.pos);
            if ch == quote {
                break;
            }
            if ch == 92 {
                let o = out.get_or_insert_with(Vec::new);
                o.extend_from_slice(self.input.slice(chunk_start, self.pos));
                let mut buf = std::mem::take(o);
                self.read_escaped_char(false, &mut buf)?;
                out = Some(buf);
                chunk_start = self.pos;
            } else if self.options.ecma_version >= 10 && (ch == 0x2028 || ch == 0x2029) {
                // ECMAScript 2019 allows Unicode newlines in string literals
                self.pos += 1;
            } else {
                if is_new_line(i32::from(ch)) {
                    return self.raise(self.start, "Unterminated string constant");
                }
                self.pos += 1;
            }
        }
        let val = match out {
            None => TokVal::Src(chunk_start, self.pos),
            Some(mut o) => {
                o.extend_from_slice(self.input.slice(chunk_start, self.pos));
                TokVal::Units(o.into())
            }
        };
        self.pos += 1;
        self.finish_token_val(TokenType::String, val);
        Ok(())
    }

    // Port of com.semmle.jcorn.Parser#tryReadTemplateToken.
    fn try_read_template_token(&mut self) -> PResult<()> {
        self.in_template_element = true;
        let result = match self.read_tmpl_token() {
            Err(Error::InvalidTemplateEscape) => self.read_invalid_template_token(),
            r => r,
        };
        self.in_template_element = false;
        result
    }

    /// Port of com.semmle.jcorn.Parser#invalidStringToken.
    pub(crate) fn invalid_string_token(&mut self, position: usize, message: &str) -> PResult<()> {
        if self.in_template_element && self.options.ecma_version >= 9 {
            Err(Error::InvalidTemplateEscape)
        } else {
            self.raise(position, message.to_owned())
        }
    }

    // Port of com.semmle.jcorn.Parser#readTmplToken.
    fn read_tmpl_token(&mut self) -> PResult<()> {
        let mut out: Option<Vec<u16>> = None;
        let mut chunk_start = self.pos;
        loop {
            if self.pos >= self.input.len() {
                return self.raise(self.start, "Unterminated template");
            }
            let ch = self.input.unit(self.pos);
            if ch == 96 || ch == 36 && self.input.char_at(self.pos + 1) == 123 {
                if self.pos == self.start
                    && (self.ty == TokenType::Template || self.ty == TokenType::InvalidTemplate)
                {
                    if ch == 36 {
                        self.pos += 2;
                        self.finish_token(TokenType::DollarBraceL);
                    } else {
                        self.pos += 1;
                        self.finish_token(TokenType::BackQuote);
                    }
                    return Ok(());
                }
                let val = match out {
                    None => TokVal::Src(chunk_start, self.pos),
                    Some(mut o) => {
                        o.extend_from_slice(self.input.slice(chunk_start, self.pos));
                        TokVal::Units(o.into())
                    }
                };
                self.finish_token_val(TokenType::Template, val);
                return Ok(());
            }
            if ch == 92 {
                let mut o = out.take().unwrap_or_default();
                o.extend_from_slice(self.input.slice(chunk_start, self.pos));
                self.read_escaped_char(true, &mut o)?;
                out = Some(o);
                chunk_start = self.pos;
            } else if is_new_line(i32::from(ch)) {
                let mut o = out.take().unwrap_or_default();
                o.extend_from_slice(self.input.slice(chunk_start, self.pos));
                self.pos += 1;
                match ch {
                    13 | 10 => {
                        if ch == 13 && self.input.char_at(self.pos) == 10 {
                            self.pos += 1;
                        }
                        o.push(10);
                    }
                    _ => o.push(ch),
                }
                out = Some(o);
                self.cur_line += 1;
                self.line_start = self.pos;
                chunk_start = self.pos;
            } else {
                self.pos += 1;
            }
        }
    }

    // Port of com.semmle.jcorn.Parser#readInvalidTemplateToken.
    fn read_invalid_template_token(&mut self) -> PResult<()> {
        while self.pos < self.input.len() {
            match self.input.unit(self.pos) {
                0x5C => self.pos += 1,
                0x24 if self.input.char_at(self.pos + 1) != '{' as i32 => {}
                0x24 | 0x60 => {
                    let end = self.pos.min(self.input.len());
                    self.finish_token_val(TokenType::InvalidTemplate, TokVal::Src(self.start, end));
                    return Ok(());
                }
                _ => {}
            }
            self.pos += 1;
        }
        self.raise(self.start, "Unterminated template")
    }

    /// Reads an escaped character, appending its value to `out`.
    ///
    /// Port of com.semmle.jcorn.Parser#readEscapedChar.
    pub(crate) fn read_escaped_char(
        &mut self,
        in_template: bool,
        out: &mut Vec<u16>,
    ) -> PResult<()> {
        self.pos += 1;
        let ch = self.input.char_at(self.pos);
        self.pos += 1;
        match ch {
            110 => out.push(u16::from(b'\n')),
            114 => out.push(u16::from(b'\r')),
            120 => {
                let c = self.read_hex_char(2)?;
                out.push(c as u16);
            }
            117 => {
                let c = self.read_code_point()?;
                push_code_point(out, c);
            }
            116 => out.push(u16::from(b'\t')),
            98 => out.push(8),
            118 => out.push(0x0b),
            102 => out.push(0x0c),
            13 | 10 => {
                if ch == 13 && self.input.char_at(self.pos) == 10 {
                    self.pos += 1;
                }
                self.line_start = self.pos;
                self.cur_line += 1;
            }
            48..=55 => {
                let octal_units = self.input.slice(self.pos - 1, self.pos + 2);
                let mut len = octal_units
                    .iter()
                    .take_while(|&&c| (48..=55).contains(&c))
                    .count();
                let digits = |n: usize| -> i32 {
                    octal_units[..n]
                        .iter()
                        .fold(0, |acc, &c| acc * 8 + i32::from(c - 48))
                };
                let mut octal = digits(len);
                if octal > 255 {
                    len -= 1;
                    octal = digits(len);
                }
                if !(len == 1 && octal_units[0] == 48) && (self.strict || in_template) {
                    self.invalid_string_token(self.pos - 2, "Octal literal in strict mode")?;
                }
                self.pos += len - 1;
                out.push(octal as u16);
            }
            _ => out.push(ch as u16),
        }
        Ok(())
    }

    /// Reads a character escape sequence's hex digits (`\x`, `\u`).
    ///
    /// Port of com.semmle.jcorn.Parser#readHexChar.
    pub(crate) fn read_hex_char(&mut self, len: i64) -> PResult<i32> {
        let code_pos = self.pos;
        if let Some(n) = self.read_int(16, Some(len)) {
            Ok(n as i32)
        } else {
            self.invalid_string_token(code_pos, "Bad character escape sequence")?;
            unreachable!("invalid_string_token always fails")
        }
    }

    /// Reads an identifier; sets `contains_esc` to whether it contained a `\u` escape.
    ///
    /// Port of com.semmle.jcorn.Parser#readWord1.
    pub(crate) fn read_word1(&mut self) -> PResult<TokVal> {
        self.contains_esc = false;
        let word_start = self.pos;
        let mut word: Vec<u16> = Vec::new();
        let mut first = true;
        let mut chunk_start = self.pos;
        let astral = self.options.ecma_version >= 6;
        while self.pos < self.input.len() {
            let ch = self.full_char_code_at_pos();
            if is_identifier_char(ch, astral) {
                self.pos += if ch <= 0xffff { 1 } else { 2 };
            } else if ch == 92 {
                self.contains_esc = true;
                word.extend_from_slice(self.input.slice(chunk_start, self.pos));
                let esc_start = self.pos;
                self.pos += 1;
                if self.input.char_at(self.pos) != 117 {
                    self.invalid_string_token(
                        self.pos,
                        "Expecting Unicode escape sequence \\uXXXX",
                    )?;
                }
                self.pos += 1;
                let esc = self.read_code_point()?;
                let valid = if first {
                    is_identifier_start(esc, astral)
                } else {
                    is_identifier_char(esc, astral)
                };
                if !valid {
                    self.invalid_string_token(esc_start, "Invalid Unicode escape")?;
                }
                push_code_point(&mut word, esc);
                chunk_start = self.pos;
            } else {
                break;
            }
            first = false;
        }
        if !self.contains_esc {
            return Ok(TokVal::Src(word_start, self.pos));
        }
        word.extend_from_slice(self.input.slice(chunk_start, self.pos));
        Ok(TokVal::Units(Rc::from(word)))
    }

    /// Reads an identifier or keyword token.
    ///
    /// Port of com.semmle.jcorn.Parser#readWord.
    pub(crate) fn read_word(&mut self) -> PResult<()> {
        let word = self.read_word1()?;
        let mut ty = TokenType::Name;
        if self.options.ecma_version >= 6 || !self.contains_esc {
            let units: &[u16] = match &word {
                TokVal::Src(s, e) => self.input.slice(*s, *e),
                TokVal::Units(u) => u,
                _ => &[],
            };
            if self.keywords.contains_units(units) {
                let s = String::from_utf16_lossy(units);
                ty = TokenType::keyword_type(&s).unwrap_or(TokenType::Name);
            }
        }
        self.finish_token_val(ty, word);
        Ok(())
    }
}

/// The digit value of a character for `readInt` (`Integer.MAX_VALUE` if not a digit).
pub(crate) fn digit_val(code: i32) -> i32 {
    if code >= 97 {
        code - 97 + 10
    } else if code >= 65 {
        code - 65 + 10
    } else if (48..=57).contains(&code) {
        code - 48
    } else {
        i32::MAX
    }
}
