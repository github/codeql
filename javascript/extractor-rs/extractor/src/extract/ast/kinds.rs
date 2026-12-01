//! The numeric `exprs`, `stmts` and `typeexprs` kinds of nodes.
//!
//! Port of `com.semmle.js.extractor.ExprKinds`, `StmtKinds` and `TypeExprKinds`. The Java classes
//! are `DefaultVisitor`s; here, the classes they override are matched explicitly and every other
//! class falls back to the table lookup of the method its `DefaultVisitor` default reaches.

use codeql_js_ast::{
    Ast, Identifier, LiteralKind, LiteralValue, NodeClass, NodeId, NodeKind, NodeType,
    UnaryTypeKind,
};

use super::IdContext;

/// Throws Java's `CatastrophicError`, which fails the extraction of the file.
fn catastrophic(message: &str) -> ! {
    panic!("com.semmle.util.exception.CatastrophicError: {message}")
}

/// `Object#getClass().toString()` of a node.
fn class_of(ast: &Ast, id: NodeId) -> String {
    format!("class {}", ast.node_type(id).java_class())
}

// Port of ExprKinds.binOpKinds
fn bin_op_kind(op: &str) -> Option<i32> {
    Some(match op {
        "==" => 23,
        "!=" => 24,
        "===" => 25,
        "!==" => 26,
        "<" => 27,
        "<=" => 28,
        ">" => 29,
        ">=" => 30,
        "<<" => 31,
        ">>" => 32,
        ">>>" => 33,
        "+" => 34,
        "-" => 35,
        "*" => 36,
        "/" => 37,
        "%" => 38,
        "|" => 39,
        "^" => 40,
        "&" => 41,
        "in" => 42,
        "instanceof" => 43,
        "&&" => 44,
        "||" => 45,
        "=" => 47,
        "+=" => 48,
        "-=" => 49,
        "*=" => 50,
        "/=" => 51,
        "%=" => 52,
        "<<=" => 53,
        ">>=" => 54,
        ">>>=" => 55,
        "|=" => 56,
        "^=" => 57,
        "&=" => 58,
        "**" => 87,
        "**=" => 88,
        "??" => 107,
        "&&=" => 116,
        "||=" => 117,
        "??=" => 118,
        _ => return None,
    })
}

// Port of ExprKinds.unOpKinds
fn un_op_kind(op: &str) -> Option<i32> {
    Some(match op {
        "-" => 16,
        "+" => 17,
        "!" => 18,
        "~" => 19,
        "typeof" => 20,
        "void" => 21,
        "delete" => 22,
        _ => return None,
    })
}

// Port of ExprKinds.exprKinds, keyed by `Node#getType()`.
fn expr_kind_by_type(java_type: &str) -> Option<i32> {
    Some(match java_type {
        "ArrayExpression" => 7,
        "CallExpression" => 13,
        "ConditionalExpression" => 11,
        "FunctionExpression" => 9,
        "NewExpression" => 12,
        "ObjectExpression" => 8,
        "SequenceExpression" => 10,
        "ThisExpression" => 6,
        "ParenthesizedExpression" => 63,
        "VariableDeclarator" => 64,
        "ArrowFunctionExpression" => 65,
        "SpreadElement" => 66,
        "ArrayPattern" => 67,
        "ObjectPattern" => 68,
        "YieldExpression" => 69,
        "TaggedTemplateExpression" => 70,
        "TemplateLiteral" => 71,
        "TemplateElement" => 72,
        "LetExpression" => 77,
        "ClassExpression" => 80,
        "Super" => 81,
        "ImportSpecifier" => 83,
        "ImportDefaultSpecifier" => 84,
        "ImportNamespaceSpecifier" => 85,
        "ExportSpecifier" => 86,
        "JSXElement" => 89,
        "JSXNamespacedName" => 90,
        "JSXEmptyExpression" => 91,
        "AwaitExpression" => 92,
        "Decorator" => 94,
        "ExportDefaultSpecifier" => 95,
        "ExportNamespaceSpecifier" => 96,
        "BindExpression" => 97,
        "ExternalModuleReference" => 98,
        "NonNullAssertion" => 105,
        "AngularPipeRef" => 119,
        "GeneratedCodeExpr" => 120,
        _ => return None,
    })
}

/// The `exprs` kind of the spread element of a JSX spread attribute.
pub const SPREAD_ELEMENT: i32 = 66;
/// The `exprs` kind of a JSX empty expression.
pub const JSX_EMPTY_EXPRESSION: i32 = 91;

// Port of ExprKinds.idKinds
fn id_kind(idcontext: IdContext) -> Option<i32> {
    Some(match idcontext {
        IdContext::Label => 0,
        IdContext::VarDecl
        | IdContext::VarAndTypeDecl
        | IdContext::NamespaceDecl
        | IdContext::VarAndNamespaceDecl
        | IdContext::VarAndTypeAndNamespaceDecl
        | IdContext::TypeOnlyImport => 78,
        IdContext::TypeOnlyExport | IdContext::Export | IdContext::ExportBase => 103,
        IdContext::VarBind => 79,
        _ => return None,
    })
}

