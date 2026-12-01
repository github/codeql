//! Flow type annotations, which are parsed and discarded.
//!
//! Port of `com.semmle.jcorn.flow.FlowParser` (itself a port of Babylon's Flow plugin, MIT licence;
//! see `../../NOTICE`). Most overrides only differ from `super` with `allowFlowTypes`, which
//! `JcornWrapper` only turns on when it retries a failed parse; the `{|` and `|}` tokens, the token
//! overrides inside types and the import specifier handling apply to every parse.

use codeql_js_ast::{ImportPhaseModifier, LocId, MethodKind, NodeId, NodeKind, Position};

use super::context::TokContext;
use super::expression::{ParenthesisedExpressions, PropertyInfo};
use super::identifiers::is_identifier_start;
use super::input::{self, code_point_at};
use super::token_type::TokenType;
use super::{Error, PResult, Parser, TokVal};

/// The fields of `FlowParser`.
#[derive(Clone, Debug, Default)]
pub(crate) struct FlowState {
    pub(crate) in_type: bool,
    pub(crate) no_anon_function_type: bool,
}

/// A snapshot of the parser state, to either restore ([`Parser::flow_reset`]) or commit to
/// ([`Parser::flow_commit`]) after speculative parsing.
///
/// Port of `com.semmle.jcorn.flow.FlowParser.State`. Java buffers the tokens and recoverable errors
/// reported while speculating and forwards them on commit; here they go to the parser's lists
/// directly, and a reset truncates the lists again. Comments are not buffered, as in Java.
struct State {
    expr_allowed: bool,
    pos: usize,
    line_start: usize,
    cur_line: i32,
    start: usize,
    end: usize,
    potential_arrow_at: Option<usize>,
    ty: TokenType,
    value: TokVal,
    start_loc: Position,
    end_loc: Position,
    last_tok_end_loc: Option<Position>,
    last_tok_start_loc: Option<Position>,
    last_tok_start: usize,
    last_tok_end: usize,
    context: Vec<TokContext>,
    flow: FlowState,
    tokens: usize,
    errors: usize,
    collect_recoverable_errors: bool,
}

