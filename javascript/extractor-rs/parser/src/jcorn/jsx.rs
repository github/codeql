//! JSX support.
//!
//! Port of `com.semmle.jcorn.jsx.JSXParser` and `XHTMLEntities` (themselves a port of acorn-jsx
//! 3.0.1, MIT licence; see `../../NOTICE`). `JSXOptions` is [`super::options::Options`]'s `jsx`;
//! its namespace flags are always on.
//!
//! `JSXParser#jsx_readChunk`, which `CustomParser` overrides, is the virtual method
//! [`Parser::jsx_read_chunk`] (`dispatch.rs`); its implementation here is `jsx_jsx_read_chunk`.

use codeql_js_ast::{
    Identifier, JSXAttribute, JSXClosingElement, JSXElement, JSXEmptyExpression,
    JSXExpressionContainer, JSXMemberExpression, JSXNamespacedName, JSXOpeningElement,
    JSXSpreadAttribute, JavaString, JsStr, NodeId, NodeKind, Position, SourceLocation,
    ThisExpression,
};

use super::context::TokContext;
use super::identifiers::{is_identifier_char, is_identifier_start};
use super::input::{is_new_line, push_code_point};
use super::numbers::parse_int;
use super::token_type::TokenType;
use super::{PResult, Parser, TokVal};

impl Parser {
    /// Reads inline JSX contents token.
    ///
    /// Port of `com.semmle.jcorn.jsx.JSXParser#jsx_readToken`.
    fn jsx_read_contents_token(&mut self) -> PResult<()> {
        let mut out = Vec::new();
        let mut chunk_start = self.pos;
        loop {
            if self.pos >= self.input.len() {
                return self.raise(self.start, "Unterminated JSX contents");
            }
            let ch = self.input.char_at(self.pos);
            match self.jsx_read_chunk(&mut out, chunk_start, ch)? {
                Some(next) => chunk_start = next,
                None => return Ok(()),
            }
        }
    }

    /// Reads a chunk of inline JSX content: returns the start of the next chunk, or `None` once
    /// the token is finished (Java returns `Either.left(chunkStart)` or `Either.right(token)`).
    ///
    /// Port of `com.semmle.jcorn.jsx.JSXParser#jsx_readChunk`.
    pub(crate) fn jsx_jsx_read_chunk(
        &mut self,
        out: &mut Vec<u16>,
        chunk_start: usize,
        ch: i32,
    ) -> PResult<Option<usize>> {
        match ch {
            // '<', '{'
            60 | 123 => {
                if self.pos == self.start {
                    if ch == 60 && self.expr_allowed {
                        self.pos += 1;
                        self.finish_token(TokenType::JsxTagStart);
                        return Ok(None);
                    }
                    self.get_token_from_code(ch)?;
                    return Ok(None);
                }
                let val = if out.is_empty() {
                    TokVal::Src(chunk_start, self.pos)
                } else {
                    out.extend_from_slice(self.input.slice(chunk_start, self.pos));
                    TokVal::Units(std::mem::take(out).into())
                };
                self.finish_token_val(TokenType::JsxText, val);
                Ok(None)
            }
            // '&'
            38 => {
                out.extend_from_slice(self.input.slice(chunk_start, self.pos));
                self.jsx_read_entity(out)?;
                Ok(Some(self.pos))
            }
            _ if is_new_line(ch) => {
                out.extend_from_slice(self.input.slice(chunk_start, self.pos));
                self.jsx_read_new_line(true, out);
                Ok(Some(self.pos))
            }
            _ => {
                self.pos += 1;
                Ok(Some(chunk_start))
            }
        }
    }

    /// Reads a line break, appending it to `out` (`\r\n` as `\n` if `normalize_crlf`).
    ///
    /// Port of `com.semmle.jcorn.jsx.JSXParser#jsx_readNewLine`.
    fn jsx_read_new_line(&mut self, normalize_crlf: bool, out: &mut Vec<u16>) {
        let ch = self.input.unit(self.pos);
        self.pos += 1;
        if ch == 13 && self.input.char_at(self.pos) == 10 {
            self.pos += 1;
            if !normalize_crlf {
                out.push(13);
            }
            out.push(10);
        } else {
            out.push(ch);
        }
        self.cur_line += 1;
        self.line_start = self.pos;
    }