/// The `exprs` kind of an expression.
///
/// Port of `ExprKinds#getExprKind`.
pub fn expr_kind(ast: &Ast, id: NodeId, idcontext: IdContext) -> i32 {
    let text = |t| ast.text(t);
    let kind = match ast.kind(id) {
        NodeKind::AssignmentExpression(b)
        | NodeKind::BinaryExpression(b)
        | NodeKind::LogicalExpression(b) => bin_op_kind(text(b.operator)),
        NodeKind::Identifier(_) | NodeKind::JSXIdentifier(_) => id_kind(idcontext),
        NodeKind::Literal(lit) => Some(match lit.token_type {
            LiteralKind::Null => 1,
            LiteralKind::True | LiteralKind::False => 2,
            LiteralKind::Num => 3,
            LiteralKind::String | LiteralKind::JsxText => 4,
            LiteralKind::Regexp => 5,
            LiteralKind::Bigint => 106,
        }),
        NodeKind::MemberExpression(m) => Some(if m.computed { 15 } else { 14 }),
        // JSX member expressions are dot expressions.
        NodeKind::JSXMemberExpression(_) => Some(14),
        // JSX spread attributes are spread elements.
        NodeKind::JSXSpreadAttribute(_) => Some(SPREAD_ELEMENT),
        NodeKind::UnaryExpression(u) => un_op_kind(text(u.operator)),
        NodeKind::UpdateExpression(u) => match (u.prefix, text(u.operator)) {
            (true, "++") => Some(59),
            (true, "--") => Some(61),
            (false, "++") => Some(60),
            (false, "--") => Some(62),
            _ => None,
        },
        NodeKind::ComprehensionExpression(c) => Some(if c.generator { 74 } else { 73 }),
        NodeKind::ComprehensionBlock(c) => Some(if c.of { 76 } else { 75 }),
        NodeKind::MetaProperty(m) => {
            let meta = m.meta.and_then(|i| ast.get::<Identifier>(i));
            let name = meta.map(|i| ast.js_str(i.name));
            Some(match name {
                Some(n) if n == "new" => 82,     // @newtarget_expr
                Some(n) if n == "import" => 115, // @import_meta_expr
                _ => 93,                         // @function_sent_expr
            })
        }
        NodeKind::DynamicImport(_) => Some(99),
        NodeKind::ExpressionWithTypeArguments(_) => Some(100),
        NodeKind::TypeAssertion(t) => Some(if t.is_as_expression { 102 } else { 101 }),
        NodeKind::SatisfiesExpr(_) => Some(121),
        NodeKind::DecoratorList(_) => Some(104),
        NodeKind::XMLAnyName(_) => Some(108),
        NodeKind::XMLAttributeSelector(x) => Some(if x.computed { 110 } else { 109 }),
        NodeKind::XMLFilterExpression(_) => Some(111),
        NodeKind::XMLQualifiedIdentifier(x) => Some(if x.computed { 113 } else { 112 }),
        NodeKind::XMLDotDotExpression(_) => Some(114),
        // `DefaultVisitor#visit(AssignmentPattern)` visits the left operand as an `Expression`.
        NodeKind::AssignmentPattern(p) => expr_kind_by_type(ast.node_type(p.left).java_type()),
        _ => {
            let ty = ast.node_type(id);
            if ty.is(NodeClass::Expression) {
                expr_kind_by_type(ty.java_type())
            } else {
                None
            }
        }
    };
    kind.unwrap_or_else(|| {
        catastrophic(&format!(
            "Unsupported expression kind: {}",
            class_of(ast, id)
        ))
    })
}

/// The `stmts` kind of a statement.
///
/// Port of `StmtKinds#getStmtKind`.
pub fn stmt_kind(ast: &Ast, id: NodeId) -> i32 {
    let ty = ast.node_type(id);
    let kind = match ast.kind(id) {
        NodeKind::VariableDeclaration(d) => match ast.text(d.kind) {
            "var" => Some(18),
            "const" => Some(22),
            "let" => Some(23),
            "using" => Some(40),
            _ => None,
        },
        NodeKind::ForInStatement(f) if f.each => Some(25),
        _ if ty.is(NodeClass::Statement) => Some(match ty {
            NodeType::EmptyStatement => 0,
            NodeType::BlockStatement => 1,
            NodeType::ExpressionStatement => 2,
            NodeType::IfStatement => 3,
            NodeType::LabeledStatement => 4,
            NodeType::BreakStatement => 5,
            NodeType::ContinueStatement => 6,
            NodeType::WithStatement => 7,
            NodeType::SwitchStatement => 8,
            NodeType::ReturnStatement => 9,
            NodeType::ThrowStatement => 10,
            NodeType::TryStatement => 11,
            NodeType::WhileStatement => 12,
            NodeType::DoWhileStatement => 13,
            NodeType::ForStatement => 14,
            NodeType::ForInStatement => 15,
            NodeType::DebuggerStatement => 16,
            NodeType::FunctionDeclaration => 17,
            NodeType::SwitchCase => 19,
            NodeType::CatchClause => 20,
            NodeType::ForOfStatement => 21,
            NodeType::LetStatement => 24,
            NodeType::ClassDeclaration => 26,
            NodeType::ImportDeclaration => 27,
            NodeType::ExportAllDeclaration => 28,
            NodeType::ExportDefaultDeclaration => 29,
            NodeType::ExportNamedDeclaration => 30,
            NodeType::NamespaceDeclaration => 31,
            NodeType::ImportWholeDeclaration => 32,
            NodeType::ExportWholeDeclaration => 33,
            NodeType::InterfaceDeclaration => 34,
            NodeType::TypeAliasDeclaration => 35,
            NodeType::EnumDeclaration => 36,
            NodeType::ExternalModuleDeclaration => 37,
            NodeType::ExportAsNamespaceDeclaration => 38,
            NodeType::GlobalAugmentationDeclaration => 39,
            _ => unsupported_stmt(ast, id),
        }),
        _ => None,
    };
    kind.unwrap_or_else(|| unsupported_stmt(ast, id))
}

