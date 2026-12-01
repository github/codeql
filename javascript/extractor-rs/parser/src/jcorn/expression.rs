//! Expression parsing.
//!
//! Port of the `expression.js` part of `com.semmle.jcorn.Parser`.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use codeql_js_ast::{
    ABinaryExpression, AFunctionExpression, ArrayExpression, AwaitExpression,
    ConditionalExpression, GeneratedCodeExpr, Identifier, InvokeExpression, JavaString, JsStr,
    LiteralKind, LiteralValue, MemberExpression, MetaProperty, MethodKind, NodeId, NodeKind,
    NodeType, ObjectExpression, ParenthesizedExpression, Position, PropertyKind,
    SequenceExpression, SourceLocation, SpreadElement, TaggedTemplateExpression, TemplateElement,
    Text, UnaryExpression, UpdateExpression, YieldExpression,
};

use super::input;
use super::token_type::TokenType;
use super::{PResult, Parser, TokVal};

/// Port of `com.semmle.jcorn.Parser.PropInfo`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PropInfo {
    init: bool,
    get: bool,
    set: bool,
}

impl PropInfo {
    fn is(self, kind: PropertyKind) -> bool {
        match kind {
            PropertyKind::Init => self.init,
            PropertyKind::Get => self.get,
            PropertyKind::Set => self.set,
        }
    }

    fn set(&mut self, kind: PropertyKind) {
        match kind {
            PropertyKind::Init => self.init = true,
            PropertyKind::Get => self.get = true,
            PropertyKind::Set => self.set = true,
        }
    }
}

/// The property names seen in an object literal (Java `Map<String, PropInfo> propHash`).
pub(crate) type PropHash = HashMap<Vec<u16>, PropInfo>;

/// Port of `com.semmle.jcorn.Parser.ParenthesisedExpressions`: information about a list of
/// expressions between parentheses.
#[derive(Clone, Debug)]
pub(crate) struct ParenthesisedExpressions {
    /// If non-zero, the location of a spread expression in the list.
    pub(crate) spread_start: usize,
    /// If non-zero, the location of a parenthesised expression in the list.
    pub(crate) inner_paren_start: usize,
    /// The start position (right after the opening parenthesis) of the list.
    pub(crate) start_loc: Position,
    /// The end position (before the closing parenthesis) of the list.
    pub(crate) end_loc: Position,
    pub(crate) expr_list: Vec<NodeId>,
    pub(crate) last_is_comma: bool,
}

/// Port of `com.semmle.jcorn.Parser.PropertyInfo`: information collected while parsing a property
/// or class member.
#[derive(Clone, Debug)]
pub(crate) struct PropertyInfo {
    pub(crate) key: Option<NodeId>,
    pub(crate) value: Option<NodeId>,
    /// `init`, `get`, `set`, `method` or `constructor`.
    pub(crate) kind: &'static str,
    pub(crate) computed: bool,
    pub(crate) method: bool,
    pub(crate) is_pattern: bool,
    pub(crate) is_generator: bool,
    pub(crate) is_async: bool,
    pub(crate) start_loc: Position,
}

impl PropertyInfo {
    pub(crate) fn new(is_pattern: bool, is_generator: bool, start_loc: Position) -> Self {
        PropertyInfo {
            key: None,
            value: None,
            kind: "init",
            computed: false,
            method: false,
            is_pattern,
            is_generator,
            is_async: false,
            start_loc,
        }
    }

    // Port of com.semmle.jcorn.Parser.PropertyInfo#getMethodKind.
    pub(crate) fn method_kind(&self) -> MethodKind {
        match self.kind {
            "constructor" => MethodKind::Constructor,
            "get" => MethodKind::Get,
            "set" => MethodKind::Set,
            "method" => MethodKind::Method,
            k => panic!(
                "java.lang.IllegalArgumentException: No enum constant com.semmle.js.ast.MethodDefinition.Kind.{}",
                k.to_uppercase()
            ),
        }
    }
}

/// Port of `Property.Kind.valueOf(StringUtil.uc(kind))` in the `Property` constructor.
pub(crate) fn property_kind(kind: &str) -> PropertyKind {
    match kind {
        "init" => PropertyKind::Init,
        "get" => PropertyKind::Get,
        "set" => PropertyKind::Set,
        k => panic!(
            "java.lang.IllegalArgumentException: No enum constant com.semmle.js.ast.Property.Kind.{}",
            k.to_uppercase()
        ),
    }
}

impl Parser {
    // ### Parser utilities (parseutil.js)

    /// Whether a statement is the directive `"use strict"`.
    ///
    /// Port of com.semmle.jcorn.Parser#isUseStrict.
    pub(crate) fn is_use_strict(&self, stmt: Option<NodeId>) -> bool {
        let Some(stmt) = stmt else { return false };
        if self.options.ecma_version < 5 {
            return false;
        }
        let NodeKind::ExpressionStatement(es) = self.ast.kind(stmt) else {
            return false;
        };
        let Some(NodeKind::Literal(lit)) = es.expression.map(|e| self.ast.kind(e)) else {
            return false;
        };
        let raw = lit.raw.map_or("", |r| self.ast.text(r));
        let units: Vec<u16> = raw.encode_utf16().collect();
        units.len() >= 2 && input::units_eq(&units[1..units.len() - 1], "use strict")
    }

