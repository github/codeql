//! Port of `com.semmle.js.parser.JSDocParser.TypeExpressionParser`: parses the type expression
//! between the braces of a block tag, e.g. the `{Array.<string>=}` in `@param {Array.<string>=} x`.
//! Derived from doctrine (BSD 2-Clause, later Apache-2.0); see `../../NOTICE`.

use codeql_js_ast::jsdoc::{FieldType, JSDocTypeExpression, TypeExprKind};
use codeql_js_ast::{Position, Span};
use codeql_js_java::fmt::double_to_string;

use super::{
    MAX_QUALIFIED_NAME_TEXT, MAX_TYPE_NESTING, is_decimal_digit, is_hex_digit, is_identifier_start,
    is_line_terminator, is_octal_digit, is_type_name, is_white_space_or_line_terminator,
    skip_stars, unit, utf16_to_string,
};

/// Why a type expression could not be parsed.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Failure {
    /// A `ParseError`. Java's carries a message, but the tag parser always discards type
    /// expression syntax errors, so it is not kept.
    Syntax,
    /// The type expression is nested more deeply than [`MAX_TYPE_NESTING`].
    TooDeep,
    /// A qualified name is longer than [`MAX_QUALIFIED_NAME_TEXT`] allows.
    TooLong,
}

type Result<T> = std::result::Result<T, Failure>;

// Port of com.semmle.js.parser.JSDocParser#throwError
fn throw_error<T>() -> Result<T> {
    Err(Failure::Syntax)
}

// Port of com.semmle.js.parser.JSDocParser.Token
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token {
    Illegal,
    Dot,
    DotLt,
    Rest,
    Lt,
    Gt,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBrack,
    RBrack,
    Comma,
    Colon,
    Star,
    Pipe,
    Question,
    Bang,
    Equal,
    Name,
    String,
    Number,
    Eof,
}

// Port of com.semmle.js.parser.JSDocParser.TypeExpressionParser.Context: note that the line
// number and line start are not part of it, so they are not restored on backtracking.
struct Context {
    start_of_cur_token: usize,
    end_of_prev_token: usize,
    index: usize,
    token: Token,
    value: String,
}

pub(super) struct TypeExpressionParser<'a> {
    source: &'a [u16],
    end_index: usize,
    start_of_cur_token: usize,
    end_of_prev_token: usize,
    index: usize,
    token: Token,
    /// The text of the most recent name, string or number token (Java's `Object value`, with
    /// numbers already converted by `toString`); only meaningful while `token` is one of those,
    /// and consumers may move it out.
    value: String,
    line_start: isize,
    line_number: i32,
    /// The number of enclosing `parse_type_expression` calls.
    depth: u32,
}

impl<'a> TypeExpressionParser<'a> {
    // Port of com.semmle.js.parser.JSDocParser.TypeExpressionParser#parseType and #parseParamType:
    // parses `source[start_index..end_index]`, whose first line starts at `line_start` (relative
    // to `source`, possibly negative) and has the 0-based number `line_number`.
    pub(super) fn parse(
        source: &'a [u16],
        start_index: usize,
        end_index: usize,
        line_start: isize,
        line_number: i32,
        param_type: bool,
    ) -> Result<JSDocTypeExpression> {
        let mut p = TypeExpressionParser {
            source,
            end_index,
            start_of_cur_token: start_index,
            end_of_prev_token: start_index,
            index: start_index,
            token: Token::Eof,
            value: String::new(),
            line_start,
            line_number,
            depth: 0,
        };
        p.next()?;
        let expr = if param_type {
            p.parse_top_param_type()?
        } else {
            p.parse_top()?
        };
        if p.token != Token::Eof {
            return throw_error();
        }
        Ok(expr)
    }

    fn save(&self) -> Context {
        Context {
            start_of_cur_token: self.start_of_cur_token,
            end_of_prev_token: self.end_of_prev_token,
            index: self.index,
            token: self.token,
            value: self.value.clone(),
        }
    }

    fn restore(&mut self, context: Context) {
        self.start_of_cur_token = context.start_of_cur_token;
        self.end_of_prev_token = context.end_of_prev_token;
        self.index = context.index;
        self.token = context.token;
        self.value = context.value;
    }

    fn char_at(&self, index: usize) -> u16 {
        self.source[index]
    }