    /// Port of `com.semmle.jcorn.jsx.JSXParser#jsx_readString`.
    fn jsx_read_string(&mut self, quote: u16) -> PResult<()> {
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
            if ch == 38 {
                let o = out.get_or_insert_with(Vec::new);
                o.extend_from_slice(self.input.slice(chunk_start, self.pos));
                let mut buf = std::mem::take(o);
                self.jsx_read_entity(&mut buf)?;
                out = Some(buf);
                chunk_start = self.pos;
            } else if is_new_line(i32::from(ch)) {
                let o = out.get_or_insert_with(Vec::new);
                o.extend_from_slice(self.input.slice(chunk_start, self.pos));
                let mut buf = std::mem::take(o);
                self.jsx_read_new_line(false, &mut buf);
                out = Some(buf);
                chunk_start = self.pos;
            } else {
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

    /// Reads an entity reference at an `&`, appending its value (or the `&` itself if it is not a
    /// known entity) to `out`.
    ///
    /// Port of `com.semmle.jcorn.jsx.JSXParser#jsx_readEntity`.
    fn jsx_read_entity(&mut self, out: &mut Vec<u16>) -> PResult<()> {
        if self.input.char_at(self.pos) != 38 {
            return self.raise(self.pos, "Entity must start with an ampersand");
        }
        self.pos += 1;
        let start_pos = self.pos;
        let units = self.input.units();
        let semi = units[start_pos..]
            .iter()
            .position(|&c| c == u16::from(b';'))
            .map(|i| i + start_pos);
        let entity = semi.and_then(|semi| {
            let name = &units[start_pos..semi];
            // Java's `\d` is ASCII.
            let number = |digits: &[u16], radix: u32| {
                let all_digits = !digits.is_empty()
                    && digits
                        .iter()
                        .all(|&c| char::from_u32(u32::from(c)).is_some_and(|c| c.is_digit(radix)));
                all_digits.then(|| {
                    let s: String = digits.iter().map(|&c| char::from(c as u8)).collect();
                    // Java `parseInt(...).intValue()`.
                    parse_int(&s, radix) as i32
                })
            };
            if let Some(hex) = name.strip_prefix(&[u16::from(b'#'), u16::from(b'x')]) {
                number(hex, 16).map(Entity::CodePoint)
            } else if let Some(dec) = name.strip_prefix(&[u16::from(b'#')]) {
                number(dec, 10).map(Entity::CodePoint)
            } else {
                xhtml_entity(name).map(Entity::Char)
            }
        });
        if let (Some(semi), Some(entity)) = (semi, entity) {
            match entity {
                Entity::CodePoint(code) => push_code_point(out, code),
                Entity::Char(c) => out.push(c),
            }
            self.pos = semi + 1;
        } else {
            self.pos = start_pos;
            out.push(u16::from(b'&'));
        }
        Ok(())
    }

    /// Reads a JSX identifier (valid tag or attribute name). JSX identifiers cannot contain
    /// escapes, and the first character has already been checked by `readToken`.
    ///
    /// Port of `com.semmle.jcorn.jsx.JSXParser#jsx_readWord`.
    fn jsx_read_word(&mut self) {
        let start = self.pos;
        loop {
            self.pos += 1;
            let ch = self.input.char_at(self.pos);
            // '-'
            if !(is_identifier_char(ch, true) || ch == 45) {
                break;
            }
        }
        self.finish_token_val(TokenType::JsxName, TokVal::Src(start, self.pos));
    }

    /// The qualified name of a JSX element name (`IJSXName#getQualifiedName`), or `None` for
    /// `None` (fragments).
    ///
    /// Port of com.semmle.jcorn.jsx.JSXParser#getQualifiedJSXName.
    fn jsx_qualified_name(&self, name: Option<NodeId>) -> Option<Vec<u16>> {
        let ident = |id: Option<NodeId>| match id.map(|id| self.ast.kind(id)) {
            Some(NodeKind::JSXIdentifier(i)) => self.ast.js_str(i.name).utf16_units(),
            _ => Vec::new(),
        };
        // `JSXMemberExpression#getQualifiedName` recurses into the object; walk the chain instead.
        let mut properties = Vec::new();
        let mut node = name?;
        while let NodeKind::JSXMemberExpression(m) = self.ast.kind(node) {
            properties.push(m.property);
            node = m.object?;
        }
        let mut qualified = match self.ast.kind(node) {
            NodeKind::JSXThisExpr(_) => "this".encode_utf16().collect(),
            NodeKind::JSXNamespacedName(n) => {
                let mut s = ident(n.namespace);
                s.push(u16::from(b':'));
                s.extend(ident(n.name));
                s
            }
            _ => ident(Some(node)),
        };
        for property in properties.into_iter().rev() {
            qualified.push(u16::from(b'.'));
            qualified.extend(ident(property));
        }
        Some(qualified)
    }

    /// Parses the next token as a JSX identifier.
    ///
    /// Port of `com.semmle.jcorn.jsx.JSXParser#jsx_parseIdentifier`.
    fn jsx_parse_identifier(&mut self, expect_this_expr: bool) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        let name = if self.ty == TokenType::JsxName {
            let value = self.value.clone();
            self.tok_val_str(&value)
        } else if let Some(keyword) = self.ty.keyword() {
            JsStr::Text(self.static_text(keyword))
        } else {
            return self.unexpected();
        };
        self.next()?;
        if expect_this_expr && self.ast.js_str(name) == "this" {
            Ok(self.finish(start_loc, NodeKind::JSXThisExpr(ThisExpression)))
        } else {
            Ok(self.finish(start_loc, NodeKind::JSXIdentifier(Identifier { name })))
        }
    }

    /// Parses a namespaced identifier.
    ///
    /// Port of `com.semmle.jcorn.jsx.JSXParser#jsx_parseNamespacedName`.
    fn jsx_parse_namespaced_name(&mut self) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        let namespace = self.jsx_parse_identifier(true)?;
        if matches!(self.ast.kind(namespace), NodeKind::JSXThisExpr(_))
            || !self.eat(TokenType::Colon)?
        {
            return Ok(namespace);
        }
        let name = self.jsx_parse_identifier(false)?;
        Ok(self.finish(
            start_loc,
            NodeKind::JSXNamespacedName(JSXNamespacedName {
                namespace: Some(namespace),
                name: Some(name),
            }),
        ))
    }

