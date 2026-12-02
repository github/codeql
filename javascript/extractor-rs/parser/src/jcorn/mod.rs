//! Port of `com.semmle.jcorn`, the Java port of the Acorn JavaScript parser, with its dialect
//! extensions, and of `com.semmle.js.parser.JcornWrapper`.
//!
//! Derived from Acorn 4.0.3 (MIT licence), via the Java port; see `../../NOTICE`.
//!
//! # Structure
//!
//! Java builds the parser from a class chain, each class overriding methods of the one below:
//!
//! ```text
//! AngularExpressionParser -> CustomParser -> FlowParser -> ESNextParser -> JSXParser -> Parser
//! ```
//!
//! Here a single [`Parser`] struct holds the state of all classes. Each Java class is a module:
//! the core `Parser` is split over `state` (this file), `tokenize`, `context`, `expression`, `lval`
//! and `statement`; the extensions are `jsx`, `esnext`, `flow`, `custom` and `angular`. A Java
//! method that some subclass overrides is a *virtual method*: `dispatch.rs` defines its entry point,
//! which calls the most-derived override; each override is named `<layer>_<method>` in its layer's
//! module and calls the next lower layer's override (or `base_<method>` in the core) where Java
//! calls `super`. See `../../CONTRACTS.md` ("jcorn parser") for the rules.

mod context;
mod dispatch;
mod expression;
mod identifier_tables;
mod identifiers;
mod input;
mod lval;
mod numbers;
mod options;
mod statement;
mod token_type;
mod tokenize;
mod wrapper;

mod angular;
mod custom;
mod esnext;
mod flow;
mod jsx;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use codeql_js_ast::{
    Ast, Comment, JavaString, JsStr, LocId, NodeId, NodeKind, Position, SourceLocation, Text, Token,
};

pub use wrapper::{
    Config, Crash, EcmaVersion, SourceType, always_parse_with_jsx, first_attempt, parse,
};

use context::TokContext;
use identifiers::WordSet;
use input::Input;
use options::{AllowReserved, Options};
use token_type::TokenType;

/// A syntax error: the message (including Java's `" (line:column)"` suffix) and position.
///
/// Port of `com.semmle.jcorn.SyntaxError`.
#[derive(Clone, Debug)]
pub(crate) struct SyntaxError {
    pub(crate) message: JavaString<'static>,
    pub(crate) position: Position,
}

/// Why parsing stopped.
#[derive(Clone, Debug)]
pub(crate) enum Error {
    /// A `SyntaxError`.
    Syntax(Box<SyntaxError>),
    /// Java's private `INVALID_TEMPLATE_ESCAPE_ERROR`, caught by `tryReadTemplateToken`.
    InvalidTemplateEscape,
    /// Nesting beyond [`MAX_STACK`]: Java's `StackOverflowError`.
    StackOverflow,
}

pub(crate) type PResult<T> = Result<T, Error>;

/// The stack space, in bytes, that parsing a file may use before it fails like Java's
/// `StackOverflowError` (checked by [`Parser::guarded`] at every nesting construct).
///
/// Java's limit depends on its JIT state: with `-Xss16m` jcorn parses about 5,800 nested
/// parentheses, 8,300 nested arrays or 65,000 nested unary operators in a fresh JVM, and about
/// 28,000 parentheses, 150,000 arrays or 148,000-173,000 unary operators (depending on the run)
/// once the JIT has compiled the parser. Guarding stack space rather than a level count lets each construct nest at least as
/// deep as in a warm JVM: release builds need at most about 1.8 kB per level (nested classes;
/// nested arrays need 0.9 kB, so 150,000 of them take 132 MiB), debug builds about five times as
/// much.
pub const MAX_STACK: usize = if cfg!(debug_assertions) {
    1 << 30
} else {
    256 << 20
};

/// The stack size a thread that runs the parser needs: [`MAX_STACK`] plus room for the frames
/// between guard checks and for the caller.
pub const STACK_SIZE: usize = MAX_STACK + (16 << 20);

/// The value of the current token (Java `Object value`).
#[derive(Clone, Debug)]
pub(crate) enum TokVal {
    /// Java `null`.
    None,
    /// A string that is the input between two code unit offsets.
    Src(usize, usize),
    /// Any other string.
    Units(Rc<[u16]>),
    /// A `Double`.
    Num(f64),
}

/// Port of `com.semmle.jcorn.Parser.LabelInfo`.
#[derive(Clone, Debug)]
pub(crate) struct LabelInfo {
    name: Option<Rc<[u16]>>,
    kind: Option<&'static str>,
    statement_start: i64,
}

