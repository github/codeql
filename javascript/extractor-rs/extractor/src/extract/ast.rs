//! Syntax and binding facts. Port of `com.semmle.js.extractor.ASTExtractor` (with
//! `SyntacticContextManager`, `ExprKinds`, `StmtKinds`, `TypeExprKinds` and `TopLevelKind`).
//!
//! [`AstExtractor::extract`] emits the `toplevels`, `exprs`, `stmts`, `typeexprs`, `properties`
//! and related tuples of one parsed text, resolving names through a [`ScopeManager`].
//!
//! Node labels are the trap writer's local labels for [`NodeLabels::key`]; the CFG extractor runs
//! afterwards on the same [`Ast`] and gets the same labels through the same keys. The `null` object
//! (Java `trapwriter.localID(null)`, the target of a `break` without one) has [`NULL_OBJECT_KEY`].
//!
//! The extractor calls the other extractors directly where they are in this crate (regular
//! expressions: [`super::regexp`]) and through [`AstHooks`] for the parts that need the textual
//! extractor's source map or the HTML extractor.

mod context;
mod default_ctor;
mod detect;
mod kinds;
mod template;
mod visit;

use std::fmt;

use codeql_js_ast::{Ast, NodeId, ParseError};
use codeql_js_trap::{Label, LocalKey, LocationManager, TrapWriter, Value};

use super::metrics::ExtractionPhase;
use super::scope::ScopeManager;
use super::textual::TextualExtractor;

pub use default_ctor::add_default_constructors;
pub use detect::{looks_like_es2015, looks_like_nodejs, resolve_platform};
pub use template::make_template_location;

/// How deeply [`AstExtractor::extract`] descends into the AST (in nodes below the root) before it
/// fails like Java's `StackOverflowError` (deviation D5).
///
/// Java's limit depends on its stack size (`-Xss16m`) and JIT state. With a cold JIT, it overflows
/// at about 104,000 levels of member expressions (`a.b.b...`, which jcorn parses without
/// recursion). Warmed up by a long extraction run, it extracted up to 129,843 levels of member
/// expressions, and 173,437 unary operators (`!!...x`), the deepest nesting jcorn parsed; the
/// depths vary from run to run with the JIT's compilation decisions, so the guard leaves a generous
/// margin, as far as [`AST_STACK_SIZE`] allows for the most expensive nodes.
pub const MAX_DEPTH: u32 = 300_000;

/// A stack on which [`AstExtractor::extract`] handles ASTs [`MAX_DEPTH`] deep, with room to spare.
///
/// Extraction recurses once per AST level. In release builds, a level takes 100-700 bytes of
/// stack depending on the node (about 150 for member expressions, 600 for binary expressions and
/// 670 for arrow functions, so 300,000 levels need at most about 195 MiB); unoptimised builds
/// need several times more.
pub const AST_STACK_SIZE: usize = 256 << 20;

// The driver's workers run AST extraction.
const _: () = assert!(crate::driver::runner::WORKER_STACK_SIZE >= AST_STACK_SIZE);

/// The binding semantics of an identifier: a label, or a declaration of or reference to a
/// variable, type or namespace.
///
/// Port of `com.semmle.js.extractor.ASTExtractor.IdContext`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdContext {
    /// Binds to a variable.
    VarBind,
    /// Declares a variable.
    VarDecl,
    /// Declares a variable and a type.
    VarAndTypeDecl,
    /// Not associated with variables or types, such as a property name or statement label.
    Label,
    /// Binds to a type (and not a variable).
    TypeBind,
    /// Declares a type (and not a variable).
    TypeDecl,
    /// Part of a type, but does not bind to a type name; unlike [`IdContext::Label`], this does not
    /// make an expression.
    TypeLabel,
    /// Refers to a variable from inside a type (the operand of a `typeof` type, or the left operand
    /// of an `is` type).
    VarInTypeBind,
    /// Refers to a namespace from inside a type.
    NamespaceBind,
    /// Declares a namespace.
    NamespaceDecl,
    /// Declares a variable and a namespace.
    VarAndNamespaceDecl,
    /// An identifier in a type-only import.
    TypeOnlyImport,
    /// An identifier in a type-only export.
    TypeOnlyExport,
    /// Declares a variable, a type and a namespace.
    VarAndTypeAndNamespaceDecl,
    /// An identifier in a named export such as `export { A }`.
    Export,
    /// The qualifier in a default export such as `A` in `export default A.B`.
    ExportBase,
}

impl IdContext {
    /// Whether this occurs in a type annotation. Port of `IdContext#isInsideType`.
    pub fn is_inside_type(self) -> bool {
        matches!(
            self,
            IdContext::TypeBind
                | IdContext::TypeDecl
                | IdContext::TypeLabel
                | IdContext::VarInTypeBind
                | IdContext::NamespaceBind
        )
    }
}