    /// Parses an element name in any form: namespaced, member or single identifier; `None` if the
    /// next token is a tag end (fragments).
    ///
    /// Port of `com.semmle.jcorn.jsx.JSXParser#jsx_parseElementName`.
    fn jsx_parse_element_name(&mut self) -> PResult<Option<NodeId>> {
        if self.ty == TokenType::JsxTagEnd {
            return Ok(None);
        }
        let start_loc = self.start_loc;
        let mut node = self.jsx_parse_namespaced_name()?;
        while self.eat(TokenType::Dot)? {
            let property = self.jsx_parse_identifier(false)?;
            node = self.finish(
                start_loc,
                NodeKind::JSXMemberExpression(JSXMemberExpression {
                    object: Some(node),
                    property: Some(property),
                }),
            );
        }
        Ok(Some(node))
    }

    /// Parses any type of JSX attribute value.
    ///
    /// Port of `com.semmle.jcorn.jsx.JSXParser#jsx_parseAttributeValue`.
    fn jsx_parse_attribute_value(&mut self) -> PResult<NodeId> {
        match self.ty {
            TokenType::BraceL => {
                let node = self.jsx_parse_expression_container()?;
                let empty = matches!(
                    self.ast.kind(node),
                    NodeKind::JSXExpressionContainer(JSXExpressionContainer {
                        expression: Some(e)
                    }) if matches!(self.ast.kind(*e), NodeKind::JSXEmptyExpression(_))
                );
                if empty {
                    self.raise_node(
                        node,
                        "JSX attributes must only be assigned a non-empty expression",
                    )?;
                }
                Ok(node)
            }
            TokenType::JsxTagStart | TokenType::String => self.parse_expr_atom(),
            _ => self.raise(
                self.start,
                "JSX value should be either an expression or a quoted JSX text",
            ),
        }
    }

