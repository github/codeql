//! Mozilla (JavaScript 1.x), `JScript`, V8 and E4X extensions.
//!
//! Port of `com.semmle.jcorn.CustomParser`. So far only its constructor is ported; every other
//! function below is one of the class's overrides and currently behaves like the Java `super` call.
//! All of them only differ from `super` when `mozExtensions`, `jscript`, `v8Extensions` or `e4x` is
//! on, which `JcornWrapper` only enables when it retries a failed parse. Porting the class replaces
//! these bodies; see `CONTRACTS.md` ("jcorn parser").

use codeql_js_ast::{NodeId, Position};

use super::expression::ParenthesisedExpressions;
use super::{PResult, Parser};

/// Port of com.semmle.jcorn.CustomParser#CustomParser: recognises `const` as a keyword,
/// irrespective of the ECMAScript version.
pub(crate) fn custom_init(p: &mut Parser) {
    p.keywords.add("const");
}

impl Parser {
    /// `CustomParser#readToken` (not yet ported: E4X processing instructions).
    pub(crate) fn custom_read_token(&mut self, code: i32) -> PResult<()> {
        self.flow_read_token(code)
    }

    /// `CustomParser#getTokenFromCode` (not yet ported: E4X `..`).
    pub(crate) fn custom_get_token_from_code(&mut self, code: i32) -> PResult<()> {
        self.flow_get_token_from_code(code)
    }

    /// `CustomParser#parseMaybeAssign` (not yet ported: Mozilla `yield` outside generators).
    pub(crate) fn custom_parse_maybe_assign(
        &mut self,
        no_in: bool,
        after_left_parse: bool,
    ) -> PResult<NodeId> {
        self.base_parse_maybe_assign(no_in, after_left_parse)
    }

    /// `CustomParser#parseExprAtom` (not yet ported: `let` expressions, array comprehensions, V8
    /// natives, E4X attribute selectors).
    pub(crate) fn custom_parse_expr_atom(&mut self) -> PResult<NodeId> {
        self.esnext_parse_expr_atom()
    }

    /// `CustomParser#parseSubscript` (not yet ported: E4X accesses and filters).
    pub(crate) fn custom_parse_subscript(
        &mut self,
        base: NodeId,
        start_loc: Position,
        no_calls: bool,
    ) -> PResult<(NodeId, bool)> {
        self.flow_parse_subscript(base, start_loc, no_calls)
    }

    /// `CustomParser#parseParenAndDistinguishExpression` (not yet ported: generator
    /// comprehensions).
    pub(crate) fn custom_parse_paren_and_distinguish_expression(
        &mut self,
        can_be_arrow: bool,
    ) -> PResult<NodeId> {
        self.base_parse_paren_and_distinguish_expression(can_be_arrow)
    }

    /// `CustomParser#parseParenthesisedExpression` (not yet ported: generator comprehensions).
    pub(crate) fn custom_parse_parenthesised_expression(
        &mut self,
        allow_trailing_comma: bool,
        paren_exprs: &mut ParenthesisedExpressions,
        first: bool,
    ) -> PResult<bool> {
        self.base_parse_parenthesised_expression(allow_trailing_comma, paren_exprs, first)
    }

    /// `CustomParser#parseNew` (not yet ported: Rhino-style trailing object argument).
    pub(crate) fn custom_parse_new(&mut self) -> PResult<NodeId> {
        self.base_parse_new()
    }

    /// `CustomParser#parseFunction` (not yet ported: expression closures, `JScript` `A::f`).
    pub(crate) fn custom_parse_function(
        &mut self,
        start_loc: Position,
        is_statement: bool,
        allow_expression_body: bool,
        is_async: bool,
    ) -> PResult<NodeId> {
        self.esnext_parse_function(start_loc, is_statement, allow_expression_body, is_async)
    }

    /// `CustomParser#parseTryStatement` (not yet ported: guarded `catch` clauses).
    pub(crate) fn custom_parse_try_statement(&mut self, start_loc: Position) -> PResult<NodeId> {
        self.base_parse_try_statement(start_loc)
    }

    /// `CustomParser#parseCatchClause` (not yet ported: `catch (e if guard)`).
    pub(crate) fn custom_parse_catch_clause(&mut self, start_loc: Position) -> PResult<NodeId> {
        self.esnext_parse_catch_clause(start_loc)
    }

    /// `CustomParser#parseVarStatement` (not yet ported: `let` statements).
    pub(crate) fn custom_parse_var_statement(
        &mut self,
        start_loc: Position,
        kind: &'static str,
    ) -> PResult<NodeId> {
        self.base_parse_var_statement(start_loc, kind)
    }

    /// `CustomParser#parseForStatement` (not yet ported: `for each`).
    pub(crate) fn custom_parse_for_statement(&mut self, start_loc: Position) -> PResult<NodeId> {
        self.esnext_parse_for_statement(start_loc)
    }

    /// `CustomParser#mayFollowLet` (not yet ported: `let (`).
    pub(crate) fn custom_may_follow_let(&self, c: i32) -> bool {
        self.base_may_follow_let(c)
    }

    /// `CustomParser#parseDecoratorBody` (not yet ported: E4X `@[expr]`).
    pub(crate) fn custom_parse_decorator_body(&mut self) -> PResult<NodeId> {
        self.esnext_parse_decorator_body()
    }
}
