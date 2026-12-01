//! JSX support.
//!
//! Port of `com.semmle.jcorn.jsx.JSXParser` (itself a port of acorn-jsx, MIT licence; see
//! `../../NOTICE`). Only the hook points exist so far: each function below is one of the class's
//! overrides and currently behaves like the Java `super` call, i.e. like a parser without JSX.
//! Porting the class replaces these bodies (and adds the `jsx_*` helpers, the `jsx_readChunk` hook
//! that `CustomParser` overrides, and `XHTMLEntities`); see `CONTRACTS.md` ("jcorn parser").

use codeql_js_ast::NodeId;

use super::token_type::TokenType;
use super::{PResult, Parser};

impl Parser {
    /// `JSXParser#parseExprAtom` (not yet ported: JSX text and elements).
    pub(crate) fn jsx_parse_expr_atom(&mut self) -> PResult<NodeId> {
        self.base_parse_expr_atom()
    }

    /// `JSXParser#readToken` (not yet ported: JSX contexts and `jsxTagStart`).
    pub(crate) fn jsx_read_token(&mut self, code: i32) -> PResult<()> {
        self.base_read_token(code)
    }

    /// `JSXParser#updateContext` (not yet ported: braces and slashes inside JSX).
    pub(crate) fn jsx_update_context(&mut self, prev_type: TokenType) {
        self.base_update_context(prev_type);
    }

    /// The `updateContext` overrides of `JSXParser.jsxTagStart` and `JSXParser.jsxTagEnd` (not yet
    /// ported; no JSX tokens are produced yet). Called by the core for those token types.
    pub(crate) fn jsx_token_update_context(&mut self, ty: TokenType, _prev_type: TokenType) {
        self.expr_allowed = ty.before_expr();
    }
}
