//! The entry points of jcorn's virtual methods.
//!
//! Java's parser is the class chain `AngularExpressionParser -> CustomParser -> FlowParser ->
//! ESNextParser -> JSXParser -> Parser`. Every method that a subclass overrides is called through
//! the entry point below, which calls the most-derived override: `<layer>_<method>` in the layer's
//! module (`angular`, `custom`, `flow`, `esnext`, `jsx`), or `base_<method>` in the core. An override
//! calls the next lower layer's function where Java calls `super`, so the chain is fixed here and in
//! the layer modules once, and porting an override only changes its own function body.
//!
//! The entry points of recursive constructs also apply the nesting guard ([`Parser::guarded`]).

use std::collections::HashSet;

use codeql_js_ast::{ImportPhaseModifier, LocId, MethodKind, NodeId, Position, Text};

use super::expression::{ParenthesisedExpressions, PropHash, PropertyInfo};
use super::token_type::TokenType;
use super::{PResult, Parser};

impl Parser {
    // Tokenizer

    pub(crate) fn read_token(&mut self, code: i32) -> PResult<()> {
        self.custom_read_token(code)
    }

    pub(crate) fn get_token_from_code(&mut self, code: i32) -> PResult<()> {
        self.custom_get_token_from_code(code)
    }

    pub(crate) fn read_int(&mut self, radix: i32, len: Option<i64>) -> Option<f64> {
        self.esnext_read_int(radix, len)
    }

    pub(crate) fn is_keyword(&self, src: &[u16]) -> bool {
        self.flow_is_keyword(src)
    }

    pub(crate) fn update_context(&mut self, prev_type: TokenType) {
        self.jsx_update_context(prev_type);
    }

    /// `JSXParser#jsx_readChunk`: `Some(next_chunk_start)` for Java's `Either.left`, `None` once
    /// the token is finished (`Either.right`).
    pub(crate) fn jsx_read_chunk(
        &mut self,
        out: &mut Vec<u16>,
        chunk_start: usize,
        ch: i32,
    ) -> PResult<Option<usize>> {
        self.custom_jsx_read_chunk(out, chunk_start, ch)
    }

    // Expressions

    pub(crate) fn parse_maybe_assign(
        &mut self,
        no_in: bool,
        after_left_parse: bool,
    ) -> PResult<NodeId> {
        self.guarded(|p| p.custom_parse_maybe_assign(no_in, after_left_parse))
    }

    pub(crate) fn build_binary(
        &mut self,
        start_pos: usize,
        start_loc: Position,
        left: NodeId,
        right: NodeId,
        op: Text,
        logical: bool,
    ) -> PResult<NodeId> {
        if self.angular {
            self.angular_build_binary(start_pos, start_loc, left, right, op, logical)
        } else {
            self.base_build_binary(start_pos, start_loc, left, right, op, logical)
        }
    }

    pub(crate) fn parse_expr_atom(&mut self) -> PResult<NodeId> {
        self.guarded(|p| {
            if p.angular {
                p.angular_parse_expr_atom()
            } else {
                p.custom_parse_expr_atom()
            }
        })
    }

    pub(crate) fn parse_subscript(
        &mut self,
        base: NodeId,
        start_loc: Position,
        no_calls: bool,
    ) -> PResult<(NodeId, bool)> {
        self.custom_parse_subscript(base, start_loc, no_calls)
    }

    pub(crate) fn should_parse_async_arrow(&mut self) -> PResult<bool> {
        self.flow_should_parse_async_arrow()
    }

    pub(crate) fn parse_paren_and_distinguish_expression(
        &mut self,
        can_be_arrow: bool,
    ) -> PResult<NodeId> {
        self.custom_parse_paren_and_distinguish_expression(can_be_arrow)
    }

    pub(crate) fn parse_parenthesised_expressions(&mut self) -> PResult<ParenthesisedExpressions> {
        self.flow_parse_parenthesised_expressions()
    }

