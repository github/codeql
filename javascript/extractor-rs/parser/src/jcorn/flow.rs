//! Flow type annotations, which are parsed and discarded.
//!
//! Port of `com.semmle.jcorn.flow.FlowParser` (itself a port of Babylon's Flow plugin, MIT licence;
//! see `../../NOTICE`). So far only the parts that apply without `allowFlowTypes` are ported: the
//! `{|` and `|}` tokens, the token overrides inside types, and the import specifier handling (which
//! drops `import {} from ...`). The other functions below are the class's overrides and currently
//! behave like the Java `super` call, which is what Java does when `allowFlowTypes` is off;
//! `JcornWrapper` only turns it on when it retries a failed parse. Porting the class fills them in,
//! including the speculative-parsing `State` (see `CONTRACTS.md`, "jcorn parser").

use codeql_js_ast::{ImportPhaseModifier, LocId, MethodKind, NodeId, Position};

use super::expression::{ParenthesisedExpressions, PropertyInfo};
use super::identifiers::is_identifier_start;
use super::input::{self, code_point_at};
use super::token_type::TokenType;
use super::{PResult, Parser};

/// The fields of `FlowParser`.
#[derive(Clone, Debug, Default)]
pub(crate) struct FlowState {
    pub(crate) in_type: bool,
    #[allow(dead_code)] // read once the Flow type parser is ported
    pub(crate) no_anon_function_type: bool,
}