    /// The start position of the current token.
    fn start_pos(&self) -> Position {
        Position::new(
            self.line_number + 1,
            (self.start_of_cur_token as isize - self.line_start) as i32,
            -1,
        )
    }

    /// The end position of the previous token. It can differ from the start of the current token
    /// if the two are separated by whitespace, and its column is relative to the current line.
    fn end_pos(&self) -> Position {
        Position::new(
            self.line_number + 1,
            (self.end_of_prev_token as isize - self.line_start) as i32,
            -1,
        )
    }

    fn finish_node(&self, start: Position, kind: TypeExprKind) -> JSDocTypeExpression {
        JSDocTypeExpression::new(Span::new(start, self.end_pos()), kind)
    }

    /// Returns the consumed code unit, or `None` at the end of the source (Java's -1).
    fn advance(&mut self) -> Option<u16> {
        if self.index >= self.source.len() {
            return None;
        }
        let ch = self.char_at(self.index);
        self.index += 1;
        if is_line_terminator(ch)
            && !(ch == unit(b'\r')
                && self.index < self.end_index
                && self.char_at(self.index) == unit(b'\n'))
        {
            self.line_number += 1;
            self.line_start = self.index as isize;
            self.index = skip_stars(self.source, self.index, self.end_index);
        }
        Some(ch)
    }

    /// The code unit at the current index if it is before the end of the type expression.
    fn peek(&self) -> Option<u16> {
        (self.index < self.end_index).then(|| self.char_at(self.index))
    }

    fn scan_hex_escape(&mut self, prefix: u16) -> Option<u16> {
        let len = if prefix == unit(b'u') { 4 } else { 2 };
        let mut code: u32 = 0;
        for _ in 0..len {
            match self.peek() {
                Some(c) if is_hex_digit(c) => {
                    self.advance();
                    code = code * 16 + digit_value(c, 16);
                }
                _ => return None,
            }
        }
        Some(code as u16)
    }

    fn scan_string(&mut self) -> Result<Token> {
        let mut str: Vec<u16> = Vec::new();
        let quote = self.char_at(self.index);
        let mut closed = false;
        self.index += 1;

        while self.index < self.end_index {
            // `advance` only returns `None` past the end of the source, which also ends the loop.
            let Some(ch) = self.advance() else { break };
            if ch == quote {
                closed = true;
                break;
            } else if ch == unit(b'\\') {
                let Some(ch) = self.advance() else { break };
                if !is_line_terminator(ch) {
                    match u8::try_from(ch).unwrap_or(0) {
                        b'n' => str.push(unit(b'\n')),
                        b'r' => str.push(unit(b'\r')),
                        b't' => str.push(unit(b'\t')),
                        b'u' | b'x' => {
                            let restore = self.index;
                            if let Some(unescaped) = self.scan_hex_escape(ch) {
                                str.push(unescaped);
                            } else {
                                self.index = restore;
                                str.push(ch);
                            }
                        }
                        b'b' => str.push(0x08),
                        b'f' => str.push(0x0C),
                        b'v' => str.push(0x0B),
                        _ if is_octal_digit(ch) => {
                            let mut code = digit_value(ch, 8);
                            if let Some(c) = self.peek().filter(|&c| is_octal_digit(c)) {
                                self.advance();
                                code = code * 8 + digit_value(c, 8);
                                // 3 digits are only allowed when the escape starts with 0-3.
                                if ch <= unit(b'3')
                                    && let Some(c) = self.peek().filter(|&c| is_octal_digit(c))
                                {
                                    self.advance();
                                    code = code * 8 + digit_value(c, 8);
                                }
                            }
                            str.push(code as u16);
                        }
                        _ => str.push(ch),
                    }
                } else if ch == unit(b'\r') && self.peek() == Some(unit(b'\n')) {
                    self.index += 1;
                }
            } else if is_line_terminator(ch) {
                break;
            } else {
                str.push(ch);
            }
        }

        if !closed {
            return throw_error();
        }

        self.value = utf16_to_string(&str);
        Ok(Token::String)
    }

    /// Consumes the current code unit, which is ASCII, and appends it to `number`.
    fn push_advance(&mut self, number: &mut String) {
        number.push(char::from(self.char_at(self.index) as u8));
        self.advance();
    }

