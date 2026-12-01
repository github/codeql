//! Support for ECMAScript proposals and newer syntax: decorators, class fields, object rest/spread,
//! `function.sent`, function bind (`::`), export extensions, optional catch bindings, `import.meta`
//! and dynamic `import()`, `for await`, numeric separators.
//!
//! Port of `com.semmle.jcorn.ESNextParser`. Many of its overrides apply whatever the options.

use std::collections::HashSet;

use codeql_js_ast::{
    AClass, BindExpression, CatchClause, DeclarationFlags, Decorator, DynamicImport,
    ExportNamedDeclaration, FieldDefinition, ForOfStatement, Identifier, LocId, MemberDefinition,
    MetaProperty, MethodDefinition, NodeId, NodeKind, NodeType, Position, Property, PropertyKind,
    RestElement,
};

use super::expression::{PropHash, PropertyInfo};
use super::options::Options;
use super::token_type::TokenType;
use super::{PResult, Parser};

/// Port of com.semmle.jcorn.ESNextParser#ESNextParser: always allows `import` and `export`
/// everywhere.
pub(crate) fn esnext_init_options(options: &mut Options) {
    options.allow_import_export_everywhere = true;
}

impl Parser {
    // Object Rest/Spread Properties

    /// Port of com.semmle.jcorn.ESNextParser#parseProperty.
    pub(crate) fn esnext_parse_property(
        &mut self,
        is_pattern: bool,
        prop_hash: &mut PropHash,
    ) -> PResult<NodeId> {
        let start = self.start_loc;
        let decorators = self.parse_decorators()?;
        let prop = if self.ty == TokenType::Ellipsis {
            let spread = self.parse_spread()?;
            let val = if is_pattern {
                let loc = self.ast.node(spread).loc;
                let argument = match self.ast.kind(spread) {
                    NodeKind::SpreadElement(s) => s.argument,
                    _ => None,
                };
                self.ast
                    .alloc(loc, NodeKind::RestElement(RestElement { argument }))
            } else {
                spread
            };
            let p = self
                .ast
                .make_property(None, Some(val), PropertyKind::Init, false, false);
            self.finish(start, NodeKind::Property(Box::new(p)))
        } else {
            self.base_parse_property(is_pattern, prop_hash)?
        };
        if let Some(p) = self.ast.get_mut::<Property>(prop) {
            p.decorators.extend(decorators);
        }
        Ok(prop)
    }

    /// Port of com.semmle.jcorn.ESNextParser#toAssignable.
    pub(crate) fn esnext_to_assignable(
        &mut self,
        node: Option<NodeId>,
        is_binding: bool,
    ) -> PResult<Option<NodeId>> {
        if let Some(node) = node
            && let NodeKind::SpreadElement(s) = self.ast.kind(node)
        {
            let argument = s.argument;
            let loc = self.ast.node(node).loc;
            return Ok(Some(
                self.ast
                    .alloc(loc, NodeKind::RestElement(RestElement { argument })),
            ));
        }
        self.base_to_assignable(node, is_binding)
    }

    /// Port of com.semmle.jcorn.ESNextParser#checkLVal.
    pub(crate) fn esnext_check_lval(
        &mut self,
        expr: Option<NodeId>,
        is_binding: bool,
        mut check_clashes: Option<&mut HashSet<Vec<u16>>>,
    ) -> PResult<()> {
        self.base_check_lval(expr, is_binding, check_clashes.as_deref_mut())?;
        if let Some(expr) = expr
            && let NodeKind::ObjectPattern(op) = self.ast.kind(expr)
            && let Some(rest) = op.rest_pattern
        {
            self.check_lval(Some(rest), is_binding, check_clashes)?;
        }
        Ok(())
    }

    // Public Class Fields

