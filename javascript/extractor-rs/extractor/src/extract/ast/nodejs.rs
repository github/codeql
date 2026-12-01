//! Detection of Node.js code.

use codeql_js_ast::{Ast, Identifier, NodeId, NodeKind};

use super::{Platform, SourceType};

/// Does the program look like Node.js code?
///
/// That is, does it contain a top-level `require('...')` or an assignment to `exports.x`,
/// `module.exports` or `module.exports.x` (also inside top-level blocks, `if`s, `try` blocks and
/// immediately invoked functions)?
///
/// Port of `com.semmle.js.extractor.NodeJSDetector#looksLikeNodeJS` (and its base class
/// `AbstractDetector`), with explicit stacks instead of recursion.
pub fn looks_like_nodejs(ast: &Ast, root: NodeId) -> bool {
    let NodeKind::Program(program) = ast.kind(root) else {
        return false;
    };
    // Statements still to check; the result is whether any of them matches.
    let mut stmts: Vec<NodeId> = program.body.iter().rev().copied().collect();
    while let Some(stmt) = stmts.pop() {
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
                if visit_expression(ast, Some(e)) {
                    return true;
                }
            }
            NodeKind::VariableDeclaration(d) => {
                for &decl in &d.declarations {
                    let init = ast
                        .get::<codeql_js_ast::VariableDeclarator>(decl)
                        .and_then(|d| d.init)
                        .map(|i| ast.strip_parens(i));
                    if visit_expression(ast, init) {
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

// Port of NodeJSDetector#visitExpression and AbstractDetector#visitExpression, which recurse into
// callees, member expression bases and assigned values.
fn visit_expression(ast: &Ast, mut e: Option<NodeId>) -> bool {
    while let Some(id) = e {
        e = match ast.kind(id) {
            NodeKind::CallExpression(call) => {
                // require('...')
                if is_identifier(ast, call.callee, "require") && call.arguments.len() == 1 {
                    return true;
                }
                call.callee
            }
            NodeKind::AssignmentExpression(a) => {
                // Compound assignments do not count.
                if ast.text(a.operator) != "=" {
                    return false;
                }
                if let NodeKind::MemberExpression(target) = ast.kind(a.left) {
                    // `exports.foo = ...`, `module.exports = ...`, `module.exports.foo = ...`
                    if is_identifier(ast, target.object, "exports")
                        || is_module_exports(ast, Some(a.left))
                        || is_module_exports(ast, target.object)
                    {
                        return true;
                    }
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
        SourceType::CommonJsModule
    } else {
        source_type
    };
    (platform, source_type)
}