    /// Consumes the current token if it has the given type.
    ///
    /// Port of com.semmle.jcorn.Parser#eat.
    pub(crate) fn eat(&mut self, ty: TokenType) -> PResult<bool> {
        if self.ty == ty {
            self.next()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Port of com.semmle.jcorn.Parser#isContextual.
    pub(crate) fn is_contextual(&self, name: &str) -> bool {
        self.ty == TokenType::Name && self.value_is(name)
    }

    /// Port of com.semmle.jcorn.Parser#eatContextual.
    pub(crate) fn eat_contextual(&mut self, name: &str) -> PResult<bool> {
        Ok(self.value_is(name) && self.eat(TokenType::Name)?)
    }

    /// Port of com.semmle.jcorn.Parser#expectContextual.
    pub(crate) fn expect_contextual(&mut self, name: &str) -> PResult<()> {
        if !self.eat_contextual(name)? {
            self.unexpected()?;
        }
        Ok(())
    }

    /// Whether a semicolon can be inserted at the current position.
    ///
    /// Port of com.semmle.jcorn.Parser#canInsertSemicolon.
    pub(crate) fn can_insert_semicolon(&self) -> bool {
        self.ty == TokenType::Eof
            || self.ty == TokenType::BraceR
            || input::contains_line_break(self.input.slice(self.last_tok_end, self.start))
    }

    /// Port of com.semmle.jcorn.Parser#insertSemicolon.
    pub(crate) fn insert_semicolon(&self) -> bool {
        self.can_insert_semicolon()
    }

    /// Consumes a semicolon, or fails if one cannot be inserted.
    ///
    /// Port of com.semmle.jcorn.Parser#semicolon.
    pub(crate) fn semicolon(&mut self) -> PResult<()> {
        if !self.eat(TokenType::Semi)? && !self.insert_semicolon() {
            self.unexpected()?;
        }
        Ok(())
    }

    /// Port of com.semmle.jcorn.Parser#afterTrailingComma.
    pub(crate) fn after_trailing_comma(
        &mut self,
        tok_type: TokenType,
        not_next: bool,
    ) -> PResult<bool> {
        if self.ty == tok_type {
            if !not_next {
                self.next()?;
            }
            return Ok(true);
        }
        Ok(false)
    }

    /// Port of com.semmle.jcorn.Parser#expect.
    pub(crate) fn expect(&mut self, ty: TokenType) -> PResult<()> {
        if !self.eat(ty)? {
            self.unexpected()?;
        }
        Ok(())
    }

    /// Raises an "Unexpected token" error at the current token.
    ///
    /// Port of `com.semmle.jcorn.Parser#unexpected()`.
    pub(crate) fn unexpected<T>(&mut self) -> PResult<T> {
        self.raise(self.start, "Unexpected token")
    }

    /// Port of com.semmle.jcorn.Parser#unexpected(Integer).
    pub(crate) fn unexpected_at<T>(&mut self, pos: usize) -> PResult<T> {
        self.raise(pos, "Unexpected token")
    }

    /// Port of com.semmle.jcorn.Parser#unexpected(Position).
    pub(crate) fn unexpected_loc<T>(&mut self, pos: Position) -> PResult<T> {
        self.raise_loc(pos, "Unexpected token")
    }

    /// Port of com.semmle.jcorn.Parser#checkYieldAwaitInDefaultParams.
    pub(crate) fn check_yield_await_in_default_params(&mut self) -> PResult<()> {
        if self.yield_pos > 0 && (self.await_pos == 0 || self.yield_pos < self.await_pos) {
            self.raise(self.yield_pos, "Yield expression cannot be a default value")?;
        }
        if self.await_pos > 0 {
            self.raise(self.await_pos, "Await expression cannot be a default value")?;
        }
        Ok(())
    }

    // ### Expression parsing (expression.js)

    /// Checks whether a property name clashes with an earlier one.
    ///
    /// Port of com.semmle.jcorn.Parser#checkPropClash.
    pub(crate) fn check_prop_clash(
        &mut self,
        prop: NodeId,
        prop_hash: &mut PropHash,
    ) -> PResult<()> {
        let Some(p) = self.ast.get::<codeql_js_ast::Property>(prop) else {
            return Ok(());
        };
        let (key, kind, computed, method) = (p.key, p.kind, p.computed, p.method);
        let shorthand = p.is_shorthand(&self.ast);
        if self.options.ecma_version >= 6 && (computed || method || shorthand) {
            return Ok(());
        }
        let Some(key) = key else {
            panic!("java.lang.NullPointerException");
        };
        let name: Vec<u16> = match self.ast.kind(key) {
            NodeKind::Identifier(_) | NodeKind::JSXIdentifier(_) => {
                self.ident_name(key).unwrap_or_default()
            }
            NodeKind::Literal(l) => match l.string_value(&self.ast) {
                Some(s) => s.utf16_units(),
                None => panic!("java.lang.NullPointerException"),
            },
            _ => return Ok(()),
        };
        if self.options.ecma_version >= 6 {
            if input::units_eq(&name, "__proto__") && kind == PropertyKind::Init {
                if prop_hash.contains_key(&name) {
                    self.raise_recoverable_node(key, "Redefinition of __proto__ property")?;
                }
                let mut pi = PropInfo::default();
                pi.set(PropertyKind::Init);
                prop_hash.insert(name, pi);
            }
            return Ok(());
        }
        let mut other = match prop_hash.get(&name) {
            Some(&other) => {
                let is_get_set = kind.is_accessor();
                if (self.strict || is_get_set) && other.is(kind) || !(is_get_set ^ other.init) {
                    self.raise_recoverable_node(key, "Redefinition of property")?;
                }
                other
            }
            None => PropInfo::default(),
        };
        other.set(kind);
        prop_hash.insert(name, other);
        Ok(())
    }

    /// Parses a full expression; `no_in` forbids the `in` operator (in `for` loop heads).
    ///
    /// Port of com.semmle.jcorn.Parser#parseExpression.
    pub(crate) fn parse_expression(&mut self, no_in: bool) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        let expr = self.parse_maybe_assign(no_in, false)?;
        self.parse_expression_rest(expr, start_loc, no_in)
    }

    /// Port of com.semmle.jcorn.Parser#parseExpressionRest.
    pub(crate) fn parse_expression_rest(
        &mut self,
        expr: NodeId,
        start_loc: Position,
        no_in: bool,
    ) -> PResult<NodeId> {
        if self.ty == TokenType::Comma {
            let mut expressions = vec![expr];
            while self.eat(TokenType::Comma)? {
                expressions.push(self.parse_maybe_assign(no_in, false)?);
            }
            return Ok(self.finish(
                start_loc,
                NodeKind::SequenceExpression(SequenceExpression { expressions }),
            ));
        }
        Ok(expr)
    }

    /// Continues parsing a full expression after its leading atom has been parsed.
    ///
    /// Port of com.semmle.jcorn.Parser#parseExpressionFromAtom.
    pub(crate) fn parse_expression_from_atom(
        &mut self,
        atom: NodeId,
        start_pos: usize,
        start_loc: Position,
        no_in: bool,
    ) -> PResult<NodeId> {
        let expr = self.parse_subscripts(atom, start_pos, start_loc, false)?;
        let expr = self.parse_maybe_unary_rest(expr, start_pos, start_loc, false)?;
        let expr = self.parse_expr_op(expr, start_pos, start_loc, -1, no_in)?;
        let expr = self.parse_maybe_conditional_rest(expr, start_loc, no_in)?;
        let expr = self.parse_maybe_assign_rest(expr, start_pos, start_loc, no_in, false)?;
        self.parse_expression_rest(expr, start_loc, no_in)
    }

    /// Parses an assignment expression; `after_left_parse` is Java's `AfterLeftParse` callback,
    /// which is only ever `this::parseParenItem`.
    ///
    /// Port of com.semmle.jcorn.Parser#parseMaybeAssign.
    pub(crate) fn base_parse_maybe_assign(
        &mut self,
        no_in: bool,
        after_left_parse: bool,
    ) -> PResult<NodeId> {
        if self.in_generator && self.is_contextual("yield") {
            return self.parse_yield();
        }
        let start_pos = self.start;
        let start_loc = self.start_loc;
        if self.ty == TokenType::ParenL || self.ty == TokenType::Name {
            self.potential_arrow_at = Some(self.start);
        }
        let left = self.parse_maybe_conditional(no_in)?;
        self.parse_maybe_assign_rest(left, start_pos, start_loc, no_in, after_left_parse)
    }

    /// Port of com.semmle.jcorn.Parser#parseMaybeAssignRest.
    pub(crate) fn parse_maybe_assign_rest(
        &mut self,
        left: NodeId,
        start_pos: usize,
        start_loc: Position,
        no_in: bool,
        after_left_parse: bool,
    ) -> PResult<NodeId> {
        let mut left = left;
        if after_left_parse {
            left = self.parse_paren_item(left, start_pos, start_loc)?;
        }
        if self.ty.is_assign() {
            let l = if self.ty == TokenType::Eq {
                self.to_assignable(Some(left), false)?.unwrap_or(left)
            } else {
                left
            };
            let operator = self.cur_value_text();
            self.check_lval(Some(l), false, None)?;
            self.next()?;
            let r = self.parse_maybe_assign(no_in, false)?;
            return Ok(self.finish(
                start_loc,
                NodeKind::AssignmentExpression(ABinaryExpression {
                    operator,
                    left: l,
                    right: r,
                }),
            ));
        }
        Ok(left)
    }

    /// The value of the current token as a [`Text`] (Java `String.valueOf(this.value)` for
    /// operators).
    pub(crate) fn cur_value_text(&mut self) -> Text {
        match self.value.clone() {
            TokVal::Src(s, e) => self.input.text(s, e),
            TokVal::None => self.static_text("null"),
            v => {
                let units = self.tok_val_units(&v);
                match self.ast.alloc_utf16(&units) {
                    JsStr::Text(t) => t,
                    JsStr::Utf16(_) => self.ast.alloc_text(&String::from_utf16_lossy(&units)),
                }
            }
        }
    }

    /// Parses a conditional (`?:`) expression.
    ///
    /// Port of com.semmle.jcorn.Parser#parseMaybeConditional.
    pub(crate) fn parse_maybe_conditional(&mut self, no_in: bool) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        let expr = self.parse_expr_ops(no_in)?;
        self.parse_maybe_conditional_rest(expr, start_loc, no_in)
    }