    /// Port of com.semmle.jcorn.ESNextParser#parseClassPropertyBody.
    pub(crate) fn esnext_parse_class_property_body(
        &mut self,
        pi: PropertyInfo,
        had_constructor: bool,
        is_static: bool,
    ) -> PResult<NodeId> {
        if self.options.esnext && !pi.is_generator && self.is_class_property() {
            return self.parse_field_definition(&pi, is_static);
        }
        self.base_parse_class_property_body(pi, had_constructor, is_static)
    }

    /// Port of com.semmle.jcorn.ESNextParser#isClassProperty.
    pub(crate) fn esnext_is_class_property(&self) -> bool {
        self.ty == TokenType::Eq || self.ty == TokenType::Semi || self.can_insert_semicolon()
    }

    /// Port of com.semmle.jcorn.ESNextParser#parseFieldDefinition.
    pub(crate) fn esnext_parse_field_definition(
        &mut self,
        pi: &PropertyInfo,
        is_static: bool,
    ) -> PResult<NodeId> {
        let mut value = None;
        if self.ty == TokenType::Eq {
            self.next()?;
            let old_in_func = self.in_function;
            self.in_function = true;
            value = Some(self.parse_maybe_assign(false, false)?);
            self.in_function = old_in_func;
        }
        self.semicolon()?;
        let flags = DeclarationFlags::get(DeclarationFlags::STATIC, is_static)
            | DeclarationFlags::get(DeclarationFlags::COMPUTED, pi.computed);
        Ok(self.finish(
            pi.start_loc,
            NodeKind::FieldDefinition(Box::new(FieldDefinition {
                base: MemberDefinition {
                    flags,
                    key: pi.key,
                    value,
                    decorators: Vec::new(),
                },
                type_annotation: None,
                field_parameter_index: -1,
            })),
        ))
    }

    // Generator function.sent Meta Property

    /// Port of com.semmle.jcorn.ESNextParser#parseFunction.
    pub(crate) fn esnext_parse_function(
        &mut self,
        start_loc: Position,
        is_statement: bool,
        allow_expression_body: bool,
        is_async: bool,
    ) -> PResult<NodeId> {
        if self.is_function_sent(is_statement) {
            let name = self.static_text("function");
            let meta = self.finish(
                start_loc,
                NodeKind::Identifier(Identifier { name: name.into() }),
            );
            self.next()?;
            let property = self.parse_ident(true)?;
            if !self.is_ident_named(Some(property), "sent") {
                self.raise_recoverable_node(
                    property,
                    "The only valid meta property for function is function.sent",
                )?;
            }
            return Ok(self.finish(
                start_loc,
                NodeKind::MetaProperty(MetaProperty {
                    meta: Some(meta),
                    property: Some(property),
                }),
            ));
        }
        self.base_parse_function(start_loc, is_statement, allow_expression_body, is_async)
    }

    /// Port of com.semmle.jcorn.ESNextParser#isFunctionSent.
    pub(crate) fn is_function_sent(&self, is_statement: bool) -> bool {
        self.options.esnext
            && !is_statement
            && self.in_generator
            && !self.in_async
            && self.ty == TokenType::Dot
    }

    // Class and Property Decorators

    /// Port of com.semmle.jcorn.ESNextParser#getTokenFromCode.
    pub(crate) fn esnext_get_token_from_code(&mut self, code: i32) -> PResult<()> {
        if self.options.esnext && code == 64 {
            self.pos += 1;
            self.finish_token(TokenType::At);
            return Ok(());
        }
        if self.options.esnext && code == 58 && self.input.char_at(self.pos + 1) == 58 {
            self.pos += 2;
            self.finish_token(TokenType::DoubleColon);
            return Ok(());
        }
        self.base_get_token_from_code(code)
    }