/// The platform code runs on. Port of `ExtractorConfig.Platform`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Web,
    Node,
    Auto,
}

impl Platform {
    /// Port of `Platform#getPredefinedGlobals`.
    pub fn predefined_globals(self) -> &'static [&'static str] {
        match self {
            Platform::Node => &["global", "process", "console", "Buffer"],
            _ => &[],
        }
    }
}

/// The type of a source file, which with the [`Platform`] determines how its top-level scope
/// behaves. Port of `ExtractorConfig.SourceType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceType {
    Script,
    Module,
    ClosureModule,
    CommonJsModule,
    AngularStyleTemplate,
    Auto,
}

const COMMONJS_LOCALS: &[&str] = &[
    "require",
    "module",
    "exports",
    "__filename",
    "__dirname",
    "arguments",
];

impl SourceType {
    /// The source type with the given name in any case, as in `LGTM_INDEX_SOURCE_TYPE` (Java
    /// `SourceType.valueOf(StringUtil.uc(name))`).
    pub fn from_name(name: &str) -> Option<SourceType> {
        Some(match name.to_uppercase().as_str() {
            "SCRIPT" => SourceType::Script,
            "MODULE" => SourceType::Module,
            "CLOSURE_MODULE" => SourceType::ClosureModule,
            "COMMONJS_MODULE" => SourceType::CommonJsModule,
            "ANGULAR_STYLE_TEMPLATE" => SourceType::AngularStyleTemplate,
            "AUTO" => SourceType::Auto,
            _ => return None,
        })
    }

    /// Whether the source has its own local scope. Port of `SourceType#hasLocalScope`.
    pub fn has_local_scope(self) -> bool {
        self != SourceType::Script
    }

    /// Whether undeclared variables are declared in the local scope.
    /// Port of `SourceType#hasNoGlobalScope`.
    pub fn has_no_global_scope(self) -> bool {
        self == SourceType::AngularStyleTemplate
    }

    /// Port of `SourceType#isStrictMode`.
    pub fn is_strict_mode(self) -> bool {
        self == SourceType::Module
    }

    /// The local variables in scope at the top level. `extension` is the source file's extension
    /// (Java `FileUtil.extension`), e.g. `.mjs`.
    ///
    /// Port of `SourceType#getPredefinedLocals`.
    pub fn predefined_locals(self, platform: Platform, extension: &str) -> &'static [&'static str] {
        match self {
            SourceType::ClosureModule => &["exports"],
            SourceType::CommonJsModule => COMMONJS_LOCALS,
            // An ES2015 module compiled to a Node.js module has the Node.js module locals.
            SourceType::Module if platform == Platform::Node && extension != ".mjs" => {
                COMMONJS_LOCALS
            }
            _ => &[],
        }
    }
}

/// The kind of a top-level, the `@toplevel` type in the dbscheme.
/// Port of `com.semmle.js.extractor.TopLevelKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopLevelKind {
    Script = 0,
    InlineScript = 1,
    EventHandler = 2,
    JavascriptUrl = 3,
    AngularStyleTemplate = 4,
}

/// The [`LocalKey`] space of AST nodes.
pub const NODE_KEY_SPACE: u32 = 1;

/// The local key of Java's `null` object.
pub const NULL_OBJECT_KEY: LocalKey = LocalKey {
    space: 0,
    id: 0,
    kind: None,
};

/// Local label keys of the nodes of one parse (Java `trapwriter.localID(node)`).
///
/// Separate parses extracted into the same trap writer (e.g. the scripts of an HTML file) must use
/// different `parse` numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeLabels {
    pub parse: u32,
}

impl NodeLabels {
    pub fn key(self, id: NodeId) -> LocalKey {
        LocalKey::new(
            NODE_KEY_SPACE,
            (u64::from(self.parse) << 32) | id.index() as u64,
        )
    }

    pub fn label(self, tw: &mut TrapWriter, id: NodeId) -> Label {
        tw.local_id(self.key(id))
    }
}

/// An error that ends the extraction of the file, as the Java exception it stands for does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtractError {
    /// Java's `StackOverflowError`: the AST (or a regular expression in it) is nested too deeply.
    StackOverflow,
    /// Another unchecked Java exception, by its `toString`.
    Exception(String),
    /// A `UserError`, with its message: a syntax error when parse errors are not tolerated.
    User(String),
    /// Java's `OutOfMemoryError` from a heap-bound guard (deviation D6), e.g. in the scripts of an
    /// inline HTML template.
    OutOfMemory,
}

/// Java's `OutOfMemoryError#toString` for an exhausted heap.
pub const OUT_OF_MEMORY: &str = "java.lang.OutOfMemoryError: Java heap space";

impl fmt::Display for ExtractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExtractError::StackOverflow => f.write_str("java.lang.StackOverflowError"),
            ExtractError::OutOfMemory => f.write_str(OUT_OF_MEMORY),
            ExtractError::Exception(s) | ExtractError::User(s) => f.write_str(s),
        }
    }
}