    pub(crate) fn parse_parenthesised_expression(
        &mut self,
        allow_trailing_comma: bool,
        paren_exprs: &mut ParenthesisedExpressions,
        first: bool,
    ) -> PResult<bool> {
        self.custom_parse_parenthesised_expression(allow_trailing_comma, paren_exprs, first)
    }

    pub(crate) fn parse_paren_item(
        &mut self,
        left: NodeId,
        start_pos: usize,
        start_loc: Position,
    ) -> PResult<NodeId> {
        self.flow_parse_paren_item(left, start_pos, start_loc)
    }

    pub(crate) fn parse_new(&mut self) -> PResult<NodeId> {
        self.custom_parse_new()
    }

    pub(crate) fn parse_new_arguments(
        &mut self,
        start_loc: Position,
        callee: NodeId,
    ) -> PResult<NodeId> {
        self.flow_parse_new_arguments(start_loc, callee)
    }

    pub(crate) fn parse_property(
        &mut self,
        is_pattern: bool,
        prop_hash: &mut PropHash,
    ) -> PResult<NodeId> {
        self.esnext_parse_property(is_pattern, prop_hash)
    }

    pub(crate) fn parse_property_value(&mut self, pi: &mut PropertyInfo) -> PResult<()> {
        self.flow_parse_property_value(pi)
    }

    pub(crate) fn parse_property_name(&mut self, pi: &mut PropertyInfo) -> PResult<()> {
        self.flow_parse_property_name(pi)
    }

    pub(crate) fn parse_conditional_rest(
        &mut self,
        no_in: bool,
        start: Position,
        test: NodeId,
    ) -> PResult<NodeId> {
        self.flow_parse_conditional_rest(no_in, start, test)
    }

    pub(crate) fn process_expr_list_item(&mut self, e: NodeId) -> PResult<NodeId> {
        self.flow_process_expr_list_item(e)
    }

    // Patterns

    #[allow(clippy::wrong_self_convention)] // Java name
    pub(crate) fn to_assignable(
        &mut self,
        node: Option<NodeId>,
        is_binding: bool,
    ) -> PResult<Option<NodeId>> {
        self.guarded(|p| p.esnext_to_assignable(node, is_binding))
    }

    pub(crate) fn check_lval(
        &mut self,
        expr: Option<NodeId>,
        is_binding: bool,
        check_clashes: Option<&mut HashSet<Vec<u16>>>,
    ) -> PResult<()> {
        self.guarded(|p| p.esnext_check_lval(expr, is_binding, check_clashes))
    }

    pub(crate) fn parse_binding_atom(&mut self) -> PResult<NodeId> {
        self.guarded(|p| p.flow_parse_binding_atom())
    }

    pub(crate) fn process_binding_list_item(&mut self, e: NodeId) -> PResult<NodeId> {
        self.flow_process_binding_list_item(e)
    }

    // Functions

    pub(crate) fn parse_function_body(
        &mut self,
        id: Option<NodeId>,
        params: &[Option<NodeId>],
        is_arrow_function: bool,
    ) -> PResult<NodeId> {
        self.flow_parse_function_body(id, params, is_arrow_function)
    }

    pub(crate) fn parse_function_params(&mut self) -> PResult<Vec<Option<NodeId>>> {
        self.flow_parse_function_params()
    }

    pub(crate) fn parse_function(
        &mut self,
        start_loc: Position,
        is_statement: bool,
        allow_expression_body: bool,
        is_async: bool,
    ) -> PResult<NodeId> {
        self.custom_parse_function(start_loc, is_statement, allow_expression_body, is_async)
    }

    pub(crate) fn parse_generator_marker(&mut self, is_async: bool) -> PResult<bool> {
        self.esnext_parse_generator_marker(is_async)
    }

    // Statements

    pub(crate) fn parse_statement(
        &mut self,
        declaration: bool,
        top_level: bool,
        exports: bool,
    ) -> PResult<Option<NodeId>> {
        self.guarded(|p| p.flow_parse_statement(declaration, top_level, exports))
    }

    pub(crate) fn parse_expression_statement(
        &mut self,
        declaration: bool,
        start_loc: Position,
        expr: NodeId,
    ) -> PResult<Option<NodeId>> {
        self.flow_parse_expression_statement(declaration, start_loc, expr)
    }