    /// Port of com.semmle.jcorn.ESNextParser#parseStatement.
    pub(crate) fn esnext_parse_statement(
        &mut self,
        declaration: bool,
        top_level: bool,
        exports: bool,
    ) -> PResult<Option<NodeId>> {
        let decorators = self.parse_decorators()?;
        let stmt = self.base_parse_statement(declaration, top_level, exports)?;
        if !decorators.is_empty() {
            if let Some(s) = stmt
                && self
                    .ast
                    .node_type(s)
                    .is(codeql_js_ast::NodeClass::ExportDeclaration)
            {
                let exported = match self.ast.kind(s) {
                    NodeKind::ExportDefaultDeclaration(e) => e.declaration,
                    NodeKind::ExportNamedDeclaration(e) => e.declaration,
                    _ => None,
                };
                if !exported.is_some_and(|e| self.add_class_decorators(e, &decorators)) {
                    self.raise_node(s, "Decorators can only be attached to class exports")?;
                }
            } else if let Some(s) = stmt
                && !self.add_class_decorators_to_declaration(s, &decorators)
            {
                self.raise_node(
                    s,
                    "Leading decorators must be attached to a class declaration",
                )?;
            }
        }
        Ok(stmt)
    }

    /// Adds decorators to a class declaration or expression; false if `id` is neither.
    fn add_class_decorators(&mut self, id: NodeId, decorators: &[NodeId]) -> bool {
        if let Some(class) = self.class_data_mut(id) {
            class.decorators.extend_from_slice(decorators);
            true
        } else {
            false
        }
    }

    /// Adds decorators to a class declaration; false if `id` is not one.
    fn add_class_decorators_to_declaration(&mut self, id: NodeId, decorators: &[NodeId]) -> bool {
        self.ast.node_type(id) == NodeType::ClassDeclaration
            && self.add_class_decorators(id, decorators)
    }

    fn class_data_mut(&mut self, id: NodeId) -> Option<&mut AClass> {
        match &mut self.ast.node_mut(id).kind {
            NodeKind::ClassDeclaration(c) => Some(&mut c.class),
            NodeKind::ClassExpression(c) => Some(&mut c.class),
            _ => None,
        }
    }

    /// Port of com.semmle.jcorn.ESNextParser#parseExprAtom.
    pub(crate) fn esnext_parse_expr_atom(&mut self) -> PResult<NodeId> {
        if self.ty == TokenType::At {
            let decorators = self.parse_decorators()?;
            let ce = self.parse_class(self.start_loc, false)?;
            self.add_class_decorators(ce, &decorators);
            return Ok(ce);
        }
        if self.ty == TokenType::DoubleColon {
            let loc = self.loc_at(self.start_loc);
            self.next()?;
            let inner_start = self.start;
            let inner_start_loc = self.start_loc;
            let atom = self.parse_expr_atom()?;
            let callee = self.parse_subscripts(atom, inner_start, inner_start_loc, true)?;
            if self.ast.node_type(callee) != NodeType::MemberExpression {
                self.raise_recoverable_node(
                    callee,
                    "Binding should be performed on a member expression.",
                )?;
            }
            return Ok(self.finish_with_loc(
                loc,
                NodeKind::BindExpression(BindExpression {
                    object: None,
                    callee: Some(callee),
                }),
            ));
        }
        if self.ty == TokenType::Import {
            let start_loc = self.start_loc;
            self.next()?;
            if self.eat(TokenType::Dot)? {
                return self.parse_import_meta(start_loc);
            }
            self.expect(TokenType::ParenL)?;
            return self.parse_dynamic_import(start_loc);
        }
        self.jsx_parse_expr_atom()
    }

    /// Port of com.semmle.jcorn.ESNextParser#parseClassMember.
    pub(crate) fn esnext_parse_class_member(&mut self, had_constructor: bool) -> PResult<NodeId> {
        let decorators = self.parse_decorators()?;
        let member = self.base_parse_class_member(had_constructor)?;
        let is_constructor = self
            .ast
            .get::<MethodDefinition>(member)
            .is_some_and(|m| m.is_constructor(&self.ast));
        if !decorators.is_empty() && is_constructor {
            self.raise_recoverable_node(
                member,
                "Decorators cannot be attached to class constructors.",
            )?;
        }
        if let Some(m) = self.ast.get_mut::<MemberDefinition>(member) {
            m.decorators.extend(decorators);
        }
        Ok(member)
    }

