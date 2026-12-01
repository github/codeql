//! Angular template expressions.
//!
//! Port of `com.semmle.jcorn.AngularExpressionParser`, the parser for
//! `SourceType::AngularStyleTemplate`. Only the hook points exist so far: they behave like the
//! Java `super` calls. Porting the class replaces these bodies; see `CONTRACTS.md` ("jcorn parser").

use codeql_js_ast::{NodeId, Position, Text};

use super::{PResult, Parser};

impl Parser {
    /// `AngularExpressionParser#buildBinary` (not yet ported: pipe expressions).
    pub(crate) fn angular_build_binary(
        &mut self,
        start_pos: usize,
        start_loc: Position,
        left: NodeId,
        right: NodeId,
        op: Text,
        logical: bool,
    ) -> PResult<NodeId> {
        self.base_build_binary(start_pos, start_loc, left, right, op, logical)
    }

    /// `AngularExpressionParser#parseExprAtom` (not yet ported: postfix `!`).
    pub(crate) fn angular_parse_expr_atom(&mut self) -> PResult<NodeId> {
        self.custom_parse_expr_atom()
    }
}
