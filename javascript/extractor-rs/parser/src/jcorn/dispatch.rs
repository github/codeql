//! The entry points of jcorn's virtual methods.
//!
//! Java's parser is the class chain `AngularExpressionParser -> CustomParser -> FlowParser ->
//! ESNextParser -> JSXParser -> Parser`. Every method that a subclass overrides is called through
//! the entry point below, which calls the most-derived override: `<layer>_<method>` in the layer's
//! module (`angular`, `custom`, `flow`, `esnext`, `jsx`), or `base_<method>` in the core. An override
//! calls the next lower layer's function where Java calls `super`.
//!
//! The entry points of recursive constructs also apply the nesting guard ([`Parser::guarded`]).

use std::collections::HashSet;

use codeql_js_ast::{ImportPhaseModifier, LocId, MethodKind, NodeId, Position, Text};

use super::expression::{ParenthesisedExpressions, PropertyInfo};
use super::token_type::TokenType;
use super::{PResult, Parser};

/// Declares entry points that only call the override: `name(receiver, args) -> ret => override;`.
macro_rules! forward {
    () => {};
    ($(#[$a:meta])* $name:ident(&mut self $(, $arg:ident: $ty:ty)*) $(-> $ret:ty)?
        => $target:ident; $($rest:tt)*) => {
        $(#[$a])* pub(crate) fn $name(&mut self $(, $arg: $ty)*) $(-> $ret)? {
            self.$target($($arg),*)
        }
        forward! { $($rest)* }
    };
    ($(#[$a:meta])* $name:ident(&self $(, $arg:ident: $ty:ty)*) $(-> $ret:ty)?
        => $target:ident; $($rest:tt)*) => {
        $(#[$a])* pub(crate) fn $name(&self $(, $arg: $ty)*) $(-> $ret)? {
            self.$target($($arg),*)
        }
        forward! { $($rest)* }
    };
}

impl Parser {
    // Tokenizer

    forward! {
        read_token(&mut self, code: i32) -> PResult<()> => custom_read_token;
        get_token_from_code(&mut self, code: i32) -> PResult<()> => custom_get_token_from_code;
        read_int(&mut self, radix: i32, len: Option<i64>) -> Option<f64> => esnext_read_int;
        is_keyword(&self, src: &[u16]) -> bool => flow_is_keyword;
        update_context(&mut self, prev_type: TokenType) => jsx_update_context;
        /// `JSXParser#jsx_readChunk`: `Some(next_chunk_start)` for Java's `Either.left`, `None`
        /// once the token is finished (`Either.right`).
        jsx_read_chunk(&mut self, out: &mut Vec<u16>, chunk_start: usize, ch: i32)
            -> PResult<Option<usize>> => custom_jsx_read_chunk;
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

    forward! {
        parse_subscript(&mut self, base: NodeId, start_loc: Position, no_calls: bool)
            -> PResult<(NodeId, bool)> => custom_parse_subscript;
        should_parse_async_arrow(&mut self) -> PResult<bool> => flow_should_parse_async_arrow;
        parse_paren_and_distinguish_expression(&mut self, can_be_arrow: bool) -> PResult<NodeId>
            => custom_parse_paren_and_distinguish_expression;
        parse_parenthesised_expressions(&mut self) -> PResult<ParenthesisedExpressions>
            => flow_parse_parenthesised_expressions;
        parse_parenthesised_expression(&mut self, paren_exprs: &mut ParenthesisedExpressions)
            -> PResult<bool> => custom_parse_parenthesised_expression;
        parse_paren_item(&mut self, left: NodeId, start_pos: usize, start_loc: Position)
            -> PResult<NodeId> => flow_parse_paren_item;
        parse_new(&mut self) -> PResult<NodeId> => custom_parse_new;
        parse_new_arguments(&mut self, start_loc: Position, callee: NodeId) -> PResult<NodeId>
            => flow_parse_new_arguments;
        parse_property(&mut self, is_pattern: bool, proto_seen: &mut bool) -> PResult<NodeId>
            => esnext_parse_property;
        parse_property_value(&mut self, pi: &mut PropertyInfo) -> PResult<()>
            => flow_parse_property_value;
        parse_property_name(&mut self, pi: &mut PropertyInfo) -> PResult<()>
            => flow_parse_property_name;
        parse_conditional_rest(&mut self, no_in: bool, start: Position, test: NodeId)
            -> PResult<NodeId> => flow_parse_conditional_rest;
        process_expr_list_item(&mut self, e: NodeId) -> PResult<NodeId>
            => flow_process_expr_list_item;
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

    forward! {
        process_binding_list_item(&mut self, e: NodeId) -> PResult<NodeId>
            => flow_process_binding_list_item;

        // Functions
        parse_function_body(&mut self, id: Option<NodeId>, params: &[Option<NodeId>],
            is_arrow_function: bool) -> PResult<NodeId> => flow_parse_function_body;
        parse_function_params(&mut self) -> PResult<Vec<Option<NodeId>>>
            => flow_parse_function_params;
        parse_function(&mut self, start_loc: Position, is_statement: bool,
            allow_expression_body: bool, is_async: bool) -> PResult<NodeId> => custom_parse_function;
        parse_generator_marker(&mut self, is_async: bool) -> PResult<bool>
            => esnext_parse_generator_marker;
    }

    // Statements

    pub(crate) fn parse_statement(
        &mut self,
        declaration: bool,
        top_level: bool,
        exports: bool,
    ) -> PResult<Option<NodeId>> {
        self.guarded(|p| p.esnext_parse_statement(declaration, top_level, exports))
    }

    forward! {
        parse_expression_statement(&mut self, declaration: bool, start_loc: Position, expr: NodeId)
            -> PResult<Option<NodeId>> => flow_parse_expression_statement;
        parse_try_statement(&mut self, start_loc: Position) -> PResult<NodeId>
            => custom_parse_try_statement;
        parse_catch_clause(&mut self, start_loc: Position) -> PResult<NodeId>
            => custom_parse_catch_clause;
        parse_var_statement(&mut self, start_loc: Position, kind: &'static str) -> PResult<NodeId>
            => custom_parse_var_statement;
        parse_for_statement(&mut self, start_loc: Position) -> PResult<NodeId>
            => custom_parse_for_statement;
        may_follow_let(&self, c: i32) -> bool => custom_may_follow_let;
        parse_var_id(&mut self) -> PResult<NodeId> => flow_parse_var_id;

        // Classes
        parse_class_id(&mut self, is_statement: bool) -> PResult<Option<NodeId>>
            => flow_parse_class_id;
        parse_class_super(&mut self) -> PResult<Option<NodeId>> => flow_parse_class_super;
        parse_class_member(&mut self, had_constructor: bool) -> PResult<NodeId>
            => esnext_parse_class_member;
        parse_class_property_body(&mut self, pi: PropertyInfo, had_constructor: bool,
            is_static: bool) -> PResult<NodeId> => esnext_parse_class_property_body;
        at_getter_setter_name(&self, pi: &PropertyInfo) -> bool => flow_at_getter_setter_name;
        #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)] // Java signature
        parse_class_method(&mut self, start_loc: Position, is_generator: bool, is_async: bool,
            is_static: bool, is_computed: bool, kind: MethodKind, key: Option<NodeId>)
            -> PResult<NodeId> => flow_parse_class_method;
        is_class_property(&self) -> bool => flow_is_class_property;
        parse_field_definition(&mut self, pi: &PropertyInfo, is_static: bool) -> PResult<NodeId>
            => flow_parse_field_definition;
        parse_decorator_body(&mut self) -> PResult<NodeId> => custom_parse_decorator_body;

        // Modules
        parse_export_rest(&mut self, loc: LocId, exports: bool) -> PResult<Option<NodeId>>
            => flow_parse_export_rest;
        parse_export_all(&mut self, loc: LocId, star_loc: Position, exports: bool)
            -> PResult<NodeId> => esnext_parse_export_all;
        should_parse_export_statement(&self) -> bool => flow_should_parse_export_statement;
        parse_import(&mut self, start_loc: Position) -> PResult<Option<NodeId>>
            => esnext_parse_import;
        parse_import_specifiers(&mut self, phase_modifier: &mut ImportPhaseModifier)
            -> PResult<Option<Vec<NodeId>>> => flow_parse_import_specifiers;
        parse_import_specifier(&mut self) -> PResult<Option<NodeId>> => flow_parse_import_specifier;
    }
}