/// Whether `units` is the ASCII string `s` (Java `s.equals(lookahead(n))`).
fn is(units: &[u16], s: &str) -> bool {
    input::units_eq(units, s)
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

    // Speculative parsing

    /// Port of com.semmle.jcorn.flow.FlowParser.State#State: also starts buffering recoverable
    /// errors (Java always installs a buffering handler while speculating).
    fn flow_save_state(&mut self) -> State {
        let state = State {
            expr_allowed: self.expr_allowed,
            pos: self.pos,
            line_start: self.line_start,
            cur_line: self.cur_line,
            start: self.start,
            end: self.end,
            potential_arrow_at: self.potential_arrow_at,
            ty: self.ty,
            value: self.value.clone(),
            start_loc: self.start_loc,
            end_loc: self.end_loc,
            last_tok_end_loc: self.last_tok_end_loc,
            last_tok_start_loc: self.last_tok_start_loc,
            last_tok_start: self.last_tok_start,
            last_tok_end: self.last_tok_end,
            context: self.context.clone(),
            flow: self.flow.clone(),
            tokens: self.tokens.len(),
            errors: self.recoverable_errors.len(),
            collect_recoverable_errors: self.options.collect_recoverable_errors,
        };
        self.options.collect_recoverable_errors = true;
        state
    }

    /// Port of com.semmle.jcorn.flow.FlowParser.State#reset.
    fn flow_reset(&mut self, state: State) {
        self.expr_allowed = state.expr_allowed;
        self.pos = state.pos;
        self.line_start = state.line_start;
        self.cur_line = state.cur_line;
        self.start = state.start;
        self.end = state.end;
        self.potential_arrow_at = state.potential_arrow_at;
        self.ty = state.ty;
        self.value = state.value;
        self.start_loc = state.start_loc;
        self.end_loc = state.end_loc;
        self.last_tok_end_loc = state.last_tok_end_loc;
        self.last_tok_start_loc = state.last_tok_start_loc;
        self.last_tok_start = state.last_tok_start;
        self.last_tok_end = state.last_tok_end;
        self.context = state.context;
        self.flow = state.flow;
        self.tokens.truncate(state.tokens);
        self.recoverable_errors.truncate(state.errors);
        self.options.collect_recoverable_errors = state.collect_recoverable_errors;
    }

    /// Port of com.semmle.jcorn.flow.FlowParser.State#commit: the buffered recoverable errors are
    /// dropped if there was no handler to forward them to.
    fn flow_commit(&mut self, state: &State) {
        if !state.collect_recoverable_errors {
            self.recoverable_errors.truncate(state.errors);
        }
        self.options.collect_recoverable_errors = state.collect_recoverable_errors;
    }

    /// Runs `f` speculatively: commits to its result if it succeeds, and backtracks if it fails
    /// with a syntax error (Java's `try { ...; backup.commit(); } catch (SyntaxError e) {
    /// backup.reset(); }`).
    fn flow_try(&mut self, f: impl FnOnce(&mut Self) -> PResult<()>) -> PResult<()> {
        let backup = self.flow_save_state();
        match f(self) {
            Ok(()) => self.flow_commit(&backup),
            Err(Error::Syntax(_)) => self.flow_reset(backup),
            Err(e) => return Err(e),
        }
        Ok(())
    }

    // Utilities

    /// Port of com.semmle.jcorn.flow.FlowParser#isRelational.
    fn is_relational(&self, op: &str) -> bool {
        self.ty == TokenType::Relational && self.value_is(op)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#expectRelational.
    fn expect_relational(&mut self, op: &str) -> PResult<()> {
        if self.is_relational(op) {
            self.next()
        } else {
            self.unexpected()
        }
    }

    /// The next `n` code units after whitespace and comments, including newlines.
    ///
    /// Port of com.semmle.jcorn.flow.FlowParser#lookahead.
    fn flow_lookahead(&self, n: usize) -> &[u16] {
        self.lookahead(n, true)
    }

    // Type annotations

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseTypeInitialiser (Java passes `null` for
    /// `colon`).
    fn flow_parse_type_initialiser(
        &mut self,
        tok: TokenType,
        allow_leading_pipe_or_and: bool,
    ) -> PResult<()> {
        let old_in_type = self.flow.in_type;
        self.flow.in_type = true;
        self.expect(tok)?;
        if self.ty == TokenType::Modulo {
            // an annotation like '%checks' without a preceding type
            self.flow.in_type = old_in_type;
            return Ok(());
        }
        if allow_leading_pipe_or_and
            && (self.ty == TokenType::BitwiseAnd || self.ty == TokenType::BitwiseOr)
        {
            self.next()?;
        }
        self.flow_parse_type()?;
        self.flow.in_type = old_in_type;
        Ok(())
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseTypeAnnotation.
    fn flow_parse_type_annotation(&mut self) -> PResult<()> {
        self.flow_parse_type_initialiser(TokenType::Colon, false)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseTypeAnnotatableIdentifier (Java's
    /// `requireTypeAnnotation` and `canBeOptionalParam` are always `false`).
    fn flow_parse_type_annotatable_identifier(&mut self) -> PResult<()> {
        self.parse_ident(false)?;
        if self.ty == TokenType::Colon {
            self.flow_parse_type_annotation()?;
        }
        Ok(())
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseChecksAnnotation.
    fn flow_parse_checks_annotation(&mut self) -> PResult<()> {
        // predicate functions with the special '%checks' annotation
        if self.ty == TokenType::Modulo && self.lookahead_is_ident("checks", true) {
            self.next()?;
            self.next()?;
        }
        Ok(())
    }

    // Declarations

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseDeclare. Guarded, as `declare module`
    /// bodies nest.
    fn flow_parse_declare(&mut self) -> PResult<()> {
        self.guarded(|p| {
            if p.ty == TokenType::Class {
                // flowParseDeclareClass
                p.next()?;
                p.flow_parse_interfaceish(true)
            } else if p.ty == TokenType::Function {
                p.flow_parse_declare_function()
            } else if p.ty == TokenType::Var {
                // flowParseDeclareVariable
                p.next()?;
                p.flow_parse_type_annotatable_identifier()?;
                p.semicolon()
            } else if p.is_contextual("module") {
                if is(p.flow_lookahead(1), ".") {
                    p.flow_parse_declare_module_exports()
                } else {
                    p.flow_parse_declare_module()
                }
            } else if p.is_contextual("type") {
                // flowParseDeclareTypeAlias
                p.next()?;
                p.flow_parse_type_alias()
            } else if p.is_contextual("opaque") {
                // flowParseDeclareOpaqueType
                p.next()?;
                p.flow_parse_opaque_type(true)
            } else if p.is_contextual("interface") {
                // flowParseDeclareInterface
                p.next()?;
                p.flow_parse_interfaceish(false)
            } else if p.ty == TokenType::Export {
                p.flow_parse_declare_export_declaration()
            } else {
                p.unexpected()
            }
        })
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseDeclareFunction.
    fn flow_parse_declare_function(&mut self) -> PResult<()> {
        self.next()?;
        let id = self.parse_ident(false)?;
        if self.is_relational("<") {
            self.flow_parse_type_parameter_declaration()?;
        }
        self.expect(TokenType::ParenL)?;
        self.flow_parse_function_type_params()?;
        self.expect(TokenType::ParenR)?;
        self.flow_parse_type_annotation()?;
        self.finish_node(id);
        self.semicolon()
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseDeclareModule.
    fn flow_parse_declare_module(&mut self) -> PResult<()> {
        self.next()?;
        if self.ty == TokenType::String {
            self.parse_expr_atom()?;
        } else {
            self.parse_ident(false)?;
        }
        self.expect(TokenType::BraceL)?;
        while self.ty != TokenType::BraceR {
            let stmt_start = self.start_loc;
            if self.eat_contextual("declare")? {
                self.flow_parse_declare()?;
            } else if self.eat(TokenType::Import)? {
                if self.peek_at_special_flow_import_specifier().is_none() {
                    self.raise_loc(
                        stmt_start,
                        "Imports within a `declare module` body must always be `import type` or `import typeof`.",
                    )?;
                }
                let loc = self.loc_at(stmt_start);
                self.parse_import_rest(loc)?;
            } else {
                self.unexpected()?;
            }
        }
        self.expect(TokenType::BraceR)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseDeclareModuleExports.
    fn flow_parse_declare_module_exports(&mut self) -> PResult<()> {
        self.expect_contextual("module")?;
        self.expect(TokenType::Dot)?;
        self.expect_contextual("exports")?;
        self.flow_parse_type_annotation()?;
        self.semicolon()
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseDeclareExportDeclaration.
    fn flow_parse_declare_export_declaration(&mut self) -> PResult<()> {
        let start = self.start_loc;
        self.expect(TokenType::Export)?;
        if self.eat(TokenType::Default)? {
            if self.ty == TokenType::Function || self.ty == TokenType::Class {
                // declare export default class ...
                // declare export default function ...
                self.flow_parse_declare()?;
            } else {
                // declare export default [type];
                self.flow_parse_type()?;
                self.semicolon()?;
            }
            return Ok(());
        }
        if self.ty == TokenType::Const || self.is_contextual("let") {
            self.unexpected()?;
        }
        if self.ty == TokenType::Var
            || self.ty == TokenType::Function
            || self.ty == TokenType::Class
            || self.is_contextual("opaque")
        {
            // declare export var|function|class|opaque ...
            return self.flow_parse_declare();
        }
        if self.ty == TokenType::Star
            || self.ty == TokenType::BraceL
            || self.is_contextual("interface")
            || self.is_contextual("type")
        {
            // declare export * from '' | {} ... | interface ... | type ...
            // Java passes a fresh export set, so only duplicates within this declaration count.
            let loc = self.loc_at(start);
            let exports = std::mem::take(&mut self.exports);
            let result = self.parse_export_rest(loc, true);
            self.exports = exports;
            result?;
            return Ok(());
        }
        self.unexpected()
    }

    // Interfaces

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseInterfaceish (and #flowParseInterface,
    /// which passes `allowStatic = false`).
    fn flow_parse_interfaceish(&mut self, allow_static: bool) -> PResult<()> {
        self.parse_ident(false)?;
        if self.is_relational("<") {
            self.flow_parse_type_parameter_declaration()?;
        }
        if self.eat(TokenType::Extends)? {
            loop {
                self.flow_parse_interface_extends()?;
                if !self.eat(TokenType::Comma)? {
                    break;
                }
            }
        }
        if self.is_contextual("mixins") {
            self.next()?;
            loop {
                self.flow_parse_interface_extends()?;
                if !self.eat(TokenType::Comma)? {
                    break;
                }
            }
        }
        self.flow_parse_object_type(allow_static, false, false)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseInterfaceExtends.
    fn flow_parse_interface_extends(&mut self) -> PResult<()> {
        // flowParseQualifiedTypeIdentifier(null)
        self.parse_ident(false)?;
        while self.eat(TokenType::Dot)? {
            self.parse_ident(false)?;
        }
        if self.is_relational("<") {
            self.flow_parse_type_parameter_instantiation()?;
        }
        Ok(())
    }

    // Type aliases

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseTypeAlias.
    fn flow_parse_type_alias(&mut self) -> PResult<()> {
        self.parse_ident(false)?;
        if self.is_relational("<") {
            self.flow_parse_type_parameter_declaration()?;
        }
        self.flow_parse_type_initialiser(TokenType::Eq, true)?;
        self.semicolon()
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseOpaqueType.
    fn flow_parse_opaque_type(&mut self, declare: bool) -> PResult<()> {
        self.expect_contextual("type")?;
        self.parse_ident(false)?;
        if self.is_relational("<") {
            self.flow_parse_type_parameter_declaration()?;
        }
        // Parse the supertype
        if self.ty == TokenType::Colon {
            self.flow_parse_type_initialiser(TokenType::Colon, false)?;
        }
        if !declare {
            self.flow_parse_type_initialiser(TokenType::Eq, false)?;
        }
        self.semicolon()
    }

    // Type parameters

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseTypeParameterDeclaration (including
    /// #flowParseTypeParameter).
    fn flow_parse_type_parameter_declaration(&mut self) -> PResult<()> {
        if self.is_relational("<") || self.ty == TokenType::JsxTagStart {
            self.next()?;
        } else {
            self.unexpected()?;
        }
        loop {
            // flowParseTypeParameter
            self.eat(TokenType::PlusMin)?;
            self.flow_parse_type_annotatable_identifier()?;
            if self.eat(TokenType::Eq)? {
                self.flow_parse_type()?;
            }
            if !self.is_relational(">") {
                self.expect(TokenType::Comma)?;
            }
            if self.is_relational(">") {
                break;
            }
        }
        self.expect_relational(">")
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseTypeParameterInstantiation.
    fn flow_parse_type_parameter_instantiation(&mut self) -> PResult<()> {
        let old_in_type = self.flow.in_type;
        self.flow.in_type = true;
        self.expect_relational("<")?;
        while !self.is_relational(">") {
            self.flow_parse_type()?;
            if !self.is_relational(">") {
                self.expect(TokenType::Comma)?;
            }
        }
        self.expect_relational(">")?;
        self.flow.in_type = old_in_type;
        Ok(())
    }

    // Object types

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseObjectPropertyKey.
    fn flow_parse_object_property_key(&mut self) -> PResult<()> {
        if self.ty == TokenType::Num || self.ty == TokenType::String {
            self.parse_expr_atom()?;
        } else if is(self.input.slice(self.start, self.start + 10), "@@iterator") {
            // allow `@@iterator` as property name; this doesn't appear to be standard Flow syntax,
            // but is used a few times in react-native
            self.expect(TokenType::At)?;
            self.expect(TokenType::At)?;
            self.expect(TokenType::Name)?;
        } else {
            self.parse_ident(true)?;
        }
        Ok(())
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseObjectTypeIndexer.
    fn flow_parse_object_type_indexer(&mut self) -> PResult<()> {
        self.expect(TokenType::BracketL)?;
        if is(self.flow_lookahead(1), ":") {
            self.flow_parse_object_property_key()?;
            self.flow_parse_type_annotation()?;
        } else {
            self.flow_parse_type()?;
        }
        self.expect(TokenType::BracketR)?;
        self.flow_parse_type_annotation()?;
        self.flow_object_type_semicolon()
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseObjectTypeMethodish, followed by
    /// #flowObjectTypeSemicolon as in #flowParseObjectTypeMethod and
    /// #flowParseObjectTypeCallProperty.
    fn flow_parse_object_type_method(&mut self) -> PResult<()> {
        if self.is_relational("<") {
            self.flow_parse_type_parameter_declaration()?;
        }
        self.expect(TokenType::ParenL)?;
        self.flow_parse_function_type_params()?;
        self.expect(TokenType::ParenR)?;
        self.flow_parse_type_annotation()?;
        self.flow_object_type_semicolon()
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseObjectType.
    fn flow_parse_object_type(
        &mut self,
        allow_static: bool,
        allow_exact: bool,
        allow_spread: bool,
    ) -> PResult<()> {
        // Java never resets this for later members.
        let mut is_static = false;
        let end_delim = if allow_exact && self.eat(TokenType::BraceBarL)? {
            TokenType::BraceBarR
        } else {
            self.expect(TokenType::BraceL)?;
            TokenType::BraceR
        };
        while self.ty != end_delim {
            if allow_static && self.is_contextual("static") {
                self.next()?;
                is_static = true;
            }
            // variance annotation
            self.eat(TokenType::PlusMin)?;
            if self.ty == TokenType::BracketL {
                self.flow_parse_object_type_indexer()?;
            } else if self.ty == TokenType::ParenL || self.is_relational("<") {
                self.flow_parse_object_type_method()?;
            } else {
                if is_static && self.ty == TokenType::Colon {
                    self.parse_ident(false)?;
                } else if allow_spread && self.eat(TokenType::Ellipsis)? {
                    let has_type = self.ty != end_delim
                        && self.ty != TokenType::Comma
                        && self.ty != TokenType::Semi;
                    if has_type {
                        self.flow_parse_type()?;
                    }
                    self.flow_object_type_semicolon()?;
                    continue;
                } else {
                    self.flow_parse_object_property_key()?;
                }
                if self.is_relational("<") || self.ty == TokenType::ParenL {
                    // This is a method property
                    self.flow_parse_object_type_method()?;
                } else {
                    self.eat(TokenType::Question)?;
                    self.flow_parse_type_annotation()?;
                    self.flow_object_type_semicolon()?;
                }
            }
        }
        self.expect(end_delim)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowObjectTypeSemicolon.
    fn flow_object_type_semicolon(&mut self) -> PResult<()> {
        if !self.eat(TokenType::Semi)?
            && !self.eat(TokenType::Comma)?
            && self.ty != TokenType::BraceR
            && self.ty != TokenType::BraceBarR
        {
            self.unexpected()?;
        }
        Ok(())
    }

    // Types

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseTupleType.
    fn flow_parse_tuple_type(&mut self) -> PResult<()> {
        self.expect(TokenType::BracketL)?;
        // We allow trailing commas
        while self.pos < self.input.len() && self.ty != TokenType::BracketR {
            self.flow_parse_type()?;
            if self.ty == TokenType::BracketR {
                break;
            }
            self.expect(TokenType::Comma)?;
        }
        self.expect(TokenType::BracketR)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseFunctionTypeParam.
    fn flow_parse_function_type_param(&mut self) -> PResult<()> {
        let lh = self.flow_lookahead(1);
        if is(lh, ":") || is(lh, "?") {
            self.parse_ident(false)?;
            self.eat(TokenType::Question)?;
            self.flow_parse_type_annotation()
        } else {
            self.flow_parse_type()
        }
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseFunctionTypeParams.
    fn flow_parse_function_type_params(&mut self) -> PResult<()> {
        while self.ty != TokenType::ParenR && self.ty != TokenType::Ellipsis {
            self.flow_parse_function_type_param()?;
            if self.ty != TokenType::ParenR {
                self.expect(TokenType::Comma)?;
            }
        }
        if self.eat(TokenType::Ellipsis)? {
            self.flow_parse_function_type_param()?;
        }
        Ok(())
    }

    /// Parses a primary type: the types that other types are built from, much like primary
    /// expressions.
    ///
    /// Port of com.semmle.jcorn.flow.FlowParser#flowParsePrimaryType. Guarded, as `typeof` types
    /// nest.
    fn flow_parse_primary_type(&mut self) -> PResult<()> {
        self.guarded(Self::flow_parse_primary_type_inner)
    }

    fn flow_parse_primary_type_inner(&mut self) -> PResult<()> {
        use TokenType as T;
        let old_no_anon_function_type = self.flow.no_anon_function_type;
        match self.ty {
            T::Name => {
                let id = self.parse_ident(false)?;
                // flowIdentToTypeAnnotation
                let name = self.ident_name(id).unwrap_or_default();
                if ![
                    "any", "void", "bool", "boolean", "mixed", "number", "string",
                ]
                .iter()
                .any(|s| is(&name, s))
                {
                    // flowParseGenericType
                    while self.eat(T::Dot)? {
                        self.parse_ident(false)?;
                    }
                    if self.is_relational("<") {
                        self.flow_parse_type_parameter_instantiation()?;
                    }
                }
                Ok(())
            }
            T::BraceL => self.flow_parse_object_type(false, false, true),
            T::BraceBarL => self.flow_parse_object_type(false, true, true),
            T::BracketL => self.flow_parse_tuple_type(),
            T::Relational => {
                if !self.value_is("<") {
                    return self.unexpected();
                }
                self.flow_parse_type_parameter_declaration()?;
                self.expect(T::ParenL)?;
                self.flow_parse_function_type_params()?;
                self.expect(T::ParenR)?;
                self.expect(T::Arrow)?;
                self.flow_parse_type()
            }
            T::ParenL => {
                self.next()?;
                // Check to see if this is actually a grouped type
                let is_grouped_type = self.ty != T::ParenR
                    && self.ty != T::Ellipsis
                    && (self.ty != T::Name || {
                        let lh = self.flow_lookahead(1);
                        !is(lh, "?") && !is(lh, ":")
                    });
                if is_grouped_type {
                    self.flow.no_anon_function_type = false;
                    self.flow_parse_type()?;
                    self.flow.no_anon_function_type = old_no_anon_function_type;
                    if self.flow.no_anon_function_type
                        || !(self.ty == T::Comma
                            || (self.ty == T::ParenR && is(self.flow_lookahead(2), "=>")))
                    {
                        return self.expect(T::ParenR);
                    }
                    // Eat a comma if there is one
                    self.eat(T::Comma)?;
                }
                self.flow_parse_function_type_params()?;
                self.expect(T::ParenR)?;
                self.expect(T::Arrow)?;
                self.flow_parse_type()
            }
            T::PlusMin | T::Num => {
                if self.value_is("-") {
                    self.next()?;
                    if self.ty != T::Num {
                        self.unexpected()?;
                    }
                }
                self.next()
            }
            T::Void | T::String | T::True | T::False | T::Null | T::This | T::Star => self.next(),
            _ if self.ty.keyword() == Some("typeof") => {
                // flowParseTypeofType
                self.expect(T::Typeof)?;
                self.flow_parse_primary_type()
            }
            _ => self.unexpected(),
        }
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParsePostfixType.
    fn flow_parse_postfix_type(&mut self) -> PResult<()> {
        self.flow_parse_primary_type()?;
        while self.ty == TokenType::BracketL {
            self.expect(TokenType::BracketL)?;
            self.expect(TokenType::BracketR)?;
        }
        Ok(())
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParsePrefixType. Guarded, as `?` prefixes
    /// nest.
    fn flow_parse_prefix_type(&mut self) -> PResult<()> {
        self.guarded(|p| {
            if p.eat(TokenType::Question)? {
                p.flow_parse_prefix_type()
            } else {
                p.flow_parse_postfix_type()
            }
        })
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseIntersectionType (including
    /// #flowParseAnonFunctionWithoutParens).
    fn flow_parse_intersection_type(&mut self) -> PResult<()> {
        self.eat(TokenType::BitwiseAnd)?;
        loop {
            // flowParseAnonFunctionWithoutParens
            self.flow_parse_prefix_type()?;
            if !self.flow.no_anon_function_type && self.eat(TokenType::Arrow)? {
                self.flow_parse_type()?;
            }
            if !self.eat(TokenType::BitwiseAnd)? {
                return Ok(());
            }
        }
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#flowParseType (including #flowParseUnionType).
    /// Guarded, as types nest.
    fn flow_parse_type(&mut self) -> PResult<()> {
        self.guarded(|p| {
            let old_in_type = p.flow.in_type;
            p.flow.in_type = true;
            // flowParseUnionType
            p.eat(TokenType::BitwiseOr)?;
            p.flow_parse_intersection_type()?;
            while p.eat(TokenType::BitwiseOr)? {
                p.flow_parse_intersection_type()?;
            }
            p.flow.in_type = old_in_type;
            Ok(())
        })
    }

    /// Whether Flow syntax is allowed.
    ///
    /// Port of com.semmle.jcorn.flow.FlowParser#flow.
    fn flow(&self) -> bool {
        self.options.allow_flow_types
    }

    // Overrides

    /// Port of com.semmle.jcorn.flow.FlowParser#parseFunctionBody: return types.
    pub(crate) fn flow_parse_function_body(
        &mut self,
        id: Option<NodeId>,
        params: &[Option<NodeId>],
        is_arrow_function: bool,
    ) -> PResult<NodeId> {
        // plain function return types: `function name(): string {}`
        if self.flow() && self.ty == TokenType::Colon {
            self.flow_parse_type_annotation()?;
            self.flow_parse_checks_annotation()?;
        }
        self.base_parse_function_body(id, params, is_arrow_function)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#parseStatement: `interface` is a reserved word in
    /// strict mode.
    pub(crate) fn flow_parse_statement(
        &mut self,
        declaration: bool,
        top_level: bool,
        exports: bool,
    ) -> PResult<Option<NodeId>> {
        if self.flow()
            && declaration
            && self.strict
            && self.ty == TokenType::Name
            && self.value_is("interface")
        {
            self.next()?;
            self.flow_parse_interfaceish(false)?;
            return Ok(None);
        }
        self.esnext_parse_statement(declaration, top_level, exports)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#parseExpressionStatement: `declare`, `interface`,
    /// `type` and `opaque` declarations, which yield no statement.
    pub(crate) fn flow_parse_expression_statement(
        &mut self,
        declaration: bool,
        start_loc: Position,
        expr: NodeId,
    ) -> PResult<Option<NodeId>> {
        if self.flow() && declaration && self.ast.get::<codeql_js_ast::Identifier>(expr).is_some() {
            if self.is_ident_named(Some(expr), "declare") {
                if matches!(
                    self.ty,
                    TokenType::Class
                        | TokenType::Name
                        | TokenType::Function
                        | TokenType::Var
                        | TokenType::Export
                ) {
                    self.flow_parse_declare()?;
                    return Ok(None);
                }
            } else if self.ty == TokenType::Name {
                if self.is_ident_named(Some(expr), "interface") {
                    self.flow_parse_interfaceish(false)?;
                    return Ok(None);
                } else if self.is_ident_named(Some(expr), "type") {
                    self.flow_parse_type_alias()?;
                    return Ok(None);
                } else if self.is_ident_named(Some(expr), "opaque") {
                    self.flow_parse_opaque_type(false)?;
                    return Ok(None);
                }
            }
        }
        self.base_parse_expression_statement(declaration, start_loc, expr)
            .map(Some)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#shouldParseExportStatement: `export type`.
    pub(crate) fn flow_should_parse_export_statement(&self) -> bool {
        self.flow()
            && (self.is_contextual("type")
                || self.is_contextual("interface")
                || self.is_contextual("opaque"))
            || self.base_should_parse_export_statement()
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#parseParenItem: type casts.
    pub(crate) fn flow_parse_paren_item(
        &mut self,
        left: NodeId,
        start_pos: usize,
        start_loc: Position,
    ) -> PResult<NodeId> {
        let node = self.base_parse_paren_item(left, start_pos, start_loc)?;
        if self.flow() {
            self.eat(TokenType::Question)?;
            if self.ty == TokenType::Colon {
                self.flow_parse_type_annotation()?;
            }
        }
        Ok(node)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#parseExportRest: type exports, which yield no
    /// declaration.
    pub(crate) fn flow_parse_export_rest(
        &mut self,
        loc: LocId,
        exports: bool,
    ) -> PResult<Option<NodeId>> {
        if self.flow() && (self.ty.keyword().is_some() || self.should_parse_export_statement()) {
            if self.is_contextual("type") {
                self.next()?;
                if self.ty == TokenType::BraceL {
                    // `export type { foo, bar };`
                    let specifiers = self.parse_export_specifiers(exports)?;
                    self.parse_export_from(Some(&specifiers), None, false)?;
                    self.parse_import_or_export_attributes_and_semicolon()?;
                } else if self.eat(TokenType::Star)? {
                    if self.eat_contextual("as")? {
                        self.parse_ident(true)?;
                    }
                    self.parse_export_from(None, None, true)?;
                    self.parse_import_or_export_attributes_and_semicolon()?;
                } else {
                    // `export type Foo = Bar;`
                    self.flow_parse_type_alias()?;
                }
                return Ok(None);
            } else if self.is_contextual("opaque") {
                self.next()?;
                self.flow_parse_opaque_type(false)?;
                return Ok(None);
            } else if self.is_contextual("interface") {
                self.next()?;
                self.flow_parse_interfaceish(false)?;
                return Ok(None);
            }
        }
        self.esnext_parse_export_rest(loc, exports)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#parseClassId: type parameters.
    pub(crate) fn flow_parse_class_id(&mut self, is_statement: bool) -> PResult<Option<NodeId>> {
        let id = self.base_parse_class_id(is_statement)?;
        if self.flow() && self.is_relational("<") {
            self.flow_parse_type_parameter_declaration()?;
        }
        Ok(id)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#isKeyword: `void` is no keyword inside types, so
    /// that it does not get the `void` token type, which starts an expression.
    pub(crate) fn flow_is_keyword(&self, src: &[u16]) -> bool {
        if self.flow.in_type && is(src, "void") {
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

    /// Port of com.semmle.jcorn.flow.FlowParser#parseClassMethod: type parameters.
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
        if self.flow() && self.is_relational("<") {
            self.flow_parse_type_parameter_declaration()?;
        }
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

    /// Port of com.semmle.jcorn.flow.FlowParser#parseClassSuper: the super class's type arguments
    /// and `implements`.
    pub(crate) fn flow_parse_class_super(&mut self) -> PResult<Option<NodeId>> {
        let ext = self.base_parse_class_super()?;
        if self.flow() && ext.is_some() && self.is_relational("<") {
            self.flow_parse_type_parameter_instantiation()?;
        }
        if self.flow() && self.is_contextual("implements") {
            self.next()?;
            loop {
                self.parse_ident(false)?;
                if self.is_relational("<") {
                    self.flow_parse_type_parameter_instantiation()?;
                }
                if !self.eat(TokenType::Comma)? {
                    break;
                }
            }
        }
        Ok(ext)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#processBindingListItem: parameter types, which
    /// extend the parameter's location.
    pub(crate) fn flow_process_binding_list_item(&mut self, param: NodeId) -> PResult<NodeId> {
        self.flow_parse_optional_type_annotation(param)?;
        // Java returns `param` without calling `super`, which returns it unchanged.
        self.base_process_binding_list_item(param)
    }

    /// The body shared by the `processBindingListItem`, `parseBindingAtom` and
    /// `processExprListItem` overrides of com.semmle.jcorn.flow.FlowParser: an optional `?` and
    /// type annotation, which extend the node's location.
    fn flow_parse_optional_type_annotation(&mut self, node: NodeId) -> PResult<()> {
        if self.flow() {
            self.eat(TokenType::Question)?;
            if self.ty == TokenType::Colon {
                self.flow_parse_type_annotation()?;
            }
            self.finish_node(node);
        }
        Ok(())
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
            let lh = self.flow_lookahead(4);
            if !lh.is_empty() {
                let c = code_point_at(lh, 0);
                if (is_identifier_start(c, true) && !is(lh, "from"))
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
        if self.flow() {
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
            let lh = self.flow_lookahead(2);
            let Some(&first) = lh.first() else {
                panic!(
                    "java.lang.StringIndexOutOfBoundsException: Index 0 out of bounds for length 0"
                );
            };
            if first == u16::from(b',') || first == u16::from(b'}') || is(lh, "as") {
                return self.base_parse_import_specifier();
            }
            self.next()?;
            self.base_parse_import_specifier()?;
            return Ok(None);
        }
        self.base_parse_import_specifier()
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#parseFunctionParams: type parameters.
    pub(crate) fn flow_parse_function_params(&mut self) -> PResult<Vec<Option<NodeId>>> {
        if self.flow() {
            let old_in_type = self.flow.in_type;
            self.flow.in_type = true;
            if self.is_relational("<") {
                self.flow_parse_type_parameter_declaration()?;
            }
            self.flow.in_type = old_in_type;
        }
        self.base_parse_function_params()
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#parseVarId: types of variable declarators, as in
    /// `let foo: string = bar`.
    pub(crate) fn flow_parse_var_id(&mut self) -> PResult<NodeId> {
        let var_id = self.base_parse_var_id()?;
        if self.flow() && self.ty == TokenType::Colon {
            self.flow_parse_type_annotation()?;
            self.finish_node(var_id);
        }
        Ok(var_id)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#parseBindingAtom: binding types.
    pub(crate) fn flow_parse_binding_atom(&mut self) -> PResult<NodeId> {
        let binding_atom = self.base_parse_binding_atom()?;
        self.flow_parse_optional_type_annotation(binding_atom)?;
        Ok(binding_atom)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#processExprListItem: types in arrow parameter
    /// lists.
    pub(crate) fn flow_process_expr_list_item(&mut self, item: NodeId) -> PResult<NodeId> {
        self.flow_parse_optional_type_annotation(item)?;
        // Java returns `item` without calling `super`, which returns it unchanged.
        self.base_process_expr_list_item(item)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#parseConditionalRest: `(x?: T)` and `(x?)` in
    /// arrow parameter lists.
    pub(crate) fn flow_parse_conditional_rest(
        &mut self,
        no_in: bool,
        start: Position,
        test: NodeId,
    ) -> PResult<NodeId> {
        if self.flow() {
            if self.ty == TokenType::Colon {
                self.flow_parse_type_annotation()?;
                return Ok(test);
            } else if self.ty == TokenType::Comma || self.ty == TokenType::ParenR {
                return Ok(test);
            }
        }
        self.base_parse_conditional_rest(no_in, start, test)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#parseParenthesisedExpressions: arrow return types.
    pub(crate) fn flow_parse_parenthesised_expressions(
        &mut self,
    ) -> PResult<ParenthesisedExpressions> {
        let pe = self.base_parse_parenthesised_expressions()?;
        // handle return types for arrow functions
        if self.flow() && self.ty == TokenType::Colon {
            // This is a tricky case: we have parsed `c ? (e) :`
            // We could be in the middle of parsing an arrow expression with a declared
            // return type (that is, we are expecting to see `t => b : f`, with `t` the
            // declared return type, `b` the body of the arrow expression, and `f` the
            // "else" branch of the conditional expression), or we could be done parsing
            // the "then" branch of the conditional (that is, we are expecting to see the
            // "else" branch `f`).
            // We model the behaviour of Babel and Flow by trying to parse the following
            // tokens as a type annotation followed by an arrow token. If this fails, we
            // backtrack.
            self.flow_try(|p| {
                let old_no_anon_function_type = p.flow.no_anon_function_type;
                p.flow.no_anon_function_type = true;
                p.flow_parse_type_annotation()?;
                p.flow_parse_checks_annotation()?;
                p.flow.no_anon_function_type = old_no_anon_function_type;
                if p.ty != TokenType::Arrow {
                    p.unexpected()?;
                }
                Ok(())
            })?;
        }
        Ok(pe)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#shouldParseAsyncArrow: async arrow return types.
    pub(crate) fn flow_should_parse_async_arrow(&mut self) -> PResult<bool> {
        if self.flow() && self.ty == TokenType::Colon {
            let old_no_anon_function_type = self.flow.no_anon_function_type;
            self.flow.no_anon_function_type = true;
            self.flow_parse_type_annotation()?;
            self.flow.no_anon_function_type = old_no_anon_function_type;
        }
        self.base_should_parse_async_arrow()
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#isClassProperty: typed fields.
    pub(crate) fn flow_is_class_property(&self) -> bool {
        self.flow() && self.ty == TokenType::Colon || self.esnext_is_class_property()
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#parseFieldDefinition: field types.
    pub(crate) fn flow_parse_field_definition(
        &mut self,
        pi: &PropertyInfo,
        is_static: bool,
    ) -> PResult<NodeId> {
        if self.flow() && self.ty == TokenType::Colon {
            self.flow_parse_type_annotation()?;
        }
        self.esnext_parse_field_definition(pi, is_static)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#parsePropertyValue: type parameters of method
    /// shorthands.
    pub(crate) fn flow_parse_property_value(&mut self, pi: &mut PropertyInfo) -> PResult<()> {
        if self.flow() && self.is_relational("<") {
            self.flow_parse_type_parameter_declaration()?;
            if self.ty != TokenType::ParenL {
                self.unexpected()?;
            }
        }
        self.base_parse_property_value(pi)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#parsePropertyName: variance sigils.
    pub(crate) fn flow_parse_property_name(&mut self, pi: &mut PropertyInfo) -> PResult<()> {
        if self.flow() {
            self.eat(TokenType::PlusMin)?;
        }
        self.base_parse_property_name(pi)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#atGetterSetterName: `get<T>()` is a method.
    pub(crate) fn flow_at_getter_setter_name(&self, pi: &PropertyInfo) -> bool {
        if self.flow() && self.is_relational("<") {
            return false;
        }
        self.base_at_getter_setter_name(pi)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#parseSubscript: explicit type arguments of calls.
    pub(crate) fn flow_parse_subscript(
        &mut self,
        base: NodeId,
        start_loc: Position,
        no_calls: bool,
    ) -> PResult<(NodeId, bool)> {
        if !no_calls {
            self.maybe_flow_parse_type_parameter_instantiation(base, true)?;
        }
        self.esnext_parse_subscript(base, start_loc, no_calls)
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#maybeFlowParseTypeParameterInstantiation.
    fn maybe_flow_parse_type_parameter_instantiation(
        &mut self,
        left: NodeId,
        require_paren_l: bool,
    ) -> PResult<()> {
        if self.flow() && self.is_relational("<") {
            // Ambiguous case: `e1<e2>(e3)` is parsed differently as JS and Flow code:
            // JS: two relational comparisons: `e1 < e2 > e3`
            // Flow: a call `e1(e3)` with explicit type parameter `e2`

            // Heuristic: if the left operand of the `<` token is a primitive from a literal or
            // unary/binary expression, then it probably isn't a call, as that would always crash
            let left = self.ast.strip_parens(left);
            if matches!(
                self.ast.kind(left),
                NodeKind::Literal(_) | NodeKind::UnaryExpression(_) | NodeKind::BinaryExpression(_)
            ) {
                return Ok(());
            }
            // If it can be parsed as Flow, we use that, otherwise we parse it as JS
            self.flow_try(|p| {
                p.flow_parse_type_parameter_instantiation()?;
                if require_paren_l && p.ty != TokenType::ParenL {
                    p.unexpected()?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Port of com.semmle.jcorn.flow.FlowParser#parseNewArguments: explicit type arguments of
    /// `new`, as in `new e1<e2>e3`.
    pub(crate) fn flow_parse_new_arguments(
        &mut self,
        start_loc: Position,
        callee: NodeId,
    ) -> PResult<NodeId> {
        self.maybe_flow_parse_type_parameter_instantiation(callee, false)?;
        self.base_parse_new_arguments(start_loc, callee)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::{Config, Crash, STACK_SIZE, SourceType, parse};

    /// Parses `src` (which needs the retry with Flow) on a thread with the stack the parser needs;
    /// returns whether it has an AST.
    fn parse_deep(src: String) -> Result<bool, Crash> {
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn(move || {
                parse(
                    &Config::new(true),
                    SourceType::Script,
                    ".js",
                    Arc::from(src),
                )
                .map(|r| r.root.is_some())
            })
            .expect("spawn")
            .join()
            .expect("join")
    }

    /// Flow types nested as deep as Java parses them with `-Xss16m` and a warm JIT.
    #[test]
    fn nesting_at_java_depth_parses() {
        let nest = |open: &str, inner: &str, close: &str, n: usize| {
            format!("var x: {}{inner}{};", open.repeat(n), close.repeat(n))
        };
        for (what, src) in [
            ("tuple types", nest("[", "", "]", 46_886)),
            ("maybe types", nest("? ", "T", "", 356_378)),
            ("typeof types", nest("typeof ", "x", "", 94_726)),
            ("function types", nest("T => ", "T", "", 344_663)),
            ("object types", nest("{a: ", "T", "}", 47_618)),
            ("generic types", nest("A<", "T", ">", 78_616)),
            ("parenthesised types", nest("(", "T", ")", 61_042)),
            (
                "declare module",
                format!(
                    "{}{}",
                    "declare module A {".repeat(138_659),
                    "}".repeat(138_659)
                ),
            ),
        ] {
            assert_eq!(parse_deep(src), Ok(true), "{what}");
        }
    }

    #[test]
    fn nesting_beyond_the_guard_fails_like_java() {
        for src in [
            format!("var x: {}T;", "? ".repeat(10_000_000)),
            format!("var x: {}T;", "T => ".repeat(10_000_000)),
            format!(
                "{}{}",
                "declare module A {".repeat(5_000_000),
                "}".repeat(5_000_000)
            ),
        ] {
            assert_eq!(parse_deep(src), Err(Crash::StackOverflow));
        }
    }
}