    fn scan_number(&mut self) -> Result<Token> {
        // All characters appended to `number` are ASCII: digits, `x`, `.`, `e`, `+` and `-`.
        let mut number = String::new();
        let mut is_float = false;

        let next = self.char_at(self.index);
        self.push_advance(&mut number);
        let mut ch = self.peek().unwrap_or(0);

        if next == unit(b'0') {
            if ch == unit(b'x') || ch == unit(b'X') {
                // Java scans the hex digits and then always fails, because it passes the `0x`
                // prefix to `Integer.parseInt(number, 16)`. Hex digits are not line terminators,
                // so the skipped scan does not change any state that survives the error.
                return throw_error();
            }

            if is_octal_digit(ch) {
                self.push_advance(&mut number);
                while let Some(c) = self.peek() {
                    if !is_octal_digit(c) {
                        break;
                    }
                    self.push_advance(&mut number);
                }
                if self
                    .peek()
                    .is_some_and(|c| is_identifier_start(c) || is_decimal_digit(c))
                {
                    return throw_error();
                }
                let Ok(value) = i32::from_str_radix(&number, 8) else {
                    return throw_error();
                };
                self.value = value.to_string();
                return Ok(Token::Number);
            }

            if is_decimal_digit(ch) {
                return throw_error();
            }
        }

        while let Some(c) = self.peek() {
            ch = c;
            if !is_decimal_digit(ch) {
                break;
            }
            self.push_advance(&mut number);
        }

        if ch == unit(b'.') {
            is_float = true;
            self.push_advance(&mut number);
            while let Some(c) = self.peek() {
                ch = c;
                if !is_decimal_digit(ch) {
                    break;
                }
                self.push_advance(&mut number);
            }
        }

        if ch == unit(b'e') || ch == unit(b'E') {
            is_float = true;
            self.push_advance(&mut number);

            ch = self.peek().unwrap_or(0);
            if ch == unit(b'+') || ch == unit(b'-') {
                self.push_advance(&mut number);
            }

            ch = self.peek().unwrap_or(0);
            if is_decimal_digit(ch) {
                self.push_advance(&mut number);
                while let Some(c) = self.peek() {
                    if !is_decimal_digit(c) {
                        break;
                    }
                    self.push_advance(&mut number);
                }
            } else {
                return throw_error();
            }
        }

        if self.peek().is_some_and(is_identifier_start) {
            return throw_error();
        }

        // `number` matches Java's `Double.parseDouble` and `Integer.parseInt` syntax here, so
        // Rust's parsers agree with them (including overflow to infinity and int overflow).
        self.value = if is_float {
            match number.parse::<f64>() {
                Ok(d) => double_to_string(d),
                Err(_) => return throw_error(),
            }
        } else {
            match number.parse::<i32>() {
                Ok(i) => i.to_string(),
                Err(_) => return throw_error(),
            }
        };
        Ok(Token::Number)
    }

    fn scan_type_name(&mut self) -> Token {
        let start = self.index;
        self.advance();
        while self.peek().is_some_and(is_type_name) {
            self.advance();
        }
        // A type name never spans a line terminator, so `advance` did not skip anything.
        self.value = utf16_to_string(&self.source[start..self.index]);
        Token::Name
    }

    fn next(&mut self) -> Result<Token> {
        self.end_of_prev_token = self.index;

        while self.peek().is_some_and(is_white_space_or_line_terminator) {
            self.advance();
        }
        let Some(ch) = self.peek() else {
            self.token = Token::Eof;
            return Ok(self.token);
        };

        self.start_of_cur_token = self.index;

        self.token = match u8::try_from(ch).unwrap_or(0) {
            b'"' => self.scan_string()?,
            b':' => self.single(Token::Colon),
            b',' => self.single(Token::Comma),
            b'(' => self.single(Token::LParen),
            b')' => self.single(Token::RParen),
            b'[' => self.single(Token::LBrack),
            b']' => self.single(Token::RBrack),
            b'{' => self.single(Token::LBrace),
            b'}' => self.single(Token::RBrace),
            b'.' => {
                self.advance();
                match self.peek() {
                    Some(c) if c == unit(b'<') => {
                        self.advance();
                        Token::DotLt
                    }
                    Some(c)
                        if c == unit(b'.')
                            && self.index + 1 < self.end_index
                            && self.char_at(self.index + 1) == unit(b'.') =>
                    {
                        self.advance();
                        self.advance();
                        Token::Rest
                    }
                    Some(c) if is_decimal_digit(c) => self.scan_number()?,
                    _ => Token::Dot,
                }
            }
            b'<' => self.single(Token::Lt),
            b'>' => self.single(Token::Gt),
            b'*' => self.single(Token::Star),
            b'|' => self.single(Token::Pipe),
            b'?' => self.single(Token::Question),
            b'!' => self.single(Token::Bang),
            b'=' => self.single(Token::Equal),
            _ if is_decimal_digit(ch) => self.scan_number()?,
            // type string permits following case: namespace.module.MyClass
            _ if is_type_name(ch) => self.scan_type_name(),
            _ => Token::Illegal,
        };
        Ok(self.token)
    }

