//! Synthetic default constructors.

use codeql_js_ast::{
    AFunctionExpression, Ast, BlockStatement, ClassBody, DeclarationFlags, ExpressionStatement,
    Identifier, InvokeExpression, MemberDefinition, MethodDefinition, MethodKind, NodeId, NodeKind,
    RestElement, SourceLocation, SpreadElement, Super,
};

/// Adds a synthetic default constructor to every class without one.
///
/// The constructor is `constructor() {}`, or `constructor(...args) { super(...args); }` for classes
/// with a superclass. The synthetic nodes are located at the start of the class body, with the
/// source text they stand for.
///
/// Java adds the constructor while `ASTExtractor` visits the class, before its body; this pass runs
/// before extraction instead (see CONTRACTS.md, "AST model"). The constructor is appended to the
/// class body, and the CFG extractor sees it too.
///
/// Port of `com.semmle.js.extractor.ASTExtractor.V#addDefaultConstructor`.
pub fn add_default_constructors(ast: &mut Ast) {
    // The synthetic nodes are not visited: `node_ids` captures the number of nodes up front.
    for id in ast.node_ids() {
        let class = match ast.kind(id) {
            NodeKind::ClassDeclaration(c) => &c.class,
            NodeKind::ClassExpression(c) => &c.class,
            _ => continue,
        };
        let Some(body) = class.body else { continue };
        // Skip bodies with a constructor. A parser may leave a class node behind that shares its
        // body with the class in the tree (jcorn's `export default class`); like Java, which only
        // adds constructors to the classes it visits, add one constructor per body.
        if ast
            .get::<ClassBody>(body)
            .is_none_or(|b| b.constructor(ast).is_some())
        {
            continue;
        }
        let ctor = make_default_constructor(ast, body, class.super_class.is_some());
        if let Some(b) = ast.get_mut::<ClassBody>(body) {
            b.body.push(ctor);
        }
    }
}

fn make_default_constructor(ast: &mut Ast, class_body: NodeId, has_super_class: bool) -> NodeId {
    let pos = ast.node_loc(class_body).start;
    // Port of com.semmle.js.extractor.ASTExtractor.V#fakeLoc
    let fake_loc = |ast: &mut Ast, src: &str| SourceLocation::new(ast.alloc_text(src), pos, pos);
    let alloc = |ast: &mut Ast, src: &str, kind| {
        let loc = fake_loc(ast, src);
        ast.alloc_at(loc, kind)
    };
    let ident = |ast: &mut Ast, src: &str| {
        let loc = fake_loc(ast, src);
        let name = ast.alloc_text(src).into();
        ast.alloc_at(loc, NodeKind::Identifier(Identifier { name }))
    };
    let (body_src, fn_src, ctor_src) = if has_super_class {
        (
            "{ super(...args); }",
            "(...args) { super(...args); }",
            "constructor(...args) { super(...args); }",
        )
    } else {
        ("{}", "() {}", "constructor() {}")
    };

    // The fake identifier `constructor`.
    let id = ident(ast, "constructor");

    // The fake body `{}` or `{ super(...args); }`, located before its children.
    let body_loc = fake_loc(ast, body_src);
    let mut stmts = Vec::new();
    if has_super_class {
        let argument = Some(ident(ast, "args"));
        let spread = alloc(
            ast,
            "...args",
            NodeKind::SpreadElement(SpreadElement { argument }),
        );
        let callee = Some(alloc(ast, "super", NodeKind::Super(Super)));
        let call = NodeKind::CallExpression(Box::new(InvokeExpression {
            callee,
            type_arguments: Vec::new(),
            arguments: vec![spread],
            optional: false,
            on_optional_chain: false,
        }));
        let expression = Some(alloc(ast, "super(...args)", call));
        let stmt = NodeKind::ExpressionStatement(ExpressionStatement { expression });
        stmts.push(alloc(ast, "super(...args);", stmt));
    }
    let body = ast.alloc_at(
        body_loc,
        NodeKind::BlockStatement(BlockStatement { body: stmts }),
    );

    // The fake function `() {}` or `(...args) { super(...args); }`.
    let mut params = Vec::new();
    if has_super_class {
        let argument = Some(ident(ast, "args"));
        params.push(alloc(
            ast,
            "...args",
            NodeKind::RestElement(RestElement { argument }),
        ));
    }
    let mut function = ast.make_function(params);
    function.body = Some(body);
    let value = alloc(
        ast,
        fn_src,
        NodeKind::FunctionExpression(Box::new(AFunctionExpression { function })),
    );

    // The fake constructor definition.
    let ctor = MethodDefinition {
        base: MemberDefinition {
            flags: DeclarationFlags::NONE,
            key: Some(id),
            value: Some(value),
            decorators: Vec::new(),
        },
        kind: MethodKind::Constructor,
        parameter_fields: Vec::new(),
    };
    alloc(ast, ctor_src, NodeKind::MethodDefinition(Box::new(ctor)))
}

#[cfg(test)]
mod tests {
    use codeql_js_ast::{
        AClass, Ast, ClassBody, ClassDeclaration, ClassExpression, NodeKind, Position,
        SourceLocation,
    };

    use super::add_default_constructors;

    /// A class node left behind by the parser that shares its body with the class in the tree
    /// does not add a second constructor.
    #[test]
    fn one_constructor_per_class_body() {
        let mut ast = Ast::new("class C {}".into());
        let loc = SourceLocation::at(Position::new(1, 8, 8));
        let body = ast.alloc_at(loc, NodeKind::ClassBody(ClassBody { body: Vec::new() }));
        let class = AClass {
            id: None,
            type_parameters: Vec::new(),
            super_class: None,
            super_interfaces: Vec::new(),
            body: Some(body),
            decorators: Vec::new(),
        };
        let expression = NodeKind::ClassExpression(Box::new(ClassExpression {
            class: class.clone(),
        }));
        ast.alloc_at(loc, expression);
        let declaration = NodeKind::ClassDeclaration(Box::new(ClassDeclaration {
            class,
            has_declare_keyword: false,
            has_abstract_keyword: false,
        }));
        ast.alloc_at(loc, declaration);
        add_default_constructors(&mut ast);
        assert_eq!(ast.get::<ClassBody>(body).unwrap().body.len(), 1);
    }
}