    /// Port of com.semmle.jcorn.ESNextParser#parseDecorators.
    pub(crate) fn parse_decorators(&mut self) -> PResult<Vec<NodeId>> {
        let mut result = Vec::new();
        while self.ty == TokenType::At {
            result.push(self.parse_decorator()?);
        }
        Ok(result)
    }

    /// Port of com.semmle.jcorn.ESNextParser#parseDecorator.
    fn parse_decorator(&mut self) -> PResult<NodeId> {
        let start = self.start_loc;
        self.next()?;
        let body = self.parse_decorator_body()?;
        Ok(self.finish(
            start,
            NodeKind::Decorator(Decorator {
                expression: Some(body),
            }),
        ))
    }

    /// Port of com.semmle.jcorn.ESNextParser#parseDecoratorBody.
    pub(crate) fn esnext_parse_decorator_body(&mut self) -> PResult<NodeId> {
        let start_pos = self.start;
        let start_loc = self.start_loc;
        let base = if self.ty == TokenType::ParenL {
            self.parse_paren_expression()?
        } else {
            self.parse_ident(true)?
        };
        self.parse_subscripts(base, start_pos, start_loc, false)
    }

    // Export extensions

    /// Port of com.semmle.jcorn.ESNextParser#parseExportRest.
    pub(crate) fn esnext_parse_export_rest(
        &mut self,
        export_start: LocId,
        exports: bool,
    ) -> PResult<Option<NodeId>> {
        if self.options.esnext && self.is_export_default_specifier() {
            let spec_start = self.start_loc;
            let exported = self.parse_ident(true)?;
            let spec = self.ast.make_export_specifier(None, Some(exported));
            let default_spec = self.finish(spec_start, NodeKind::ExportDefaultSpecifier(spec));
            let mut specifiers = vec![default_spec];
            if self.ty == TokenType::Comma && super::input::units_eq(self.lookahead(1, true), "*") {
                self.next()?;
                let spec_start = self.start_loc;
                self.expect(TokenType::Star)?;
                self.expect_contextual("as")?;
                let exported = self.parse_ident(false)?;
                let spec = self.ast.make_export_specifier(None, Some(exported));
                specifiers.push(self.finish(spec_start, NodeKind::ExportNamespaceSpecifier(spec)));
            } else {
                self.parse_export_specifiers_maybe(&mut specifiers, exports)?;
            }
            return self
                .finish_export_extension(export_start, specifiers)
                .map(Some);
        }
        self.base_parse_export_rest(export_start, exports)
    }

    /// The common end of the `ESNextParser` export extensions: `from` clause, attributes and the
    /// `ExportNamedDeclaration`.
    fn finish_export_extension(
        &mut self,
        export_start: LocId,
        specifiers: Vec<NodeId>,
    ) -> PResult<NodeId> {
        let source = self.parse_export_from(Some(&specifiers), None, true)?;
        let attributes = self.parse_import_or_export_attributes_and_semicolon()?;
        Ok(self.finish_with_loc(
            export_start,
            NodeKind::ExportNamedDeclaration(Box::new(ExportNamedDeclaration {
                declaration: None,
                specifiers,
                source,
                attributes,
                has_type_keyword: false,
            })),
        ))
    }

    /// Port of com.semmle.jcorn.ESNextParser#parseExportAll.
    pub(crate) fn esnext_parse_export_all(
        &mut self,
        export_start: LocId,
        star_loc: Position,
        exports: bool,
    ) -> PResult<NodeId> {
        if self.options.esnext && self.eat_contextual("as")? {
            let exported = self.parse_ident(false)?;
            let spec = self.ast.make_export_specifier(None, Some(exported));
            let ns_spec = self.finish(star_loc, NodeKind::ExportNamespaceSpecifier(spec));
            let mut specifiers = vec![ns_spec];
            self.parse_export_specifiers_maybe(&mut specifiers, exports)?;
            return self.finish_export_extension(export_start, specifiers);
        }
        self.base_parse_export_all(export_start, star_loc, exports)
    }

