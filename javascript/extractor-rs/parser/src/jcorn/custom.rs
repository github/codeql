//! Mozilla (JavaScript 1.8.5), `JScript`, V8 and E4X extensions.
//!
//! Port of `com.semmle.jcorn.CustomParser`. Apart from the `const` keyword, its overrides only differ
//! from `super` when `mozExtensions`, `jscript`, `v8Extensions` or `e4x` is on, which `JcornWrapper`
//! only enables when it retries a failed parse.

use codeql_js_ast::{
    ABinaryExpression, AFunctionExpression, ArrayExpression, CatchClause, ClassExpression,
    ComprehensionBlock, ComprehensionExpression, Decorator, ExpressionStatement,
    FunctionDeclaration, Identifier, InvokeExpression, JavaString, LetExpression, LetStatement,
    MemberExpression, NodeId, NodeKind, Position, SourceLocation, XMLAnyName, XMLAttributeSelector,
    XMLDotDotExpression, XMLFilterExpression,
};

use super::expression::ParenthesisedExpressions;
use super::identifiers::is_identifier_char;
use super::token_type::TokenType;
use super::{PResult, Parser};

/// Port of com.semmle.jcorn.CustomParser#CustomParser: recognises `const` as a keyword,
/// irrespective of the ECMAScript version.
pub(crate) fn custom_init(p: &mut Parser) {
    p.keywords.add("const");
}

impl Parser {
    // Guarded `catch` clauses

    /// Port of com.semmle.jcorn.CustomParser#parseTryStatement.
    pub(crate) fn custom_parse_try_statement(&mut self, start_loc: Position) -> PResult<NodeId> {
        if !self.options.moz_extensions {
            return self.base_parse_try_statement(start_loc);
        }
        self.next()?;
        let block = self.parse_block(false)?;
        let mut handler = None;
        let mut guarded_handlers = Vec::new();
        while self.ty == TokenType::Catch {
            let catch_start_loc = self.start_loc;
            let katch = self.parse_catch_clause(catch_start_loc)?;
            if handler.is_some() {
                self.raise_loc(catch_start_loc, "Catch after unconditional catch")?;
            }
            if self
                .ast
                .get::<CatchClause>(katch)
                .is_some_and(|c| c.guard.is_some())
            {
                guarded_handlers.push(katch);
            } else {
                handler = Some(katch);
            }
        }
        let finalizer = if self.eat(TokenType::Finally)? {
            Some(self.parse_block(false)?)
        } else {
            None
        };
        if handler.is_none() && finalizer.is_none() && guarded_handlers.is_empty() {
            self.raise_loc(start_loc, "Missing catch or finally clause")?;
        }
        let ts = self
            .ast
            .make_try_statement(Some(block), handler, guarded_handlers, finalizer);
        Ok(self.finish(start_loc, NodeKind::TryStatement(Box::new(ts))))
    }

    /// Port of com.semmle.jcorn.CustomParser#parseCatchClause: guarded `catch` clauses and omitted
    /// catch bindings.
    pub(crate) fn custom_parse_catch_clause(&mut self, start_loc: Position) -> PResult<NodeId> {
        if !self.options.moz_extensions {
            return self.esnext_parse_catch_clause(start_loc);
        }
        self.next()?;
        let mut param = None;
        let mut guard = None;
        if self.eat(TokenType::ParenL)? {
            let p = self.parse_binding_atom()?;
            self.check_lval(Some(p), true, None)?;
            if self.eat(TokenType::If)? {
                guard = Some(self.parse_expression(false)?);
            }
            self.expect(TokenType::ParenR)?;
            param = Some(p);
        } else if !self.options.esnext {
            self.unexpected()?;
        }
        let body = self.parse_block(false)?;
        Ok(self.finish(
            start_loc,
            NodeKind::CatchClause(CatchClause {
                param,
                guard,
                body: Some(body),
            }),
        ))
    }

    // `let` statements and expressions

    /// Port of com.semmle.jcorn.CustomParser#mayFollowLet.
    pub(crate) fn custom_may_follow_let(&self, c: i32) -> bool {
        self.options.moz_extensions && c == '(' as i32 || self.base_may_follow_let(c)
    }

