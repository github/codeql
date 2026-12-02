//! Statement parsing.
//!
//! Port of the `statement.js` part of `com.semmle.jcorn.Parser`.

use codeql_js_ast::{
    AClass, AFunctionExpression, BlockStatement, ClassBody, ClassDeclaration, ClassExpression,
    DebuggerStatement, DeclarationFlags, DoWhileStatement, EmptyStatement, ExportAllDeclaration,
    ExportDefaultDeclaration, ExportNamedDeclaration, ExpressionStatement, ForInStatement,
    ForOfStatement, ForStatement, FunctionDeclaration, Identifier, IfStatement, ImportDeclaration,
    ImportPhaseModifier, JavaString, JsStr, JumpStatement, LabeledStatement, LiteralValue,
    MemberDefinition, MethodDefinition, MethodKind, NodeId, NodeKind, NodeType, Position, Program,
    ReturnStatement, StaticInitializer, SwitchCase, SwitchStatement, ThrowStatement,
    VariableDeclaration, VariableDeclarator, WhileStatement, WithStatement,
};
use codeql_js_java::string::is_regex_space;

use super::expression::PropertyInfo;
use super::identifiers::{is_identifier_char, is_identifier_start};
use super::input;
use super::token_type::TokenType;
use super::{LabelInfo, PResult, Parser};

impl Parser {
    /// Parses a program.
    ///
    /// Port of com.semmle.jcorn.Parser#parseTopLevel.
    pub(crate) fn parse_top_level(&mut self, start_loc: Position) -> PResult<NodeId> {
        let mut body = Vec::new();
        while self.ty != TokenType::Eof {
            let stmt = self.parse_statement(true, true, true)?;
            body.extend(stmt);
        }
        self.next()?;
        let source_type = (self.options.ecma_version >= 6)
            .then(|| self.static_text(self.options.source_type.as_str()));
        Ok(self.finish(
            start_loc,
            NodeKind::Program(Box::new(Program { body, source_type })),
        ))
    }

    /// Port of com.semmle.jcorn.Parser#isLet.
    pub(crate) fn is_let(&self) -> bool {
        if self.ty != TokenType::Name || self.options.ecma_version < 6 || !self.value_is("let") {
            return false;
        }
        let next = self.input.skip_white_space(self.pos, true);
        let next_ch = self.input.char_at(next);
        if self.may_follow_let(next_ch) {
            return true;
        }
        if is_identifier_start(next_ch, true) {
            let mut end_pos = next + 1;
            while is_identifier_char(self.input.char_at(end_pos), true) {
                end_pos += 1;
            }
            if !self
                .keywords
                .contains_units(self.input.slice(next, end_pos))
            {
                return true;
            }
        }
        false
    }

    /// Port of com.semmle.jcorn.Parser#mayFollowLet.
    #[allow(clippy::unused_self, clippy::needless_pass_by_ref_mut)] // overridable hook
    pub(crate) fn base_may_follow_let(&self, c: i32) -> bool {
        c == 91 || c == 123
    }

    /// Checks for `async [no LineTerminator here] function`.
    ///
    /// Port of com.semmle.jcorn.Parser#isAsyncFunction.
    pub(crate) fn is_async_function(&self) -> bool {
        self.is_async_keyword("async", "function")
    }

    /// Port of com.semmle.jcorn.Parser#isAwaitUsing.
    pub(crate) fn is_await_using(&self) -> bool {
        if !self.is_async_keyword("await", "using") {
            return false;
        }
        let end = self.input.skip_white_space(self.pos, true);
        self.is_using_decl_at(end + "using".len())
    }

    /// Checks for `pre [no LineTerminator here] keyword`.
    ///
    /// Port of com.semmle.jcorn.Parser#isAsyncKeyword.
    fn is_async_keyword(&self, pre: &str, keyword: &str) -> bool {
        if self.ty != TokenType::Name || self.options.ecma_version < 8 || !self.value_is(pre) {
            return false;
        }
        let next = self.input.skip_white_space(self.pos, true);
        let len = keyword.len();
        !input::is_line_break(self.input.slice(self.pos, next))
            && self.input.slice_eq(next, next + len, keyword)
            && (next + len == self.input.len()
                || !is_identifier_char(self.input.code_point_at(next + len), false))
    }

    /// Matches `using [identifier]`.
    ///
    /// Port of `com.semmle.jcorn.Parser#isUsingDecl()`.
    pub(crate) fn is_using_decl(&self) -> bool {
        if self.ty != TokenType::Name || self.options.ecma_version < 8 || !self.value_is("using") {
            return false;
        }
        self.is_using_decl_at(self.pos)
    }

    /// Port of com.semmle.jcorn.Parser#isUsingDecl(int).
    fn is_using_decl_at(&self, pos: usize) -> bool {
        let next = self.input.skip_white_space(pos, true);
        self.input.len() > next
            && !input::is_line_break(self.input.slice(pos, next))
            && is_identifier_char(self.input.code_point_at(next), false)
    }

    /// Checks for the abandoned ES6 draft syntax `module namespace from "module-name";`, i.e.
    /// `\s+[A-Za-z_$][A-Za-z0-9_$]*\s+from\s*['"]` after `module`.
    ///
    /// Port of com.semmle.jcorn.Parser#isLegacyModuleImport.
    fn is_legacy_module_import(&self) -> bool {
        if self.ty != TokenType::Name || !self.value_is("module") {
            return false;
        }
        let u = |i: usize| self.input.char_at(i);
        let is_ws = |c: i32| u32::try_from(c).is_ok_and(is_regex_space);
        let is_start = |c: i32| {
            (0..0x80).contains(&c)
                && ((c as u8).is_ascii_alphabetic() || c == '_' as i32 || c == '$' as i32)
        };
        let is_part =
            |c: i32| is_start(c) || ((0..0x80).contains(&c) && (c as u8).is_ascii_digit());
        let mut i = self.pos;
        if !is_ws(u(i)) {
            return false;
        }
        while is_ws(u(i)) {
            i += 1;
        }
        if !is_start(u(i)) {
            return false;
        }
        while is_part(u(i)) {
            i += 1;
        }
        if !is_ws(u(i)) {
            return false;
        }
        while is_ws(u(i)) {
            i += 1;
        }
        if !self.input.slice_eq(i, i + 4, "from") {
            return false;
        }
        i += 4;
        while is_ws(u(i)) {
            i += 1;
        }
        u(i) == '\'' as i32 || u(i) == '"' as i32
    }