impl LabelInfo {
    // Port of com.semmle.jcorn.Parser#loopLabel.
    fn loop_label() -> Self {
        LabelInfo {
            name: None,
            kind: Some("loop"),
            statement_start: -1,
        }
    }

    // Port of com.semmle.jcorn.Parser#switchLabel.
    fn switch_label() -> Self {
        LabelInfo {
            name: None,
            kind: Some("switch"),
            statement_start: -1,
        }
    }
}

/// The parser state: `com.semmle.jcorn.Parser` and the fields of its subclasses.
pub(crate) struct Parser {
    pub(crate) options: Options,
    pub(crate) keywords: WordSet,
    reserved_words: WordSet,
    reserved_words_strict: WordSet,
    reserved_words_strict_bind: WordSet,
    pub(crate) input: Input,
    pub(crate) ast: Ast,
    contains_esc: bool,
    pub(crate) expr_allowed: bool,
    pub(crate) strict: bool,
    in_module: bool,
    pub(crate) in_function: bool,
    pub(crate) in_generator: bool,
    pub(crate) in_class: bool,
    pub(crate) in_async: bool,
    in_template_element: bool,
    pub(crate) pos: usize,
    pub(crate) line_start: usize,
    pub(crate) cur_line: i32,
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) ty: TokenType,
    pub(crate) value: TokVal,
    pub(crate) start_loc: Position,
    pub(crate) end_loc: Position,
    pub(crate) last_tok_end_loc: Option<Position>,
    pub(crate) last_tok_start_loc: Option<Position>,
    pub(crate) last_tok_start: usize,
    pub(crate) last_tok_end: usize,
    pub(crate) context: Vec<TokContext>,
    /// `-1` in Java is `None`.
    pub(crate) potential_arrow_at: Option<usize>,
    labels: Vec<LabelInfo>,
    pub(crate) yield_pos: usize,
    pub(crate) await_pos: usize,
    /// Set by `ESNextParser#readInt` if the number contains an underscore.
    pub(crate) seen_underscore_numeric_separator: bool,
    /// The export names seen by `parseTopLevel` (Java passes this set as `exports`).
    exports: HashSet<Rc<[u16]>>,

    /// The tokens, comments and recoverable errors reported so far (Java's `onToken`, `onComment`
    /// and `onRecoverableError` callbacks).
    pub(crate) tokens: Vec<Token>,
    pub(crate) comments: Vec<Comment>,
    pub(crate) recoverable_errors: Vec<SyntaxError>,

    /// The stack address at the start of [`Parser::parse`], see [`Parser::guarded`].
    stack_base: usize,
    /// Interned synthetic strings.
    static_texts: HashMap<&'static str, Text>,

    /// State of the `FlowParser` layer.
    pub(crate) flow: flow::FlowState,
    /// Whether this is an `AngularExpressionParser`.
    pub(crate) angular: bool,
}

impl Parser {
    /// Creates the parser for `input` (Java: `new CustomParser(options, input, 0)`, or
    /// `AngularExpressionParser` if `angular`).
    ///
    /// Port of com.semmle.jcorn.Parser#Parser and the constructors of its subclasses.
    pub(crate) fn new(mut options: Options, source: Arc<str>, angular: bool) -> Self {
        // ESNextParser#ESNextParser
        esnext::esnext_init_options(&mut options);
        let keywords = identifiers::keywords(options.ecma_version >= 6);
        let mut reserved_words = WordSet::default();
        if options.allow_reserved == AllowReserved::No {
            reserved_words = identifiers::reserved_words(options.dialect());
            if options.source_type == SourceType::Module {
                reserved_words.add("await");
            }
        }
        let reserved_words_strict = reserved_words.union(identifiers::reserved_words_strict());
        let reserved_words_strict_bind =
            reserved_words_strict.union(identifiers::reserved_words_strict_bind());
        let in_module = options.source_type == SourceType::Module;
        let ast = Ast::new(Arc::clone(&source));
        let start_loc = Position::new(1, 0, 0);
        let mut p = Parser {
            options,
            keywords,
            reserved_words,
            reserved_words_strict,
            reserved_words_strict_bind,
            input: Input::new(source),
            ast,
            contains_esc: false,
            expr_allowed: true,
            // jcorn hardcodes non-strict mode, see the Java constructor.
            strict: false,
            in_module,
            in_function: false,
            in_generator: false,
            in_class: false,
            in_async: false,
            in_template_element: false,
            pos: 0,
            line_start: 0,
            cur_line: 1,
            start: 0,
            end: 0,
            ty: TokenType::Eof,
            value: TokVal::None,
            start_loc,
            end_loc: start_loc,
            last_tok_end_loc: None,
            last_tok_start_loc: None,
            last_tok_start: 0,
            last_tok_end: 0,
            context: vec![TokContext::BStat],
            potential_arrow_at: None,
            labels: Vec::new(),
            yield_pos: 0,
            await_pos: 0,
            seen_underscore_numeric_separator: false,
            exports: HashSet::new(),
            tokens: Vec::new(),
            comments: Vec::new(),
            recoverable_errors: Vec::new(),
            stack_base: 0,
            static_texts: HashMap::new(),
            flow: flow::FlowState::default(),
            angular,
        };
        custom::custom_init(&mut p);
        p
    }