    fn single(&mut self, token: Token) -> Token {
        self.advance();
        token
    }

    fn consume(&mut self, target: Token) -> Result<()> {
        if self.token != target {
            return throw_error();
        }
        self.next()?;
        Ok(())
    }

    // Java's `expect` only differs from `consume` in the (discarded) error message.
    fn expect(&mut self, target: Token) -> Result<()> {
        self.consume(target)
    }

    // UnionType := '(' TypeUnionList ')'
    //
    // TypeUnionList :=
    //     <<empty>>
    //   | NonemptyTypeUnionList
    //
    // NonemptyTypeUnionList :=
    //     TypeExpression
    //   | TypeExpression '|' NonemptyTypeUnionList
    fn parse_union_type(&mut self) -> Result<JSDocTypeExpression> {
        let start = self.start_pos();
        let mut elements = Vec::new();
        self.consume(Token::LParen)?;
        if self.token != Token::RParen {
            loop {
                elements.push(self.parse_type_expression()?);
                if self.token == Token::RParen {
                    break;
                }
                self.expect(Token::Pipe)?;
            }
        }
        self.consume(Token::RParen)?;
        Ok(self.finish_node(start, TypeExprKind::UnionType { elements }))
    }

    // ArrayType := '[' ElementTypeList ']'
    //
    // ElementTypeList :=
    //     <<empty>>
    //  | TypeExpression
    //  | '...' TypeExpression
    //  | TypeExpression ',' ElementTypeList
    fn parse_array_type(&mut self) -> Result<JSDocTypeExpression> {
        let start = self.start_pos();
        let mut elements = Vec::new();
        self.consume(Token::LBrack)?;
        while self.token != Token::RBrack {
            if self.token == Token::Rest {
                let rest_start = self.start_pos();
                self.consume(Token::Rest)?;
                let expression = Box::new(self.parse_type_expression()?);
                elements.push(self.finish_node(rest_start, TypeExprKind::RestType { expression }));
                break;
            }
            elements.push(self.parse_type_expression()?);
            if self.token != Token::RBrack {
                self.expect(Token::Comma)?;
            }
        }
        self.expect(Token::RBrack)?;
        Ok(self.finish_node(start, TypeExprKind::ArrayType { elements }))
    }

    fn parse_field_name(&mut self) -> Result<String> {
        match self.token {
            Token::Name | Token::String | Token::Number => {
                let v = std::mem::take(&mut self.value);
                self.next()?;
                Ok(v)
            }
            _ => throw_error(),
        }
    }

    // FieldType :=
    //     FieldName
    //   | FieldName ':' TypeExpression
    //
    // FieldName :=
    //     NameExpression
    //   | StringLiteral
    //   | NumberLiteral
    //   | ReservedIdentifier
    fn parse_field_type(&mut self) -> Result<FieldType> {
        let start = self.start_pos();
        let key = self.parse_field_name()?;
        let value = if self.token == Token::Colon {
            self.consume(Token::Colon)?;
            Some(self.parse_type_expression()?)
        } else {
            None
        };
        Ok(FieldType {
            loc: Span::new(start, self.end_pos()),
            key,
            value,
        })
    }

