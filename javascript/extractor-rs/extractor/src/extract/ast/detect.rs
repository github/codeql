//! Detection of Node.js code and ES2015 modules from the top-level statements of a program.

use codeql_js_ast::{Ast, Identifier, NodeClass, NodeId, NodeKind};

use codeql_js_parser::jcorn::SourceType;

use super::Platform;

/// A subclass of Java's `AbstractDetector`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Detector {
    NodeJs,
    Es2015,
}

/// Does the program look like Node.js code?
///
/// That is, does a top-level expression statement or variable initialiser call `require` with one
/// argument or assign to `exports.x`, `module.exports` or `module.exports.x`, also as the callee,
/// object or assigned value of a call, member access or assignment? Statements in top-level blocks,
/// `if`s, `try` blocks (not their handlers or finalizers) count as top-level, and so do the block
/// bodies of functions immediately invoked without arguments in an expression statement.
///
/// Port of `com.semmle.js.extractor.NodeJSDetector#looksLikeNodeJS`.
pub fn looks_like_nodejs(ast: &Ast, root: NodeId) -> bool {
    program_detection(ast, root, Detector::NodeJs)
}

/// Does the program use ES2015 modules: does it contain a top-level `import` or `export`
/// declaration or a dynamic `import(...)` (in the same places as for [`looks_like_nodejs`])?
///
/// Port of `com.semmle.js.extractor.ES2015Detector#looksLikeES2015`.
pub fn looks_like_es2015(ast: &Ast, root: NodeId) -> bool {
    program_detection(ast, root, Detector::Es2015)
}

/// Port of `AbstractDetector#programDetection`, with explicit stacks instead of recursion.
fn program_detection(ast: &Ast, root: NodeId, detector: Detector) -> bool {
    let NodeKind::Program(program) = ast.kind(root) else {
        return false;
    };
    // Statements still to check; the result is whether any of them matches.
    let mut stmts: Vec<NodeId> = program.body.iter().rev().copied().collect();
    while let Some(stmt) = stmts.pop() {
        // ES2015Detector#visitStatement
        if detector == Detector::Es2015
            && (ast.node_type(stmt) == codeql_js_ast::NodeType::ImportDeclaration
                || ast.node_type(stmt).is(NodeClass::ExportDeclaration))
        {
            return true;
        }
        match ast.kind(stmt) {
            NodeKind::ExpressionStatement(s) => {
                let Some(mut e) = s.expression.map(|e| ast.strip_parens(e)) else {
                    continue;
                };
                // An immediately invoked function, possibly as `!function(){...}()`: check its body.
                if let NodeKind::UnaryExpression(u) = ast.kind(e)
                    && let Some(arg) = u.argument
                {
                    e = arg;
                }
                if let NodeKind::CallExpression(call) = ast.kind(e)
                    && call.arguments.is_empty()
                    && let Some(callee) = call.callee
                    && let Some(f) = ast.function(ast.strip_parens(callee))
                    && let Some(NodeKind::BlockStatement(b)) = f.body.map(|b| ast.kind(b))
                {
                    stmts.extend(b.body.iter().rev());
                    continue;
                }
                if visit_expression(ast, Some(e), detector) {
                    return true;
                }
            }
            NodeKind::VariableDeclaration(d) => {
                for &decl in &d.declarations {
                    let init = ast
                        .get::<codeql_js_ast::VariableDeclarator>(decl)
                        .and_then(|d| d.init)
                        .map(|i| ast.strip_parens(i));
                    if visit_expression(ast, init, detector) {
                        return true;
                    }
                }
            }
            NodeKind::TryStatement(t) => stmts.extend(t.block),
            NodeKind::BlockStatement(b) => stmts.extend(b.body.iter().rev()),
            NodeKind::IfStatement(s) => stmts.extend(s.alternate.into_iter().chain(s.consequent)),
            _ => {}
        }
    }
    false
}

fn is_identifier(ast: &Ast, e: Option<NodeId>, name: &str) -> bool {
    e.and_then(|e| ast.get::<Identifier>(e))
        .is_some_and(|i| ast.js_str(i.name) == name)
}

/// Is `e` a member expression `module.exports`?
fn is_module_exports(ast: &Ast, e: Option<NodeId>) -> bool {
    let Some(NodeKind::MemberExpression(m)) = e.map(|e| ast.kind(e)) else {
        return false;
    };
    !m.computed
        && is_identifier(ast, m.object, "module")
        && is_identifier(ast, m.property, "exports")
}

// Port of NodeJSDetector#visitExpression, ES2015Detector#visitExpression and
// AbstractDetector#visitExpression, which recurse into callees, member expression bases and
// assigned values.
fn visit_expression(ast: &Ast, mut e: Option<NodeId>, detector: Detector) -> bool {
    while let Some(id) = e {
        if detector == Detector::Es2015 && matches!(ast.kind(id), NodeKind::DynamicImport(_)) {
            return true;
        }
        e = match ast.kind(id) {
            NodeKind::CallExpression(call) => {
                // require('...')
                if detector == Detector::NodeJs
                    && is_identifier(ast, call.callee, "require")
                    && call.arguments.len() == 1
                {
                    return true;
                }
                call.callee
            }
            NodeKind::AssignmentExpression(a) => {
                // Compound assignments do not count.
                if ast.text(a.operator) != "=" {
                    return false;
                }
                if detector == Detector::NodeJs
                    && let NodeKind::MemberExpression(target) = ast.kind(a.left)
                    // `exports.foo = ...`, `module.exports = ...`, `module.exports.foo = ...`
                    && (is_identifier(ast, target.object, "exports")
                        || is_module_exports(ast, Some(a.left))
                        || is_module_exports(ast, target.object))
                {
                    return true;
                }
                Some(a.right)
            }
            NodeKind::MemberExpression(m) => m.object,
            _ => return false,
        };
    }
    false
}

/// The platform and source type `JSExtractor` extracts a parsed file with.
///
/// An `AUTO` platform becomes Node.js if the code looks like Node.js code (and the web otherwise),
/// and scripts on Node.js are `CommonJS` modules.
///
/// Port of `JSExtractor#getPlatform` and the start of `JSExtractor#extract(..., JSParser.Result)`.
pub fn resolve_platform(
    ast: &Ast,
    root: NodeId,
    platform: Platform,
    source_type: SourceType,
) -> (Platform, SourceType) {
    let platform = match platform {
        Platform::Auto if looks_like_nodejs(ast, root) => Platform::Node,
        Platform::Auto => Platform::Web,
        p => p,
    };
    let source_type = if source_type == SourceType::Script && platform == Platform::Node {
        SourceType::CommonjsModule
    } else {
        source_type
    };
    (platform, source_type)
}