    /// Port of com.semmle.jcorn.Parser#parseMaybeConditionalRest.
    pub(crate) fn parse_maybe_conditional_rest(
        &mut self,
        expr: NodeId,
        start_loc: Position,
        no_in: bool,
    ) -> PResult<NodeId> {
        if self.eat(TokenType::Question)? {
            return self.parse_conditional_rest(no_in, start_loc, expr);
        }
        Ok(expr)
    }

    /// Port of com.semmle.jcorn.Parser#parseConditionalRest.
    pub(crate) fn base_parse_conditional_rest(
        &mut self,
        no_in: bool,
        start: Position,
        test: NodeId,
    ) -> PResult<NodeId> {
        let consequent = self.parse_maybe_assign(false, false)?;
        self.expect(TokenType::Colon)?;
        let alternate = self.parse_maybe_assign(no_in, false)?;
        Ok(self.finish(
            start,
            NodeKind::ConditionalExpression(ConditionalExpression {
                test: Some(test),
                consequent: Some(consequent),
                alternate: Some(alternate),
            }),
        ))
    }

    /// Starts the precedence parser.
    ///
    /// Port of com.semmle.jcorn.Parser#parseExprOps.
    pub(crate) fn parse_expr_ops(&mut self, no_in: bool) -> PResult<NodeId> {
        let start_pos = self.start;
        let start_loc = self.start_loc;
        let expr = self.parse_maybe_unary(false)?;
        self.parse_expr_op(expr, start_pos, start_loc, -1, no_in)
    }

    /// Parses binary operators with operator precedence parsing; `left` is the left-hand side.
    /// Java recurses for the tail call that continues with the combined node; this loops.
    ///
    /// Port of com.semmle.jcorn.Parser#parseExprOp.
    pub(crate) fn parse_expr_op(
        &mut self,
        mut left: NodeId,
        left_start_pos: usize,
        left_start_loc: Position,
        min_prec: i32,
        no_in: bool,
    ) -> PResult<NodeId> {
        loop {
            let prec = self.ty.binop();
            if prec != 0 && (!no_in || self.ty != TokenType::In) && prec > min_prec {
                let logical = self.ty == TokenType::LogicalOr || self.ty == TokenType::LogicalAnd;
                let op = self.cur_value_text();
                self.next()?;
                let start_pos = self.start;
                let start_loc = self.start_loc;
                let operand = self.parse_maybe_unary(false)?;
                let right = self.parse_expr_op(operand, start_pos, start_loc, prec, no_in)?;
                left =
                    self.build_binary(left_start_pos, left_start_loc, left, right, op, logical)?;
            } else {
                return Ok(left);
            }
        }
    }

    /// Port of com.semmle.jcorn.Parser#buildBinary.
    pub(crate) fn base_build_binary(
        &mut self,
        _start_pos: usize,
        start_loc: Position,
        left: NodeId,
        right: NodeId,
        op: Text,
        logical: bool,
    ) -> PResult<NodeId> {
        let data = ABinaryExpression {
            operator: op,
            left,
            right,
        };
        let kind = if logical {
            NodeKind::LogicalExpression(data)
        } else {
            NodeKind::BinaryExpression(data)
        };
        Ok(self.finish(start_loc, kind))
    }

    /// Parses unary operators, both prefix and postfix.
    ///
    /// Port of com.semmle.jcorn.Parser#parseMaybeUnary.
    pub(crate) fn parse_maybe_unary(&mut self, saw_unary: bool) -> PResult<NodeId> {
        self.guarded(|p| p.parse_maybe_unary_inner(saw_unary))
    }

    fn parse_maybe_unary_inner(&mut self, mut saw_unary: bool) -> PResult<NodeId> {
        let start_pos = self.start;
        let start_loc = self.start_loc;
        let expr;
        if (self.in_async || self.options.esnext && !self.in_function)
            && self.is_contextual("await")
        {
            expr = self.parse_await()?;
            saw_unary = true;
        } else if self.ty.is_prefix() {
            let operator = self.cur_value_text();
            let update = self.ty == TokenType::IncDec;
            self.next()?;
            let argument = self.parse_maybe_unary(true)?;
            let node = if update {
                NodeKind::UpdateExpression(UpdateExpression {
                    operator,
                    argument: Some(argument),
                    prefix: true,
                })
            } else {
                NodeKind::UnaryExpression(UnaryExpression {
                    operator,
                    argument: Some(argument),
                    prefix: true,
                })
            };
            let node = self.new_node(start_loc, node);
            if update {
                self.check_lval(Some(argument), false, None)?;
            } else if self.strict
                && self.ast.text(operator) == "delete"
                && self.ast.node_type(argument) == NodeType::Identifier
            {
                self.raise_recoverable_node(node, "Deleting local variable in strict mode")?;
            } else {
                saw_unary = true;
            }
            expr = self.finish_node(node);
        } else {
            let atom = self.parse_expr_subscripts()?;
            return self.parse_maybe_unary_rest(atom, start_pos, start_loc, saw_unary);
        }
        if !saw_unary && self.eat(TokenType::Starstar)? {
            let right = self.parse_maybe_unary(false)?;
            let op = self.static_text("**");
            self.build_binary(start_pos, start_loc, expr, right, op, false)
        } else {
            Ok(expr)
        }
    }

    /// Port of com.semmle.jcorn.Parser#parseMaybeUnaryRest.
    pub(crate) fn parse_maybe_unary_rest(
        &mut self,
        mut expr: NodeId,
        start_pos: usize,
        start_loc: Position,
        saw_unary: bool,
    ) -> PResult<NodeId> {
        while self.ty.is_postfix() && !self.can_insert_semicolon() {
            let operator = self.cur_value_text();
            let node = self.new_node(
                start_loc,
                NodeKind::UpdateExpression(UpdateExpression {
                    operator,
                    argument: Some(expr),
                    prefix: false,
                }),
            );
            self.check_lval(Some(expr), false, None)?;
            self.next()?;
            expr = self.finish_node(node);
        }
        if !saw_unary && self.eat(TokenType::Starstar)? {
            let right = self.parse_maybe_unary(false)?;
            let op = self.static_text("**");
            self.build_binary(start_pos, start_loc, expr, right, op, false)
        } else {
            Ok(expr)
        }
    }

    /// Parses call, dot, and `[]`-subscript expressions.
    ///
    /// Port of com.semmle.jcorn.Parser#parseExprSubscripts.
    pub(crate) fn parse_expr_subscripts(&mut self) -> PResult<NodeId> {
        let start_pos = self.start;
        let start_loc = self.start_loc;
        let expr = self.parse_expr_atom()?;
        let skip_arrow_subscripts = self.ast.node_type(expr) == NodeType::ArrowFunctionExpression
            && !self
                .input
                .slice_eq(self.last_tok_start, self.last_tok_end, ")");
        if skip_arrow_subscripts {
            return Ok(expr);
        }
        self.parse_subscripts(expr, start_pos, start_loc, false)
    }

    /// Port of com.semmle.jcorn.Parser#parseSubscripts.
    pub(crate) fn parse_subscripts(
        &mut self,
        mut base: NodeId,
        _start_pos: usize,
        start_loc: Position,
        no_calls: bool,
    ) -> PResult<NodeId> {
        loop {
            let (expr, more) = self.parse_subscript(base, start_loc, no_calls)?;
            if more {
                base = expr;
            } else {
                return Ok(expr);
            }
        }
    }