impl Parser {
    /// Port of com.semmle.jcorn.flow.FlowParser#getTokenFromCode.
    pub(crate) fn flow_get_token_from_code(&mut self, code: i32) -> PResult<()> {
        if code == '{' as i32 && self.input.char_at(self.pos + 1) == '|' as i32 {
            self.pos += 2;
            self.finish_token(TokenType::BraceBarL);
            return Ok(());
        } else if code == '|' as i32 && self.input.char_at(self.pos + 1) == '}' as i32 {
            self.pos += 2;
            self.finish_token(TokenType::BraceBarR);
            return Ok(());
        }
        self.esnext_get_token_from_code(code)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#isKeyword: `void` is no keyword inside types.
    pub(crate) fn flow_is_keyword(&self, src: &[u16]) -> bool {
        if self.flow.in_type && input::units_eq(src, "void") {
            return false;
        }
        self.base_is_keyword(src)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#readToken: inside types, bypass the JSX parser.
    pub(crate) fn flow_read_token(&mut self, code: i32) -> PResult<()> {
        if self.flow.in_type && (code == 62 || code == 60) {
            self.finish_op(TokenType::Relational, 1);
            return Ok(());
        }
        self.jsx_read_token(code)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#peekAtSpecialFlowImportSpecifier.
    fn peek_at_special_flow_import_specifier(&self) -> Option<&'static str> {
        if self.ty == TokenType::Typeof {
            Some("typeof")
        } else if self.is_contextual("type") {
            Some("type")
        } else {
            None
        }
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseImportSpecifiers.
    fn flow_parse_import_specifiers_kind(&mut self) -> PResult<Option<&'static str>> {
        let kind = self.peek_at_special_flow_import_specifier();
        if kind.is_some() {
            let lh = self.lookahead(4, true);
            if !lh.is_empty() {
                let c = code_point_at(lh, 0);
                if (is_identifier_start(c, true) && !input::units_eq(lh, "from"))
                    || c == '{' as i32
                    || c == '*' as i32
                {
                    self.next()?;
                }
            }
        }
        Ok(kind)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#parseImportSpecifiers: an import of type
    /// specifiers, or of no specifiers at all, is dropped.
    pub(crate) fn flow_parse_import_specifiers(
        &mut self,
        phase_modifier: &mut ImportPhaseModifier,
    ) -> PResult<Option<Vec<NodeId>>> {
        let mut kind = None;
        if self.options.allow_flow_types {
            kind = self.flow_parse_import_specifiers_kind()?;
        }
        let specs = self.base_parse_import_specifiers(phase_modifier)?;
        if kind.is_some() || specs.as_ref().is_none_or(Vec::is_empty) {
            return Ok(None);
        }
        Ok(specs)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#parseImportSpecifier: `type`/`typeof` specifiers
    /// are dropped.
    pub(crate) fn flow_parse_import_specifier(&mut self) -> PResult<Option<NodeId>> {
        if self.peek_at_special_flow_import_specifier().is_some() {
            let lh = self.lookahead(2, true);
            let Some(&first) = lh.first() else {
                panic!(
                    "java.lang.StringIndexOutOfBoundsException: Index 0 out of bounds for length 0"
                );
            };
            if first == u16::from(b',') || first == u16::from(b'}') || input::units_eq(lh, "as") {
                return self.base_parse_import_specifier();
            }
            self.next()?;
            self.base_parse_import_specifier()?;
            return Ok(None);
        }
        self.base_parse_import_specifier()
    }

    // Overrides that only differ from `super` with `allowFlowTypes`.

    /// `FlowParser#parseFunctionBody` (not yet ported: return types).
    pub(crate) fn flow_parse_function_body(
        &mut self,
        id: Option<NodeId>,
        params: &[Option<NodeId>],
        is_arrow_function: bool,
    ) -> PResult<NodeId> {
        self.base_parse_function_body(id, params, is_arrow_function)
    }

    /// `FlowParser#parseStatement` (not yet ported: `interface` in strict mode).
    pub(crate) fn flow_parse_statement(
        &mut self,
        declaration: bool,
        top_level: bool,
        exports: bool,
    ) -> PResult<Option<NodeId>> {
        self.esnext_parse_statement(declaration, top_level, exports)
    }

    /// `FlowParser#parseExpressionStatement` (not yet ported: `declare`, `interface`, `type` and
    /// `opaque` declarations, which yield `None`).
    pub(crate) fn flow_parse_expression_statement(
        &mut self,
        declaration: bool,
        start_loc: Position,
        expr: NodeId,
    ) -> PResult<Option<NodeId>> {
        self.base_parse_expression_statement(declaration, start_loc, expr)
            .map(Some)
    }

    /// `FlowParser#shouldParseExportStatement` (not yet ported: `export type`).
    pub(crate) fn flow_should_parse_export_statement(&self) -> bool {
        self.base_should_parse_export_statement()
    }

    /// `FlowParser#parseParenItem` (not yet ported: type casts).
    pub(crate) fn flow_parse_paren_item(
        &mut self,
        left: NodeId,
        start_pos: usize,
        start_loc: Position,
    ) -> PResult<NodeId> {
        self.base_parse_paren_item(left, start_pos, start_loc)
    }

    /// `FlowParser#parseExportRest` (not yet ported: type exports).
    pub(crate) fn flow_parse_export_rest(
        &mut self,
        loc: LocId,
        exports: bool,
    ) -> PResult<Option<NodeId>> {
        self.esnext_parse_export_rest(loc, exports)
    }

    /// `FlowParser#parseClassId` (not yet ported: type parameters).
    pub(crate) fn flow_parse_class_id(&mut self, is_statement: bool) -> PResult<Option<NodeId>> {
        self.base_parse_class_id(is_statement)
    }

    /// `FlowParser#parseClassMethod` (not yet ported: type parameters).
    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)] // Java signature
    pub(crate) fn flow_parse_class_method(
        &mut self,
        start_loc: Position,
        is_generator: bool,
        is_async: bool,
        is_static: bool,
        is_computed: bool,
        kind: MethodKind,
        key: Option<NodeId>,
    ) -> PResult<NodeId> {
        self.base_parse_class_method(
            start_loc,
            is_generator,
            is_async,
            is_static,
            is_computed,
            kind,
            key,
        )
    }

    /// `FlowParser#parseClassSuper` (not yet ported: type arguments and `implements`).
    pub(crate) fn flow_parse_class_super(&mut self) -> PResult<Option<NodeId>> {
        self.base_parse_class_super()
    }

    /// `FlowParser#processBindingListItem` (not yet ported: parameter types).
    pub(crate) fn flow_process_binding_list_item(&mut self, param: NodeId) -> PResult<NodeId> {
        self.base_process_binding_list_item(param)
    }

    /// `FlowParser#parseFunctionParams` (not yet ported: type parameters).
    pub(crate) fn flow_parse_function_params(&mut self) -> PResult<Vec<Option<NodeId>>> {
        self.base_parse_function_params()
    }

    /// `FlowParser#parseVarId` (not yet ported: variable types).
    pub(crate) fn flow_parse_var_id(&mut self) -> PResult<NodeId> {
        self.base_parse_var_id()
    }

    /// `FlowParser#parseBindingAtom` (not yet ported: binding types).
    pub(crate) fn flow_parse_binding_atom(&mut self) -> PResult<NodeId> {
        self.base_parse_binding_atom()
    }

    /// `FlowParser#processExprListItem` (not yet ported: types in arrow parameter lists).
    pub(crate) fn flow_process_expr_list_item(&mut self, item: NodeId) -> PResult<NodeId> {
        self.base_process_expr_list_item(item)
    }

    /// `FlowParser#parseConditionalRest` (not yet ported: arrow return types after `?`).
    pub(crate) fn flow_parse_conditional_rest(
        &mut self,
        no_in: bool,
        start: Position,
        test: NodeId,
    ) -> PResult<NodeId> {
        self.base_parse_conditional_rest(no_in, start, test)
    }

    /// `FlowParser#parseParenthesisedExpressions` (not yet ported: arrow return types, with
    /// backtracking).
    pub(crate) fn flow_parse_parenthesised_expressions(
        &mut self,
    ) -> PResult<ParenthesisedExpressions> {
        self.base_parse_parenthesised_expressions()
    }

    /// `FlowParser#shouldParseAsyncArrow` (not yet ported: async arrow return types).
    pub(crate) fn flow_should_parse_async_arrow(&mut self) -> PResult<bool> {
        self.base_should_parse_async_arrow()
    }

    /// `FlowParser#isClassProperty` (not yet ported: typed fields).
    pub(crate) fn flow_is_class_property(&self) -> bool {
        self.esnext_is_class_property()
    }

    /// `FlowParser#parseFieldDefinition` (not yet ported: field types).
    pub(crate) fn flow_parse_field_definition(
        &mut self,
        pi: &PropertyInfo,
        is_static: bool,
    ) -> PResult<NodeId> {
        self.esnext_parse_field_definition(pi, is_static)
    }

    /// `FlowParser#parsePropertyValue` (not yet ported: method type parameters).
    pub(crate) fn flow_parse_property_value(&mut self, pi: &mut PropertyInfo) -> PResult<()> {
        self.base_parse_property_value(pi)
    }

    /// `FlowParser#parsePropertyName` (not yet ported: variance sigils).
    pub(crate) fn flow_parse_property_name(&mut self, pi: &mut PropertyInfo) -> PResult<()> {
        self.base_parse_property_name(pi)
    }

    /// `FlowParser#atGetterSetterName` (not yet ported: type parameters).
    pub(crate) fn flow_at_getter_setter_name(&self, pi: &PropertyInfo) -> bool {
        self.base_at_getter_setter_name(pi)
    }

    /// `FlowParser#parseSubscript` (not yet ported: explicit type arguments of calls).
    pub(crate) fn flow_parse_subscript(
        &mut self,
        base: NodeId,
        start_loc: Position,
        no_calls: bool,
    ) -> PResult<(NodeId, bool)> {
        self.esnext_parse_subscript(base, start_loc, no_calls)
    }

    /// `FlowParser#parseNewArguments` (not yet ported: explicit type arguments of `new`).
    pub(crate) fn flow_parse_new_arguments(
        &mut self,
        start_loc: Position,
        callee: NodeId,
    ) -> PResult<NodeId> {
        self.base_parse_new_arguments(start_loc, callee)
    }
}