impl std::error::Error for ExtractError {}

/// The part of AST extraction that belongs to the HTML extractor.
pub trait AstHooks {
    /// Extracts the HTML snippet `tx` (the string value of a property `template`, an Angular
    /// component's inline template), returning the labels of its root nodes.
    ///
    /// `source_type` is the [`AstOutput::config_source_type`] of the enclosing extraction.
    /// `depth` is the AST depth of the snippet's expression; scripts in the snippet are extracted
    /// with it as their [`AstOutput::depth`], since Java extracts them on the same stack.
    ///
    /// Java: `HTMLExtractor.forEmbeddedHtml(config).extractEx(innerTextualExtractor).fst()` in
    /// `ASTExtractor.V#extractStringValueAsHtml`; an error is an exception thrown while extracting
    /// the snippet's scripts, which ends the extraction.
    fn extract_embedded_html(
        &mut self,
        tx: &mut TextualExtractor<'_>,
        source_type: SourceType,
        depth: u32,
    ) -> Result<Vec<Label>, ExtractError>;
}

/// Where AST extraction writes to: the textual extractor of the parsed text (Java reaches it through
/// the `LexicalExtractor`), the file's scope manager, and the HTML extractor.
pub struct AstOutput<'o, 'a> {
    pub tx: &'o mut TextualExtractor<'a>,
    pub scopes: &'o mut ScopeManager,
    pub hooks: &'o mut dyn AstHooks,
    /// The source type of the extractor configuration (Java: `ASTExtractor`'s
    /// `config.getSourceType()`, which may be `Auto`), for HTML in strings.
    pub config_source_type: SourceType,
    /// The AST depth at which the extracted text is embedded (0 for a file); it counts towards
    /// [`MAX_DEPTH`].
    pub depth: u32,
}

/// Port of `com.semmle.js.extractor.ASTExtractor`.
#[derive(Clone, Copy, Debug)]
pub struct AstExtractor {
    toplevel: Label,
    keys: NodeLabels,
}

/// The label of the top-level starting at the given position (1-based), which may be used before
/// the top-level is extracted.
///
/// Port of `ASTExtractor#makeTopLevelLabel`.
pub fn make_toplevel_label(
    tw: &mut TrapWriter,
    file: Label,
    start_line: i32,
    start_column: i32,
) -> Label {
    tw.global_id_fmt(format_args!(
        "script;{{{file}}},{start_line},{start_column}"
    ))
}

impl AstExtractor {
    /// Creates the extractor and the top-level's label, like the Java constructor.
    pub fn new(tw: &mut TrapWriter, lm: &LocationManager, keys: NodeLabels) -> Self {
        let toplevel = make_toplevel_label(tw, lm.file_label(), lm.start_line(), lm.start_column());
        AstExtractor { toplevel, keys }
    }

    pub fn toplevel_label(&self) -> Label {
        self.toplevel
    }

    pub fn node_labels(&self) -> NodeLabels {
        self.keys
    }

    /// Extracts the AST rooted at `root`, returning further parse errors found while extracting.
    ///
    /// The caller must have run [`add_default_constructors`] on `ast` (before creating the
    /// `LexicalExtractor`, which borrows the `Ast`); the CFG extractor runs on the same `ast`
    /// afterwards.
    ///
    /// Port of `ASTExtractor#extract`.
    pub fn extract(
        &self,
        out: &mut AstOutput<'_, '_>,
        ast: &Ast,
        root: NodeId,
        platform: Platform,
        source_type: SourceType,
        toplevel_kind: TopLevelKind,
    ) -> Result<Vec<ParseError>, ExtractError> {
        out.tx
            .metrics
            .start_phase(ExtractionPhase::AstExtractorExtract);
        out.tx.tw.add_tuple(
            "toplevels",
            &[self.toplevel.into(), Value::Int(toplevel_kind as i64)],
        );
        let (start, end) = node_span(ast, root);
        out.tx
            .lm
            .emit_node_location(out.tx.tw, self.toplevel, start, end);
        let mut v = visit::V::new(out, self.toplevel, self.keys, platform, source_type);
        v.extract_root(ast, root);
        let res = v.finish();
        out.tx
            .metrics
            .stop_phase(ExtractionPhase::AstExtractorExtract);
        res
    }
}

/// The start and exclusive end of a node in parser coordinates.
fn node_span(ast: &Ast, id: NodeId) -> ((i32, i32), (i32, i32)) {
    let loc = ast.node_loc(id);
    let Some(end) = loc.end else {
        // Java dereferences the missing end.
        panic!(
            "java.lang.NullPointerException: unfinished location of {}",
            ast.node_type(id).class_name()
        );
    };
    ((loc.start.line, loc.start.column), (end.line, end.column))
}