    /// Parses a single subscript; the flag tells whether more subscripts may follow.
    ///
    /// Port of com.semmle.jcorn.Parser#parseSubscript.
    pub(crate) fn base_parse_subscript(
        &mut self,
        base: NodeId,
        start_loc: Position,
        no_calls: bool,
    ) -> PResult<(NodeId, bool)> {
        let maybe_async_arrow = self.options.ecma_version >= 8
            && self.ast.node_type(base) == NodeType::Identifier
            && self.is_ident_named(Some(base), "async")
            && !self.can_insert_semicolon();
        let optional = self.eat(TokenType::QuestionDot)?;
        if self.eat(TokenType::BracketL)? {
            let property = self.parse_expression(false)?;
            let on_optional_chain = self.ast.is_on_optional_chain(optional, Some(base));
            let node = self.new_node(
                start_loc,
                NodeKind::MemberExpression(MemberExpression {
                    object: Some(base),
                    property: Some(property),
                    computed: true,
                    optional,
                    on_optional_chain,
                }),
            );
            self.expect(TokenType::BracketR)?;
            Ok((self.finish_node(node), true))
        } else if !no_calls && self.eat(TokenType::ParenL)? {
            let old_yield_pos = self.yield_pos;
            let old_await_pos = self.await_pos;
            self.yield_pos = 0;
            self.await_pos = 0;
            let expr_list =
                self.parse_expr_list(TokenType::ParenR, self.options.ecma_version >= 8, false)?;
            if maybe_async_arrow && self.should_parse_async_arrow()? {
                self.check_yield_await_in_default_params()?;
                self.yield_pos = old_yield_pos;
                self.await_pos = old_await_pos;
                let arrow = self.parse_arrow_expression(start_loc, expr_list, true)?;
                return Ok((arrow, false));
            }
            if old_yield_pos > 0 {
                self.yield_pos = old_yield_pos;
            }
            if old_await_pos > 0 {
                self.await_pos = old_await_pos;
            }
            let on_optional_chain = self.ast.is_on_optional_chain(optional, Some(base));
            let node = NodeKind::CallExpression(Box::new(InvokeExpression {
                callee: Some(base),
                type_arguments: Vec::new(),
                arguments: expr_list.into_iter().flatten().collect(),
                optional,
                on_optional_chain,
            }));
            Ok((self.finish(start_loc, node), true))
        } else if self.ty == TokenType::BackQuote {
            if self.ast.is_on_optional_chain(optional, Some(base)) {
                self.raise_node(
                    base,
                    "An optional chain may not be used in a tagged template expression.",
                )?;
            }
            let quasi = self.parse_template(true)?;
            let node = NodeKind::TaggedTemplateExpression(TaggedTemplateExpression {
                tag: Some(base),
                quasi: Some(quasi),
                type_arguments: Vec::new(),
            });
            Ok((self.finish(start_loc, node), true))
        } else if optional || self.eat(TokenType::Dot)? {
            let property = self.parse_ident(true)?;
            let on_optional_chain = self.ast.is_on_optional_chain(optional, Some(base));
            let node = NodeKind::MemberExpression(MemberExpression {
                object: Some(base),
                property: Some(property),
                computed: false,
                optional,
                on_optional_chain,
            });
            Ok((self.finish(start_loc, node), true))
        } else {
            Ok((base, false))
        }
    }

    /// Port of com.semmle.jcorn.Parser#shouldParseAsyncArrow.
    pub(crate) fn base_should_parse_async_arrow(&mut self) -> PResult<bool> {
        Ok(!self.can_insert_semicolon() && self.eat(TokenType::Arrow)?)
    }

    /// Parses an atomic expression.
    ///
    /// Port of com.semmle.jcorn.Parser#parseExprAtom.
    #[allow(clippy::too_many_lines)] // kept close to the Java
    pub(crate) fn base_parse_expr_atom(&mut self) -> PResult<NodeId> {
        use TokenType as T;
        let can_be_arrow = self.potential_arrow_at == Some(self.start);
        match self.ty {
            T::Super => {
                if !self.in_function {
                    self.raise(self.start, "'super' outside of function or class")?;
                }
                let node = self.new_node(self.start_loc, NodeKind::Super(codeql_js_ast::Super));
                self.next()?;
                Ok(self.finish_node(node))
            }
            T::This => {
                let node = self.new_node(
                    self.start_loc,
                    NodeKind::ThisExpression(codeql_js_ast::ThisExpression),
                );
                self.next()?;
                Ok(self.finish_node(node))
            }
            T::Pound => {
                let start_loc = self.start_loc;
                // there is only one case where this is valid, and that is "Ergonomic brand checks
                // for Private Fields", i.e. `#name in obj`.
                let id = self.parse_ident(true)?;
                if !self.value_is("in") {
                    self.unexpected_loc(start_loc)?;
                }
                self.parse_expr_op(id, self.start, start_loc, -1, false)
            }
            T::Name => {
                let start_loc = self.start_loc;
                let mut id = self.parse_ident(self.ty != T::Name)?;
                if self.options.ecma_version >= 8
                    && self.is_ident_named(Some(id), "async")
                    && !self.can_insert_semicolon()
                    && self.eat(T::Function)?
                {
                    return self.parse_function(start_loc, false, false, true);
                }
                if can_be_arrow && !self.can_insert_semicolon() {
                    if self.eat(T::Arrow)? {
                        return self.parse_arrow_expression(start_loc, vec![Some(id)], false);
                    }
                    if self.options.ecma_version >= 8
                        && self.is_ident_named(Some(id), "async")
                        && self.ty == T::Name
                    {
                        id = self.parse_ident(false)?;
                        if self.can_insert_semicolon() || !self.eat(T::Arrow)? {
                            self.unexpected()?;
                        }
                        return self.parse_arrow_expression(start_loc, vec![Some(id)], true);
                    }
                }
                Ok(id)
            }
            T::Regexp | T::Num | T::String | T::Bigint => {
                let value = self.value.clone();
                self.parse_literal(self.ty, &value)
            }
            T::Null | T::True | T::False => {
                let value = match self.ty {
                    T::Null => LiteralValue::Null,
                    t => LiteralValue::Boolean(t == T::True),
                };
                let keyword = self.ty.keyword().unwrap_or_default();
                let source = self.static_text(keyword);
                let loc = self.ast.alloc_loc(SourceLocation {
                    source: Some(source),
                    start: self.start_loc,
                    end: None,
                });
                let kind = literal_kind(self.ty);
                let lit = self.ast.make_literal(loc, kind, value);
                let node = self.ast.alloc(loc, NodeKind::Literal(lit));
                self.next()?;
                Ok(self.finish_node(node))
            }
            T::ParenL => self.parse_paren_and_distinguish_expression(can_be_arrow),
            T::BracketL => {
                let start_loc = self.start_loc;
                self.next()?;
                let elements = self.parse_expr_list(T::BracketR, true, true)?;
                Ok(self.finish(
                    start_loc,
                    NodeKind::ArrayExpression(ArrayExpression { elements }),
                ))
            }
            T::BraceL => self.parse_obj(false),
            T::Function => {
                let start_loc = self.start_loc;
                self.next()?;
                self.parse_function(start_loc, false, false, false)
            }
            T::Class => self.parse_class(self.start_loc, false),
            T::New => self.parse_new(),
            T::BackQuote => self.parse_template(false),
            T::GeneratedCodeDelimiterEjs => {
                let opening = match self.value {
                    TokVal::Src(s, e) => self.input.str(s, e).to_owned(),
                    _ => String::new(),
                };
                self.parse_generated_code_expr(self.start_loc, &opening, "%>")
            }
            _ => self.unexpected(),
        }
    }

    /// Port of com.semmle.jcorn.Parser#parseLiteral.
    pub(crate) fn parse_literal(
        &mut self,
        token_type: TokenType,
        value: &TokVal,
    ) -> PResult<NodeId> {
        let source = self.input.text(self.start, self.end);
        let loc = self.ast.alloc_loc(SourceLocation {
            source: Some(source),
            start: self.start_loc,
            end: None,
        });
        let value = match value {
            TokVal::None => LiteralValue::Null,
            TokVal::Num(d) => LiteralValue::Double(*d),
            v => LiteralValue::String(self.tok_val_str(v)),
        };
        let lit = self.ast.make_literal(loc, literal_kind(token_type), value);
        let node = self.ast.alloc(loc, NodeKind::Literal(lit));
        self.next()?;
        Ok(self.finish_node(node))
    }