    /// Port of com.semmle.jcorn.ESNextParser#isExportDefaultSpecifier.
    fn is_export_default_specifier(&self) -> bool {
        if self.ty == TokenType::Name {
            return !self.value_is("type")
                && !self.value_is("async")
                && !self.value_is("interface")
                && !self.value_is("let");
        }
        if self.ty != TokenType::Default {
            return false;
        }
        super::input::units_eq(self.lookahead(1, true), ",")
            || self.lookahead_is_ident("from", true)
    }

    /// Port of com.semmle.jcorn.ESNextParser#parseExportSpecifiersMaybe.
    fn parse_export_specifiers_maybe(
        &mut self,
        specifiers: &mut Vec<NodeId>,
        exports: bool,
    ) -> PResult<()> {
        if self.eat(TokenType::Comma)? {
            specifiers.extend(self.parse_export_specifiers(exports)?);
        }
        Ok(())
    }

    // Function Bind Syntax

    /// Port of com.semmle.jcorn.ESNextParser#parseSubscript.
    pub(crate) fn esnext_parse_subscript(
        &mut self,
        base: NodeId,
        start_loc: Position,
        no_calls: bool,
    ) -> PResult<(NodeId, bool)> {
        if !no_calls && self.eat(TokenType::DoubleColon)? {
            let atom = self.parse_expr_atom()?;
            // Java evaluates `this.start` and `this.startLoc` after parsing the atom.
            let callee = self.parse_subscripts(atom, self.start, self.start_loc, true)?;
            let bind = self.finish(
                start_loc,
                NodeKind::BindExpression(BindExpression {
                    object: Some(base),
                    callee: Some(callee),
                }),
            );
            return Ok((bind, true));
        }
        self.base_parse_subscript(base, start_loc, no_calls)
    }

    // Optional Catch Binding

    /// Port of com.semmle.jcorn.ESNextParser#parseCatchClause.
    pub(crate) fn esnext_parse_catch_clause(&mut self, start_loc: Position) -> PResult<NodeId> {
        self.next()?;
        let mut param = None;
        if self.eat(TokenType::ParenL)? {
            let p = self.parse_binding_atom()?;
            self.check_lval(Some(p), true, None)?;
            self.expect(TokenType::ParenR)?;
            param = Some(p);
        } else if self.options.ecma_version < 10 {
            self.unexpected()?;
        }
        let body = self.parse_block(false)?;
        Ok(self.finish(
            start_loc,
            NodeKind::CatchClause(CatchClause {
                param,
                guard: None,
                body: Some(body),
            }),
        ))
    }

    // import.meta and dynamic import

    /// Port of com.semmle.jcorn.ESNextParser#parseImport.
    pub(crate) fn esnext_parse_import(&mut self, start_loc: Position) -> PResult<Option<NodeId>> {
        if !self.options.esnext {
            return self.base_parse_import(start_loc);
        }
        let start_pos = self.start;
        let loc = self.loc_at(start_loc);
        self.next()?;
        if self.eat(TokenType::Dot)? {
            let meta = self.parse_import_meta(start_loc)?;
            let expr = self.parse_expression_from_atom(meta, start_pos, start_loc, false)?;
            self.parse_expression_statement(false, start_loc, expr)
        } else if self.eat(TokenType::ParenL)? {
            let di = self.parse_dynamic_import(start_loc)?;
            let expr = self.parse_expression_from_atom(di, start_pos, start_loc, false)?;
            self.parse_expression_statement(false, start_loc, expr)
        } else {
            self.parse_import_rest(loc)
        }
    }