    // RecordType := '{' FieldTypeList '}'
    //
    // FieldTypeList :=
    //     <<empty>>
    //   | FieldType
    //   | FieldType ',' FieldTypeList
    fn parse_record_type(&mut self) -> Result<JSDocTypeExpression> {
        let mut fields = Vec::new();
        let start = self.start_pos();
        self.consume(Token::LBrace)?;
        if self.token == Token::Comma {
            self.consume(Token::Comma)?;
        } else {
            while self.token != Token::RBrace {
                fields.push(self.parse_field_type()?);
                if self.token != Token::RBrace {
                    self.expect(Token::Comma)?;
                }
            }
        }
        self.expect(Token::RBrace)?;
        Ok(self.finish_node(start, TypeExprKind::RecordType { fields }))
    }

    fn parse_identifier(&mut self) -> Result<JSDocTypeExpression> {
        let start = self.start_pos();
        let name = std::mem::take(&mut self.value);
        self.expect(Token::Name)?;
        Ok(self.finish_node(start, TypeExprKind::Identifier { name }))
    }

    fn parse_name_expression(&mut self) -> Result<JSDocTypeExpression> {
        let name_start = self.start_of_cur_token;
        let mut node = self.parse_identifier()?;
        // The total length of the source text that Java copies into the nodes built so far.
        let mut copied: u64 = 0;
        while self.token == Token::Dot {
            self.consume(Token::Dot)?;
            let member_name = self.parse_identifier()?;
            copied += (self.end_of_prev_token - name_start) as u64;
            if copied > MAX_QUALIFIED_NAME_TEXT {
                return Err(Failure::TooLong);
            }
            let start = node.loc.start;
            node = self.finish_node(
                start,
                TypeExprKind::QualifiedNameExpression {
                    base: Box::new(node),
                    name: Box::new(member_name),
                },
            );
        }
        Ok(node)
    }

    // TypeExpressionList :=
    //     TopLevelTypeExpression
    //   | TopLevelTypeExpression ',' TypeExpressionList
    fn parse_type_expression_list(&mut self) -> Result<Vec<JSDocTypeExpression>> {
        let mut elements = vec![self.parse_top()?];
        while self.token == Token::Comma {
            self.consume(Token::Comma)?;
            elements.push(self.parse_top()?);
        }
        Ok(elements)
    }

    // TypeName :=
    //     NameExpression
    //   | NameExpression TypeApplication
    //
    // TypeApplication :=
    //     '.<' TypeExpressionList '>'
    //   | '<' TypeExpressionList '>'   // this is extension of doctrine
    fn parse_type_name(&mut self) -> Result<JSDocTypeExpression> {
        let start = self.start_pos();
        let expr = self.parse_name_expression()?;
        if self.token == Token::DotLt || self.token == Token::Lt {
            self.next()?;
            let applications = self.parse_type_expression_list()?;
            self.expect(Token::Gt)?;
            return Ok(self.finish_node(
                start,
                TypeExprKind::TypeApplication {
                    expression: Box::new(expr),
                    applications,
                },
            ));
        }
        Ok(expr)
    }

    // ResultType :=
    //     <<empty>>
    //   | ':' void
    //   | ':' TypeExpression
    //
    // BNF is above
    // but, we remove <<empty>> pattern, so token is always TypeToken::COLON
    fn parse_result_type(&mut self) -> Result<JSDocTypeExpression> {
        self.consume(Token::Colon)?;
        let start = self.start_pos();
        if self.token == Token::Name && self.value == "void" {
            self.consume(Token::Name)?;
            return Ok(self.finish_node(start, TypeExprKind::VoidLiteral));
        }
        self.parse_type_expression()
    }