    /// Port of com.semmle.jcorn.Parser#parseParenExpression.
    pub(crate) fn parse_paren_expression(&mut self) -> PResult<NodeId> {
        self.expect(TokenType::ParenL)?;
        let val = self.parse_expression(false)?;
        self.expect(TokenType::ParenR)?;
        Ok(val)
    }

    /// Port of com.semmle.jcorn.Parser#parseParenAndDistinguishExpression.
    pub(crate) fn base_parse_paren_and_distinguish_expression(
        &mut self,
        can_be_arrow: bool,
    ) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        let val;
        if self.options.ecma_version >= 6 {
            self.next()?;
            let old_yield_pos = self.yield_pos;
            let old_await_pos = self.await_pos;
            let paren_exprs = self.parse_parenthesised_expressions()?;
            if can_be_arrow && !self.can_insert_semicolon() && self.eat(TokenType::Arrow)? {
                self.check_yield_await_in_default_params()?;
                if paren_exprs.inner_paren_start != 0 {
                    self.unexpected_at(paren_exprs.inner_paren_start)?;
                }
                self.yield_pos = old_yield_pos;
                self.await_pos = old_await_pos;
                return self.parse_paren_arrow_list(start_loc, paren_exprs.expr_list);
            }
            if paren_exprs.expr_list.is_empty() || paren_exprs.last_is_comma {
                self.unexpected_at(self.last_tok_start)?;
            }
            if paren_exprs.spread_start != 0 {
                self.unexpected_at(paren_exprs.spread_start)?;
            }
            if old_yield_pos > 0 {
                self.yield_pos = old_yield_pos;
            }
            if old_await_pos > 0 {
                self.await_pos = old_await_pos;
            }
            if paren_exprs.expr_list.len() > 1 {
                let node = self.new_node(
                    paren_exprs.start_loc,
                    NodeKind::SequenceExpression(SequenceExpression {
                        expressions: paren_exprs.expr_list,
                    }),
                );
                val = self.finish_node_at(node, paren_exprs.end_loc);
            } else {
                val = paren_exprs.expr_list[0];
            }
        } else {
            val = self.parse_paren_expression()?;
        }
        if self.options.preserve_parens {
            Ok(self.finish(
                start_loc,
                NodeKind::ParenthesizedExpression(ParenthesizedExpression {
                    expression: Some(val),
                }),
            ))
        } else {
            Ok(val)
        }
    }

    /// Port of com.semmle.jcorn.Parser#parseParenthesisedExpressions.
    pub(crate) fn base_parse_parenthesised_expressions(
        &mut self,
    ) -> PResult<ParenthesisedExpressions> {
        let allow_trailing_comma = self.options.ecma_version >= 8;
        let mut paren_exprs = ParenthesisedExpressions {
            spread_start: 0,
            inner_paren_start: 0,
            start_loc: self.start_loc,
            end_loc: self.start_loc,
            expr_list: Vec::new(),
            last_is_comma: false,
        };
        let mut first = true;
        self.yield_pos = 0;
        self.await_pos = 0;
        while self.ty != TokenType::ParenR {
            if first {
                first = false;
            } else {
                self.expect(TokenType::Comma)?;
            }
            if !self.parse_parenthesised_expression(
                allow_trailing_comma,
                &mut paren_exprs,
                first,
            )? {
                break;
            }
        }
        paren_exprs.end_loc = self.start_loc;
        self.expect(TokenType::ParenR)?;
        Ok(paren_exprs)
    }

    /// Parses one expression of a parenthesised list; returns whether more may follow.
    ///
    /// Port of com.semmle.jcorn.Parser#parseParenthesisedExpression.
    pub(crate) fn base_parse_parenthesised_expression(
        &mut self,
        allow_trailing_comma: bool,
        paren_exprs: &mut ParenthesisedExpressions,
        _first: bool,
    ) -> PResult<bool> {
        if allow_trailing_comma && self.after_trailing_comma(TokenType::ParenR, true)? {
            paren_exprs.last_is_comma = true;
            return Ok(false);
        } else if self.ty == TokenType::Ellipsis {
            paren_exprs.spread_start = self.start;
            let rest = self.parse_rest()?;
            // Java passes -1 and null as the start, which no override reads.
            let item = self.parse_paren_item(rest, usize::MAX, Position::default())?;
            paren_exprs.expr_list.push(item);
            self.eat(TokenType::Comma)?;
            return Ok(false);
        }
        if self.ty == TokenType::ParenL && paren_exprs.inner_paren_start == 0 {
            paren_exprs.inner_paren_start = self.start;
        }
        let e = self.parse_maybe_assign(false, true)?;
        paren_exprs.expr_list.push(e);
        Ok(true)
    }

    /// Port of com.semmle.jcorn.Parser#parseParenItem.
    #[allow(clippy::unused_self, clippy::needless_pass_by_ref_mut)] // overridable hook
    pub(crate) fn base_parse_paren_item(
        &mut self,
        left: NodeId,
        _start_pos: usize,
        _start_loc: Position,
    ) -> PResult<NodeId> {
        Ok(left)
    }

    /// Port of com.semmle.jcorn.Parser#parseParenArrowList.
    pub(crate) fn parse_paren_arrow_list(
        &mut self,
        start_loc: Position,
        expr_list: Vec<NodeId>,
    ) -> PResult<NodeId> {
        self.parse_arrow_expression(start_loc, expr_list.into_iter().map(Some).collect(), false)
    }

    /// Parses a `new` expression.
    ///
    /// Port of com.semmle.jcorn.Parser#parseNew.
    pub(crate) fn base_parse_new(&mut self) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        let meta = self.parse_ident(true)?;
        if self.options.ecma_version >= 6 && self.eat(TokenType::Dot)? {
            let property = self.parse_ident(true)?;
            if !self.is_ident_named(Some(property), "target") {
                self.raise_recoverable_node(
                    property,
                    "The only valid meta property for new is new.target",
                )?;
            }
            if !self.in_function {
                self.raise_recoverable_node(meta, "new.target can only be used in functions")?;
            }
            return Ok(self.finish(
                start_loc,
                NodeKind::MetaProperty(MetaProperty {
                    meta: Some(meta),
                    property: Some(property),
                }),
            ));
        }
        let inner_start_pos = self.start;
        let inner_start_loc = self.start_loc;
        let atom = self.parse_expr_atom()?;
        let callee = self.parse_subscripts(atom, inner_start_pos, inner_start_loc, true)?;
        if self.ast.is_on_optional_chain(false, Some(callee)) {
            self.raise_node(
                callee,
                "An optional chain may not be used in a `new` expression.",
            )?;
        }
        self.parse_new_arguments(start_loc, callee)
    }

    /// Port of com.semmle.jcorn.Parser#parseNewArguments.
    pub(crate) fn base_parse_new_arguments(
        &mut self,
        start_loc: Position,
        callee: NodeId,
    ) -> PResult<NodeId> {
        let arguments = if self.eat(TokenType::ParenL)? {
            self.parse_expr_list(TokenType::ParenR, self.options.ecma_version >= 8, false)?
                .into_iter()
                .flatten()
                .collect()
        } else {
            Vec::new()
        };
        Ok(self.finish(
            start_loc,
            NodeKind::NewExpression(Box::new(InvokeExpression {
                callee: Some(callee),
                type_arguments: Vec::new(),
                arguments,
                optional: false,
                on_optional_chain: false,
            })),
        ))
    }

    /// Port of com.semmle.jcorn.Parser#parseTemplateElement.
    fn parse_template_element(&mut self, is_tagged: bool) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        let raw: Text;
        let cooked: Option<JsStr>;
        if self.ty == TokenType::InvalidTemplate {
            if !is_tagged {
                self.raise_recoverable(
                    self.start,
                    "Bad escape sequence in untagged template literal",
                )?;
            }
            raw = match self.tok_val_str(&self.value.clone()) {
                JsStr::Text(t) => t,
                JsStr::Utf16(_) => unreachable!("source slices are well-formed"),
            };
            cooked = None;
        } else {
            let units = self.input.slice(self.start, self.end);
            raw = if units.contains(&13) {
                let mut normalized = Vec::with_capacity(units.len());
                let mut i = 0;
                while i < units.len() {
                    if units[i] == 13 {
                        normalized.push(10);
                        if units.get(i + 1) == Some(&10) {
                            i += 1;
                        }
                    } else {
                        normalized.push(units[i]);
                    }
                    i += 1;
                }
                let s = String::from_utf16_lossy(&normalized);
                self.ast.alloc_text(&s)
            } else {
                self.input.text(self.start, self.end)
            };
            cooked = Some(self.tok_val_str(&self.value.clone()));
        }
        self.next()?;
        let tail = self.ty == TokenType::BackQuote;
        Ok(self.finish(
            start_loc,
            NodeKind::TemplateElement(TemplateElement { cooked, raw, tail }),
        ))
    }

    /// Parses a template literal.
    ///
    /// Port of com.semmle.jcorn.Parser#parseTemplate.
    pub(crate) fn parse_template(&mut self, is_tagged: bool) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        self.next()?;
        let mut expressions = Vec::new();
        let mut cur_elt = self.parse_template_element(is_tagged)?;
        let mut quasis = vec![cur_elt];
        while !self.is_tail(cur_elt) {
            self.expect(TokenType::DollarBraceL)?;
            expressions.push(self.parse_expression(false)?);
            self.expect(TokenType::BraceR)?;
            cur_elt = self.parse_template_element(is_tagged)?;
            quasis.push(cur_elt);
        }
        self.next()?;
        let loc = self.loc_at(start_loc);
        let lit = self.ast.make_template_literal(expressions, quasis);
        Ok(self.finish_with_loc(loc, NodeKind::TemplateLiteral(Box::new(lit))))
    }

    fn is_tail(&self, elt: NodeId) -> bool {
        matches!(self.ast.kind(elt), NodeKind::TemplateElement(te) if te.tail)
    }

    /// Parses an object literal or binding pattern.
    ///
    /// Port of com.semmle.jcorn.Parser#parseObj.
    pub(crate) fn parse_obj(&mut self, is_pattern: bool) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        if !is_pattern
            && self.options.allow_generated_code_exprs
            && self.input.char_at(self.pos) == '{' as i32
        {
            // Parse mustache-style placeholder expression: {{ ... }} or {{{ ... }}}
            return if self.input.char_at(self.pos + 1) == '{' as i32 {
                self.parse_generated_code_expr(start_loc, "{{{", "}}}")
            } else {
                self.parse_generated_code_expr(start_loc, "{{", "}}")
            };
        }
        let mut first = true;
        let mut prop_hash = PropHash::new();
        let mut properties = Vec::new();
        self.next()?; // skip '{'
        while !self.eat(TokenType::BraceR)? {
            if !first {
                self.expect(TokenType::Comma)?;
                if self.after_trailing_comma(TokenType::BraceR, false)? {
                    break;
                }
            } else {
                first = false;
            }
            let prop = self.parse_property(is_pattern, &mut prop_hash)?;
            properties.push(self.finish_node(prop));
        }
        let loc = self.loc_at(start_loc);
        let kind = if is_pattern {
            NodeKind::ObjectPattern(Box::new(self.ast.make_object_pattern(properties)))
        } else {
            NodeKind::ObjectExpression(ObjectExpression { properties })
        };
        Ok(self.finish_with_loc(loc, kind))
    }

    /// Emits a token from the current position up to `end_of_token`; returns its source range.
    ///
    /// Port of com.semmle.jcorn.Parser#generateTokenEndingAt.
    fn generate_token_ending_at(
        &mut self,
        end_of_token: usize,
        token_type: TokenType,
    ) -> (usize, usize) {
        self.last_tok_end = self.end;
        self.last_tok_start = self.start;
        self.last_tok_end_loc = Some(self.end_loc);
        self.last_tok_start_loc = Some(self.start_loc);
        self.start = self.pos;
        self.start_loc = self.cur_position();
        self.pos = end_of_token;
        self.finish_token(token_type);
        (self.start, self.end)
    }

    /// Parses a generated-code placeholder; the current token is the opening delimiter.
    ///
    /// Port of com.semmle.jcorn.Parser#parseGeneratedCodeExpr.
    pub(crate) fn parse_generated_code_expr(
        &mut self,
        start_loc: Position,
        opening_delimiter: &str,
        closing_delimiter: &str,
    ) -> PResult<NodeId> {
        // Emit a token for what's left of the opening delimiter, if there are any remaining
        // characters
        let start_of_body = start_loc.offset as usize + opening_delimiter.len();
        if self.pos != start_of_body {
            self.generate_token_ending_at(start_of_body, TokenType::GeneratedCodeDelimiter);
        }
        // Emit a token for the generated code body
        let Some(end_of_body) = self.input.index_of(closing_delimiter, start_of_body) else {
            return self.unexpected_loc(start_loc);
        };
        let (body_start, body_end) =
            self.generate_token_ending_at(end_of_body, TokenType::GeneratedCodeExpr);
        // Emit a token for the closing delimiter
        self.generate_token_ending_at(
            end_of_body + closing_delimiter.len(),
            TokenType::GeneratedCodeDelimiter,
        );
        self.next()?; // produce lookahead token
        let body = self.input.text(body_start, body_end);
        let opening_delimiter = self.ast.alloc_text(opening_delimiter);
        let closing_delimiter = self.ast.alloc_text(closing_delimiter);
        Ok(self.finish(
            start_loc,
            NodeKind::GeneratedCodeExpr(GeneratedCodeExpr {
                opening_delimiter,
                closing_delimiter,
                body,
            }),
        ))
    }

    /// Parses a property of an object literal or pattern (unfinished).
    ///
    /// Port of com.semmle.jcorn.Parser#parseProperty.
    pub(crate) fn base_parse_property(
        &mut self,
        is_pattern: bool,
        prop_hash: &mut PropHash,
    ) -> PResult<NodeId> {
        let prop_start_loc = self.start_loc;
        let mut is_generator = false;
        if self.options.ecma_version >= 6 && !is_pattern {
            is_generator = self.eat(TokenType::Star)?;
        }
        let mut pi = PropertyInfo::new(is_pattern, is_generator, prop_start_loc);
        self.parse_property_name(&mut pi)?;
        if !is_pattern && self.options.ecma_version >= 8 && !is_generator && self.is_async_prop(&pi)
        {
            pi.is_async = true;
            pi.is_generator = self.eat(TokenType::Star)?;
            self.parse_property_name(&mut pi)?;
        } else {
            pi.is_async = false;
        }
        self.parse_property_value(&mut pi)?;
        let loc = self.loc_at(pi.start_loc);
        let prop = self.ast.make_property(
            pi.key,
            pi.value,
            property_kind(pi.kind),
            pi.computed,
            pi.method,
        );
        let prop = self.ast.alloc(loc, NodeKind::Property(Box::new(prop)));
        self.check_prop_clash(prop, prop_hash)?;
        Ok(prop)
    }

    // Port of com.semmle.jcorn.Parser#isAsyncProp.
    pub(crate) fn is_async_prop(&self, pi: &PropertyInfo) -> bool {
        use TokenType as T;
        !pi.computed
            && self.is_plain_ident(pi.key)
            && self.is_ident_named(pi.key, "async")
            && (matches!(
                self.ty,
                T::Name | T::Num | T::String | T::BracketL | T::Star
            ) || self.ty.keyword().is_some())
            && !self.can_insert_semicolon()
    }

    /// Java `node instanceof Identifier`.
    pub(crate) fn is_plain_ident(&self, id: Option<NodeId>) -> bool {
        id.is_some_and(|id| self.ast.get::<Identifier>(id).is_some())
    }

    /// Port of com.semmle.jcorn.Parser#parsePropertyValue.
    pub(crate) fn base_parse_property_value(&mut self, pi: &mut PropertyInfo) -> PResult<()> {
        if (pi.is_generator || pi.is_async) && self.ty == TokenType::Colon {
            self.unexpected()?;
        }
        if self.eat(TokenType::Colon)? {
            pi.value = Some(if pi.is_pattern {
                self.parse_maybe_default(self.start_loc, None)?
            } else {
                self.parse_maybe_assign(false, false)?
            });
            pi.kind = "init";
        } else if self.options.ecma_version >= 6 && self.ty == TokenType::ParenL {
            if pi.is_pattern {
                self.unexpected()?;
            }
            pi.kind = "init";
            pi.method = true;
            pi.value = Some(self.parse_method(pi.is_generator, pi.is_async)?);
        } else if self.options.ecma_version >= 5
            && !pi.computed
            && !pi.is_pattern
            && self.is_plain_ident(pi.key)
            && (self.is_ident_named(pi.key, "get") || self.is_ident_named(pi.key, "set"))
            && (self.ty != TokenType::Comma
                && self.ty != TokenType::BraceR
                && self.ty != TokenType::Eq)
        {
            if pi.is_generator || pi.is_async || pi.is_pattern {
                self.unexpected()?;
            }
            pi.kind = if self.is_ident_named(pi.key, "get") {
                "get"
            } else {
                "set"
            };
            let mut pi2 = PropertyInfo::new(false, false, self.start_loc);
            self.parse_property_name(&mut pi2)?;
            pi.key = pi2.key;
            pi.computed = pi2.computed;
            let value = self.parse_method(false, false)?;
            pi.value = Some(value);
            self.check_accessor_params(pi.kind, value)?;
        } else if self.options.ecma_version >= 6 && !pi.computed && self.is_plain_ident(pi.key) {
            let key = pi.key.unwrap_or_else(|| unreachable!());
            let name = self.ident_name(key).unwrap_or_default();
            let name_str = String::from_utf16_lossy(&name);
            let reserved = if self.strict {
                self.reserved_words_strict
            } else {
                self.reserved_words
            };
            if self.keywords.contains_units(&name)
                || reserved.contains_units(&name)
                || (self.in_generator && name_str == "yield")
                || (self.in_async && name_str == "await")
            {
                self.raise_recoverable_node(
                    key,
                    format!("'{name_str}' can not be used as shorthand property"),
                )?;
            }
            pi.kind = "init";
            if pi.is_pattern || self.ty == TokenType::Eq {
                pi.value = Some(self.parse_maybe_default(pi.start_loc, Some(key))?);
            } else {
                pi.value = Some(key);
            }
        } else {
            self.unexpected()?;
        }
        Ok(())
    }

    /// The getter/setter parameter checks of `parsePropertyValue` and `parseClassPropertyBody`.
    pub(crate) fn check_accessor_params(&mut self, kind: &str, function: NodeId) -> PResult<()> {
        let param_count = usize::from(kind != "get");
        let (raw_params, has_rest) = match self.ast.function(function) {
            Some(f) => (f.raw_params.clone(), f.rest.is_some()),
            None => panic!(
                "java.lang.ClassCastException: class {} cannot be cast to class com.semmle.js.ast.FunctionExpression",
                self.ast.node_type(function).java_class()
            ),
        };
        if raw_params.len() != param_count {
            if kind == "get" {
                self.raise_recoverable_node(function, "getter should have no params")?;
            } else {
                self.raise_recoverable_node(function, "setter should have exactly one param")?;
            }
        }
        if kind == "set" && has_rest {
            let Some(&last) = raw_params.last() else {
                panic!("java.lang.IndexOutOfBoundsException: Index -1 out of bounds for length 0");
            };
            self.raise_recoverable_node(last, "Setter cannot use rest params")?;
        }
        Ok(())
    }

    /// Port of com.semmle.jcorn.Parser#parsePropertyName.
    pub(crate) fn base_parse_property_name(&mut self, result: &mut PropertyInfo) -> PResult<()> {
        if self.options.ecma_version >= 6 && self.eat(TokenType::BracketL)? {
            result.key = Some(self.parse_maybe_assign(false, false)?);
            result.computed = true;
            self.expect(TokenType::BracketR)?;
            return Ok(());
        }
        if self.ty == TokenType::Num || self.ty == TokenType::String {
            result.key = Some(self.parse_expr_atom()?);
        } else {
            result.key = Some(self.parse_ident(true)?);
        }
        Ok(())
    }

    /// Parses an object or class method.
    ///
    /// Port of com.semmle.jcorn.Parser#parseMethod.
    pub(crate) fn parse_method(&mut self, is_generator: bool, is_async: bool) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        let old_in_gen = self.in_generator;
        let old_in_async = self.in_async;
        let old_yield_pos = self.yield_pos;
        let old_await_pos = self.await_pos;
        self.in_generator = is_generator;
        self.in_async = is_async;
        self.yield_pos = 0;
        self.await_pos = 0;
        self.expect(TokenType::ParenL)?;
        let params =
            self.parse_binding_list(TokenType::ParenR, false, self.options.ecma_version >= 8)?;
        self.check_yield_await_in_default_params()?;
        let generator = self.options.ecma_version >= 6 && is_generator;
        let body = self.parse_function_body(None, &params, false)?;
        self.in_generator = old_in_gen;
        self.in_async = old_in_async;
        self.yield_pos = old_yield_pos;
        self.await_pos = old_await_pos;
        let mut function = self
            .ast
            .make_function(params.into_iter().flatten().collect());
        function.body = Some(body);
        function.generator = generator;
        function.is_async = is_async;
        Ok(self.finish(
            start_loc,
            NodeKind::FunctionExpression(Box::new(AFunctionExpression { function })),
        ))
    }

    /// Parses an arrow function with the given parameters.
    ///
    /// Port of com.semmle.jcorn.Parser#parseArrowExpression.
    pub(crate) fn parse_arrow_expression(
        &mut self,
        start_loc: Position,
        raw_params: Vec<Option<NodeId>>,
        is_async: bool,
    ) -> PResult<NodeId> {
        let old_in_gen = self.in_generator;
        let old_in_async = self.in_async;
        let old_yield_pos = self.yield_pos;
        let old_await_pos = self.await_pos;
        self.in_generator = false;
        self.in_async = is_async;
        self.yield_pos = 0;
        self.await_pos = 0;
        let params = self.to_assignable_list(raw_params, true)?;
        let body = self.parse_function_body(None, &params, true)?;
        self.in_generator = old_in_gen;
        self.in_async = old_in_async;
        self.yield_pos = old_yield_pos;
        self.await_pos = old_await_pos;
        let mut function = self.ast.make_function(nonnull_params(params));
        function.body = Some(body);
        function.generator = false;
        function.is_async = is_async;
        Ok(self.finish(
            start_loc,
            NodeKind::ArrowFunctionExpression(Box::new(AFunctionExpression { function })),
        ))
    }

    /// Parses a function body and checks the parameters.
    ///
    /// Port of com.semmle.jcorn.Parser#parseFunctionBody.
    pub(crate) fn base_parse_function_body(
        &mut self,
        id: Option<NodeId>,
        params: &[Option<NodeId>],
        is_arrow_function: bool,
    ) -> PResult<NodeId> {
        let is_expression = is_arrow_function && self.ty != TokenType::BraceL;
        let body = if is_expression {
            self.parse_maybe_assign(false, false)?
        } else {
            // Start a new scope with regard to labels and the `inFunction` flag (restore them to
            // their old value afterwards).
            let old_in_func = self.in_function;
            let old_labels = std::mem::take(&mut self.labels);
            self.in_function = true;
            let body = self.parse_block(true);
            self.in_function = old_in_func;
            self.labels = old_labels;
            body?
        };
        // If this is a strict mode function, verify that argument names are not repeated, and it
        // does not try to bind the words `eval` or `arguments`.
        let mut use_strict = None;
        if !is_expression
            && let NodeKind::BlockStatement(b) = self.ast.kind(body)
            && let Some(&first) = b.body.first()
            && self.is_use_strict(Some(first))
        {
            use_strict = Some(first);
        }
        if let Some(us) = use_strict
            && self.options.ecma_version >= 7
            && !self.is_simple_param_list(params)
        {
            self.raise_recoverable_node(
                us,
                "Illegal 'use strict' directive in function with non-simple parameter list",
            )?;
        }
        if self.strict || use_strict.is_some() {
            let old_strict = self.strict;
            self.strict = true;
            let r = (|| {
                if let Some(id) = id {
                    self.check_lval(Some(id), true, None)?;
                }
                self.check_params(params)
            })();
            self.strict = old_strict;
            r?;
        } else if is_arrow_function || !self.is_simple_param_list(params) {
            self.check_params(params)?;
        }
        Ok(body)
    }

    fn is_simple_param_list(&self, params: &[Option<NodeId>]) -> bool {
        params
            .iter()
            .all(|p| p.is_some_and(|p| self.ast.get::<Identifier>(p).is_some()))
    }

    /// Checks function parameters for disallowed patterns and duplicates.
    ///
    /// Port of com.semmle.jcorn.Parser#checkParams.
    pub(crate) fn check_params(&mut self, params: &[Option<NodeId>]) -> PResult<()> {
        let mut name_hash: HashSet<Vec<u16>> = HashSet::new();
        for &param in params {
            self.check_lval(param, true, Some(&mut name_hash))?;
        }
        Ok(())
    }

    /// Parses a comma-separated list of expressions up to `close`; with `allow_empty`, omitted
    /// elements are `None`.
    ///
    /// Port of com.semmle.jcorn.Parser#parseExprList.
    pub(crate) fn parse_expr_list(
        &mut self,
        close: TokenType,
        allow_trailing_comma: bool,
        allow_empty: bool,
    ) -> PResult<Vec<Option<NodeId>>> {
        let mut elts = Vec::new();
        let mut first = true;
        while !self.eat(close)? {
            if !first {
                self.expect(TokenType::Comma)?;
                if allow_trailing_comma && self.after_trailing_comma(close, false)? {
                    break;
                }
            } else {
                first = false;
            }
            let elt = if allow_empty && self.ty == TokenType::Comma {
                None
            } else if self.ty == TokenType::Ellipsis {
                let spread = self.parse_spread()?;
                Some(self.process_expr_list_item(spread)?)
            } else {
                let e = self.parse_maybe_assign(false, false)?;
                Some(self.process_expr_list_item(e)?)
            };
            elts.push(elt);
        }
        Ok(elts)
    }

    /// Port of com.semmle.jcorn.Parser#processExprListItem.
    #[allow(clippy::unused_self, clippy::needless_pass_by_ref_mut)] // overridable hook
    pub(crate) fn base_process_expr_list_item(&mut self, e: NodeId) -> PResult<NodeId> {
        Ok(e)
    }

    /// Parses an identifier; if `liberal`, keywords are accepted (property names).
    ///
    /// Port of com.semmle.jcorn.Parser#parseIdent.
    pub(crate) fn parse_ident(&mut self, liberal: bool) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        let is_private_field = liberal && self.eat(TokenType::Pound)?;
        // AllowReserved.NEVER is never configured, so `liberal` stays as it is.
        let name: Rc<[u16]>;
        let mut name_text: Option<JsStr> = None;
        if self.ty == TokenType::Name {
            let value = self.value.clone();
            let reserved = if self.strict {
                self.reserved_words_strict
            } else {
                self.reserved_words
            };
            if !liberal
                && reserved.contains_units(&self.tok_val_slice(&value))
                && (self.options.ecma_version >= 6
                    || !self
                        .input
                        .slice(self.start, self.end)
                        .contains(&u16::from(b'\\')))
            {
                let msg = JavaString::from("The keyword '")
                    .concat(&JavaString::from_utf16(&self.tok_val_slice(&value)))
                    .concat(&JavaString::from("' is reserved"));
                self.raise_recoverable(self.start, msg)?;
            }
            if !liberal && !is_private_field && self.in_generator && self.value_is("yield") {
                self.raise_recoverable(
                    self.start,
                    "Can not use 'yield' as identifier inside a generator",
                )?;
            }
            if !liberal && !is_private_field && self.in_async && self.value_is("await") {
                self.raise_recoverable(
                    self.start,
                    "Can not use 'await' as identifier inside an async function",
                )?;
            }
            if is_private_field {
                name = self.tok_val_slice(&value).into_owned().into();
            } else {
                name_text = Some(self.tok_val_str(&value));
                name = Rc::from([]);
            }
        } else if let Some(keyword) = self.ty.keyword() {
            if !liberal {
                self.raise_recoverable(
                    self.start,
                    format!("Cannot use keyword '{keyword}' as an identifier."),
                )?;
            }
            if !is_private_field {
                name_text = Some(JsStr::Text(self.static_text(keyword)));
            }
            name = keyword.encode_utf16().collect();
        } else {
            return self.unexpected();
        }
        self.next()?;
        let name = if let Some(t) = name_text {
            t
        } else {
            if !self.in_class {
                self.raise_recoverable(self.start, "Cannot use private fields outside a class")?;
            }
            let mut units = vec![u16::from(b'#')];
            units.extend_from_slice(&name);
            self.ast.alloc_utf16(&units)
        };
        Ok(self.finish(start_loc, NodeKind::Identifier(Identifier { name })))
    }

    /// Parses a `yield` expression inside a generator.
    ///
    /// Port of com.semmle.jcorn.Parser#parseYield.
    pub(crate) fn parse_yield(&mut self) -> PResult<NodeId> {
        if self.await_pos == 0 {
            self.await_pos = self.start;
        }
        let start_loc = self.start_loc;
        self.next()?;

        let (delegate, argument) = if self.ty == TokenType::Semi
            || self.can_insert_semicolon()
            || (self.ty != TokenType::Star && !self.ty.starts_expr())
        {
            (false, None)
        } else {
            (
                self.eat(TokenType::Star)?,
                Some(self.parse_maybe_assign(false, false)?),
            )
        };
        Ok(self.finish(
            start_loc,
            NodeKind::YieldExpression(YieldExpression {
                argument,
                delegating: delegate,
            }),
        ))
    }

    /// Port of com.semmle.jcorn.Parser#parseAwait.
    pub(crate) fn parse_await(&mut self) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        self.next()?;
        let argument = self.parse_maybe_unary(true)?;
        Ok(self.finish(
            start_loc,
            NodeKind::AwaitExpression(AwaitExpression {
                argument: Some(argument),
            }),
        ))
    }

    /// Parses a spread element.
    ///
    /// Port of com.semmle.jcorn.Parser#parseSpread.
    pub(crate) fn parse_spread(&mut self) -> PResult<NodeId> {
        let start = self.start_loc;
        self.next()?;
        let argument = self.parse_maybe_assign(false, false)?;
        Ok(self.finish(
            start,
            NodeKind::SpreadElement(SpreadElement {
                argument: Some(argument),
            }),
        ))
    }
}

/// The literal token type of a jcorn token type.
pub(crate) fn literal_kind(ty: TokenType) -> LiteralKind {
    match ty {
        TokenType::Num => LiteralKind::Num,
        TokenType::Bigint => LiteralKind::Bigint,
        TokenType::Regexp => LiteralKind::Regexp,
        TokenType::Null => LiteralKind::Null,
        TokenType::True => LiteralKind::True,
        TokenType::False => LiteralKind::False,
        TokenType::JsxText => LiteralKind::JsxText,
        _ => LiteralKind::String,
    }
}

/// The parameters of a function as the `AFunction` constructor sees them; Java would fail on a
/// `null` parameter, which the parser does not produce for parameter lists.
pub(crate) fn nonnull_params(params: Vec<Option<NodeId>>) -> Vec<NodeId> {
    params
        .into_iter()
        .map(|p| p.unwrap_or_else(|| panic!("java.lang.NullPointerException")))
        .collect()
}