fn unsupported_stmt(ast: &Ast, id: NodeId) -> ! {
    catastrophic(&format!(
        "Unsupported statement kind: {}",
        class_of(ast, id)
    ))
}

/// The `typeexprs` kind of a node in a type.
///
/// Port of `TypeExprKinds#getTypeExprKind`.
pub fn type_expr_kind(ast: &Ast, id: NodeId, idcontext: IdContext) -> i32 {
    let import_kind = || match idcontext {
        IdContext::NamespaceBind => 31,
        IdContext::VarInTypeBind => 32,
        _ => 30,
    };
    let kind = match ast.kind(id) {
        NodeKind::Identifier(_) => Some(match idcontext {
            IdContext::TypeDecl => 1,
            IdContext::TypeBind => 0,
            IdContext::VarInTypeBind => 17,
            IdContext::NamespaceBind => 25,
            _ => 15,
        }),
        NodeKind::KeywordTypeExpr(k) => Some(
            if idcontext == IdContext::VarInTypeBind && ast.text(k.keyword) == "this" {
                19
            } else {
                2
            },
        ),
        NodeKind::ThisExpression(_) => Some(19),
        NodeKind::ArrayTypeExpr(_) => Some(6),
        NodeKind::UnionTypeExpr(_) => Some(7),
        NodeKind::IndexedAccessTypeExpr(_) => Some(8),
        NodeKind::IntersectionTypeExpr(_) => Some(9),
        NodeKind::ParenthesizedTypeExpr(_) => Some(10),
        NodeKind::TupleTypeExpr(_) => Some(11),
        NodeKind::UnaryTypeExpr(u) => Some(match u.kind {
            UnaryTypeKind::Keyof => 12,
            UnaryTypeKind::Readonly => 36,
        }),
        NodeKind::MemberExpression(_) => Some(match idcontext {
            IdContext::VarInTypeBind => 18,
            IdContext::NamespaceBind => 26,
            _ => 13,
        }),
        NodeKind::GenericTypeExpr(_) => Some(14),
        NodeKind::TypeofTypeExpr(_) => Some(16),
        NodeKind::PredicateTypeExpr(_) => Some(20),
        NodeKind::InterfaceTypeExpr(_) => Some(21),
        NodeKind::Literal(lit) => Some(match (lit.value, lit.token_type) {
            // The null type is a keyword type in QL.
            (LiteralValue::Null, _) => 2,
            (_, LiteralKind::String) => 3,
            (_, LiteralKind::Num) => 4,
            (_, LiteralKind::True | LiteralKind::False) => 5,
            (_, LiteralKind::Bigint) => 35,
            (value, _) => {
                let class = match value {
                    LiteralValue::Boolean(_) => "java.lang.Boolean",
                    LiteralValue::Long(_) => "java.lang.Long",
                    LiteralValue::Double(_) => "java.lang.Double",
                    LiteralValue::String(_) | LiteralValue::Null => "java.lang.String",
                };
                catastrophic(&format!(
                    "Unsupported literal type expression kind: class {class}"
                ))
            }
        }),
        NodeKind::TypeParameter(_) => Some(22),
        NodeKind::FunctionTypeExpr(f) => Some(if f.is_constructor { 24 } else { 23 }),
        NodeKind::MappedTypeExpr(_) => Some(27),
        NodeKind::ConditionalTypeExpr(_) => Some(28),
        NodeKind::InferTypeExpr(_) => Some(29),
        // Dynamic imports may appear in interface `extends` clauses.
        NodeKind::ImportTypeExpr(_) | NodeKind::DynamicImport(_) => Some(import_kind()),
        NodeKind::OptionalTypeExpr(_) => Some(33),
        NodeKind::RestTypeExpr(_) => Some(34),
        NodeKind::TemplateLiteralTypeExpr(_) => Some(37),
        NodeKind::TemplateElement(_) => Some(3),
        _ => None,
    };
    kind.unwrap_or_else(|| {
        catastrophic(&format!(
            "Unsupported type expression kind: {}",
            class_of(ast, id)
        ))
    })
}