    /// The empty expression of `{}`: it starts at the end of the left brace and ends at the start
    /// of the right brace, with an empty source text.
    ///
    /// Port of `com.semmle.jcorn.jsx.JSXParser#jsx_parseEmptyExpression`.
    fn jsx_parse_empty_expression(&mut self) -> NodeId {
        let Some(start) = self.last_tok_end_loc else {
            panic!("java.lang.NullPointerException");
        };
        let source = self.static_text("");
        let loc = SourceLocation::new(source, start, self.start_loc);
        self.ast
            .alloc_at(loc, NodeKind::JSXEmptyExpression(JSXEmptyExpression))
    }

    /// Parses a JSX expression enclosed in curly braces.
    ///
    /// Port of `com.semmle.jcorn.jsx.JSXParser#jsx_parseExpressionContainer`.
    fn jsx_parse_expression_container(&mut self) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        self.next()?;
        let expression = if self.ty == TokenType::BraceR {
            self.jsx_parse_empty_expression()
        } else {
            self.parse_expression(false)?
        };
        self.expect(TokenType::BraceR)?;
        Ok(self.finish(
            start_loc,
            NodeKind::JSXExpressionContainer(JSXExpressionContainer {
                expression: Some(expression),
            }),
        ))
    }

    /// Parses the next JSX attribute name-value pair.
    ///
    /// Port of `com.semmle.jcorn.jsx.JSXParser#jsx_parseAttribute`.
    fn jsx_parse_attribute(&mut self) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        if self.eat(TokenType::BraceL)? {
            self.expect(TokenType::Ellipsis)?;
            let argument = self.parse_maybe_assign(false, false)?;
            self.expect(TokenType::BraceR)?;
            return Ok(self.finish(
                start_loc,
                NodeKind::JSXSpreadAttribute(JSXSpreadAttribute {
                    argument: Some(argument),
                }),
            ));
        }
        let name = self.jsx_parse_namespaced_name()?;
        let value = if self.eat(TokenType::Eq)? {
            Some(self.jsx_parse_attribute_value()?)
        } else {
            None
        };
        Ok(self.finish(
            start_loc,
            NodeKind::JSXAttribute(JSXAttribute {
                name: Some(name),
                value,
            }),
        ))
    }

    /// Parses a JSX opening tag starting after `<`.
    ///
    /// Port of `com.semmle.jcorn.jsx.JSXParser#jsx_parseOpeningElementAt`.
    fn jsx_parse_opening_element_at(&mut self, start_loc: Position) -> PResult<NodeId> {
        let mut attributes = Vec::new();
        let name = self.jsx_parse_element_name()?;
        while self.ty != TokenType::Slash && self.ty != TokenType::JsxTagEnd {
            attributes.push(self.jsx_parse_attribute()?);
        }
        let self_closing = self.eat(TokenType::Slash)?;
        self.expect(TokenType::JsxTagEnd)?;
        Ok(self.finish(
            start_loc,
            NodeKind::JSXOpeningElement(JSXOpeningElement {
                name,
                attributes,
                self_closing,
            }),
        ))
    }

    /// Parses a JSX closing tag starting after `</`.
    ///
    /// Port of `com.semmle.jcorn.jsx.JSXParser#jsx_parseClosingElementAt`.
    fn jsx_parse_closing_element_at(&mut self, start_loc: Position) -> PResult<NodeId> {
        let name = self.jsx_parse_element_name()?;
        self.expect(TokenType::JsxTagEnd)?;
        Ok(self.finish(
            start_loc,
            NodeKind::JSXClosingElement(JSXClosingElement { name }),
        ))
    }

    /// Parses an entire JSX element (starting after `<`): its opening tag, attributes, contents
    /// and closing tag.
    ///
    /// Port of `com.semmle.jcorn.jsx.JSXParser#jsx_parseElementAt`.
    fn jsx_parse_element_at(&mut self, start_loc: Position) -> PResult<NodeId> {
        let mut children = Vec::new();
        let opening_element = self.jsx_parse_opening_element_at(start_loc)?;
        let mut closing_element = None;
        let self_closing = matches!(
            self.ast.kind(opening_element),
            NodeKind::JSXOpeningElement(o) if o.self_closing
        );
        if !self_closing {
            let closing = loop {
                match self.ty {
                    TokenType::JsxTagStart => {
                        let child_start = self.start_loc;
                        self.next()?;
                        if self.eat(TokenType::Slash)? {
                            break self.jsx_parse_closing_element_at(child_start)?;
                        }
                        // Nested elements do not pass through another nesting guard.
                        children.push(self.guarded(|p| p.jsx_parse_element_at(child_start))?);
                    }
                    TokenType::JsxText => children.push(self.parse_expr_atom()?),
                    TokenType::BraceL => children.push(self.jsx_parse_expression_container()?),
                    _ => return self.unexpected(),
                }
            };
            closing_element = Some(closing);
            let opening_name = match self.ast.kind(opening_element) {
                NodeKind::JSXOpeningElement(o) => o.name,
                _ => None,
            };
            let closing_name = match self.ast.kind(closing) {
                NodeKind::JSXClosingElement(c) => c.name,
                _ => None,
            };
            let closing_qual_name = self.jsx_qualified_name(opening_name);
            if self.jsx_qualified_name(closing_name) != closing_qual_name {
                let mut msg: Vec<u16> = "Expected corresponding JSX closing tag for <"
                    .encode_utf16()
                    .collect();
                msg.extend(closing_qual_name.unwrap_or_default());
                msg.push(u16::from(b'>'));
                self.raise_node(closing, JavaString::from_utf16(&msg))?;
            }
        }
        if self.ty == TokenType::Relational && self.value_is("<") {
            self.raise(
                self.start,
                "Adjacent JSX elements must be wrapped in an enclosing tag",
            )?;
        }
        Ok(self.finish(
            start_loc,
            NodeKind::JSXElement(JSXElement {
                opening_element: Some(opening_element),
                children,
                closing_element,
            }),
        ))
    }

    /// Parses an entire JSX element from the current position.
    ///
    /// Port of `com.semmle.jcorn.jsx.JSXParser#jsx_parseElement`.
    fn jsx_parse_element(&mut self) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        self.next()?;
        self.jsx_parse_element_at(start_loc)
    }

    /// Port of com.semmle.jcorn.jsx.JSXParser#parseExprAtom.
    pub(crate) fn jsx_parse_expr_atom(&mut self) -> PResult<NodeId> {
        match self.ty {
            TokenType::JsxText => {
                let value = self.value.clone();
                self.parse_literal(TokenType::JsxText, &value)
            }
            TokenType::JsxTagStart => self.jsx_parse_element(),
            _ => self.base_parse_expr_atom(),
        }
    }

    /// Port of com.semmle.jcorn.jsx.JSXParser#readToken.
    pub(crate) fn jsx_read_token(&mut self, code: i32) -> PResult<()> {
        let context = self.cur_context();
        if context == Some(TokContext::JExpr) {
            return self.jsx_read_contents_token();
        }
        if matches!(context, Some(TokContext::JOTag | TokContext::JCTag)) {
            if is_identifier_start(code, true) {
                self.jsx_read_word();
                return Ok(());
            }
            // '>'
            if code == 62 {
                self.pos += 1;
                self.finish_token(TokenType::JsxTagEnd);
                return Ok(());
            }
            // '"', '\''
            if (code == 34 || code == 39) && context == Some(TokContext::JOTag) {
                return self.jsx_read_string(code as u16);
            }
        }
        // '<', but not an HTML comment or EJS-style template tag
        if self.options.jsx
            && code == 60
            && self.expr_allowed
            && self.input.char_at(self.pos + 1) != i32::from(b'!')
            && self.input.char_at(self.pos + 1) != i32::from(b'%')
        {
            self.pos += 1;
            self.finish_token(TokenType::JsxTagStart);
            return Ok(());
        }
        self.base_read_token(code)
    }

    /// Port of com.semmle.jcorn.jsx.JSXParser#updateContext.
    pub(crate) fn jsx_update_context(&mut self, prev_type: TokenType) {
        if self.options.jsx {
            if self.ty == TokenType::BraceL {
                match self.cur_context() {
                    Some(TokContext::JOTag) => self.context.push(TokContext::BExpr),
                    Some(TokContext::JExpr) => self.context.push(TokContext::BTmpl),
                    _ => self.token_type_update_context(TokenType::BraceL, prev_type),
                }
                self.expr_allowed = true;
                return;
            } else if self.ty == TokenType::Slash && prev_type == TokenType::JsxTagStart {
                self.context.pop();
                // do not consider JSX expr -> JSX open tag -> ... anymore
                self.context.pop();
                self.context.push(TokContext::JCTag);
                self.expr_allowed = false;
                return;
            }
        }
        self.base_update_context(prev_type);
    }

    /// The `updateContext` overrides of `JSXParser.jsxTagStart` and `JSXParser.jsxTagEnd`. Called
    /// by the core for those token types.
    pub(crate) fn jsx_token_update_context(&mut self, ty: TokenType, prev_type: TokenType) {
        if ty == TokenType::JsxTagStart {
            // treat as beginning of JSX expression, then start the opening tag context
            self.context.push(TokContext::JExpr);
            self.context.push(TokContext::JOTag);
            self.expr_allowed = false;
        } else {
            let out = self.context.pop();
            if out == Some(TokContext::JOTag) && prev_type == TokenType::Slash
                || out == Some(TokContext::JCTag)
            {
                self.context.pop();
                self.expr_allowed = self.cur_context() == Some(TokContext::JExpr);
            } else {
                self.expr_allowed = true;
            }
        }
    }
}

