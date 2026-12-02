//! Syntactic helpers of the CFG extractor: the first CFG node of a subtree, hoisted function
//! declarations, and Java's virtual `MemberDefinition` predicates.

use codeql_js_ast::{Ast, MemberDefinition, NodeClass, NodeId, NodeKind, NodeType};

use super::{npe, out_of_bounds};

/// The first sub-expression or sub-statement of `id` in control-flow order (Java `null` for class
/// declarations without a name and class bodies without methods).
///
/// Keep this in sync with the QL predicate `AstNode.getFirstControlFlowNode()` and its overrides.
///
/// Port of com.semmle.js.extractor.CFGExtractor.First. Java visits the node recursively; every
/// method either returns or visits one child as its last step, so this loops instead, except for
/// class expressions and bodies, which need the result of a nested call.
#[allow(clippy::too_many_lines)]
pub(super) fn first(ast: &Ast, mut id: NodeId) -> Option<NodeId> {
    loop {
        let next = match ast.kind(id) {
            NodeKind::ReturnStatement(s) => match s.argument {
                Some(argument) => argument,
                None => return Some(id),
            },
            NodeKind::ThrowStatement(s) => req(s.argument),
            NodeKind::SpreadElement(s) => req(s.argument),
            NodeKind::UnaryExpression(e) => req(e.argument),
            NodeKind::UpdateExpression(e) => req(e.argument),
            NodeKind::YieldExpression(e) => match e.argument {
                Some(argument) => argument,
                None => return Some(id),
            },
            NodeKind::Property(p) => req(p.key.or(p.value)),
            NodeKind::FieldDefinition(_)
            | NodeKind::MethodDefinition(_)
            | NodeKind::StaticInitializer(_) => {
                if !is_concrete(ast, id) || is_parameter_field(ast, id) {
                    return Some(id);
                }
                req(member(ast, id).key)
            }
            NodeKind::BinaryExpression(e) => {
                if ast.text(e.operator) == "??" {
                    return Some(id);
                }
                e.left
            }
            NodeKind::AssignmentExpression(e) => {
                if is_destructuring_pattern(ast, Some(e.left)) {
                    e.right
                } else {
                    e.left
                }
            }
            NodeKind::VariableDeclarator(d) => match d.init {
                Some(init) if is_destructuring_pattern(ast, d.id) => init,
                _ => req(d.id),
            },
            NodeKind::MemberExpression(e) => req(e.object),
            NodeKind::CallExpression(e) | NodeKind::NewExpression(e) => req(e.callee),
            NodeKind::JSXElement(e) => {
                let opening = req(e.opening_element);
                match jsx_opening_element(ast, opening).name {
                    Some(name) => name,
                    None => match e.children.first() {
                        Some(&child) => child,
                        None => return Some(id),
                    },
                }
            }
            NodeKind::JSXMemberExpression(e) => req(e.object),
            NodeKind::JSXNamespacedName(e) => req(e.namespace),
            NodeKind::JSXAttribute(a) => req(a.name),
            NodeKind::JSXSpreadAttribute(a) => req(a.argument),
            NodeKind::JSXExpressionContainer(e) => req(e.expression),
            NodeKind::AwaitExpression(e) => req(e.argument),
            NodeKind::Decorator(d) => req(d.expression),
            NodeKind::BindExpression(e) => req(e.object.or(e.callee)),
            NodeKind::ExternalModuleReference(r) => req(r.expression),
            NodeKind::DynamicImport(i) => req(i.source),
            NodeKind::ClassDeclaration(c) => {
                return if c.has_declare_keyword {
                    Some(id)
                } else {
                    c.class.id
                };
            }
            NodeKind::ClassExpression(c) => {
                let def = &c.class;
                if def.id.is_some() {
                    return def.id;
                }
                match def.super_class {
                    Some(super_class) => super_class,
                    None => return first(ast, req(def.body)).or(Some(id)),
                }
            }
            NodeKind::ClassBody(b) => {
                return b
                    .body
                    .iter()
                    .filter(|&&m| ast.node_type(m) == NodeType::MethodDefinition)
                    .find_map(|&m| first(ast, m));
            }
            NodeKind::ExpressionWithTypeArguments(e) => req(e.expression),
            NodeKind::TypeAssertion(e) => req(e.expression),
            NodeKind::SatisfiesExpr(e) => req(e.expression),
            NodeKind::NonNullAssertion(e) => req(e.expression),
            NodeKind::EnumDeclaration(e) => return e.id,
            NodeKind::EnumMember(e) => return e.id,
            NodeKind::DecoratorList(d) => match d.decorators.first() {
                Some(&decorator) => decorator,
                None => return Some(id),
            },
            NodeKind::NamespaceDeclaration(n) => {
                return if n.has_declare_keyword {
                    Some(id)
                } else {
                    n.name
                };
            }
            NodeKind::ImportWholeDeclaration(i) => return i.lhs,
            NodeKind::ForInStatement(s) => req(s.base.right),
            NodeKind::ForOfStatement(s) => req(s.base.right),
            NodeKind::XMLAttributeSelector(e) => req(e.attribute),
            NodeKind::XMLFilterExpression(e) => req(e.left),
            NodeKind::XMLDotDotExpression(e) => req(e.left),
            // DefaultVisitor#visit(AssignmentPattern) visits the left operand as an Expression,
            // which First does not override.
            NodeKind::AssignmentPattern(e) => return Some(e.left),
            NodeKind::RestElement(_) => rest_element(),
            _ => return Some(id),
        };
        id = next;
    }
}

