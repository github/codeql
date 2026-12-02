//! Deep nesting: AST extraction handles the deepest ASTs the Java extractor extracts and fails like
//! its `StackOverflowError` beyond (deviation D5).

use std::path::Path;
use std::sync::Arc;

use codeql_js_ast::{
    AFunctionExpression, Ast, ExpressionStatement, Identifier, LocId, MemberExpression, NodeId,
    NodeKind, Position, Program, SourceLocation, Text,
};
use codeql_js_extractor::extract::FileError;
use codeql_js_extractor::extract::ast::{
    AST_STACK_SIZE, AstExtractor, AstHooks, AstOutput, MAX_DEPTH, NodeLabels, Platform,
    TopLevelKind, add_default_constructors,
};
use codeql_js_extractor::extract::metrics::ExtractionMetrics;
use codeql_js_extractor::extract::scope::{FileKind, ScopeManager};
use codeql_js_extractor::extract::textual::TextualExtractor;
use codeql_js_parser::jcorn::{self, SourceType};
use codeql_js_trap::{Label, LocationManager, PathTransformer, TrapWriter};

struct NoHtml;

impl AstHooks for NoHtml {
    fn extract_embedded_html(
        &mut self,
        _tx: &mut TextualExtractor<'_>,
        _source_type: SourceType,
        _depth: u32,
    ) -> Result<Vec<Label>, FileError> {
        Ok(Vec::new())
    }
}

/// The program `a.b.b...b;` with `depth` nested member expressions.
fn member_chain(depth: usize) -> (Ast, NodeId) {
    let source = format!("a{};", ".b".repeat(depth));
    let mut ast = Ast::new(source.into());
    let mut expr = ident(&mut ast, 0);
    for k in 1..=depth {
        let property = ident(&mut ast, 2 * k);
        let loc = span(&mut ast, 0, 2 * k + 1);
        expr = ast.alloc(
            loc,
            NodeKind::MemberExpression(MemberExpression {
                object: Some(expr),
                property: Some(property),
                computed: false,
                optional: false,
                on_optional_chain: false,
            }),
        );
    }
    let end = 2 * depth + 2;
    let program = wrap_in_program(&mut ast, expr, end);
    (ast, program)
}

/// The program `x=>x=>...x;` with `depth` nested arrow functions, the AST nodes that take the
/// most stack to extract. jcorn's own guard stops it from parsing chains this deep.
fn arrow_chain(depth: usize) -> (Ast, NodeId) {
    let source = format!("{}x;", "x=>".repeat(depth));
    let end = source.len();
    let mut ast = Ast::new(source.into());
    let mut expr = ident(&mut ast, 3 * depth);
    for k in (0..depth).rev() {
        let param = ident(&mut ast, 3 * k);
        let mut function = ast.make_function(vec![param]);
        function.body = Some(expr);
        let loc = span(&mut ast, 3 * k, end - 1);
        expr = ast.alloc(
            loc,
            NodeKind::ArrowFunctionExpression(Box::new(AFunctionExpression { function })),
        );
    }
    let program = wrap_in_program(&mut ast, expr, end);
    (ast, program)
}

fn span(ast: &mut Ast, start: usize, end: usize) -> LocId {
    let pos = |o: usize| Position::new(1, o as i32, o as i32);
    ast.alloc_loc(SourceLocation::new(
        Text::in_source(start, end),
        pos(start),
        pos(end),
    ))
}

/// The one-character identifier at `start`.
fn ident(ast: &mut Ast, start: usize) -> NodeId {
    let loc = span(ast, start, start + 1);
    let name = Text::in_source(start, start + 1).into();
    ast.alloc(loc, NodeKind::Identifier(Identifier { name }))
}

/// Wraps `expr` in an expression statement and a program spanning `0..end`.
fn wrap_in_program(ast: &mut Ast, expr: NodeId, end: usize) -> NodeId {
    let loc = span(ast, 0, end);
    let stmt = ast.alloc(
        loc,
        NodeKind::ExpressionStatement(ExpressionStatement {
            expression: Some(expr),
        }),
    );
    let loc = span(ast, 0, end);
    ast.alloc(
        loc,
        NodeKind::Program(Box::new(Program {
            body: vec![stmt],
            source_type: None,
        })),
    )
}

fn extract(depth: usize) -> Result<(), FileError> {
    extract_at(depth, 0)
}

/// Extracts a member chain embedded at AST depth `base` (as in an HTML snippet).
fn extract_at(depth: usize, base: u32) -> Result<(), FileError> {
    let (ast, root) = member_chain(depth);
    extract_ast(ast, root, base)
}