    // ParametersType :=
    //     RestParameterType
    //   | NonRestParametersType
    //   | NonRestParametersType ',' RestParameterType
    //
    // RestParameterType :=
    //     '...'
    //     '...' Identifier
    //
    // NonRestParametersType :=
    //     ParameterType ',' NonRestParametersType
    //   | ParameterType
    //   | OptionalParametersType
    //
    // OptionalParametersType :=
    //     OptionalParameterType
    //   | OptionalParameterType, OptionalParametersType
    //
    // OptionalParameterType := ParameterType=
    //
    // ParameterType := TypeExpression | Identifier ':' TypeExpression
    //
    // Identifier is "new" or "this"
    fn parse_parameters_type(&mut self) -> Result<Vec<JSDocTypeExpression>> {
        let mut params = Vec::new();
        let mut normal = true;
        let mut rest = false;

        while self.token != Token::RParen {
            if self.token == Token::Rest {
                // RestParameterType
                self.consume(Token::Rest)?;
                rest = true;
            }

            let start = self.start_pos();
            let mut expr = self.parse_type_expression()?;
            if let TypeExprKind::Identifier { name } = &expr.kind
                && self.token == Token::Colon
            {
                // Identifier ':' TypeExpression
                let name = name.clone();
                self.consume(Token::Colon)?;
                let expression = Box::new(self.parse_type_expression()?);
                expr = self.finish_node(start, TypeExprKind::ParameterType { name, expression });
            }
            if self.token == Token::Equal {
                self.consume(Token::Equal)?;
                expr = self.finish_node(
                    start,
                    TypeExprKind::OptionalType {
                        expression: Box::new(expr),
                    },
                );
                normal = false;
            } else if !normal {
                return throw_error();
            }
            if rest {
                expr = self.finish_node(
                    start,
                    TypeExprKind::RestType {
                        expression: Box::new(expr),
                    },
                );
            }
            params.push(expr);
            if self.token != Token::RParen {
                self.expect(Token::Comma)?;
            }
        }
        Ok(params)
    }

    // FunctionType := 'function' FunctionSignatureType
    //
    // FunctionSignatureType :=
    //   | TypeParameters '(' ')' ResultType
    //   | TypeParameters '(' ParametersType ')' ResultType
    //   | TypeParameters '(' 'this' ':' TypeName ')' ResultType
    //   | TypeParameters '(' 'this' ':' TypeName ',' ParametersType ')' ResultType
    fn parse_function_type(&mut self) -> Result<JSDocTypeExpression> {
        let start = self.start_pos();
        self.consume(Token::Name)?;

        // Google Closure Compiler is not implementing TypeParameters.
        // So we do not. if we don't get '(', we see it as error.
        self.expect(Token::LParen)?;

        let mut is_new = false;
        let mut params = Vec::new();
        let mut this = None;
        if self.token != Token::RParen {
            // ParametersType or 'this'
            if self.token == Token::Name && (self.value == "this" || self.value == "new") {
                // 'this' or 'new'
                // 'new' is Closure Compiler extension
                is_new = self.value == "new";
                self.consume(Token::Name)?;
                self.expect(Token::Colon)?;
                this = Some(Box::new(self.parse_type_name()?));
                if self.token == Token::Comma {
                    self.consume(Token::Comma)?;
                    params = self.parse_parameters_type()?;
                }
            } else {
                params = self.parse_parameters_type()?;
            }
        }

        self.expect(Token::RParen)?;

        let result = if self.token == Token::Colon {
            Some(Box::new(self.parse_result_type()?))
        } else {
            None
        };

        Ok(self.finish_node(
            start,
            TypeExprKind::FunctionType {
                this,
                is_new,
                params,
                result,
            },
        ))
    }

    // BasicTypeExpression :=
    //     '*'
    //   | 'null'
    //   | 'undefined'
    //   | TypeName
    //   | FunctionType
    //   | UnionType
    //   | RecordType
    //   | ArrayType
    fn parse_basic_type_expression(&mut self) -> Result<JSDocTypeExpression> {
        match self.token {
            Token::Star => {
                let start = self.start_pos();
                self.consume(Token::Star)?;
                Ok(self.finish_node(start, TypeExprKind::AllLiteral))
            }
            Token::LParen => self.parse_union_type(),
            Token::LBrack => self.parse_array_type(),
            Token::LBrace => self.parse_record_type(),
            Token::Name => {
                if self.value == "null" {
                    let start = self.start_pos();
                    self.consume(Token::Name)?;
                    return Ok(self.finish_node(start, TypeExprKind::NullLiteral));
                }
                if self.value == "undefined" {
                    let start = self.start_pos();
                    self.consume(Token::Name)?;
                    return Ok(self.finish_node(start, TypeExprKind::UndefinedLiteral));
                }
                if self.value == "function" {
                    let context = self.save();
                    match self.parse_function_type() {
                        Ok(f) => return Ok(f),
                        Err(Failure::Syntax) => self.restore(context),
                        Err(e) => return Err(e),
                    }
                }
                self.parse_type_name()
            }
            _ => throw_error(),
        }
    }