    /// The kind of a variable declaration started by the current token's value.
    fn var_kind(&self) -> &'static str {
        ["var", "let", "const", "using"]
            .into_iter()
            .find(|k| self.value_is(k))
            .unwrap_or("var")
    }

    /// Parses a statement; `None` for a declaration without meaning (such as a Flow type alias).
    /// `exports` tells whether this is a top-level statement whose exports are checked for
    /// duplicates (Java passes the export set).
    ///
    /// Port of com.semmle.jcorn.Parser#parseStatement.
    #[allow(clippy::too_many_lines)] // kept close to the Java
    pub(crate) fn base_parse_statement(
        &mut self,
        declaration: bool,
        top_level: bool,
        exports: bool,
    ) -> PResult<Option<NodeId>> {
        use TokenType as T;
        let mut starttype = self.ty;
        let mut kind: Option<&'static str> = None;
        let start_loc = self.start_loc;
        if self.is_let() {
            starttype = T::Var;
            kind = Some("let");
        }
        // Most types of statements are recognized by the keyword they start with.
        Ok(Some(match starttype {
            T::Break | T::Continue => {
                return self.parse_break_continue_statement(start_loc, starttype == T::Break);
            }
            T::Debugger => {
                let loc = self.loc_at(start_loc);
                self.next()?;
                self.semicolon()?;
                self.finish_with_loc(loc, NodeKind::DebuggerStatement(DebuggerStatement))
            }
            T::Do => self.parse_do_statement(start_loc)?,
            T::For => {
                self.next()?;
                self.parse_for_statement(start_loc)?
            }
            T::Function => {
                if !declaration && self.options.ecma_version >= 6 {
                    self.unexpected()?;
                }
                self.parse_function_statement(start_loc, false)?
            }
            T::Class => {
                if !declaration {
                    self.unexpected()?;
                }
                self.parse_class(start_loc, true)?
            }
            T::If => self.parse_if_statement(start_loc)?,
            T::Return => self.parse_return_statement(start_loc)?,
            T::Switch => self.parse_switch_statement(start_loc)?,
            T::Throw => self.parse_throw_statement(start_loc)?,
            T::Try => self.parse_try_statement(start_loc)?,
            _ if starttype == T::Const || starttype == T::Var || self.is_using_decl() => {
                let kind = kind.unwrap_or_else(|| self.var_kind());
                if !declaration && kind != "var" {
                    self.unexpected()?;
                }
                self.parse_var_statement(start_loc, kind)?
            }
            T::While => self.parse_while_statement(start_loc)?,
            T::With => self.parse_with_statement(start_loc)?,
            T::BraceL => self.parse_block(false)?,
            T::Semi => {
                self.next()?;
                self.finish(start_loc, NodeKind::EmptyStatement(EmptyStatement))
            }
            _ if top_level && self.is_legacy_module_import() => {
                if !self.options.allow_import_export_everywhere && !self.in_module {
                    self.raise(
                        self.start,
                        "Legacy module imports may appear only with 'sourceType: module'",
                    )?;
                }
                self.parse_legacy_module_import(start_loc)?
            }
            T::Export | T::Import => {
                if !self.options.allow_import_export_everywhere {
                    if !top_level {
                        self.raise(
                            self.start,
                            "'import' and 'export' may only appear at the top level",
                        )?;
                    }
                    if !self.in_module {
                        self.raise(
                            self.start,
                            "'import' and 'export' may appear only with 'sourceType: module'",
                        )?;
                    }
                }
                return if starttype == T::Import {
                    self.parse_import(start_loc)
                } else {
                    self.parse_export(start_loc, exports)
                };
            }
            _ => {
                if self.is_await_using()
                    && (self.in_async || self.options.esnext && !self.in_function)
                {
                    self.next()?;
                    return self.parse_var_statement(start_loc, "using").map(Some);
                }
                if self.is_async_function() && declaration {
                    self.next()?;
                    return self.parse_function_statement(start_loc, true).map(Some);
                }
                // An expression statement or a labeled statement.
                let maybe_name = self.value.clone();
                let expr = self.parse_expression(false)?;
                if starttype == T::Name
                    && self.ast.get::<Identifier>(expr).is_some()
                    && self.eat(T::Colon)?
                {
                    let maybe_name = self.tok_val_units(&maybe_name);
                    return self.parse_labeled_statement(start_loc, maybe_name, expr);
                }
                return self.parse_expression_statement(declaration, start_loc, expr);
            }
        }))
    }

    /// Port of com.semmle.jcorn.Parser#parseBreakContinueStatement.
    fn parse_break_continue_statement(
        &mut self,
        start_loc: Position,
        is_break: bool,
    ) -> PResult<Option<NodeId>> {
        let keyword = if is_break { "break" } else { "continue" };
        let loc = self.loc_at(start_loc);
        self.next()?;
        let mut label = None;
        if self.eagerly_try_semicolon()? {
            label = None;
        } else if self.ty != TokenType::Name {
            self.unexpected()?;
        } else {
            label = Some(self.parse_ident(false)?);
            self.semicolon()?;
        }
        // Verify that there is an actual destination to break or continue to.
        let label_name = label.and_then(|l| self.ident_name(l));
        let mut i = 0;
        while i < self.labels.len() {
            let lab = &self.labels[i];
            if label_name.is_none() || label_name.as_deref() == lab.name.as_deref() {
                if lab.kind.is_some() && (is_break || lab.kind == Some("loop")) {
                    break;
                }
                if label.is_some() && is_break {
                    break;
                }
            }
            i += 1;
        }
        if i == self.labels.len() {
            self.raise_loc(start_loc, format!("Unsyntactic {keyword}"))?;
        }
        let data = JumpStatement { label };
        let kind = if is_break {
            NodeKind::BreakStatement(data)
        } else {
            NodeKind::ContinueStatement(data)
        };
        Ok(Some(self.finish_with_loc(loc, kind)))
    }

    /// Port of com.semmle.jcorn.Parser#parseDoStatement.
    fn parse_do_statement(&mut self, start_loc: Position) -> PResult<NodeId> {
        self.next()?;
        self.labels.push(LabelInfo::loop_label());
        let body = self.parse_statement(false, false, false)?;
        self.labels.pop();
        self.expect(TokenType::While)?;
        let test = self.parse_paren_expression()?;
        if self.options.ecma_version >= 6 {
            self.eat(TokenType::Semi)?;
        } else {
            self.semicolon()?;
        }
        Ok(self.finish(
            start_loc,
            NodeKind::DoWhileStatement(DoWhileStatement {
                body,
                test: Some(test),
            }),
        ))
    }

    /// Parses a `for` statement after its keyword.
    ///
    /// Port of com.semmle.jcorn.Parser#parseForStatement.
    pub(crate) fn base_parse_for_statement(&mut self, start_loc: Position) -> PResult<NodeId> {
        self.labels.push(LabelInfo::loop_label());
        self.expect(TokenType::ParenL)?;
        if self.ty == TokenType::Semi {
            return self.parse_for(start_loc, None);
        }
        let is_let = self.is_let();
        if self.is_await_using() && self.in_async {
            self.next()?; // just skip the await and treat it as a `using` statement
        }
        if self.ty == TokenType::Var
            || self.ty == TokenType::Const
            || is_let
            || self.is_using_decl()
        {
            let init_start_loc = self.start_loc;
            let kind = if is_let { "let" } else { self.var_kind() };
            self.next()?;
            let init = self.parse_var(init_start_loc, true, kind)?;
            let init = self.finish_node(init);
            let decls = match self.ast.kind(init) {
                NodeKind::VariableDeclaration(vd) => vd.declarations.clone(),
                _ => Vec::new(),
            };
            let first_has_init = decls
                .first()
                .and_then(|&d| self.ast.get::<VariableDeclarator>(d))
                .is_some_and(|d| d.init.is_some());
            if (self.ty == TokenType::In
                || (self.options.ecma_version >= 6 && self.is_contextual("of")))
                && decls.len() == 1
                && !(kind != "var" && first_has_init)
            {
                return self.parse_for_in(start_loc, Some(init));
            }
            return self.parse_for(start_loc, Some(init));
        }
        let init = self.parse_expression(true)?;
        if self.ty == TokenType::In || (self.options.ecma_version >= 6 && self.is_contextual("of"))
        {
            let init = self.to_assignable(Some(init), false)?;
            self.check_lval(init, false, None)?;
            return self.parse_for_in(start_loc, init);
        }
        self.parse_for(start_loc, Some(init))
    }

    /// Port of com.semmle.jcorn.Parser#parseFunctionStatement.
    fn parse_function_statement(&mut self, start_loc: Position, is_async: bool) -> PResult<NodeId> {
        self.next()?;
        let f = self.parse_function(start_loc, true, false, is_async)?;
        // if we encountered an anonymous function, wrap it in an expression statement (we will
        // have logged a syntax error already)
        if self
            .ast
            .node_type(f)
            .is(codeql_js_ast::NodeClass::Expression)
        {
            return Ok(self.finish(
                start_loc,
                NodeKind::ExpressionStatement(ExpressionStatement {
                    expression: Some(f),
                }),
            ));
        }
        Ok(f)
    }

    // Port of com.semmle.jcorn.Parser#isFunction.
    fn is_function(&self) -> bool {
        self.ty == TokenType::Function || self.is_async_function()
    }

    /// Port of com.semmle.jcorn.Parser#parseIfStatement.
    fn parse_if_statement(&mut self, start_loc: Position) -> PResult<NodeId> {
        self.next()?;
        let test = self.parse_paren_expression()?;
        // allow function declarations in branches, but only in non-strict mode
        let consequent = self.parse_statement(!self.strict && self.is_function(), false, false)?;
        let alternate = if self.eat(TokenType::Else)? {
            self.parse_statement(!self.strict && self.is_function(), false, false)?
        } else {
            None
        };
        Ok(self.finish(
            start_loc,
            NodeKind::IfStatement(IfStatement {
                test: Some(test),
                consequent,
                alternate,
            }),
        ))
    }

    /// Consumes or inserts a semicolon if possible.
    ///
    /// Port of com.semmle.jcorn.Parser#eagerlyTrySemicolon.
    pub(crate) fn eagerly_try_semicolon(&mut self) -> PResult<bool> {
        Ok(self.eat(TokenType::Semi)? || self.insert_semicolon())
    }

    /// Port of com.semmle.jcorn.Parser#parseReturnStatement.
    fn parse_return_statement(&mut self, start_loc: Position) -> PResult<NodeId> {
        if !self.in_function && !self.options.allow_return_outside_function {
            self.raise(self.start, "'return' outside of function")?;
        }
        self.next()?;
        let argument = if self.eagerly_try_semicolon()? {
            None
        } else {
            let a = self.parse_expression(false)?;
            self.semicolon()?;
            Some(a)
        };
        Ok(self.finish(
            start_loc,
            NodeKind::ReturnStatement(ReturnStatement { argument }),
        ))
    }

    /// Port of com.semmle.jcorn.Parser#parseSwitchStatement.
    fn parse_switch_statement(&mut self, start_loc: Position) -> PResult<NodeId> {
        self.next()?;
        let discriminant = self.parse_paren_expression()?;
        let mut cases = Vec::new();
        self.expect(TokenType::BraceL)?;
        self.labels.push(LabelInfo::switch_label());
        // Statements under must be grouped (by label) in SwitchCase nodes.
        let mut saw_default = false;
        let mut cur_case_start = Position::default();
        let mut cur_test = None;
        let mut cur_consequent: Option<Vec<NodeId>> = None;
        while self.ty != TokenType::BraceR {
            if self.ty == TokenType::Case || self.ty == TokenType::Default {
                let is_case = self.ty == TokenType::Case;
                if let Some(consequent) = cur_consequent.take() {
                    cases.push(self.finish(
                        cur_case_start,
                        NodeKind::SwitchCase(SwitchCase {
                            test: cur_test,
                            consequent,
                        }),
                    ));
                }
                cur_case_start = self.start_loc;
                cur_consequent = Some(Vec::new());
                self.next()?;
                if is_case {
                    cur_test = Some(self.parse_expression(false)?);
                } else {
                    if saw_default {
                        self.raise_recoverable(self.last_tok_start, "Multiple default clauses")?;
                    }
                    saw_default = true;
                    cur_test = None;
                }
                self.expect(TokenType::Colon)?;
            } else {
                if cur_consequent.is_none() {
                    self.unexpected()?;
                }
                let stmt = self.parse_statement(true, false, false)?;
                if let (Some(stmt), Some(c)) = (stmt, cur_consequent.as_mut()) {
                    c.push(stmt);
                }
            }
        }
        if let Some(consequent) = cur_consequent.take() {
            cases.push(self.finish(
                cur_case_start,
                NodeKind::SwitchCase(SwitchCase {
                    test: cur_test,
                    consequent,
                }),
            ));
        }
        self.next()?; // Closing brace
        self.labels.pop();
        Ok(self.finish(
            start_loc,
            NodeKind::SwitchStatement(SwitchStatement {
                discriminant: Some(discriminant),
                cases,
            }),
        ))
    }

    /// Port of com.semmle.jcorn.Parser#parseThrowStatement.
    fn parse_throw_statement(&mut self, start_loc: Position) -> PResult<NodeId> {
        self.next()?;
        if input::contains_line_break(self.input.slice(self.last_tok_end, self.start)) {
            self.raise(self.last_tok_end, "Illegal newline after throw")?;
        }
        let argument = self.parse_expression(false)?;
        self.semicolon()?;
        Ok(self.finish(
            start_loc,
            NodeKind::ThrowStatement(ThrowStatement {
                argument: Some(argument),
            }),
        ))
    }

    /// Port of com.semmle.jcorn.Parser#parseTryStatement.
    pub(crate) fn base_parse_try_statement(&mut self, start_loc: Position) -> PResult<NodeId> {
        self.next()?;
        let block = self.parse_block(false)?;
        let handler = if self.ty == TokenType::Catch {
            Some(self.parse_catch_clause(self.start_loc)?)
        } else {
            None
        };
        let finalizer = if self.eat(TokenType::Finally)? {
            Some(self.parse_block(false)?)
        } else {
            None
        };
        if handler.is_none() && finalizer.is_none() {
            self.raise_loc(start_loc, "Missing catch or finally clause")?;
        }
        let loc = self.loc_at(start_loc);
        let ts = self
            .ast
            .make_try_statement(Some(block), handler, Vec::new(), finalizer);
        Ok(self.finish_with_loc(loc, NodeKind::TryStatement(Box::new(ts))))
    }

    /// Port of com.semmle.jcorn.Parser#parseVarStatement.
    pub(crate) fn base_parse_var_statement(
        &mut self,
        start_loc: Position,
        kind: &'static str,
    ) -> PResult<NodeId> {
        self.next()?;
        let node = self.parse_var(start_loc, false, kind)?;
        self.semicolon()?;
        Ok(self.finish_node(node))
    }

    /// Port of com.semmle.jcorn.Parser#parseWhileStatement.
    fn parse_while_statement(&mut self, start_loc: Position) -> PResult<NodeId> {
        self.next()?;
        let test = self.parse_paren_expression()?;
        self.labels.push(LabelInfo::loop_label());
        let body = self.parse_statement(false, false, false)?;
        self.labels.pop();
        Ok(self.finish(
            start_loc,
            NodeKind::WhileStatement(WhileStatement {
                body,
                test: Some(test),
            }),
        ))
    }

    /// Port of com.semmle.jcorn.Parser#parseWithStatement.
    fn parse_with_statement(&mut self, start_loc: Position) -> PResult<NodeId> {
        if self.strict {
            self.raise_loc(start_loc, "'with' in strict mode")?;
        }
        self.next()?;
        let object = self.parse_paren_expression()?;
        let body = self.parse_statement(false, false, false)?;
        Ok(self.finish(
            start_loc,
            NodeKind::WithStatement(WithStatement {
                object: Some(object),
                body,
            }),
        ))
    }

    /// Port of com.semmle.jcorn.Parser#parseLabeledStatement.
    fn parse_labeled_statement(
        &mut self,
        start_loc: Position,
        maybe_name: std::rc::Rc<[u16]>,
        expr: NodeId,
    ) -> PResult<Option<NodeId>> {
        if self
            .labels
            .iter()
            .any(|l| l.name.as_deref() == Some(&*maybe_name))
        {
            let msg = JavaString::from("Label '")
                .concat(&JavaString::from_utf16(&maybe_name))
                .concat(&JavaString::from("' is already declared"));
            self.raise_node(expr, msg)?;
        }
        let kind = if self.ty.is_loop() {
            Some("loop")
        } else if self.ty == TokenType::Switch {
            Some("switch")
        } else {
            None
        };
        let start = self.start;
        for label in self.labels.iter_mut().rev() {
            if label.statement_start == i64::from(start_loc.offset) {
                label.statement_start = start as i64;
                label.kind = kind;
            } else {
                break;
            }
        }
        self.labels.push(LabelInfo {
            name: Some(maybe_name),
            kind,
            statement_start: start as i64,
        });
        let body = self.parse_statement(true, false, false)?;
        self.labels.pop();
        let Some(body) = body else { return Ok(None) };
        Ok(Some(self.finish(
            start_loc,
            NodeKind::LabeledStatement(LabeledStatement {
                label: Some(expr),
                body: Some(body),
            }),
        )))
    }

    /// Port of com.semmle.jcorn.Parser#parseExpressionStatement.
    pub(crate) fn base_parse_expression_statement(
        &mut self,
        _declaration: bool,
        start_loc: Position,
        expr: NodeId,
    ) -> PResult<NodeId> {
        self.semicolon()?;
        Ok(self.finish(
            start_loc,
            NodeKind::ExpressionStatement(ExpressionStatement {
                expression: Some(expr),
            }),
        ))
    }

    /// Parses a block of statements.
    ///
    /// Port of com.semmle.jcorn.Parser#parseBlock.
    pub(crate) fn parse_block(&mut self, _allow_strict: bool) -> PResult<NodeId> {
        let start_loc = self.start_loc;
        let mut body = Vec::new();
        self.expect(TokenType::BraceL)?;
        while !self.eat(TokenType::BraceR)? {
            let stmt = self.parse_statement(true, false, false)?;
            body.extend(stmt);
        }
        // `setStrict` is a no-op: jcorn never enters strict mode.
        Ok(self.finish(start_loc, NodeKind::BlockStatement(BlockStatement { body })))
    }

    /// Parses a regular `for` loop after its init part.
    ///
    /// Port of com.semmle.jcorn.Parser#parseFor.
    fn parse_for(&mut self, start_loc: Position, init: Option<NodeId>) -> PResult<NodeId> {
        self.expect(TokenType::Semi)?;
        let test = if self.ty == TokenType::Semi {
            None
        } else {
            Some(self.parse_expression(false)?)
        };
        self.expect(TokenType::Semi)?;
        let update = if self.ty == TokenType::ParenR {
            None
        } else {
            Some(self.parse_expression(false)?)
        };
        self.expect(TokenType::ParenR)?;
        let body = self.parse_statement(false, false, false)?;
        self.labels.pop();
        Ok(self.finish(
            start_loc,
            NodeKind::ForStatement(ForStatement {
                body,
                init,
                test,
                update,
            }),
        ))
    }

    /// Parses a `for`/`in` or `for`/`of` loop.
    ///
    /// Port of com.semmle.jcorn.Parser#parseForIn.
    fn parse_for_in(&mut self, start_loc: Position, left: Option<NodeId>) -> PResult<NodeId> {
        let loc = self.loc_at(start_loc);
        let is_for_in = self.ty == TokenType::In;
        self.next()?;
        let right = self.parse_expression(false)?;
        self.expect(TokenType::ParenR)?;
        let body = self.parse_statement(false, false, false)?;
        self.labels.pop();
        let base = self.ast.make_enhanced_for(left, Some(right), body);
        let kind = if is_for_in {
            NodeKind::ForInStatement(ForInStatement { base, each: false })
        } else {
            NodeKind::ForOfStatement(ForOfStatement {
                base,
                is_await: false,
            })
        };
        Ok(self.finish_with_loc(loc, kind))
    }

    /// Parses a list of variable declarations; the declaration is not finished.
    ///
    /// Port of com.semmle.jcorn.Parser#parseVar.
    pub(crate) fn parse_var(
        &mut self,
        start_loc: Position,
        is_for: bool,
        kind: &'static str,
    ) -> PResult<NodeId> {
        let mut declarations = Vec::new();
        loop {
            let var_decl_start = self.start_loc;
            let id = self.parse_var_id()?;
            let mut init = None;
            if self.eat(TokenType::Eq)? {
                init = Some(self.parse_maybe_assign(is_for, false)?);
            } else if (kind == "const" || kind == "using")
                && !(self.ty == TokenType::In
                    || (self.options.ecma_version >= 6 && self.is_contextual("of")))
            {
                self.raise_recoverable(
                    self.last_tok_end,
                    "Constant declarations require an initialization value",
                )?;
            } else if self.ast.get::<Identifier>(id).is_none()
                && !(is_for && (self.ty == TokenType::In || self.is_contextual("of")))
            {
                self.raise_recoverable(
                    self.last_tok_end,
                    "Complex binding patterns require an initialization value",
                )?;
            }
            declarations.push(self.finish(
                var_decl_start,
                NodeKind::VariableDeclarator(VariableDeclarator {
                    id: Some(id),
                    init,
                    type_annotation: None,
                    flags: DeclarationFlags::NONE,
                }),
            ));
            if !self.eat(TokenType::Comma)? {
                break;
            }
        }
        let kind = self.static_text(kind);
        Ok(self.new_node(
            start_loc,
            NodeKind::VariableDeclaration(VariableDeclaration {
                kind,
                declarations,
                has_declare_keyword: false,
            }),
        ))
    }

    /// Port of com.semmle.jcorn.Parser#parseVarId.
    pub(crate) fn base_parse_var_id(&mut self) -> PResult<NodeId> {
        let res = self.parse_binding_atom()?;
        self.check_lval(Some(res), true, None)?;
        Ok(res)
    }

    /// Parses a function; with `is_statement` and a name the result is a `FunctionDeclaration`,
    /// otherwise a `FunctionExpression`.
    ///
    /// Port of com.semmle.jcorn.Parser#parseFunction.
    pub(crate) fn base_parse_function(
        &mut self,
        start_loc: Position,
        is_statement: bool,
        allow_expression_body: bool,
        is_async: bool,
    ) -> PResult<NodeId> {
        let saved = self.save_function_state();
        let (generator, id) = self.parse_function_name(is_statement, is_async)?;
        self.parse_function_rest(
            start_loc,
            is_statement,
            allow_expression_body,
            saved,
            generator,
            id,
        )
    }

    /// The state that `parseFunctionRest` restores (Java's `oldInGen`, `oldInAsync`,
    /// `oldYieldPos` and `oldAwaitPos`).
    pub(crate) fn save_function_state(&self) -> (bool, bool, usize, usize) {
        (
            self.in_generator,
            self.in_async,
            self.yield_pos,
            self.await_pos,
        )
    }

    /// Port of com.semmle.jcorn.Parser#parseFunctionName.
    pub(crate) fn parse_function_name(
        &mut self,
        is_statement: bool,
        is_async: bool,
    ) -> PResult<(bool, Option<NodeId>)> {
        let generator = self.parse_generator_marker(is_async)?;
        let mut id = None;
        if is_statement {
            if self.ty == TokenType::Name {
                id = Some(self.parse_ident(false)?);
            } else {
                self.raise_recoverable(self.start, "Missing function name")?;
            }
        }
        self.in_generator = generator;
        self.in_async = is_async;
        self.yield_pos = 0;
        self.await_pos = 0;
        if !is_statement && self.ty == TokenType::Name {
            id = Some(self.parse_ident(false)?);
        }
        Ok((generator, id))
    }

    /// Port of com.semmle.jcorn.Parser#parseFunctionRest.
    pub(crate) fn parse_function_rest(
        &mut self,
        start_loc: Position,
        is_statement: bool,
        allow_expression_body: bool,
        saved: (bool, bool, usize, usize),
        generator: bool,
        id: Option<NodeId>,
    ) -> PResult<NodeId> {
        let is_async = self.in_async;
        let params = self.parse_function_params()?;
        let body = self.parse_function_body(id, &params, allow_expression_body)?;
        (
            self.in_generator,
            self.in_async,
            self.yield_pos,
            self.await_pos,
        ) = saved;
        let mut function = self
            .ast
            .make_function(super::expression::nonnull_params(params));
        function.id = id;
        function.body = Some(body);
        function.generator = generator;
        function.is_async = is_async;
        let kind = if is_statement && id.is_some() {
            NodeKind::FunctionDeclaration(Box::new(FunctionDeclaration {
                function,
                has_declare_keyword: false,
            }))
        } else {
            NodeKind::FunctionExpression(Box::new(AFunctionExpression { function }))
        };
        Ok(self.finish(start_loc, kind))
    }

    /// Port of com.semmle.jcorn.Parser#parseFunctionParams.
    pub(crate) fn base_parse_function_params(&mut self) -> PResult<Vec<Option<NodeId>>> {
        self.expect(TokenType::ParenL)?;
        let params =
            self.parse_binding_list(TokenType::ParenR, false, self.options.ecma_version >= 8)?;
        self.check_yield_await_in_default_params()?;
        Ok(params)
    }

    /// Parses a class declaration or expression.
    ///
    /// Port of com.semmle.jcorn.Parser#parseClass.
    pub(crate) fn parse_class(
        &mut self,
        start_loc: Position,
        is_statement: bool,
    ) -> PResult<NodeId> {
        let old_in_class = self.in_class;
        self.in_class = true;
        let loc = self.loc_at(start_loc);
        self.next()?;
        let id = self.parse_class_id(is_statement)?;
        let super_class = self.parse_class_super()?;
        let body_start_loc = self.start_loc;
        let mut had_constructor = false;
        let mut body = Vec::new();
        self.expect(TokenType::BraceL)?;
        while !self.eat(TokenType::BraceR)? {
            if self.eat(TokenType::Semi)? {
                continue;
            }
            let member = self.parse_class_member(had_constructor)?;
            body.push(member);
            had_constructor = had_constructor
                || self
                    .ast
                    .get::<MethodDefinition>(member)
                    .is_some_and(|m| m.is_constructor(&self.ast));
        }
        let class_body = self.finish(body_start_loc, NodeKind::ClassBody(ClassBody { body }));
        let class = AClass {
            id,
            type_parameters: Vec::new(),
            super_class,
            super_interfaces: Vec::new(),
            body: Some(class_body),
            decorators: Vec::new(),
        };
        let kind = if is_statement {
            NodeKind::ClassDeclaration(Box::new(ClassDeclaration {
                class,
                has_declare_keyword: false,
                has_abstract_keyword: false,
            }))
        } else {
            NodeKind::ClassExpression(Box::new(ClassExpression { class }))
        };
        self.in_class = old_in_class;
        Ok(self.finish_with_loc(loc, kind))
    }

    /// Parses a member of a class.
    ///
    /// Port of com.semmle.jcorn.Parser#parseClassMember.
    pub(crate) fn base_parse_class_member(&mut self, had_constructor: bool) -> PResult<NodeId> {
        let method_start_loc = self.start_loc;
        let mut is_generator = self.eat(TokenType::Star)?;
        let is_maybe_static = self.ty == TokenType::Name && self.value_is("static");
        let mut pi = PropertyInfo::new(false, is_generator, method_start_loc);
        self.parse_property_name(&mut pi)?;
        let is_static = is_maybe_static && self.ty != TokenType::ParenL;
        if is_static && self.ty == TokenType::BraceL {
            let block = self.parse_block(false)?;
            let loc = self.ast.node(block).loc;
            return Ok(self.ast.alloc(
                loc,
                NodeKind::StaticInitializer(Box::new(StaticInitializer {
                    base: MemberDefinition {
                        flags: DeclarationFlags::STATIC,
                        key: None,
                        value: Some(block),
                        decorators: Vec::new(),
                    },
                })),
            ));
        }
        if is_static {
            if is_generator {
                self.unexpected()?;
            }
            is_generator = self.eat(TokenType::Star)?;
            pi = PropertyInfo::new(false, is_generator, method_start_loc);
            self.parse_property_name(&mut pi)?;
        }
        if self.options.ecma_version >= 8 && !is_generator && self.is_async_prop(&pi) {
            pi.is_async = true;
            pi.is_generator = self.eat(TokenType::Star)?;
            self.parse_property_name(&mut pi)?;
        }
        self.parse_class_property_body(pi, had_constructor, is_static)
    }

    /// Port of com.semmle.jcorn.Parser#atGetterSetterName.
    pub(crate) fn base_at_getter_setter_name(&self, pi: &PropertyInfo) -> bool {
        !pi.is_generator
            && !pi.is_async
            && self.is_plain_ident(pi.key)
            && self.ty != TokenType::ParenL
            && (self.is_ident_named(pi.key, "get") || self.is_ident_named(pi.key, "set"))
    }

    /// Parses a method of a class whose name has been consumed.
    ///
    /// Port of com.semmle.jcorn.Parser#parseClassPropertyBody.
    pub(crate) fn base_parse_class_property_body(
        &mut self,
        mut pi: PropertyInfo,
        had_constructor: bool,
        is_static: bool,
    ) -> PResult<NodeId> {
        pi.kind = "method";
        let mut is_get_set = false;
        if !pi.computed {
            if self.at_getter_setter_name(&pi) {
                is_get_set = true;
                pi.kind = if self.is_ident_named(pi.key, "get") {
                    "get"
                } else {
                    "set"
                };
                self.parse_property_name(&mut pi)?;
            }
            let key_is_constructor = self.is_ident_named(pi.key, "constructor")
                || pi.key.is_some_and(|k| match self.ast.kind(k) {
                    NodeKind::Literal(l) => match l.string_value(&self.ast) {
                        Some(s) => s == "constructor",
                        None => panic!("java.lang.NullPointerException"),
                    },
                    _ => false,
                });
            if !is_static && key_is_constructor {
                let key = pi.key.unwrap_or_else(|| unreachable!());
                if had_constructor {
                    self.raise_node(key, "Duplicate constructor in the same class")?;
                }
                if is_get_set {
                    self.raise_node(key, "Constructor can't have get/set modifier")?;
                }
                if pi.is_generator {
                    self.raise_node(key, "Constructor can't be a generator")?;
                }
                if pi.is_async {
                    self.raise_node(key, "Constructor can't be an async method")?;
                }
                pi.kind = "constructor";
            }
        }
        let node = self.parse_class_method(
            pi.start_loc,
            pi.is_generator,
            pi.is_async,
            is_static,
            pi.computed,
            pi.method_kind(),
            pi.key,
        )?;
        if is_get_set {
            let value = self
                .ast
                .get::<MemberDefinition>(node)
                .and_then(|m| m.value)
                .unwrap_or_else(|| panic!("java.lang.NullPointerException"));
            self.check_accessor_params(pi.kind, value)?;
        }
        Ok(node)
    }

    /// Port of com.semmle.jcorn.Parser#parseClassMethod.
    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)] // Java signature
    pub(crate) fn base_parse_class_method(
        &mut self,
        start_loc: Position,
        is_generator: bool,
        is_async: bool,
        is_static: bool,
        is_computed: bool,
        kind: MethodKind,
        key: Option<NodeId>,
    ) -> PResult<NodeId> {
        let loc = self.loc_at(start_loc);
        let body = self.parse_method(is_generator, is_async)?;
        let flags = DeclarationFlags::get(DeclarationFlags::STATIC, is_static)
            | DeclarationFlags::get(DeclarationFlags::COMPUTED, is_computed);
        Ok(self.finish_with_loc(
            loc,
            NodeKind::MethodDefinition(Box::new(MethodDefinition {
                base: MemberDefinition {
                    flags,
                    key,
                    value: Some(body),
                    decorators: Vec::new(),
                },
                kind,
                parameter_fields: Vec::new(),
            })),
        ))
    }

    /// Port of com.semmle.jcorn.Parser#parseClassId.
    pub(crate) fn base_parse_class_id(&mut self, is_statement: bool) -> PResult<Option<NodeId>> {
        if self.ty == TokenType::Name {
            return self.parse_ident(false).map(Some);
        }
        if is_statement {
            self.unexpected()?;
        }
        Ok(None)
    }

    /// Port of com.semmle.jcorn.Parser#parseClassSuper.
    pub(crate) fn base_parse_class_super(&mut self) -> PResult<Option<NodeId>> {
        if self.eat(TokenType::Extends)? {
            return self.parse_expr_subscripts().map(Some);
        }
        Ok(None)
    }

    /// Parses an export declaration.
    ///
    /// Port of com.semmle.jcorn.Parser#parseExport.
    fn parse_export(&mut self, start_loc: Position, exports: bool) -> PResult<Option<NodeId>> {
        let loc = self.loc_at(start_loc);
        self.next()?;
        self.parse_export_rest(loc, exports)
    }

    /// Parses the body of an `export` declaration after the keyword.
    ///
    /// Port of com.semmle.jcorn.Parser#parseExportRest.
    #[allow(clippy::too_many_lines)] // kept close to the Java
    pub(crate) fn base_parse_export_rest(
        &mut self,
        loc: codeql_js_ast::LocId,
        exports: bool,
    ) -> PResult<Option<NodeId>> {
        let export_rest_loc = self.start_loc;
        // export * from '...'
        if self.eat(TokenType::Star)? {
            return self
                .parse_export_all(loc, export_rest_loc, exports)
                .map(Some);
        }
        if self.eat(TokenType::Default)? {
            // export default ...
            let last_tok_start_loc = self.last_tok_start_loc.unwrap_or_default();
            self.check_export(
                exports,
                &"default".encode_utf16().collect::<Vec<_>>(),
                last_tok_start_loc,
            )?;
            let mut is_async = false;
            let declaration;
            if self.ty == TokenType::Function || {
                is_async = self.is_async_function();
                is_async
            } {
                let start_loc = self.start_loc;
                self.next()?;
                if is_async {
                    self.next()?;
                }
                let fe = self.parse_function(start_loc, false, false, is_async)?;
                let NodeKind::FunctionExpression(f) = self.ast.kind(fe) else {
                    panic!(
                        "java.lang.ClassCastException: class {} cannot be cast to class com.semmle.js.ast.FunctionExpression",
                        self.ast.node_type(fe).java_class()
                    );
                };
                let f = f.function.clone();
                if f.id.is_some() {
                    if let Some(body) = f.body
                        && self.ast.node_type(body) != NodeType::BlockStatement
                    {
                        panic!(
                            "java.lang.ClassCastException: class {} cannot be cast to class com.semmle.js.ast.BlockStatement",
                            self.ast.node_type(body).java_class()
                        );
                    }
                    let mut function = self.ast.make_function(f.raw_params.clone());
                    function.id = f.id;
                    function.body = f.body;
                    function.generator = f.generator;
                    function.is_async = f.is_async;
                    let fe_loc = self.ast.node(fe).loc;
                    declaration = self.ast.alloc(
                        fe_loc,
                        NodeKind::FunctionDeclaration(Box::new(FunctionDeclaration {
                            function,
                            has_declare_keyword: false,
                        })),
                    );
                } else {
                    declaration = fe;
                }
            } else if self.ty == TokenType::Class {
                let ce = self.parse_class(self.start_loc, false)?;
                let class = match self.ast.kind(ce) {
                    NodeKind::ClassExpression(c) => c.class.clone(),
                    _ => unreachable!("parse_class returns a class expression"),
                };
                if class.id.is_some() {
                    let ce_loc = self.ast.node(ce).loc;
                    declaration = self.ast.alloc(
                        ce_loc,
                        NodeKind::ClassDeclaration(Box::new(ClassDeclaration {
                            class,
                            has_declare_keyword: false,
                            has_abstract_keyword: false,
                        })),
                    );
                } else {
                    declaration = ce;
                }
            } else {
                declaration = self.parse_maybe_assign(false, false)?;
                self.semicolon()?;
            }
            return Ok(Some(self.finish_with_loc(
                loc,
                NodeKind::ExportDefaultDeclaration(ExportDefaultDeclaration {
                    declaration: Some(declaration),
                }),
            )));
        }
        // export var|const|let|function|class ...
        let declaration;
        let specifiers;
        let mut source = None;
        let mut attributes = None;
        if self.should_parse_export_statement() {
            let Some(decl) = self.parse_statement(true, false, false)? else {
                return Ok(None);
            };
            declaration = Some(decl);
            if let NodeKind::VariableDeclaration(vd) = self.ast.kind(decl) {
                let decls = vd.declarations.clone();
                self.check_variable_export(exports, &decls)?;
            } else if let Some(id) = self.get_id(decl) {
                let name = self.ident_name(id).unwrap_or_default();
                let start = self.ast.node_loc(id).start;
                self.check_export(exports, &name, start)?;
            }
            specifiers = Vec::new();
        } else {
            // export { x, y as z } [from '...']
            declaration = None;
            specifiers = self.parse_export_specifiers(exports)?;
            source = self.parse_export_from(Some(&specifiers), None, false)?;
            attributes = self.parse_import_or_export_attributes_and_semicolon()?;
        }
        Ok(Some(self.finish_with_loc(
            loc,
            NodeKind::ExportNamedDeclaration(Box::new(ExportNamedDeclaration {
                declaration,
                specifiers,
                source,
                attributes,
                has_type_keyword: false,
            })),
        )))
    }

    /// Parses the `from` clause of an export, without attributes or semicolon.
    ///
    /// Port of com.semmle.jcorn.Parser#parseExportFrom.
    pub(crate) fn parse_export_from(
        &mut self,
        specifiers: Option<&[NodeId]>,
        source: Option<NodeId>,
        expect_from: bool,
    ) -> PResult<Option<NodeId>> {
        let mut source = source;
        if self.eat_contextual("from")? {
            if self.ty == TokenType::String {
                source = Some(self.parse_expr_atom()?);
            } else {
                self.unexpected()?;
            }
        } else {
            if expect_from {
                self.unexpected()?;
            }
            // check for keywords used as local names
            for &specifier in specifiers.unwrap_or_else(|| panic!("java.lang.NullPointerException"))
            {
                let local = self
                    .ast
                    .get::<codeql_js_ast::ExportSpecifier>(specifier)
                    .and_then(|s| s.local)
                    .unwrap_or_else(|| panic!("java.lang.NullPointerException"));
                let local_name = self.ident_name(local).unwrap_or_default();
                if self.keywords.contains_units(&local_name)
                    || self.reserved_words.contains_units(&local_name)
                {
                    let start = self.ast.node_loc(specifier).start;
                    self.unexpected_loc(start)?;
                }
            }
            source = None;
        }
        Ok(source)
    }

    /// Port of com.semmle.jcorn.Parser#parseExportAll.
    pub(crate) fn base_parse_export_all(
        &mut self,
        loc: codeql_js_ast::LocId,
        _star_loc: Position,
        _exports: bool,
    ) -> PResult<NodeId> {
        let source = self.parse_export_from(None, None, true)?;
        let attributes = self.parse_import_or_export_attributes_and_semicolon()?;
        Ok(self.finish_with_loc(
            loc,
            NodeKind::ExportAllDeclaration(ExportAllDeclaration { source, attributes }),
        ))
    }

    /// Port of com.semmle.jcorn.Parser#checkExport.
    pub(crate) fn check_export(
        &mut self,
        exports: bool,
        name: &[u16],
        pos: Position,
    ) -> PResult<()> {
        if !exports {
            return Ok(());
        }
        if self.exports.contains(name) {
            let msg = JavaString::from("Duplicate export '")
                .concat(&JavaString::from_utf16(name))
                .concat(&JavaString::from("'"));
            self.raise_recoverable(pos.offset as usize, msg)?;
        }
        self.exports.insert(name.into());
        Ok(())
    }

    /// Port of com.semmle.jcorn.Parser#checkPatternExport.
    fn check_pattern_export(&mut self, exports: bool, pat: Option<NodeId>) -> PResult<()> {
        let Some(pat) = pat else {
            panic!("java.lang.NullPointerException");
        };
        match self.ast.kind(pat).clone() {
            NodeKind::Identifier(_) | NodeKind::JSXIdentifier(_) => {
                let name = self.ident_name(pat).unwrap_or_default();
                let start = self.ast.node_loc(pat).start;
                self.check_export(exports, &name, start)?;
            }
            NodeKind::ObjectPattern(op) => {
                for prop in op.properties {
                    let value = self
                        .ast
                        .get::<codeql_js_ast::Property>(prop)
                        .and_then(|p| p.value);
                    self.check_pattern_export(exports, value)?;
                }
            }
            NodeKind::ArrayPattern(ap) => {
                for elt in ap.elements.into_iter().flatten() {
                    self.check_pattern_export(exports, Some(elt))?;
                }
            }
            NodeKind::AssignmentPattern(ap) => self.check_pattern_export(exports, Some(ap.left))?,
            NodeKind::ParenthesizedExpression(p) => {
                self.check_pattern_export(exports, p.expression)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Port of com.semmle.jcorn.Parser#checkVariableExport.
    fn check_variable_export(&mut self, exports: bool, decls: &[NodeId]) -> PResult<()> {
        if !exports {
            return Ok(());
        }
        for &decl in decls {
            let id = self.ast.get::<VariableDeclarator>(decl).and_then(|d| d.id);
            self.check_pattern_export(exports, id)?;
        }
        Ok(())
    }

    /// Port of com.semmle.jcorn.Parser#shouldParseExportStatement.
    pub(crate) fn base_should_parse_export_statement(&self) -> bool {
        self.ty.keyword().is_some() || self.is_let() || self.is_async_function()
    }

    /// Parses a comma-separated list of module exports.
    ///
    /// Port of com.semmle.jcorn.Parser#parseExportSpecifiers.
    pub(crate) fn parse_export_specifiers(&mut self, exports: bool) -> PResult<Vec<NodeId>> {
        let mut nodes = Vec::new();
        let mut first = true;
        // export { x, y as z } [from '...']
        self.expect(TokenType::BraceL)?;
        while !self.eat(TokenType::BraceR)? {
            if !first {
                self.expect(TokenType::Comma)?;
                if self.after_trailing_comma(TokenType::BraceR, false)? {
                    break;
                }
            } else {
                first = false;
            }
            let loc = self.loc_at(self.start_loc);
            let local = self.parse_ident(self.ty == TokenType::Default)?;
            let exported = if !self.eat_contextual("as")? {
                local
            } else if self.ty == TokenType::String {
                // e.g. `export { Foo_new as "Foo::new" }`
                let string = self.parse_expr_atom()?;
                let name = self.literal_string_value(string);
                self.finish_with_loc(loc, NodeKind::Identifier(Identifier { name }))
            } else {
                self.parse_ident(true)?
            };
            let name = self.ident_name(exported).unwrap_or_default();
            let start = self.ast.node_loc(exported).start;
            self.check_export(exports, &name, start)?;
            let spec = self.ast.make_export_specifier(Some(local), Some(exported));
            nodes.push(self.finish_with_loc(loc, NodeKind::ExportSpecifier(spec)));
        }
        Ok(nodes)
    }

    /// Java `((Literal) string).getStringValue()` for a string literal, as an identifier name.
    fn literal_string_value(&mut self, lit: NodeId) -> JsStr {
        match self.ast.kind(lit) {
            NodeKind::Literal(l) => {
                if let LiteralValue::String(s) = l.value {
                    s
                } else {
                    let s = l
                        .string_value(&self.ast)
                        .map_or_default(|s| s.utf16_units());
                    self.ast.alloc_utf16(&s)
                }
            }
            _ => panic!(
                "java.lang.ClassCastException: class {} cannot be cast to class com.semmle.js.ast.Literal",
                self.ast.node_type(lit).java_class()
            ),
        }
    }

    /// Parses an import declaration.
    ///
    /// Port of com.semmle.jcorn.Parser#parseImport.
    pub(crate) fn base_parse_import(&mut self, start_loc: Position) -> PResult<Option<NodeId>> {
        let loc = self.loc_at(start_loc);
        self.next()?;
        self.parse_import_rest(loc)
    }

    /// Parses `module namespace from "module-name";` as `import * as namespace from ...`.
    ///
    /// Port of com.semmle.jcorn.Parser#parseLegacyModuleImport.
    fn parse_legacy_module_import(&mut self, start_loc: Position) -> PResult<NodeId> {
        let loc = self.loc_at(start_loc);
        self.next()?;
        let specifier_loc = self.loc_at(self.start_loc);
        let local = self.parse_ident(false)?;
        self.check_lval(Some(local), true, None)?;
        self.expect_contextual("from")?;
        if self.ty != TokenType::String {
            self.unexpected()?;
        }
        let source = self.parse_expr_atom()?;
        self.semicolon()?;
        let spec = self.ast.make_import_specifier(None, Some(local), false);
        let spec = self.finish_with_loc(specifier_loc, NodeKind::ImportNamespaceSpecifier(spec));
        Ok(self.finish_with_loc(
            loc,
            NodeKind::ImportDeclaration(Box::new(ImportDeclaration {
                specifiers: vec![spec],
                source: Some(source),
                attributes: None,
                phase_modifier: ImportPhaseModifier::None,
            })),
        ))
    }

    /// Port of com.semmle.jcorn.Parser#parseImportOrExportAttributesAndSemicolon.
    pub(crate) fn parse_import_or_export_attributes_and_semicolon(
        &mut self,
    ) -> PResult<Option<NodeId>> {
        let mut result = None;
        if !self.eagerly_try_semicolon()? {
            if !self.eat_contextual("assert")? {
                self.expect(TokenType::With)?;
            }
            result = Some(self.parse_obj(false)?);
            self.semicolon()?;
        }
        Ok(result)
    }

    /// Port of com.semmle.jcorn.Parser#parseImportRest.
    pub(crate) fn parse_import_rest(
        &mut self,
        loc: codeql_js_ast::LocId,
    ) -> PResult<Option<NodeId>> {
        let mut phase_modifier = ImportPhaseModifier::None;
        let specifiers;
        let source;
        // import '...'
        if self.ty == TokenType::String {
            specifiers = Some(Vec::new());
            source = self.parse_expr_atom()?;
        } else {
            specifiers = self.parse_import_specifiers(&mut phase_modifier)?;
            self.expect_contextual("from")?;
            if self.ty != TokenType::String {
                self.unexpected()?;
            }
            source = self.parse_expr_atom()?;
        }
        let attributes = self.parse_import_or_export_attributes_and_semicolon()?;
        let Some(specifiers) = specifiers else {
            return Ok(None);
        };
        Ok(Some(self.finish_with_loc(
            loc,
            NodeKind::ImportDeclaration(Box::new(ImportDeclaration {
                specifiers,
                source: Some(source),
                attributes,
                phase_modifier,
            })),
        )))
    }

    /// Parses a comma-separated list of module imports; `None` drops the declaration.
    ///
    /// Port of com.semmle.jcorn.Parser#parseImportSpecifiers.
    pub(crate) fn base_parse_import_specifiers(
        &mut self,
        phase_modifier: &mut ImportPhaseModifier,
    ) -> PResult<Option<Vec<NodeId>>> {
        let mut nodes = Vec::new();
        let mut first = true;
        if self.ty == TokenType::Name {
            // import defaultObj, { x, y as z } from '...'
            let loc = self.loc_at(self.start_loc);
            let local = self.parse_ident(false)?;
            // Parse `import defer *` as the beginning of a deferred import, instead of a default
            // import specifier
            if self.ty == TokenType::Star && self.is_ident_named(Some(local), "defer") {
                *phase_modifier = ImportPhaseModifier::Defer;
            } else {
                self.check_lval(Some(local), true, None)?;
                let spec = self.ast.make_import_specifier(None, Some(local), false);
                nodes.push(self.finish_with_loc(loc, NodeKind::ImportDefaultSpecifier(spec)));
                if !self.eat(TokenType::Comma)? {
                    return Ok(Some(nodes));
                }
            }
        }
        if self.ty == TokenType::Star {
            let loc = self.loc_at(self.start_loc);
            self.next()?;
            self.expect_contextual("as")?;
            let local = self.parse_ident(false)?;
            self.check_lval(Some(local), true, None)?;
            let spec = self.ast.make_import_specifier(None, Some(local), false);
            nodes.push(self.finish_with_loc(loc, NodeKind::ImportNamespaceSpecifier(spec)));
            return Ok(Some(nodes));
        }
        self.expect(TokenType::BraceL)?;
        while !self.eat(TokenType::BraceR)? {
            if !first {
                self.expect(TokenType::Comma)?;
                if self.after_trailing_comma(TokenType::BraceR, false)? {
                    break;
                }
            } else {
                first = false;
            }
            if let Some(spec) = self.parse_import_specifier()? {
                nodes.push(spec);
            }
        }
        Ok(Some(nodes))
    }

    /// Port of com.semmle.jcorn.Parser#parseImportSpecifier.
    pub(crate) fn base_parse_import_specifier(&mut self) -> PResult<Option<NodeId>> {
        let loc = self.loc_at(self.start_loc);
        let imported;
        if self.ty == TokenType::String {
            // Arbitrary Module Namespace Identifiers
            // e.g. `import { "Foo::new" as Foo_new } from "./foo.wasm"`
            let string = self.parse_expr_atom()?;
            let name = self.literal_string_value(string);
            imported = self.finish_with_loc(loc, NodeKind::Identifier(Identifier { name }));
            // only makes sense if there is a local identifier
            if !self.is_contextual("as") {
                self.raise_recoverable(self.start, "Unexpected string")?;
            }
        } else {
            imported = self.parse_ident(true)?;
        }
        let local;
        if self.eat_contextual("as")? {
            local = self.parse_ident(false)?;
        } else {
            local = imported;
            let name = self.ident_name(local).unwrap_or_default();
            if self.keywords.contains_units(&name) {
                let start = self.ast.node_loc(local).start;
                self.unexpected_loc(start)?;
            }
            if self.reserved_words_strict.contains_units(&name) {
                let msg = format!(
                    "The keyword '{}' is reserved",
                    String::from_utf16_lossy(&name)
                );
                self.raise_recoverable_node(local, msg)?;
            }
        }
        self.check_lval(Some(local), true, None)?;
        let spec = self
            .ast
            .make_import_specifier(Some(imported), Some(local), false);
        Ok(Some(
            self.finish_with_loc(loc, NodeKind::ImportSpecifier(spec)),
        ))
    }

    /// Port of com.semmle.jcorn.Parser#getId.
    fn get_id(&self, s: NodeId) -> Option<NodeId> {
        match self.ast.kind(s) {
            NodeKind::ClassDeclaration(c) => c.class.id,
            NodeKind::FunctionDeclaration(f) => f.function.id,
            _ => None,
        }
    }

    /// The next `n` code units after whitespace and comments.
    ///
    /// Port of com.semmle.jcorn.Parser#lookahead.
    pub(crate) fn lookahead(&self, n: usize, allow_newline: bool) -> &[u16] {
        let end = self.input.skip_white_space(self.pos, allow_newline);
        self.input.slice(end, end + n)
    }

    /// Whether the next input token is the identifier `name`.
    ///
    /// Port of com.semmle.jcorn.Parser#lookaheadIsIdent.
    pub(crate) fn lookahead_is_ident(&self, name: &str, allow_newline: bool) -> bool {
        let n = name.len();
        let lh = self.lookahead(n + 1, allow_newline);
        lh.len() >= n
            && input::units_eq(&lh[..n], name)
            && (lh.len() == n || !is_identifier_char(input::code_point_at(lh, n), true))
    }
}