    /// Parses the input as a program.
    ///
    /// Port of com.semmle.jcorn.Parser#parse.
    pub(crate) fn parse(&mut self) -> PResult<NodeId> {
        self.stack_base = stack_address();
        let start_loc = self.start_loc;
        self.next_token()?;
        self.parse_top_level(start_loc)
    }

    // ---------------------------------------------------------------------------------------------
    // location.js

    /// Port of com.semmle.jcorn.Parser#raise(int, String, boolean).
    fn raise_at_offset(
        &mut self,
        pos: usize,
        msg: &JavaString<'_>,
        recoverable: bool,
    ) -> PResult<()> {
        let loc = input::get_line_info(self.input.units(), pos);
        self.raise_at_loc(loc, msg, recoverable)
    }

    /// Port of com.semmle.jcorn.Parser#raise(Position, String, boolean).
    fn raise_at_loc(
        &mut self,
        loc: Position,
        msg: &JavaString<'_>,
        recoverable: bool,
    ) -> PResult<()> {
        let message = msg.concat(&JavaString::from(format!(" ({}:{})", loc.line, loc.column)));
        let err = SyntaxError {
            message,
            position: loc,
        };
        if recoverable && self.options.collect_recoverable_errors {
            self.recoverable_errors.push(err);
            Ok(())
        } else {
            Err(Error::Syntax(Box::new(err)))
        }
    }

    /// Raises an unrecoverable error at an offset.
    pub(crate) fn raise<T>(
        &mut self,
        pos: usize,
        msg: impl Into<JavaString<'static>>,
    ) -> PResult<T> {
        self.raise_at_offset(pos, &msg.into(), false)?;
        unreachable!("unrecoverable errors are returned")
    }

    /// Raises an unrecoverable error at a position.
    pub(crate) fn raise_loc<T>(
        &mut self,
        loc: Position,
        msg: impl Into<JavaString<'static>>,
    ) -> PResult<T> {
        self.raise_at_loc(loc, &msg.into(), false)?;
        unreachable!("unrecoverable errors are returned")
    }

    /// Raises an unrecoverable error at the start of a node.
    pub(crate) fn raise_node<T>(
        &mut self,
        nd: NodeId,
        msg: impl Into<JavaString<'static>>,
    ) -> PResult<T> {
        let loc = self.ast.node_loc(nd).start;
        self.raise_loc(loc, msg)
    }

    pub(crate) fn raise_recoverable(
        &mut self,
        pos: usize,
        msg: impl Into<JavaString<'static>>,
    ) -> PResult<()> {
        self.raise_at_offset(pos, &msg.into(), true)
    }

    pub(crate) fn raise_recoverable_node(
        &mut self,
        nd: NodeId,
        msg: impl Into<JavaString<'static>>,
    ) -> PResult<()> {
        let loc = self.ast.node_loc(nd).start;
        self.raise_at_loc(loc, &msg.into(), true)
    }

    /// Port of com.semmle.jcorn.Parser#curPosition.
    pub(crate) fn cur_position(&self) -> Position {
        Position::new(
            self.cur_line,
            (self.pos - self.line_start) as i32,
            self.pos as i32,
        )
    }

    // ---------------------------------------------------------------------------------------------
    // Nesting guard

    /// Runs `f` (a nesting construct), failing like Java's `StackOverflowError` if parsing has
    /// used more than [`MAX_STACK`] bytes of stack.
    pub(crate) fn guarded<T>(&mut self, f: impl FnOnce(&mut Self) -> PResult<T>) -> PResult<T> {
        if self.stack_base.abs_diff(stack_address()) > MAX_STACK {
            return Err(Error::StackOverflow);
        }
        f(self)
    }

    // ---------------------------------------------------------------------------------------------
    // node.js

    /// A new location starting at `start` (Java `new SourceLocation(start)`).
    pub(crate) fn loc_at(&mut self, start: Position) -> LocId {
        self.ast.alloc_loc(SourceLocation::at(start))
    }

    /// Allocates an unfinished node starting at `start`.
    pub(crate) fn new_node(&mut self, start: Position, kind: NodeKind) -> NodeId {
        let loc = self.loc_at(start);
        self.ast.alloc(loc, kind)
    }