/// Java `First.of(nd)` for an optional node: `null.accept(..)` throws, for example for the
/// missing consequent jcorn produces for `if (true) export type {};`.
pub(super) fn first_of(ast: &Ast, id: Option<NodeId>) -> Option<NodeId> {
    let Some(id) = id else {
        panic!(
            "java.lang.NullPointerException: Cannot invoke \"com.semmle.js.ast.Node.accept(\
             com.semmle.js.ast.Visitor, Object)\" because \"nd\" is null"
        )
    };
    first(ast, id)
}

/// The declaring identifiers (`None` for anonymous ones) of the function declarations among
/// `body` that are hoisted: not nested in a block or control statement, and not ambient.
///
/// Port of com.semmle.js.extractor.CFGExtractor.HoistedFunDecls; its only recursion, through
/// labels and export declarations, is a loop here.
pub(super) fn hoisted_fun_decls(
    ast: &Ast,
    body: impl IntoIterator<Item = Option<NodeId>>,
) -> Vec<Option<NodeId>> {
    let mut decls = Vec::new();
    for stmt in body {
        let mut stmt = req(stmt);
        loop {
            match ast.kind(stmt) {
                NodeKind::FunctionDeclaration(f) => {
                    if !f.has_declare_keyword {
                        decls.push(f.function.id);
                    }
                }
                NodeKind::LabeledStatement(l) => {
                    stmt = req(l.body);
                    continue;
                }
                NodeKind::ExportDefaultDeclaration(e) => {
                    stmt = req(e.declaration);
                    continue;
                }
                NodeKind::ExportNamedDeclaration(e) => {
                    if let Some(declaration) = e.declaration {
                        stmt = declaration;
                        continue;
                    }
                }
                _ => {}
            }
            break;
        }
    }
    decls
}

/// The `MemberDefinition` data of a field, method or static initializer.
pub(super) fn member(ast: &Ast, id: NodeId) -> &MemberDefinition {
    ast.get::<MemberDefinition>(id).unwrap_or_else(|| npe())
}

/// Java's `MemberDefinition#isConcrete`, which each subclass implements.
pub(super) fn is_concrete(ast: &Ast, id: NodeId) -> bool {
    match ast.kind(id) {
        NodeKind::FieldDefinition(f) => f.is_concrete(),
        NodeKind::MethodDefinition(m) => m.is_concrete(ast),
        _ => false,
    }
}

/// Java's `MemberDefinition#isParameterField`.
pub(super) fn is_parameter_field(ast: &Ast, id: NodeId) -> bool {
    matches!(ast.kind(id), NodeKind::FieldDefinition(f) if f.is_parameter_field())
}

/// Java's `MemberDefinition#isConstructor`.
pub(super) fn is_constructor(ast: &Ast, id: NodeId) -> bool {
    matches!(ast.kind(id), NodeKind::MethodDefinition(m) if m.is_constructor(ast))
}

/// Java `x instanceof DestructuringPattern`.
pub(super) fn is_destructuring_pattern(ast: &Ast, id: Option<NodeId>) -> bool {
    id.is_some_and(|id| ast.node_type(id).is(NodeClass::DestructuringPattern))
}

pub(super) fn jsx_opening_element(ast: &Ast, id: NodeId) -> &codeql_js_ast::JSXOpeningElement {
    ast.get(id).unwrap_or_else(|| npe())
}

/// Java's `List#get(0)`.
pub(super) fn first_element(list: &[NodeId]) -> NodeId {
    list.first().copied().unwrap_or_else(|| out_of_bounds(0, 0))
}

pub(super) fn req(id: Option<NodeId>) -> NodeId {
    id.unwrap_or_else(|| npe())
}

/// `DefaultVisitor#visit(RestElement)`, which every visitor of `CFGExtractor` inherits.
fn rest_element() -> ! {
    panic!(
        "com.semmle.util.exception.CatastrophicError: Rest elements should not appear in the AST."
    )
}