    // TypeExpression :=
    //     BasicTypeExpression
    //   | '?' BasicTypeExpression
    //   | '!' BasicTypeExpression
    //   | BasicTypeExpression '?'
    //   | BasicTypeExpression '!'
    //   | '?'
    //   | BasicTypeExpression '[]'
    fn parse_type_expression(&mut self) -> Result<JSDocTypeExpression> {
        if self.depth >= MAX_TYPE_NESTING {
            return Err(Failure::TooDeep);
        }
        self.depth += 1;
        let result = self.parse_type_expression_inner();
        self.depth -= 1;
        result
    }

    fn parse_type_expression_inner(&mut self) -> Result<JSDocTypeExpression> {
        let start = self.start_pos();

        if self.token == Token::Question {
            self.consume(Token::Question)?;
            if matches!(
                self.token,
                Token::Comma
                    | Token::Equal
                    | Token::RBrace
                    | Token::RParen
                    | Token::Pipe
                    | Token::Eof
                    | Token::RBrack
            ) {
                return Ok(self.finish_node(start, TypeExprKind::NullableLiteral));
            }
            let expression = Box::new(self.parse_basic_type_expression()?);
            return Ok(self.finish_node(
                start,
                TypeExprKind::NullableType {
                    expression,
                    prefix: true,
                },
            ));
        }

        if self.token == Token::Bang {
            self.consume(Token::Bang)?;
            let expression = Box::new(self.parse_basic_type_expression()?);
            return Ok(self.finish_node(
                start,
                TypeExprKind::NonNullableType {
                    expression,
                    prefix: true,
                },
            ));
        }

        let expr = self.parse_basic_type_expression()?;
        if self.token == Token::Bang {
            self.consume(Token::Bang)?;
            return Ok(self.finish_node(
                start,
                TypeExprKind::NonNullableType {
                    expression: Box::new(expr),
                    prefix: false,
                },
            ));
        }

        if self.token == Token::Question {
            self.consume(Token::Question)?;
            return Ok(self.finish_node(
                start,
                TypeExprKind::NullableType {
                    expression: Box::new(expr),
                    prefix: false,
                },
            ));
        }

        if self.token == Token::LBrack {
            self.consume(Token::LBrack)?;
            self.consume(Token::RBrack)?;
            let name_expr = self.finish_node(
                start,
                TypeExprKind::Identifier {
                    name: "Array".to_owned(),
                },
            );
            return Ok(self.finish_node(
                start,
                TypeExprKind::TypeApplication {
                    expression: Box::new(name_expr),
                    applications: vec![expr],
                },
            ));
        }

        Ok(expr)
    }

    // TopLevelTypeExpression :=
    //      TypeExpression
    //    | TypeUnionList
    //
    // This rule is Google Closure Compiler extension, not ES4
    // like,
    //   { number | string }
    // If strict to ES4, we should write it as
    //   { (number|string) }
    fn parse_top(&mut self) -> Result<JSDocTypeExpression> {
        let start = self.start_pos();

        let expr = self.parse_type_expression()?;
        if self.token != Token::Pipe {
            return Ok(expr);
        }

        let mut elements = vec![expr];
        self.consume(Token::Pipe)?;
        loop {
            elements.push(self.parse_type_expression()?);
            if self.token != Token::Pipe {
                break;
            }
            self.consume(Token::Pipe)?;
        }

        Ok(self.finish_node(start, TypeExprKind::UnionType { elements }))
    }

    fn parse_top_param_type(&mut self) -> Result<JSDocTypeExpression> {
        let start = self.start_pos();

        if self.token == Token::Rest {
            self.consume(Token::Rest)?;
            let expression = Box::new(self.parse_top()?);
            return Ok(self.finish_node(start, TypeExprKind::RestType { expression }));
        }

        let expr = self.parse_top()?;
        if self.token == Token::Equal {
            self.consume(Token::Equal)?;
            return Ok(self.finish_node(
                start,
                TypeExprKind::OptionalType {
                    expression: Box::new(expr),
                },
            ));
        }

        Ok(expr)
    }
}

/// The value of a digit that is known to be valid in `radix`.
fn digit_value(c: u16, radix: u32) -> u32 {
    char::from_u32(u32::from(c))
        .and_then(|c| c.to_digit(radix))
        .unwrap_or(0)
}