    /// Allocates a node starting at `start` and finishes it.
    pub(crate) fn finish(&mut self, start: Position, kind: NodeKind) -> NodeId {
        let id = self.new_node(start, kind);
        self.finish_node(id)
    }

    /// Allocates a node with the given location object and finishes it.
    pub(crate) fn finish_with_loc(&mut self, loc: LocId, kind: NodeKind) -> NodeId {
        let id = self.ast.alloc(loc, kind);
        self.finish_node(id)
    }

    /// Port of com.semmle.jcorn.Parser#finishNode.
    pub(crate) fn finish_node(&mut self, id: NodeId) -> NodeId {
        let Some(end) = self.last_tok_end_loc else {
            panic!("java.lang.NullPointerException");
        };
        self.finish_node_at(id, end)
    }

    /// Port of com.semmle.jcorn.Parser#finishNodeAt.
    pub(crate) fn finish_node_at(&mut self, id: NodeId, pos: Position) -> NodeId {
        let start = self.ast.node_loc(id).start.offset;
        let source = self.input.text(start as usize, pos.offset as usize);
        let loc = self.ast.node_loc_mut(id);
        loc.source = Some(source);
        loc.end = Some(pos);
        id
    }

    /// A synthetic string, stored once per parse.
    pub(crate) fn static_text(&mut self, s: &'static str) -> Text {
        if let Some(t) = self.static_texts.get(s) {
            return *t;
        }
        let t = self.ast.alloc_text(s);
        self.static_texts.insert(s, t);
        t
    }

    /// Stores a token value string in the AST.
    pub(crate) fn tok_val_str(&mut self, v: &TokVal) -> JsStr {
        match v {
            TokVal::Src(s, e) => JsStr::Text(self.input.text(*s, *e)),
            TokVal::Units(u) => self.ast.alloc_utf16(u),
            TokVal::None => JsStr::Text(self.static_text("null")),
            TokVal::Num(d) => {
                let s = codeql_js_java::fmt::double_to_string(*d);
                JsStr::Text(self.ast.alloc_text(&s))
            }
        }
    }

    /// The code units of a token value (Java `String.valueOf(value)`), borrowed where possible.
    pub(crate) fn tok_val_slice<'a>(&'a self, v: &'a TokVal) -> std::borrow::Cow<'a, [u16]> {
        match v {
            TokVal::Src(s, e) => std::borrow::Cow::Borrowed(self.input.slice(*s, *e)),
            TokVal::Units(u) => std::borrow::Cow::Borrowed(u),
            TokVal::None => std::borrow::Cow::Owned("null".encode_utf16().collect()),
            TokVal::Num(d) => std::borrow::Cow::Owned(
                codeql_js_java::fmt::double_to_string(*d)
                    .encode_utf16()
                    .collect(),
            ),
        }
    }

    /// The code units of a token value: Java `String.valueOf(value)`.
    pub(crate) fn tok_val_units(&self, v: &TokVal) -> Rc<[u16]> {
        match v {
            TokVal::Src(s, e) => self.input.slice(*s, *e).into(),
            TokVal::Units(u) => Rc::clone(u),
            TokVal::None => "null".encode_utf16().collect(),
            TokVal::Num(d) => codeql_js_java::fmt::double_to_string(*d)
                .encode_utf16()
                .collect(),
        }
    }

    /// Java `Objects.equals(value, s)` for a string `s`.
    pub(crate) fn value_is(&self, s: &str) -> bool {
        match &self.value {
            TokVal::Src(a, b) => self.input.slice_eq(*a, *b, s),
            TokVal::Units(u) => input::units_eq(u, s),
            TokVal::None | TokVal::Num(_) => false,
        }
    }

    /// The code units of the name of an `Identifier` node.
    pub(crate) fn ident_name(&self, id: NodeId) -> Option<Vec<u16>> {
        self.ast
            .get::<codeql_js_ast::Identifier>(id)
            .map(|i| self.ast.js_str(i.name).utf16_units())
    }

    /// Whether `id` is an `Identifier` named `s` (Java `instanceof Identifier && name.equals(s)`).
    pub(crate) fn is_ident_named(&self, id: Option<NodeId>, s: &str) -> bool {
        id.and_then(|id| self.ast.get::<codeql_js_ast::Identifier>(id))
            .is_some_and(|i| self.ast.js_str(i.name) == s)
    }
}

/// The address of a local variable of the caller, i.e. the current stack position.
#[inline]
fn stack_address() -> usize {
    let marker = 0u8;
    std::hint::black_box(&raw const marker).addr()
}