    /// Port of com.semmle.jcorn.CustomParser#parseVarStatement.
    pub(crate) fn custom_parse_var_statement(
        &mut self,
        start_loc: Position,
        kind: &'static str,
    ) -> PResult<NodeId> {
        if !self.options.moz_extensions {
            return self.base_parse_var_statement(start_loc, kind);
        }
        self.next()?;
        if kind == "let" && self.eat(TokenType::ParenL)? {
            // this is a `let` statement or expression
            return self.parse_let_expression(start_loc, true);
        }
        let node = self.parse_var(start_loc, false, kind)?;
        self.semicolon()?;
        Ok(self.finish_node(node))
    }

    /// Port of com.semmle.jcorn.CustomParser#parseExprAtom. Each extension is a separate function,
    /// which keeps this frame on the path of every nested atom small.
    pub(crate) fn custom_parse_expr_atom(&mut self) -> PResult<NodeId> {
        if self.options.moz_extensions && self.is_contextual("let") {
            self.parse_let_expression_atom()
        } else if self.options.moz_extensions && self.ty == TokenType::BracketL {
            self.parse_moz_array()
        } else if self.options.v8_extensions && self.ty == TokenType::Modulo {
            self.parse_v8_native()
        } else if self.options.e4x && self.ty == TokenType::At {
            self.parse_decorated_class_or_attribute_selector()
        } else {
            self.esnext_parse_expr_atom()
        }
    }