fn extract_ast(mut ast: Ast, root: NodeId, base: u32) -> Result<(), FileError> {
    let file = Path::new("/deep.js");
    let mut tw = TrapWriter::in_memory(Arc::new(PathTransformer::new(None, false)));
    let file_label = tw.populate_file(file);
    let mut lm = LocationManager::new(file.to_owned(), file_label);
    let mut scopes = ScopeManager::new(&mut tw, jcorn::EcmaVersion::Ecma2024, FileKind::Plain);
    let extractor = AstExtractor::new(&mut tw, &lm, NodeLabels { parse: 0 });
    add_default_constructors(&mut ast);
    let source = Arc::clone(ast.source_arc());
    let mut metrics = ExtractionMetrics::new();
    let mut tx = TextualExtractor::new(&mut tw, &mut lm, &source, false, &mut metrics, file);
    let mut out = AstOutput {
        tx: &mut tx,
        scopes: &mut scopes,
        hooks: &mut NoHtml,
        config_source_type: SourceType::Auto,
        depth: base,
    };
    extractor
        .extract(
            &mut out,
            &ast,
            root,
            Platform::Web,
            SourceType::Script,
            TopLevelKind::Script,
        )
        .map(|_| ())
}

fn on_jcorn_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(jcorn::STACK_SIZE)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap()
}

/// Runs `f` on a thread with the stack AST extraction is documented to need.
fn on_extraction_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(AST_STACK_SIZE)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap()
}

/// With a warm JIT, Java's AST extractor handled up to 129,843 nested member expressions (and then
/// overflowed its stack) and 173,437 unary operators (as deep as jcorn parsed them).
#[test]
#[cfg_attr(debug_assertions, ignore = "the stack size is for release builds")]
fn extracts_at_java_depth() {
    assert_eq!(on_extraction_stack(|| extract(129_843)), Ok(()));
    let (ast, root) = parse(format!("{}x;", "!".repeat(173_437)));
    assert_eq!(
        on_extraction_stack(move || extract_ast(ast, root, 0)),
        Ok(())
    );
}

/// Parses `source` with jcorn, as a script.
fn parse(source: String) -> (Ast, NodeId) {
    on_jcorn_stack(move || {
        // AutoBuild's configuration (`new ExtractorConfig(true)`).
        let config = jcorn::Config::new(true);
        let res = jcorn::parse(&config, SourceType::Script, ".js", source.into()).unwrap();
        (res.ast, res.root.unwrap())
    })
}

/// Binary expressions, which jcorn parses without recursion, take about four times as much stack
/// per level as member expressions; [`AST_STACK_SIZE`] covers them up to the guard.
#[test]
#[cfg_attr(debug_assertions, ignore = "the stack size is for release builds")]
fn extracts_binary_chains_up_to_the_guard() {
    let depth = MAX_DEPTH as usize;
    // Below the program, the statement and the literal `1` add two levels to the chain.
    let (ast, root) = parse(format!("1{};", "+1".repeat(depth - 2)));
    assert_eq!(
        on_extraction_stack(move || extract_ast(ast, root, 0)),
        Ok(())
    );
}

#[test]
#[cfg_attr(debug_assertions, ignore = "the stack size is for release builds")]
fn extracts_arrow_chains_up_to_the_guard() {
    let depth = MAX_DEPTH as usize;
    // Below the program, the statement and the innermost `x` add two levels to the chain.
    let (ast, root) = arrow_chain(depth - 2);
    assert_eq!(
        on_extraction_stack(move || extract_ast(ast, root, 0)),
        Ok(())
    );
}

#[test]
#[cfg_attr(debug_assertions, ignore = "the stack size is for release builds")]
fn fails_like_java_beyond_the_guard() {
    let depth = MAX_DEPTH as usize;
    // Below the program, the statement and the identifier `a` add two levels to the chain.
    assert_eq!(on_extraction_stack(move || extract(depth - 2)), Ok(()));
    let err = on_extraction_stack(move || extract(depth - 1)).unwrap_err();
    assert_eq!(err.to_string(), "java.lang.StackOverflowError");
}

/// Scripts in an inline HTML template are extracted on the stack of the enclosing extraction, so
/// their depth counts towards the same guard.
#[test]
fn embedded_extraction_shares_the_guard() {
    assert_eq!(extract_at(10, MAX_DEPTH - 12), Ok(()));
    assert_eq!(
        extract_at(10, MAX_DEPTH - 11),
        Err(FileError::Exception(
            "java.lang.StackOverflowError".to_owned()
        ))
    );
}

/// Measures stack use: `PROBE_DEPTH=n PROBE_STACK=bytes cargo test --release --test ast_depth --
/// --ignored probe` aborts with a stack overflow if the stack is too small. With `PROBE_FILE`, it
/// extracts the jcorn AST of that JavaScript file (parsed as a script) instead of a member chain,
/// with `PROBE_ARROWS` an arrow chain.
#[test]
#[ignore = "manual stack measurement"]
fn probe() {
    let stack: usize = std::env::var("PROBE_STACK").unwrap().parse().unwrap();
    let depth = || std::env::var("PROBE_DEPTH").unwrap().parse().unwrap();
    let (ast, root) = match std::env::var("PROBE_FILE") {
        Ok(file) => parse(std::fs::read_to_string(file).unwrap()),
        Err(_) if std::env::var("PROBE_ARROWS").is_ok() => arrow_chain(depth()),
        Err(_) => member_chain(depth()),
    };
    let res = std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || extract_ast(ast, root, 0))
        .unwrap()
        .join()
        .unwrap();
    eprintln!("probe {stack}: {res:?}");
}