    pub(crate) fn parse_try_statement(&mut self, start_loc: Position) -> PResult<NodeId> {
        self.custom_parse_try_statement(start_loc)
    }

    pub(crate) fn parse_catch_clause(&mut self, start_loc: Position) -> PResult<NodeId> {
        self.custom_parse_catch_clause(start_loc)
    }

    pub(crate) fn parse_var_statement(
        &mut self,
        start_loc: Position,
        kind: &'static str,
    ) -> PResult<NodeId> {
        self.custom_parse_var_statement(start_loc, kind)
    }

    pub(crate) fn parse_for_statement(&mut self, start_loc: Position) -> PResult<NodeId> {
        self.custom_parse_for_statement(start_loc)
    }

    pub(crate) fn may_follow_let(&self, c: i32) -> bool {
        self.custom_may_follow_let(c)
    }

    pub(crate) fn parse_var_id(&mut self) -> PResult<NodeId> {
        self.flow_parse_var_id()
    }

    // Classes

    pub(crate) fn parse_class_id(&mut self, is_statement: bool) -> PResult<Option<NodeId>> {
        self.flow_parse_class_id(is_statement)
    }

    pub(crate) fn parse_class_super(&mut self) -> PResult<Option<NodeId>> {
        self.flow_parse_class_super()
    }

    pub(crate) fn parse_class_member(&mut self, had_constructor: bool) -> PResult<NodeId> {
        self.esnext_parse_class_member(had_constructor)
    }

    pub(crate) fn parse_class_property_body(
        &mut self,
        pi: PropertyInfo,
        had_constructor: bool,
        is_static: bool,
    ) -> PResult<NodeId> {
        self.esnext_parse_class_property_body(pi, had_constructor, is_static)
    }

    pub(crate) fn at_getter_setter_name(&self, pi: &PropertyInfo) -> bool {
        self.flow_at_getter_setter_name(pi)
    }

    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)] // Java signature
    pub(crate) fn parse_class_method(
        &mut self,
        start_loc: Position,
        is_generator: bool,
        is_async: bool,
        is_static: bool,
        is_computed: bool,
        kind: MethodKind,
        key: Option<NodeId>,
    ) -> PResult<NodeId> {
        self.flow_parse_class_method(
            start_loc,
            is_generator,
            is_async,
            is_static,
            is_computed,
            kind,
            key,
        )
    }

    pub(crate) fn is_class_property(&self) -> bool {
        self.flow_is_class_property()
    }

    pub(crate) fn parse_field_definition(
        &mut self,
        pi: &PropertyInfo,
        is_static: bool,
    ) -> PResult<NodeId> {
        self.flow_parse_field_definition(pi, is_static)
    }

    pub(crate) fn parse_decorator_body(&mut self) -> PResult<NodeId> {
        self.custom_parse_decorator_body()
    }

    // Modules

    pub(crate) fn parse_export_rest(
        &mut self,
        loc: LocId,
        exports: bool,
    ) -> PResult<Option<NodeId>> {
        self.flow_parse_export_rest(loc, exports)
    }

    pub(crate) fn parse_export_all(
        &mut self,
        loc: LocId,
        star_loc: Position,
        exports: bool,
    ) -> PResult<NodeId> {
        self.esnext_parse_export_all(loc, star_loc, exports)
    }

    pub(crate) fn should_parse_export_statement(&self) -> bool {
        self.flow_should_parse_export_statement()
    }

    pub(crate) fn parse_import(&mut self, start_loc: Position) -> PResult<Option<NodeId>> {
        self.esnext_parse_import(start_loc)
    }

    pub(crate) fn parse_import_specifiers(
        &mut self,
        phase_modifier: &mut ImportPhaseModifier,
    ) -> PResult<Option<Vec<NodeId>>> {
        self.flow_parse_import_specifiers(phase_modifier)
    }

    pub(crate) fn parse_import_specifier(&mut self) -> PResult<Option<NodeId>> {
        self.flow_parse_import_specifier()
    }
}
