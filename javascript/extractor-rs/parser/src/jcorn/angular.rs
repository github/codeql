//! Angular template expressions.
//!
//! Port of `com.semmle.jcorn.AngularExpressionParser`, the parser for
//! `SourceType::AngularStyleTemplate`: the JavaScript parser with Angular's pipe operator and
//! postfix `!`. Java's `SourceType#createParser` chooses this class for that source type, so the
//! extractor reaches it through [`super::parse`] like any other source type.

use codeql_js_ast::{
    AngularPipeRef, Identifier, InvokeExpression, NodeId, NodeKind, NonNullAssertion, Position,
    Text,
};

use super::token_type::TokenType;
use super::{PResult, Parser};

impl Parser {
    /// Port of com.semmle.jcorn.AngularExpressionParser#buildBinary: the pipe expression
    /// `x|f:a` is desugared to `f(x, a)`.
    pub(crate) fn angular_build_binary(
        &mut self,
        start_pos: usize,
        start_loc: Position,
        left: NodeId,
        right: NodeId,
        op: Text,
        logical: bool,
    ) -> PResult<NodeId> {
        if self.ast.text(op) != "|" {
            return self.base_build_binary(start_pos, start_loc, left, right, op, logical);
        }
        let mut arguments = vec![left];
        while self.ty == TokenType::Colon {
            self.next()?;
            // Java takes the position after the argument's first token, not its start.
            let arg_start_pos = self.pos;
            let arg_start_location = self.cur_position();
            let arg = self.parse_maybe_unary(false)?;
            arguments.push(self.parse_expr_op(
                arg,
                arg_start_pos,
                arg_start_location,
                TokenType::PlusMin.binop(),
                true,
            )?);
        }
        let loc = self.loc_at(start_loc);
        let mut callee = right;
        if self.ast.get::<Identifier>(right).is_some() {
            let pipe_loc = *self.ast.node_loc(right);
            callee = self.ast.alloc_at(
                pipe_loc,
                NodeKind::AngularPipeRef(AngularPipeRef {
                    identifier: Some(right),
                }),
            );
        }
        Ok(self.finish_with_loc(
            loc,
            NodeKind::CallExpression(Box::new(InvokeExpression {
                callee: Some(callee),
                type_arguments: Vec::new(),
                arguments,
                optional: false,
                on_optional_chain: false,
            })),
        ))
    }

    /// Port of com.semmle.jcorn.AngularExpressionParser#parseExprAtom: postfix `!`.
    pub(crate) fn angular_parse_expr_atom(&mut self) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        let expr = self.custom_parse_expr_atom()?;
        if self.ty == TokenType::Prefix && self.value_is("!") {
            self.next()?; // consume "!" token
            return Ok(self.finish(
                start_loc,
                NodeKind::NonNullAssertion(NonNullAssertion {
                    expression: Some(expr),
                }),
            ));
        }
        Ok(expr)
    }
}

// The differential tests are in `tests/jcorn/expected-angular.jsonl`: JDUMP output for the
// requests in `tests/jcorn/angular-snippets.ndjson` (`jdump --snippets=...`).
#[cfg(test)]
mod tests {
    use super::super::SourceType;
    use super::super::tests::parse_deep;

    /// Nesting as deep as Java's `AngularExpressionParser` parses it (`-Xss16m`, warm JIT, the
    /// default 27 GiB heap of a 108 GiB host).
    #[test]
    fn nesting_at_java_depth_parses() {
        let n = 21_260;
        let pipes = format!("a | f:{}b{}", "(a | f:".repeat(n), ")".repeat(n));
        assert_eq!(
            parse_deep(SourceType::AngularStyleTemplate, ".js", pipes),
            Ok(true)
        );
        let n = 41_523;
        let non_null = format!("{}a!{}", "(".repeat(n), ")!".repeat(n));
        assert_eq!(
            parse_deep(SourceType::AngularStyleTemplate, ".js", non_null),
            Ok(true)
        );
    }
}