/// The value of an entity reference.
enum Entity {
    /// A numeric reference (Java `codePointToString` of it).
    CodePoint(i32),
    /// A named reference.
    Char(u16),
}

/// The character of a named XHTML entity.
///
/// Port of com.semmle.jcorn.jsx.XHTMLEntities#ENTITIES, which is the HTML table except for the
/// Java key `'int'` (quotes included).
fn xhtml_entity(name: &[u16]) -> Option<u16> {
    if name.len() > 8 || !name.iter().all(|&c| c < 0x80) {
        return None;
    }
    let name: String = name.iter().map(|&c| char::from(c as u8)).collect();
    match name.as_str() {
        "int" => None,
        "'int'" => Some(0x222B),
        name => crate::html_entities::lookup(name),
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::parse_deep;
    use super::super::{Crash, SourceType};

    fn nest(open: &str, inner: &str, close: &str, n: usize) -> String {
        format!("x = {}{inner}{};", open.repeat(n), close.repeat(n))
    }

    /// JSX nesting as deep as Java parses with `-Xss16m` and a warm JIT (cold Java: 48,500
    /// elements, 10,000 attribute values, 7,500 expression containers).
    #[test]
    fn jsx_nesting_at_java_depth_parses() {
        for (what, src) in [
            ("elements", nest("<a>", "", "</a>", 67_462)),
            ("attribute values", nest("<a b=", "<a/>", " />", 26_326)),
            ("expression containers", nest("<a>{", "x", "}</a>", 30_417)),
        ] {
            assert_eq!(
                parse_deep(SourceType::Script, ".jsx", src),
                Ok(true),
                "{what}"
            );
        }
    }

    /// Nested elements recurse without passing through another guarded entry point.
    #[test]
    fn jsx_nesting_beyond_the_guard_fails_like_java() {
        let src = nest("<a>", "", "</a>", 2_000_000);
        assert_eq!(
            parse_deep(SourceType::Script, ".jsx", src),
            Err(Crash::StackOverflow)
        );
    }
}
