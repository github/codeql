//! Synthetic default constructors.

use codeql_js_ast::{
    AFunctionExpression, Ast, BlockStatement, ClassBody, DeclarationFlags, ExpressionStatement,
    Identifier, InvokeExpression, MemberDefinition, MethodDefinition, MethodKind, NodeId, NodeKind,
    Position, RestElement, SourceLocation, SpreadElement, Super,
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
    let classes: Vec<(NodeId, bool)> = ast
        .node_ids()
        .filter_map(|id| {
            let class = match ast.kind(id) {
                NodeKind::ClassDeclaration(c) => &c.class,
                NodeKind::ClassExpression(c) => &c.class,
                _ => return None,
            };
            let body = class.body?;
            let body_data = ast.get::<ClassBody>(body)?;
            body_data
                .constructor(ast)
                .is_none()
                .then_some((body, class.super_class.is_some()))
        })
        .collect();
    for (body, has_super_class) in classes {
        // A parser may leave a class node behind that shares its body with the class in the tree
        // (jcorn's `export default class`); like Java, which only adds constructors to the classes
        // it visits, add one constructor per body.
        if ast
            .get::<ClassBody>(body)
            .is_none_or(|b| b.constructor(ast).is_some())
        {
            continue;
        }
        let ctor = make_default_constructor(ast, body, has_super_class);
        if let Some(b) = ast.get_mut::<ClassBody>(body) {
            b.body.push(ctor);
        }
    }
}

fn make_default_constructor(ast: &mut Ast, class_body: NodeId, has_super_class: bool) -> NodeId {
    let pos = ast.node_loc(class_body).start;
    let fake_loc = |ast: &mut Ast, src: &str| fake_loc(ast, src, pos);

    // The fake identifier `constructor`.
    let id_loc = fake_loc(ast, "constructor");
    let name = ast.alloc_text("constructor").into();
    let id = ast.alloc_at(id_loc, NodeKind::Identifier(Identifier { name }));

    // The fake body `{}` or `{ super(...args); }`.
    let body_loc = fake_loc(
        ast,
        if has_super_class {
            "{ super(...args); }"
        } else {
            "{}"
        },
    );
    let mut stmts = Vec::new();
    if has_super_class {
        let args_ref = make_args(ast, pos);
        let spread_loc = fake_loc(ast, "...args");
        let spread = ast.alloc_at(
            spread_loc,
            NodeKind::SpreadElement(SpreadElement {
                argument: Some(args_ref),
            }),
        );
        let super_loc = fake_loc(ast, "super");
        let super_expr = ast.alloc_at(super_loc, NodeKind::Super(Super));
        let call_loc = fake_loc(ast, "super(...args)");
        let call = ast.alloc_at(
            call_loc,
            NodeKind::CallExpression(Box::new(InvokeExpression {
                callee: Some(super_expr),
                type_arguments: Vec::new(),
                arguments: vec![spread],
                optional: false,
                on_optional_chain: false,
            })),
        );
        let stmt_loc = fake_loc(ast, "super(...args);");
        stmts.push(ast.alloc_at(
            stmt_loc,
            NodeKind::ExpressionStatement(ExpressionStatement {
                expression: Some(call),
            }),
        ));
    }
    let body = ast.alloc_at(
        body_loc,
        NodeKind::BlockStatement(BlockStatement { body: stmts }),
    );

    // The fake function `() {}` or `(...args) { super(...args); }`.
    let mut params = Vec::new();
    if has_super_class {
        let args_decl = make_args(ast, pos);
        let rest_loc = fake_loc(ast, "...args");
        params.push(ast.alloc_at(
            rest_loc,
            NodeKind::RestElement(RestElement {
                argument: Some(args_decl),
            }),
        ));
    }
    let mut function = ast.make_function(params);
    function.body = Some(body);
    let fn_loc = fake_loc(
        ast,
        if has_super_class {
            "(...args) { super(...args); }"
        } else {
            "() {}"
        },
    );
    let value = ast.alloc_at(
        fn_loc,
        NodeKind::FunctionExpression(Box::new(AFunctionExpression { function })),
    );

    // The fake constructor definition.
    let ctor_loc = fake_loc(
        ast,
        if has_super_class {
            "constructor(...args) { super(...args); }"
        } else {
            "constructor() {}"
        },
    );
    ast.alloc_at(
        ctor_loc,
        NodeKind::MethodDefinition(Box::new(MethodDefinition {
            base: MemberDefinition {
                flags: DeclarationFlags::NONE,
                key: Some(id),
                value: Some(value),
                decorators: Vec::new(),
            },
            kind: MethodKind::Constructor,
            parameter_fields: Vec::new(),
        })),
    )
}

fn make_args(ast: &mut Ast, pos: Position) -> NodeId {
    let loc = fake_loc(ast, "args", pos);
    let name = ast.alloc_text("args").into();
    ast.alloc_at(loc, NodeKind::Identifier(Identifier { name }))
}

// Port of com.semmle.js.extractor.ASTExtractor.V#fakeLoc
fn fake_loc(ast: &mut Ast, src: &str, pos: Position) -> SourceLocation {
    SourceLocation::new(ast.alloc_text(src), pos, pos)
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