    /// The `let` expression case of `CustomParser#parseExprAtom`.
    #[inline(never)]
    fn parse_let_expression_atom(&mut self) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        self.next()?;
        self.expect(TokenType::ParenL)?;
        self.parse_let_expression(start_loc, false)
    }

    /// The array (comprehension) case of `CustomParser#parseExprAtom`.
    #[inline(never)]
    fn parse_moz_array(&mut self) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        self.next()?;
        // check whether this is array comprehension or regular array
        if self.ty == TokenType::For {
            let c = self.parse_comprehension(start_loc, false, None)?;
            self.expect(TokenType::BracketR)?;
            return Ok(self.finish_node(c));
        }
        let elements = if self.ty == TokenType::Comma
            || self.ty == TokenType::BracketR
            || self.ty == TokenType::Ellipsis
        {
            self.parse_expr_list(TokenType::BracketR, true, true)?
        } else {
            let first_expr = self.parse_maybe_assign(false, false)?;
            // check whether this is a postfix array comprehension
            if self.ty == TokenType::For || self.ty == TokenType::If {
                let c = self.parse_comprehension(start_loc, false, Some(first_expr))?;
                self.expect(TokenType::BracketR)?;
                return Ok(self.finish_node(c));
            }
            self.eat(TokenType::Comma)?;
            let mut elements = vec![Some(first_expr)];
            elements.extend(self.parse_expr_list(TokenType::BracketR, true, true)?);
            elements
        };
        Ok(self.finish(
            start_loc,
            NodeKind::ArrayExpression(ArrayExpression { elements }),
        ))
    }

    /// The V8 native call case of `CustomParser#parseExprAtom`.
    #[inline(never)]
    fn parse_v8_native(&mut self) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        self.next()?;
        let builtin_name = self.parse_ident(true)?;
        let mut units = vec![u16::from(b'%')];
        units.extend(self.ident_name(builtin_name).unwrap_or_default());
        let name = self.ast.alloc_utf16(&units);
        let name = self.finish(start_loc, NodeKind::Identifier(Identifier { name }));
        self.expect(TokenType::ParenL)?;
        let arguments = self.parse_expr_list(TokenType::ParenR, false, false)?;
        Ok(self.finish(
            start_loc,
            NodeKind::CallExpression(Box::new(InvokeExpression {
                callee: Some(name),
                type_arguments: Vec::new(),
                arguments: arguments.into_iter().flatten().collect(),
                optional: false,
                on_optional_chain: false,
            })),
        ))
    }

    /// The E4X `@` case of `CustomParser#parseExprAtom`.
    #[inline(never)]
    fn parse_decorated_class_or_attribute_selector(&mut self) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        // this could be either a decorator or an attribute selector; we first try parsing it as a
        // decorator, and then convert it to an attribute selector if the next token turns out not
        // to be `class`
        let decorators = self.parse_decorators()?;
        if decorators.len() == 1
            && self.ty != TokenType::Class
            && let Some(attr) = self.decorator_to_attribute_selector(decorators[0])
        {
            return Ok(attr);
        }
        let ce = self.parse_class(start_loc, false)?;
        if let Some(c) = self.ast.get_mut::<ClassExpression>(ce) {
            c.class.decorators.extend(decorators);
        }
        Ok(ce)
    }

    /// Parses the rest of a `let` statement or expression after `let (`.
    ///
    /// Port of com.semmle.jcorn.CustomParser#parseLetExpression.
    fn parse_let_expression(
        &mut self,
        start_loc: Position,
        maybe_statement: bool,
    ) -> PResult<NodeId> {
        let decl = self.parse_var(start_loc, false, "let")?;
        let head = match self.ast.kind(decl) {
            NodeKind::VariableDeclaration(vd) => vd.declarations.clone(),
            _ => Vec::new(),
        };
        self.expect(TokenType::ParenR)?;

        if self.ty == TokenType::BraceL {
            if !maybe_statement {
                // must be the start of an object literal
                let body = self.parse_obj(false)?;
                return Ok(self.finish(
                    start_loc,
                    NodeKind::LetExpression(LetExpression {
                        head,
                        body: Some(body),
                    }),
                ));
            }
            let body = self.parse_block(false)?;
            Ok(self.finish(
                start_loc,
                NodeKind::LetStatement(LetStatement {
                    head,
                    body: Some(body),
                }),
            ))
        } else if maybe_statement {
            let body = self.parse_statement(true, false, false)?;
            if body.is_none() {
                self.unexpected_loc(start_loc)?;
            }
            Ok(self.finish(
                start_loc,
                NodeKind::LetStatement(LetStatement { head, body }),
            ))
        } else {
            let body = self.parse_expression(false)?;
            Ok(self.finish(
                start_loc,
                NodeKind::LetExpression(LetExpression {
                    head,
                    body: Some(body),
                }),
            ))
        }
    }

    // Expression closures and JScript methods

    /// Port of com.semmle.jcorn.CustomParser#parseFunction.
    pub(crate) fn custom_parse_function(
        &mut self,
        start_loc: Position,
        is_statement: bool,
        allow_expression_body: bool,
        is_async: bool,
    ) -> PResult<NodeId> {
        if self.is_function_sent(is_statement) {
            return self.esnext_parse_function(
                start_loc,
                is_statement,
                allow_expression_body,
                is_async,
            );
        }
        let allow_expression_body = allow_expression_body || self.options.moz_extensions;
        let saved = self.save_function_state();
        let (generator, mut id) = self.parse_function_name(is_statement, is_async)?;
        let mut iface = None;
        if self.options.jscript && is_statement && self.eat_double_colon()? {
            iface = id;
            id = Some(self.parse_ident(false)?);
        }
        let result = self.parse_function_rest(
            start_loc,
            is_statement,
            allow_expression_body,
            saved,
            generator,
            id,
        )?;
        match (iface, id) {
            (Some(iface), Some(id)) => Ok(self.jscript_method_to_assignment(iface, id, result)),
            _ => Ok(result),
        }
    }

    /// Translates a `JScript` double colon method declaration `function A::f(...) { ... }` into
    /// `A.f = function f(...) { ... };`.
    fn jscript_method_to_assignment(
        &mut self,
        iface: NodeId,
        id: NodeId,
        result: NodeId,
    ) -> NodeId {
        let iface_name = self.ast.get::<Identifier>(iface).map(|i| i.name);
        let id_name = self.ast.get::<Identifier>(id).map(|i| i.name);
        let (Some(iface_name), Some(id_name)) = (iface_name, id_name) else {
            return result;
        };
        // Java's synthetic `iface.getName() + "::" + id.getName()`.
        let mem_source = self
            .ast
            .js_str(iface_name)
            .concat(&JavaString::from("::"))
            .concat(&self.ast.js_str(id_name))
            .to_string_lossy()
            .into_owned();
        let mem_source = self.ast.alloc_text(&mem_source);
        let mem_loc = self.ast.alloc_loc(SourceLocation {
            source: Some(mem_source),
            start: self.ast.node_loc(iface).start,
            end: self.ast.node_loc(id).end,
        });
        let id_loc = self.ast.node(id).loc;
        let property = self
            .ast
            .alloc(id_loc, NodeKind::Identifier(Identifier { name: id_name }));
        let mem = self.ast.alloc(
            mem_loc,
            NodeKind::MemberExpression(MemberExpression {
                object: Some(iface),
                property: Some(property),
                computed: false,
                optional: false,
                on_optional_chain: false,
            }),
        );
        let loc = self.ast.node(result).loc;
        let Some(function) = self
            .ast
            .get::<FunctionDeclaration>(result)
            .map(|f| f.function.clone())
        else {
            return result;
        };
        let fun = self.ast.alloc(
            loc,
            NodeKind::FunctionExpression(Box::new(AFunctionExpression { function })),
        );
        let operator = self.static_text("=");
        let assgn = self.ast.alloc(
            loc,
            NodeKind::AssignmentExpression(ABinaryExpression {
                operator,
                left: mem,
                right: fun,
            }),
        );
        self.ast.alloc(
            loc,
            NodeKind::ExpressionStatement(ExpressionStatement {
                expression: Some(assgn),
            }),
        )
    }

    /// Port of com.semmle.jcorn.CustomParser#eatDoubleColon.
    fn eat_double_colon(&mut self) -> PResult<bool> {
        if self.eat(TokenType::Colon)? {
            self.expect(TokenType::Colon)?;
            Ok(true)
        } else {
            self.eat(TokenType::DoubleColon)
        }
    }

    /// Port of com.semmle.jcorn.CustomParser#parseMaybeAssign: accepts `yield` in non-generator
    /// functions.
    pub(crate) fn custom_parse_maybe_assign(
        &mut self,
        no_in: bool,
        after_left_parse: bool,
    ) -> PResult<NodeId> {
        if self.options.moz_extensions && self.is_contextual("yield") {
            if !self.in_function {
                self.raise_loc(self.start_loc, "Yield not in function")?;
            }
            return self.parse_yield();
        }
        self.base_parse_maybe_assign(no_in, after_left_parse)
    }

    // Comprehensions

    /// Parses the `for` blocks and `if` filter of a comprehension, and its body unless given; the
    /// result is not finished.
    ///
    /// Port of com.semmle.jcorn.CustomParser#parseComprehension.
    fn parse_comprehension(
        &mut self,
        start_loc: Position,
        is_generator: bool,
        body: Option<NodeId>,
    ) -> PResult<NodeId> {
        let mut blocks = Vec::new();
        while self.ty == TokenType::For {
            let block_start = self.start_loc;
            let mut of = false;
            self.next()?;
            if self.eat_contextual("each")? {
                of = true;
            }
            self.expect(TokenType::ParenL)?;
            let left = self.parse_binding_atom()?;
            self.check_lval(Some(left), true, None)?;
            if self.eat_contextual("of")? {
                of = true;
            } else {
                self.expect(TokenType::In)?;
            }
            let right = self.parse_expression(false)?;
            self.expect(TokenType::ParenR)?;
            blocks.push(self.finish(
                block_start,
                NodeKind::ComprehensionBlock(ComprehensionBlock {
                    left: Some(left),
                    right: Some(right),
                    of,
                }),
            ));
        }
        let filter = if self.eat(TokenType::If)? {
            Some(self.parse_paren_expression()?)
        } else {
            None
        };
        let body = match body {
            Some(b) => b,
            None => self.parse_expression(false)?,
        };
        Ok(self.new_node(
            start_loc,
            NodeKind::ComprehensionExpression(Box::new(ComprehensionExpression {
                body: Some(body),
                blocks,
                filter,
                generator: is_generator,
            })),
        ))
    }

    /// Port of com.semmle.jcorn.CustomParser#parseParenAndDistinguishExpression: generator
    /// comprehensions.
    pub(crate) fn custom_parse_paren_and_distinguish_expression(
        &mut self,
        can_be_arrow: bool,
    ) -> PResult<NodeId> {
        if self.options.moz_extensions
            && let Some(c) = self.parse_leading_generator_comprehension()?
        {
            return Ok(c);
        }
        let res = self.base_parse_paren_and_distinguish_expression(can_be_arrow)?;
        Ok(self.unwrap_generator_comprehension(res))
    }

    /// Parses `(for (...) ...)` if the next token is `for`, suggesting a generator comprehension.
    #[inline(never)]
    fn parse_leading_generator_comprehension(&mut self) -> PResult<Option<NodeId>> {
        let start_loc = self.start_loc;
        let end = self.input.skip_white_space(self.pos, true);
        if end + 3 < self.input.len()
            && self.input.slice_eq(end, end + 3, "for")
            && !is_identifier_char(self.input.char_at(end + 3), true)
        {
            self.next()?;
            let c = self.parse_comprehension(start_loc, true, None)?;
            self.expect(TokenType::ParenR)?;
            return Ok(Some(self.finish_node(c)));
        }
        Ok(None)
    }

    /// A parenthesised generator comprehension becomes a comprehension with the parentheses'
    /// location (unfinished, like in Java).
    #[inline(never)]
    fn unwrap_generator_comprehension(&mut self, res: NodeId) -> NodeId {
        if let NodeKind::ParenthesizedExpression(p) = self.ast.kind(res)
            && let Some(inner) = p.expression
            && let NodeKind::ComprehensionExpression(c) = self.ast.kind(inner)
            && c.generator
        {
            let c = c.clone();
            let loc = self.ast.node(res).loc;
            return self.ast.alloc(loc, NodeKind::ComprehensionExpression(c));
        }
        res
    }

    /// Port of com.semmle.jcorn.CustomParser#parseParenthesisedExpression: postfix generator
    /// comprehensions.
    pub(crate) fn custom_parse_parenthesised_expression(
        &mut self,
        allow_trailing_comma: bool,
        paren_exprs: &mut ParenthesisedExpressions,
        first: bool,
    ) -> PResult<bool> {
        let cont =
            self.base_parse_parenthesised_expression(allow_trailing_comma, paren_exprs, first)?;
        if self.options.moz_extensions
            && paren_exprs.expr_list.len() == 1
            && self.ty == TokenType::For
        {
            let body = paren_exprs.expr_list.remove(0);
            let start = self.ast.node_loc(body).start;
            let c = self.parse_comprehension(start, true, Some(body))?;
            let c = self.finish_node(c);
            paren_exprs.expr_list.push(c);
            return Ok(false);
        }
        Ok(cont)
    }

    // `for each` loops

    /// Port of com.semmle.jcorn.CustomParser#parseForStatement.
    pub(crate) fn custom_parse_for_statement(&mut self, start_loc: Position) -> PResult<NodeId> {
        let mut each = false;
        if self.options.moz_extensions && self.is_contextual("each") {
            self.next()?;
            each = true;
        }
        let after_each = self.start_loc;
        let result = self.esnext_parse_for_statement(start_loc)?;
        if each {
            if let NodeKind::ForInStatement(fis) = self.ast.kind(result) {
                // Java creates a new statement from the old one's parts; its constructor splits
                // a default value off the left-hand side again.
                let base = self
                    .ast
                    .make_enhanced_for(fis.base.left, fis.base.right, fis.base.body);
                let loc = self.ast.node(result).loc;
                return Ok(self.ast.alloc(
                    loc,
                    NodeKind::ForInStatement(codeql_js_ast::ForInStatement { base, each: true }),
                ));
            }
            self.raise_loc(after_each, "Bad for-each statement.")?;
        }
        Ok(result)
    }

    // Rhino/Nashorn-style `new` expressions with last argument after `)`

    /// Port of com.semmle.jcorn.CustomParser#parseNew.
    pub(crate) fn custom_parse_new(&mut self) -> PResult<NodeId> {
        let res = self.base_parse_new()?;
        if matches!(self.ast.kind(res), NodeKind::NewExpression(_))
            && self.options.moz_extensions
            && !self.can_insert_semicolon()
            && self.ty == TokenType::BraceL
        {
            let obj = self.parse_obj(false)?;
            if let Some(n) = self.ast.get_mut::<InvokeExpression>(res) {
                n.arguments.push(obj);
            }
            return Ok(self.finish_node(res));
        }
        Ok(res)
    }

    // E4X
    //
    // PrimaryExpression :
    //     PropertyIdentifier
    //     XMLInitialiser
    //     XMLListInitialiser
    //
    // PropertyIdentifier :
    //     AttributeIdentifier
    //     QualifiedIdentifier
    //     WildcardIdent
    //
    // AttributeIdentifier :
    //     @ PropertySelector
    //     @ QualifiedIdentifier
    //     @ [ Expression ]
    //
    // PropertySelector :
    //     Identifier
    //     WildcardIdentifier
    //
    // QualifiedIdentifier :
    //     PropertySelector :: PropertySelector
    //     PropertySelector :: [ Expression ]
    //
    // WildcardIdentifier :
    //     *
    //
    // MemberExpression :
    //     MemberExpression . PropertyIdentifier
    //     MemberExpression .. Identifier
    //     MemberExpression .. PropertyIdentifier
    //     MemberExpression . ( Expression )
    //
    // DefaultXMLNamespaceStatement :
    //     default xml namespace = Expression

    /// Port of com.semmle.jcorn.CustomParser#getTokenFromCode: the E4X `..` token.
    pub(crate) fn custom_get_token_from_code(&mut self, code: i32) -> PResult<()> {
        if self.options.e4x
            && code == '.' as i32
            && self.input.char_at(self.pos + 1) == '.' as i32
            && self.input.char_at(self.pos + 2) != '.' as i32
        {
            self.pos += 2;
            self.finish_token(TokenType::DoubleDot);
            return Ok(());
        }
        self.flow_get_token_from_code(code)
    }

    /// Port of com.semmle.jcorn.CustomParser#parseSubscript: E4X property, attribute and
    /// descendant accesses, and filter expressions.
    pub(crate) fn custom_parse_subscript(
        &mut self,
        base: NodeId,
        start_loc: Position,
        no_calls: bool,
    ) -> PResult<(NodeId, bool)> {
        if self.options.e4x && self.eat(TokenType::Dot)? {
            let start = self.loc_at(start_loc);
            if self.eat(TokenType::ParenL)? {
                let filter = self.parse_expression(false)?;
                self.expect(TokenType::ParenR)?;
                let node = self.finish_with_loc(
                    start,
                    NodeKind::XMLFilterExpression(XMLFilterExpression {
                        left: Some(base),
                        right: Some(filter),
                    }),
                );
                return Ok((node, true));
            }
            let property = self.parse_property_identifier_or_identifier()?;
            let on_optional_chain = self.ast.is_on_optional_chain(false, Some(base));
            let node = self.finish_with_loc(
                start,
                NodeKind::MemberExpression(MemberExpression {
                    object: Some(base),
                    property: Some(property),
                    computed: false,
                    optional: false,
                    on_optional_chain,
                }),
            );
            return Ok((node, true));
        } else if self.eat(TokenType::DoubleDot)? {
            let start = self.loc_at(start_loc);
            let property = self.parse_property_identifier_or_identifier()?;
            let node = self.finish_with_loc(
                start,
                NodeKind::XMLDotDotExpression(XMLDotDotExpression {
                    left: Some(base),
                    right: Some(property),
                }),
            );
            return Ok((node, true));
        }
        self.flow_parse_subscript(base, start_loc, no_calls)
    }

    /// Parses an attribute identifier, a wildcard identifier, a qualified identifier, or a plain
    /// identifier.
    ///
    /// Port of com.semmle.jcorn.CustomParser#parsePropertyIdentifierOrIdentifier.
    fn parse_property_identifier_or_identifier(&mut self) -> PResult<NodeId> {
        let start = self.start_loc;
        if self.eat(TokenType::At)? {
            // attribute identifier
            self.parse_attribute_identifier(start)
        } else {
            self.parse_property_selector(start)
        }
    }

    /// Parses a property selector, that is, either a wildcard identifier or a plain identifier.
    ///
    /// Port of com.semmle.jcorn.CustomParser#parsePropertySelector.
    fn parse_property_selector(&mut self, start: Position) -> PResult<NodeId> {
        if self.eat(TokenType::Star)? {
            // wildcard identifier
            Ok(self.finish(start, NodeKind::XMLAnyName(XMLAnyName)))
        } else {
            self.parse_ident(true)
        }
    }

    /// Parses an attribute identifier, either computed (`[ Expr ]`) or a possibly qualified
    /// identifier.
    ///
    /// Port of com.semmle.jcorn.CustomParser#parseAttributeIdentifier.
    fn parse_attribute_identifier(&mut self, start: Position) -> PResult<NodeId> {
        let loc = self.loc_at(start);
        let (attribute, computed) = if self.eat(TokenType::BracketL)? {
            let idx = self.parse_expression(false)?;
            self.expect(TokenType::BracketR)?;
            (idx, true)
        } else {
            (self.parse_property_selector(self.start_loc)?, false)
        };
        Ok(self.finish_with_loc(
            loc,
            NodeKind::XMLAttributeSelector(XMLAttributeSelector {
                attribute: Some(attribute),
                computed,
            }),
        ))
    }

    /// Port of com.semmle.jcorn.CustomParser#parseDecoratorBody: E4X `@[expr]`.
    pub(crate) fn custom_parse_decorator_body(&mut self) -> PResult<NodeId> {
        let start = self.start_loc;
        if self.options.e4x && self.eat(TokenType::BracketL)? {
            // this must be an attribute selector, so only allow a single expression followed by
            // a right bracket, which will later be converted by `decorator_to_attribute_selector`
            let element = self.parse_expression(false)?;
            self.expect(TokenType::BracketR)?;
            return Ok(self.finish(
                start,
                NodeKind::ArrayExpression(ArrayExpression {
                    elements: vec![Some(element)],
                }),
            ));
        }
        self.esnext_parse_decorator_body()
    }

    /// Converts a decorator that resulted from mis-parsing an attribute selector into an
    /// attribute selector (which is not finished, but shares the decorator's location).
    ///
    /// Port of com.semmle.jcorn.CustomParser#decoratorToAttributeSelector.
    fn decorator_to_attribute_selector(&mut self, d: NodeId) -> Option<NodeId> {
        let e = self.ast.get::<Decorator>(d)?.expression?;
        let (attribute, computed) = match self.ast.kind(e) {
            NodeKind::ArrayExpression(ae) if ae.elements.len() == 1 => (ae.elements[0], true),
            _ if self.ast.get::<Identifier>(e).is_some() => (Some(e), false),
            _ => return None,
        };
        let loc = self.ast.node(d).loc;
        Some(self.ast.alloc(
            loc,
            NodeKind::XMLAttributeSelector(XMLAttributeSelector {
                attribute,
                computed,
            }),
        ))
    }

    /// Port of com.semmle.jcorn.CustomParser#readToken: skips XML processing instructions.
    pub(crate) fn custom_read_token(&mut self, mut code: i32) -> PResult<()> {
        // skip XML processing instructions (which are allowed in E4X, but not in JSX); there is a
        // lexical ambiguity between an XML processing instruction starting a chunk of E4X content
        // and a Flow type annotation (both can start with `<?`) hence if we can't find the closing
        // `?>` of a putative XML processing instruction we backtrack and try lexing as something
        // else; to avoid frequent backtracking, we only consider `<?xml ...?>` processing
        // instructions; while other processing instructions are technically possible, they are
        // unlikely in practice
        if self.options.e4x {
            while code == '<' as i32 {
                if !self.input.slice_eq(self.pos + 1, self.pos + 5, "?xml") {
                    break;
                }
                let old_pos = self.pos;
                self.pos += 5;
                if !self.jsx_read_until("?>") {
                    // didn't find a closing `?>`, so backtrack
                    self.pos = old_pos;
                    break;
                }
                self.skip_space()?;
                code = self.full_char_code_at_pos();
            }
        }
        self.flow_read_token(code)
    }

    /// Port of `com.semmle.jcorn.CustomParser#jsx_readChunk`: skips XML comments, processing
    /// instructions and CDATA markup inside XML literals.
    pub(crate) fn custom_jsx_read_chunk(
        &mut self,
        out: &mut Vec<u16>,
        chunk_start: usize,
        ch: i32,
    ) -> PResult<Option<usize>> {
        // skip XML comments, processing instructions and CDATA (which are allowed in E4X, but not
        // in JSX); unlike in `custom_read_token` above, we know that we're inside JSX/E4X code, so
        // there is no ambiguity with Flow type annotations
        if self.options.e4x && ch == '<' as i32 {
            if self.input.slice_eq(self.pos + 1, self.pos + 4, "!--") {
                out.extend_from_slice(self.input.slice(chunk_start, self.pos));
                self.pos += 4;
                self.jsx_read_until("-->");
                return Ok(Some(self.pos));
            } else if self.input.char_at(self.pos + 1) == '?' as i32 {
                out.extend_from_slice(self.input.slice(chunk_start, self.pos));
                self.pos += 2;
                self.jsx_read_until("?>");
                return Ok(Some(self.pos));
            } else if self.input.slice_eq(self.pos + 1, self.pos + 9, "![CDATA[") {
                out.extend_from_slice(self.input.slice(chunk_start, self.pos));
                self.pos += 9;
                let cdata_start = self.pos;
                self.jsx_read_until("]]>");
                // Without a closing `]]>` this end precedes the start, and Java throws.
                out.extend_from_slice(self.input.slice(cdata_start, self.pos - 3));
                return Ok(Some(self.pos));
            }
        }
        self.jsx_jsx_read_chunk(out, chunk_start, ch)
    }

    /// Advances past the next occurrence of `terminator`; if there is none, stops where it can no
    /// longer start and returns false.
    ///
    /// Port of `com.semmle.jcorn.CustomParser#jsx_readUntil`.
    fn jsx_read_until(&mut self, terminator: &str) -> bool {
        let fst = i32::from(terminator.as_bytes()[0]);
        let len = terminator.len();
        while self.pos + len <= self.input.len() {
            if self.input.char_at(self.pos) == fst
                && self.input.slice_eq(self.pos, self.pos + len, terminator)
            {
                self.pos += len;
                return true;
            }
            self.pos += 1;
        }
        false
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use super::super::{Config, STACK_SIZE, SourceType, parse};

    /// Parses `src` on a thread with the stack the parser needs; whether it has an AST.
    pub(crate) fn parse_deep(
        source_type: SourceType,
        src: String,
    ) -> Result<bool, super::super::Crash> {
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn(move || {
                parse(&Config::new(true), source_type, ".js", Arc::from(src))
                    .map(|r| r.root.is_some())
            })
            .expect("spawn")
            .join()
            .expect("join")
    }

    /// Nesting as deep as Java parses it in `JcornWrapper`'s retry with all extensions
    /// (`-Xss16m`, warm JIT, the default 27 GiB heap of a 108 GiB host).
    #[test]
    fn nesting_at_java_depth_parses() {
        // Not valid without the Mozilla extensions, so the extensions' retry parses the rest.
        let retry = "function q() 1;\n";
        let nest = |open: &str, inner: &str, close: &str, n: usize| {
            format!("{retry}{}{inner}{};", open.repeat(n), close.repeat(n))
        };
        for (what, src) in [
            ("arrays", nest("[", "", "]", 103_867)),
            ("let expressions", nest("x = let (a) ", "1", "", 47_757)),
            ("let statements", nest("let (a) ", "", "", 46_198)),
            (
                "comprehensions",
                nest("x = [x for (x of ", "y", ")]", 36_067),
            ),
            (
                "generator comprehensions",
                nest("x = (x for (x of ", "y", "))", 26_326),
            ),
            ("parentheses", nest("(", "x", ")", 57_109)),
            ("E4X filters", nest("x.(", "x", ")", 64_901)),
            ("E4X attribute selectors", nest("x.@[", "x", "]", 56_329)),
            (
                "new with object argument",
                nest("x = new X {a: ", "1", "}", 31_391),
            ),
        ] {
            assert_eq!(parse_deep(SourceType::Script, src), Ok(true), "{what}");
        }
    }
}