    /// Parses `import.meta` after `import` and `.`.
    ///
    /// Port of com.semmle.jcorn.ESNextParser#parseImportMeta.
    fn parse_import_meta(&mut self, loc: Position) -> PResult<NodeId> {
        let property_loc = self.start_loc;
        let property = self.parse_ident(true)?;
        if !self.is_ident_named(Some(property), "meta") {
            self.unexpected_loc(property_loc)?;
        }
        // The `import` identifier is never finished.
        let name = self.static_text("import");
        let meta = self.new_node(loc, NodeKind::Identifier(Identifier { name: name.into() }));
        Ok(self.finish(
            loc,
            NodeKind::MetaProperty(MetaProperty {
                meta: Some(meta),
                property: Some(property),
            }),
        ))
    }

    /// Parses a dynamic import after `import` and `(`.
    ///
    /// Port of com.semmle.jcorn.ESNextParser#parseDynamicImport.
    fn parse_dynamic_import(&mut self, start_loc: Position) -> PResult<NodeId> {
        let source = self.parse_maybe_assign(false, false)?;
        let mut attributes = None;
        if self.eat(TokenType::Comma)? && self.ty != TokenType::ParenR {
            // Skip if the comma was a trailing comma
            attributes = Some(self.parse_maybe_assign(false, false)?);
            self.eat(TokenType::Comma)?; // Allow trailing comma
        }
        self.expect(TokenType::ParenR)?;
        Ok(self.finish(
            start_loc,
            NodeKind::DynamicImport(DynamicImport {
                source: Some(source),
                attributes,
            }),
        ))
    }

    // Asynchronous iteration

    /// Port of com.semmle.jcorn.ESNextParser#parseForStatement.
    pub(crate) fn esnext_parse_for_statement(&mut self, start_loc: Position) -> PResult<NodeId> {
        let start_pos = self.start;
        let mut is_await = false;
        if (self.in_async || (self.options.esnext && !self.in_function))
            && self.eat_contextual("await")?
        {
            is_await = true;
        }
        let for_stmt = self.base_parse_for_statement(start_loc)?;
        if is_await {
            if let Some(f) = self.ast.get_mut::<ForOfStatement>(for_stmt) {
                f.is_await = true;
            } else {
                self.raise_recoverable(
                    start_pos,
                    "Only for-of statements can be annotated with 'await'.",
                )?;
            }
        }
        Ok(for_stmt)
    }

    /// Port of com.semmle.jcorn.ESNextParser#parseGeneratorMarker: always allows `*`, even if
    /// `is_async`.
    pub(crate) fn esnext_parse_generator_marker(&mut self, _is_async: bool) -> PResult<bool> {
        self.eat(TokenType::Star)
    }

    // Numeric separators

    /// Port of com.semmle.jcorn.ESNextParser#readInt.
    pub(crate) fn esnext_read_int(&mut self, radix: i32, len: Option<i64>) -> Option<f64> {
        // implementation mostly copied from the core
        let start = self.pos;
        let mut code = -1;
        let mut total = 0.0;
        // no leading underscore
        let mut underscore_allowed = false;
        let e = len.unwrap_or(i64::MAX);
        let mut i = 0;
        while i < e {
            if self.pos >= self.input.len() {
                break;
            }
            code = i32::from(self.input.unit(self.pos));
            if code == '_' as i32 {
                if underscore_allowed {
                    self.seen_underscore_numeric_separator = true;
                    // no adjacent underscores
                    underscore_allowed = false;
                    self.pos += 1;
                    i += 1;
                    continue;
                }
            } else {
                underscore_allowed = true;
            }
            let val = super::tokenize::digit_val(code);
            if val >= radix {
                break;
            }
            self.pos += 1;
            total = total * f64::from(radix) + f64::from(val);
            i += 1;
        }
        if self.pos == start || len.is_some_and(|len| (self.pos - start) as i64 != len) {
            return None;
        }
        if code == '_' as i32 {
            // no trailing underscore
            return None;
        }
        Some(total)
    }
}
