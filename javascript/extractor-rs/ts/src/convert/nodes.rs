//! The conversion of each kind of tsrs node.
//!
//! Port of the `convert*` methods of `com.semmle.ts.extractor.TypeScriptASTConverter`. Java
//! converts the children of a node in a particular order, which decides which `ParseError` is
//! reported first; the ports keep that order. A Java `null` child or list is `None` or an empty
//! list here.

use codeql_js_ast::{
    ABinaryExpression, AClass, AFunctionExpression, ArrayExpression, ArrayTypeExpr,
    AwaitExpression, BlockStatement, CatchClause, ClassBody, ClassDeclaration, ClassExpression,
    ConditionalExpression, ConditionalTypeExpr, DebuggerStatement, DeclarationFlags, Decorator,
    DecoratorList, DoWhileStatement, DynamicImport, EmptyStatement, EnumDeclaration, EnumMember,
    ExportAllDeclaration, ExportAsNamespaceDeclaration, ExportDefaultDeclaration,
    ExportNamedDeclaration, ExportWholeDeclaration, ExpressionStatement,
    ExpressionWithTypeArguments, ExternalModuleDeclaration, ExternalModuleReference,
    FieldDefinition, ForInStatement, ForOfStatement, ForStatement, FunctionDeclaration,
    FunctionTypeExpr, GenericTypeExpr, GlobalAugmentationDeclaration, Identifier, IfStatement,
    ImportDeclaration, ImportPhaseModifier, ImportTypeExpr, ImportWholeDeclaration,
    IndexedAccessTypeExpr, InferTypeExpr, InterfaceDeclaration, InterfaceTypeExpr,
    IntersectionTypeExpr, InvokeExpression, JSXAttribute, JSXClosingElement, JSXElement,
    JSXEmptyExpression, JSXExpressionContainer, JSXMemberExpression, JSXOpeningElement,
    JSXSpreadAttribute, JumpStatement, KeywordTypeExpr, LabeledStatement, LiteralKind,
    LiteralValue, LocId, MappedTypeExpr, MemberDefinition, MemberExpression, MetaProperty,
    MethodDefinition, MethodKind, NamespaceDeclaration, NodeClass, NodeId, NodeKind, NodeType,
    NonNullAssertion, ObjectExpression, OptionalTypeExpr, ParenthesizedExpression,
    ParenthesizedTypeExpr, ParseError, PredicateTypeExpr, Program, PropertyKind, RestElement,
    RestTypeExpr, ReturnStatement, SatisfiesExpr, SequenceExpression, SourceLocation,
    SpreadElement, StaticInitializer, Super, SwitchCase, SwitchStatement, TaggedTemplateExpression,
    TemplateElement, ThisExpression, ThrowStatement, TupleTypeExpr, TypeAliasDeclaration,
    TypeAssertion, TypeParameter, TypeofTypeExpr, UnaryExpression, UnaryTypeExpr, UnaryTypeKind,
    UnionTypeExpr, UpdateExpression, VariableDeclaration, VariableDeclarator, WhileStatement,
    WithStatement, YieldExpression,
};
use codeql_js_java::fmt::double_to_string;
use codeql_js_java::string::trim;
use tsrs_ast::{Kind, ModifierList, Node, NodeFlags, NodeList};
use tsrs_core::P;

use super::{Converter, Fail, Res, java_whitespace_first, keyword_and_whitespace, to_i32};
use crate::source::{kind_name, source_offset};

/// Node lists of tsrs, each possibly absent (Java's `null` list, here an empty one).
pub(super) trait Nodes {
    fn slice(self) -> &'static [P<Node>];
}

impl Nodes for &'static [P<Node>] {
    fn slice(self) -> &'static [P<Node>] {
        self
    }
}

impl Nodes for P<NodeList> {
    fn slice(self) -> &'static [P<Node>] {
        self.nodes()
    }
}

impl Nodes for Option<P<NodeList>> {
    fn slice(self) -> &'static [P<Node>] {
        self.map_or(&[], |l| l.nodes())
    }
}

impl Nodes for Option<P<ModifierList>> {
    fn slice(self) -> &'static [P<Node>] {
        self.map_or(&[], |l| l.nodes())
    }
}

/// The Java declaration flag of a modifier keyword.
// Port of com.semmle.ts.extractor.TypeScriptASTConverter#getDeclarationModifierFromKeyword
fn declaration_modifier(kind: Kind) -> i32 {
    match kind {
        Kind::AbstractKeyword => DeclarationFlags::ABSTRACT,
        Kind::StaticKeyword => DeclarationFlags::STATIC,
        Kind::ReadonlyKeyword => DeclarationFlags::READONLY,
        Kind::PublicKeyword => DeclarationFlags::PUBLIC,
        Kind::PrivateKeyword => DeclarationFlags::PRIVATE,
        Kind::ProtectedKeyword => DeclarationFlags::PROTECTED,
        _ => DeclarationFlags::NONE,
    }
}

// Port of com.semmle.ts.extractor.TypeScriptASTConverter#getMemberModifierKeywords
fn member_modifiers(node: P<Node>) -> i32 {
    node.modifier_nodes()
        .iter()
        .fold(DeclarationFlags::NONE, |f, m| {
            f | declaration_modifier(m.kind())
        })
}

// Port of com.semmle.ts.extractor.TypeScriptASTConverter#hasModifier
fn has_modifier(node: P<Node>, kind: Kind) -> bool {
    node.modifier_nodes().iter().any(|m| m.kind() == kind)
}

/// Whether the `name` of `node` is a computed property name.
// Port of com.semmle.ts.extractor.TypeScriptASTConverter#hasComputedName
fn has_computed_name(name: Option<P<Node>>) -> bool {
    name.is_some_and(|n| n.kind() == Kind::ComputedPropertyName)
}

/// Whether the (5.9-shaped) node has an `asteriskToken`.
fn has_asterisk(node: P<Node>) -> bool {
    match node.kind() {
        Kind::FunctionDeclaration => node.as_function_declaration().asterisk_token().is_some(),
        Kind::FunctionExpression => node.as_function_expression().asterisk_token().is_some(),
        Kind::MethodDeclaration => node.as_method_declaration().asterisk_token().is_some(),
        _ => false,
    }
}

/// Whether `param` is the special `this` parameter.
// Port of com.semmle.ts.extractor.TypeScriptASTConverter#isThisParameter
fn is_this_parameter(param: P<Node>) -> bool {
    param
        .name()
        .is_some_and(|n| n.kind() == Kind::Identifier && n.text() == "this")
}

/// The parameters of a function other than the special `this` parameter.
// Port of com.semmle.ts.extractor.TypeScriptASTConverter#getProperParameters
fn proper_parameters(function: P<Node>) -> &'static [P<Node>] {
    match function.parameters() {
        [first, rest @ ..] if is_this_parameter(*first) => rest,
        params => params,
    }
}

/// The `null`-checked node Java's constructors would store.
fn required(id: Option<NodeId>) -> NodeId {
    id.unwrap_or_else(|| panic!("java.lang.NullPointerException"))
}

/// Parses a numeric literal's text like Java's `Double.valueOf`, which trims it with `String#trim`.
fn java_double(text: &str) -> f64 {
    trim(text)
        .parse()
        .unwrap_or_else(|_| panic!("java.lang.NumberFormatException: For input string: \"{text}\""))
}

impl Converter {
    fn alloc(&mut self, loc: LocId, kind: NodeKind) -> NodeId {
        self.ast.alloc(loc, kind)
    }

    /// Converts `node` and its children; `None` for nodes without a counterpart.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertNode
    fn node(&mut self, node: P<Node>) -> Res<Option<NodeId>> {
        self.enter()?;
        let r = self.node_untyped(node);
        self.leave();
        r
    }

    /// Converts an optional child.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertChild
    fn child(&mut self, node: impl Into<Option<P<Node>>>) -> Res<Option<NodeId>> {
        match node.into() {
            Some(n) => self.node(n),
            None => Ok(None),
        }
    }

    /// Converts a list, skipping nodes without a counterpart.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertNodes / #convertChildren
    fn nodes(&mut self, nodes: impl Nodes) -> Res<Vec<NodeId>> {
        let nodes = nodes.slice();
        let mut r = Vec::with_capacity(nodes.len());
        for &n in nodes {
            r.extend(self.node(n)?);
        }
        Ok(r)
    }

    /// Converts a list, keeping `None` for nodes without a counterpart.
    fn nodes_with_nulls(&mut self, nodes: impl Nodes) -> Res<Vec<Option<NodeId>>> {
        nodes.slice().iter().map(|&n| self.node(n)).collect()
    }

    /// `node` if it is a valid type expression.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#asType
    fn as_type(&self, node: Option<NodeId>) -> Option<NodeId> {
        node.filter(|&n| self.ast.is_valid_type_expression(n))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertChildAsType
    fn child_as_type(&mut self, node: impl Into<Option<P<Node>>>) -> Res<Option<NodeId>> {
        let n = self.child(node)?;
        Ok(self.as_type(n))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertChildrenAsTypes
    fn children_as_types(&mut self, nodes: impl Nodes) -> Res<Vec<NodeId>> {
        let mut r = Vec::new();
        for &n in nodes.slice() {
            let t = self.node(n)?;
            r.extend(self.as_type(t));
        }
        Ok(r)
    }

    fn unsupported(&self, node: P<Node>, message: &str) -> Fail {
        Fail::from(ParseError::new(message, self.source_location(node).start))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertNodeUntyped
    fn node_untyped(&mut self, node: P<Node>) -> Res<Option<NodeId>> {
        let loc = self.loc(node);
        converter(node.kind())(self, node, loc)
    }

    fn keyword(&mut self, loc: LocId, keyword: &'static str) -> Res<Option<NodeId>> {
        let keyword = self.constant(keyword);
        Ok(Some(self.alloc(
            loc,
            NodeKind::KeywordTypeExpr(KeywordTypeExpr { keyword }),
        )))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertArrayLiteralExpression
    fn convert_array_literal_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let elements = self.nodes_with_nulls(node.elements())?;
        Ok(self.alloc(loc, NodeKind::ArrayExpression(ArrayExpression { elements })))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertArrayType
    fn convert_array_type(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let element_type = self.child_as_type(node.as_array_type_node().element_type())?;
        Ok(self.alloc(loc, NodeKind::ArrayTypeExpr(ArrayTypeExpr { element_type })))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertSatisfiesExpression
    fn convert_satisfies_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let s = node.as_satisfies_expression();
        let type_annotation = self.child_as_type(s.type_())?;
        let expression = self.child(s.expression())?;
        Ok(self.alloc(
            loc,
            NodeKind::SatisfiesExpr(SatisfiesExpr {
                expression,
                type_annotation,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertAwaitExpression
    fn convert_await_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let argument = self.child(node.expression())?;
        Ok(self.alloc(loc, NodeKind::AwaitExpression(AwaitExpression { argument })))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertBigIntLiteral
    fn convert_big_int_literal(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let text = node.text();
        let value = text.get(..text.len().saturating_sub(1)).unwrap_or_default();
        let value = self.js_str(value, None);
        Ok(self.literal(loc, LiteralKind::Bigint, LiteralValue::String(value)))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertBreakStatement and #convertContinueStatement
    fn convert_break_statement(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let label = self.child(node.label())?;
        let data = JumpStatement { label };
        Ok(if node.kind() == Kind::BreakStatement {
            self.alloc(loc, NodeKind::BreakStatement(data))
        } else {
            self.alloc(loc, NodeKind::ContinueStatement(data))
        })
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertCaseClause and #convertDefaultClause
    fn convert_case_clause(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let c = node.as_case_or_default_clause();
        let test = self.child(c.expression())?;
        let consequent = self.nodes(c.statements())?;
        Ok(self.alloc(loc, NodeKind::SwitchCase(SwitchCase { test, consequent })))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertCatchClause
    fn convert_catch_clause(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let c = node.as_catch_clause();
        let param = match c.variable_declaration() {
            Some(v) => self.child(v.name())?,
            None => None,
        };
        let body = self.child(c.block())?;
        Ok(self.alloc(
            loc,
            NodeKind::CatchClause(CatchClause {
                param,
                guard: None,
                body,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertConditionalExpression
    fn convert_conditional_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let c = node.as_conditional_expression();
        let test = self.child(c.condition())?;
        let consequent = self.child(c.when_true())?;
        let alternate = self.child(c.when_false())?;
        Ok(self.alloc(
            loc,
            NodeKind::ConditionalExpression(ConditionalExpression {
                test,
                consequent,
                alternate,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertConditionalType
    fn convert_conditional_type(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let c = node.as_conditional_type_node();
        let check_type = self.child_as_type(c.check_type())?;
        let extends_type = self.child_as_type(c.extends_type())?;
        let true_type = self.child_as_type(c.true_type())?;
        let false_type = self.child_as_type(c.false_type())?;
        Ok(self.alloc(
            loc,
            NodeKind::ConditionalTypeExpr(ConditionalTypeExpr {
                check_type,
                extends_type,
                true_type,
                false_type,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertConstructorType and #convertFunctionType
    fn convert_constructor_type(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let function = self.implicit_function(node, loc)?;
        Ok(self.alloc(
            loc,
            NodeKind::FunctionTypeExpr(FunctionTypeExpr {
                function: Some(function),
                is_constructor: node.kind() == Kind::ConstructorType,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertDoStatement
    fn convert_do_statement(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let d = node.as_do_statement();
        let test = self.child(d.expression())?;
        let body = self.child(d.statement())?;
        Ok(self.alloc(
            loc,
            NodeKind::DoWhileStatement(DoWhileStatement { body, test }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertElementAccessExpression
    fn convert_element_access_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let e = node.as_element_access_expression();
        let object = self.child(e.expression())?;
        let property = self.child(e.argument_expression())?;
        Ok(self.member(
            loc,
            object,
            property,
            true,
            e.question_dot_token().is_some(),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertExportAssignment
    fn convert_export_assignment(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let e = node.as_export_assignment();
        let expression = self.child(e.expression())?;
        Ok(if e.is_export_equals() {
            self.alloc(
                loc,
                NodeKind::ExportWholeDeclaration(ExportWholeDeclaration { rhs: expression }),
            )
        } else {
            self.alloc(
                loc,
                NodeKind::ExportDefaultDeclaration(ExportDefaultDeclaration {
                    declaration: expression,
                }),
            )
        })
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertExportSpecifier
    fn convert_export_specifier(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let s = node.as_export_specifier();
        let name = s.name();
        let local = self.node_as_identifier(s.property_name().unwrap_or(name))?;
        let exported = self.node_as_identifier(name)?;
        let spec = self.ast.make_export_specifier(local, exported);
        Ok(self.alloc(loc, NodeKind::ExportSpecifier(spec)))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertNamespaceExport
    fn convert_namespace_export(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let exported = self.node_as_identifier(node.as_namespace_export().name())?;
        let spec = self.ast.make_export_specifier(None, exported);
        Ok(self.alloc(loc, NodeKind::ExportNamespaceSpecifier(spec)))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertExpressionStatement
    fn convert_expression_statement(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let expression = self.child(node.expression())?;
        Ok(self.alloc(
            loc,
            NodeKind::ExpressionStatement(ExpressionStatement { expression }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertExternalModuleReference
    fn convert_external_module_reference(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let expression = self.child(node.expression())?;
        Ok(self.alloc(
            loc,
            NodeKind::ExternalModuleReference(ExternalModuleReference { expression }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertNumericLiteral
    fn convert_numeric_literal(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let value = java_double(node.text());
        Ok(self.literal(loc, LiteralKind::Num, LiteralValue::Double(value)))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertStringLiteral
    fn convert_string_literal(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let source = self.ast.loc(loc).source;
        let value = self.js_str(node.text(), source);
        Ok(self.literal(loc, LiteralKind::String, LiteralValue::String(value)))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertForStatement
    fn convert_for_statement(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let f = node.as_for_statement();
        let init = self.child(f.initializer())?;
        let test = self.child(f.condition())?;
        let update = self.child(f.incrementor())?;
        let body = self.child(f.statement())?;
        Ok(self.alloc(
            loc,
            NodeKind::ForStatement(ForStatement {
                body,
                init,
                test,
                update,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertForInStatement and #convertForOfStatement
    fn convert_for_in_statement(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let f = node.as_for_in_or_of_statement();
        let mut left = self.child(f.initializer())?;
        if let Some(l) = left
            && self.ast.node_type(l).is(NodeClass::Expression)
        {
            left = Some(self.lvalue(l)?);
        }
        let right = self.child(f.expression())?;
        let body = self.child(f.statement())?;
        let base = self.ast.make_enhanced_for(left, right, body);
        Ok(if node.kind() == Kind::ForInStatement {
            self.alloc(
                loc,
                NodeKind::ForInStatement(ForInStatement { base, each: false }),
            )
        } else {
            self.alloc(
                loc,
                NodeKind::ForOfStatement(ForOfStatement {
                    base,
                    is_await: false,
                }),
            )
        })
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertIfStatement
    fn convert_if_statement(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let i = node.as_if_statement();
        let test = self.child(i.expression())?;
        let consequent = self.child(i.then_statement())?;
        let alternate = self.child(i.else_statement())?;
        Ok(self.alloc(
            loc,
            NodeKind::IfStatement(IfStatement {
                test,
                consequent,
                alternate,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertImportClause
    fn convert_import_clause(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let local = self.child(node.as_import_clause().name())?;
        let spec = self.ast.make_import_specifier(None, local, false);
        Ok(self.alloc(loc, NodeKind::ImportDefaultSpecifier(spec)))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertImportEqualsDeclaration
    fn convert_import_equals_declaration(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let i = node.as_import_equals_declaration();
        let lhs = self.child(i.name())?;
        let rhs = self.child(i.module_reference())?;
        let decl = self.alloc(
            loc,
            NodeKind::ImportWholeDeclaration(ImportWholeDeclaration { lhs, rhs }),
        );
        Ok(self.fix_exports(loc, decl))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertImportSpecifier
    fn convert_import_specifier(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let s = node.as_import_specifier();
        let name = s.name();
        let imported = self.node_as_identifier(s.property_name().unwrap_or(name))?;
        let local = self.child(name)?;
        let spec = self
            .ast
            .make_import_specifier(imported, local, s.is_type_only());
        Ok(self.alloc(loc, NodeKind::ImportSpecifier(spec)))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertIndexedAccessType
    fn convert_indexed_access_type(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let i = node.as_indexed_access_type_node();
        let object_type = self.child_as_type(i.object_type())?;
        let index_type = self.child_as_type(i.index_type())?;
        Ok(self.alloc(
            loc,
            NodeKind::IndexedAccessTypeExpr(IndexedAccessTypeExpr {
                object_type,
                index_type,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertInferType
    fn convert_infer_type(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let type_parameter = self.child(node.as_infer_type_node().type_parameter())?;
        Ok(self.alloc(
            loc,
            NodeKind::InferTypeExpr(InferTypeExpr { type_parameter }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertIntersectionType
    fn convert_intersection_type(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let element_types = self.children_as_types(node.as_intersection_type_node().types())?;
        Ok(self.alloc(
            loc,
            NodeKind::IntersectionTypeExpr(IntersectionTypeExpr { element_types }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertUnionType
    fn convert_union_type(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let element_types = self.children_as_types(node.as_union_type_node().types())?;
        Ok(self.alloc(
            loc,
            NodeKind::UnionTypeExpr(UnionTypeExpr { element_types }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertJsxAttribute
    fn convert_jsx_attribute(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let a = node.as_jsx_attribute();
        let mut name_node = a.name();
        if name_node.kind() == Kind::JsxNamespacedName {
            // A namespaced attribute: Java reads the `name` of the namespaced name.
            name_node = name_node.as_jsx_namespaced_name().name();
        }
        let name = self.node(name_node)?;
        let name = self.jsx_name(name);
        let value = self.child(a.initializer())?;
        Ok(self.alloc(loc, NodeKind::JSXAttribute(JSXAttribute { name, value })))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertJsxClosingElement
    fn convert_jsx_closing_element(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let tag = self.child(node.as_jsx_closing_element().tag_name())?;
        let name = self.jsx_name(tag);
        Ok(self.alloc(loc, NodeKind::JSXClosingElement(JSXClosingElement { name })))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertJsxElement
    fn convert_jsx_element(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let e = node.as_jsx_element();
        let opening_element = self.child(e.opening_element())?;
        let children = self.nodes(e.children())?;
        let closing_element = self.child(e.closing_element())?;
        Ok(self.alloc(
            loc,
            NodeKind::JSXElement(JSXElement {
                opening_element,
                children,
                closing_element,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertJsxFragment
    fn convert_jsx_fragment(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let f = node.as_jsx_fragment();
        let opening_element = self.child(f.opening_fragment())?;
        let children = self.nodes(f.children())?;
        let closing_element = self.child(f.closing_fragment())?;
        Ok(self.alloc(
            loc,
            NodeKind::JSXElement(JSXElement {
                opening_element,
                children,
                closing_element,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertJsxExpression
    fn convert_jsx_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let expression = match self.child(node.as_jsx_expression().expression())? {
            Some(e) => e,
            None => self.alloc(loc, NodeKind::JSXEmptyExpression(JSXEmptyExpression)),
        };
        Ok(self.alloc(
            loc,
            NodeKind::JSXExpressionContainer(JSXExpressionContainer {
                expression: Some(expression),
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertJsxOpeningElement
    fn convert_jsx_opening_element(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let e = node.as_jsx_opening_element();
        let attributes = self.nodes(e.attributes().properties())?;
        let tag = self.child(e.tag_name())?;
        let name = self.jsx_name(tag);
        Ok(self.alloc(
            loc,
            NodeKind::JSXOpeningElement(JSXOpeningElement {
                name,
                attributes,
                self_closing: false,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertJsxSelfClosingElement
    fn convert_jsx_self_closing_element(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let e = node.as_jsx_self_closing_element();
        let attributes = self.nodes(e.attributes().properties())?;
        let tag = self.child(e.tag_name())?;
        let name = self.jsx_name(tag);
        let opening = self.alloc(
            loc,
            NodeKind::JSXOpeningElement(JSXOpeningElement {
                name,
                attributes,
                self_closing: true,
            }),
        );
        Ok(self.alloc(
            loc,
            NodeKind::JSXElement(JSXElement {
                opening_element: Some(opening),
                children: Vec::new(),
                closing_element: None,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertJsxSpreadAttribute
    fn convert_jsx_spread_attribute(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let argument = self.child(node.expression())?;
        Ok(self.alloc(
            loc,
            NodeKind::JSXSpreadAttribute(JSXSpreadAttribute { argument }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertJsxText
    fn convert_jsx_text(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let text = if node.kind() == Kind::JsxText {
            node.as_jsx_text().text()
        } else {
            ""
        };
        let source = self.ast.loc(loc).source;
        let value = self.js_str(text, source);
        Ok(self.literal(loc, LiteralKind::String, LiteralValue::String(value)))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertLabeledStatement
    fn convert_labeled_statement(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let l = node.as_labeled_statement();
        let label = self.child(l.label())?;
        let body = self.child(l.statement())?;
        Ok(self.alloc(
            loc,
            NodeKind::LabeledStatement(LabeledStatement { label, body }),
        ))
    }

    /// As in the TypeScript AST, the `K in C` of `{ [K in C]: T }` is a type parameter with `C` as
    /// its upper bound.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertMappedType
    fn convert_mapped_type(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let m = node.as_mapped_type_node();
        let type_parameter = self.child(m.type_parameter())?;
        let element_type = self.child_as_type(m.type_())?;
        Ok(self.alloc(
            loc,
            NodeKind::MappedTypeExpr(MappedTypeExpr {
                type_parameter,
                element_type,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertNamespaceExportDeclaration
    fn convert_namespace_export_declaration(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let id = self.child(node.name())?;
        Ok(self.alloc(
            loc,
            NodeKind::ExportAsNamespaceDeclaration(ExportAsNamespaceDeclaration { id }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertNamespaceImport
    fn convert_namespace_import(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let local = self.child(node.as_namespace_import().name())?;
        let spec = self.ast.make_import_specifier(None, local, false);
        Ok(self.alloc(loc, NodeKind::ImportNamespaceSpecifier(spec)))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertNonNullExpression
    fn convert_non_null_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let expression = self.child(node.expression())?;
        Ok(self.alloc(
            loc,
            NodeKind::NonNullAssertion(NonNullAssertion { expression }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertNoSubstitutionTemplateLiteral
    fn convert_no_substitution_template_literal(
        &mut self,
        node: P<Node>,
        loc: LocId,
    ) -> Res<NodeId> {
        let source = self.ast.loc(loc).source.unwrap_or_default();
        let len = self.ast.text(source).len();
        let raw = self.sub_text(source, 1, len.saturating_sub(1));
        let cooked = self.js_str(node.text(), Some(raw));
        let element = self.alloc(
            loc,
            NodeKind::TemplateElement(TemplateElement {
                cooked: Some(cooked),
                raw,
                tail: true,
            }),
        );
        let literal = self.ast.make_template_literal(Vec::new(), vec![element]);
        Ok(self.alloc(loc, NodeKind::TemplateLiteral(Box::new(literal))))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertOptionalType
    fn convert_optional_type(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let element_type = self.child_as_type(node.as_optional_type_node().type_())?;
        Ok(self.alloc(
            loc,
            NodeKind::OptionalTypeExpr(OptionalTypeExpr { element_type }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertParenthesizedExpression
    fn convert_parenthesized_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let expression = self.child(node.expression())?;
        Ok(self.alloc(
            loc,
            NodeKind::ParenthesizedExpression(ParenthesizedExpression { expression }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertParenthesizedType
    fn convert_parenthesized_type(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let element_type = self.child_as_type(node.as_parenthesized_type_node().type_())?;
        Ok(self.alloc(
            loc,
            NodeKind::ParenthesizedTypeExpr(ParenthesizedTypeExpr { element_type }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertPostfixUnaryExpression
    fn convert_postfix_unary_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let p = node.as_postfix_unary_expression();
        let operator = self.operator(node, p.operator())?;
        let argument = self.child(p.operand())?;
        Ok(self.alloc(
            loc,
            NodeKind::UpdateExpression(UpdateExpression {
                operator,
                argument,
                prefix: false,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertPrefixUnaryExpression
    fn convert_prefix_unary_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let p = node.as_prefix_unary_expression();
        let op = p.operator();
        let operator = self.operator(node, op)?;
        let argument = self.child(p.operand())?;
        Ok(
            if matches!(op, Kind::PlusPlusToken | Kind::MinusMinusToken) {
                self.alloc(
                    loc,
                    NodeKind::UpdateExpression(UpdateExpression {
                        operator,
                        argument,
                        prefix: true,
                    }),
                )
            } else {
                self.alloc(
                    loc,
                    NodeKind::UnaryExpression(UnaryExpression {
                        operator,
                        argument,
                        prefix: true,
                    }),
                )
            },
        )
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertPropertyAccessExpression
    fn convert_property_access_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let p = node.as_property_access_expression();
        let object = self.child(p.expression())?;
        let property = self.child(p.name())?;
        Ok(self.member(
            loc,
            object,
            property,
            false,
            p.question_dot_token().is_some(),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertPropertyAssignment
    fn convert_property_assignment(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let p = node.as_property_assignment();
        let name = p.name();
        let key = self.child(name)?;
        let value = self.child(p.initializer())?;
        let computed = has_computed_name(Some(name));
        Ok(self.property(loc, key, value, PropertyKind::Init, computed, false))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertRestType
    fn convert_rest_type(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let array_type = self.child(node.as_rest_type_node().type_())?;
        Ok(self.alloc(loc, NodeKind::RestTypeExpr(RestTypeExpr { array_type })))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertQualifiedName
    fn convert_qualified_name(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let q = node.as_qualified_name();
        let object = self.child(q.left())?;
        let property = self.child(q.right())?;
        Ok(self.alloc(
            loc,
            NodeKind::MemberExpression(MemberExpression {
                object,
                property,
                computed: false,
                optional: false,
                on_optional_chain: false,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertReturnStatement
    fn convert_return_statement(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let argument = self.child(node.expression())?;
        Ok(self.alloc(loc, NodeKind::ReturnStatement(ReturnStatement { argument })))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertShorthandPropertyAssignment
    fn convert_shorthand_property_assignment(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let name = node.as_shorthand_property_assignment().name();
        let key = self.child(name)?;
        let value = self.child(name)?;
        Ok(self.property(loc, key, value, PropertyKind::Init, false, false))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertSpreadElement
    fn convert_spread_assignment(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let argument = self.child(node.expression())?;
        Ok(self.alloc(loc, NodeKind::SpreadElement(SpreadElement { argument })))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertSwitchStatement
    fn convert_switch_statement(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let s = node.as_switch_statement();
        let discriminant = self.child(s.expression())?;
        let cases = self.nodes(s.case_block().as_case_block().clauses())?;
        Ok(self.alloc(
            loc,
            NodeKind::SwitchStatement(SwitchStatement {
                discriminant,
                cases,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertTaggedTemplateExpression
    fn convert_tagged_template_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let t = node.as_tagged_template_expression();
        let tag = self.child(t.tag())?;
        let quasi = self.child(t.template())?;
        let type_arguments = self.children_as_types(t.type_arguments())?;
        Ok(self.alloc(
            loc,
            NodeKind::TaggedTemplateExpression(TaggedTemplateExpression {
                tag,
                quasi,
                type_arguments,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertTemplateExpression
    fn convert_template_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let t = node.as_template_expression();
        let mut quasis = Vec::new();
        quasis.push(required(self.child(t.head())?));
        let mut expressions = Vec::new();
        for &span in t.template_spans().nodes() {
            let s = span.as_template_span();
            expressions.push(required(self.child(s.expression())?));
            quasis.push(required(self.child(s.literal())?));
        }
        let literal = self.ast.make_template_literal(expressions, quasis);
        Ok(self.alloc(loc, NodeKind::TemplateLiteral(Box::new(literal))))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertTemplateLiteralType
    fn convert_template_literal_type(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let t = node.as_template_literal_type_node();
        let mut quasis = Vec::new();
        quasis.push(required(self.child(t.head())?));
        let mut expressions = Vec::new();
        for &span in t.template_spans().nodes() {
            let s = span.as_template_literal_type_span();
            expressions.push(required(self.child_as_type(s.type_())?));
            quasis.push(required(self.child(s.literal())?));
        }
        let literal = self.ast.make_template_literal_type(expressions, quasis);
        Ok(self.alloc(loc, NodeKind::TemplateLiteralTypeExpr(Box::new(literal))))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertTryStatement
    fn convert_try_statement(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let t = node.as_try_statement();
        let block = self.child(t.try_block())?;
        let handler = self.child(t.catch_clause())?;
        let finalizer = self.child(t.finally_block())?;
        let stmt = self
            .ast
            .make_try_statement(block, handler, Vec::new(), finalizer);
        Ok(self.alloc(loc, NodeKind::TryStatement(Box::new(stmt))))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertTypeAliasDeclaration
    fn convert_type_alias_declaration(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let t = node.as_type_alias_declaration();
        let name = self.child(t.name())?;
        let type_parameters = self.nodes(node.type_parameters())?;
        let definition = self.child_as_type(t.type_())?;
        let decl = self.alloc(
            loc,
            NodeKind::TypeAliasDeclaration(TypeAliasDeclaration {
                name,
                type_parameters,
                definition,
            }),
        );
        Ok(self.fix_exports(loc, decl))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertTypeLiteral
    fn convert_type_literal(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let body = self.nodes(node.members())?;
        Ok(self.alloc(loc, NodeKind::InterfaceTypeExpr(InterfaceTypeExpr { body })))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertTypeParameter
    fn convert_type_parameter(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let t = node.as_type_parameter_declaration();
        let id = self.child(t.name())?;
        let bound = self.child_as_type(t.constraint())?;
        let default = self.child_as_type(t.default_type())?;
        Ok(self.alloc(
            loc,
            NodeKind::TypeParameter(TypeParameter { id, bound, default }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertTypePredicate
    fn convert_type_predicate(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let t = node.as_type_predicate_node();
        let expression = self.child_as_type(t.parameter_name())?;
        let type_ = self.child_as_type(t.type_())?;
        Ok(self.alloc(
            loc,
            NodeKind::PredicateTypeExpr(PredicateTypeExpr {
                expression,
                type_,
                has_asserts_keyword: t.asserts_modifier().is_some(),
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertTypeQuery
    fn convert_type_query(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let expression = self.child_as_type(node.as_type_query_node().expr_name())?;
        Ok(self.alloc(loc, NodeKind::TypeofTypeExpr(TypeofTypeExpr { expression })))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertVariableDeclaration
    fn convert_variable_declaration(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let v = node.as_variable_declaration();
        let id = self.child(v.name())?;
        let init = self.child(v.initializer())?;
        let type_annotation = self.child_as_type(v.type_())?;
        let flags = DeclarationFlags::get(
            DeclarationFlags::DEFINITE_ASSIGNMENT_ASSERTION,
            v.exclamation_token().is_some(),
        );
        Ok(self.alloc(
            loc,
            NodeKind::VariableDeclarator(VariableDeclarator {
                id,
                init,
                type_annotation,
                flags,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertVariableDeclarationList
    fn convert_variable_declaration_list(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let kind = self.declaration_kind(node);
        let declarations = self.variable_declarations(node)?;
        Ok(self.alloc(
            loc,
            NodeKind::VariableDeclaration(VariableDeclaration {
                kind,
                declarations,
                has_declare_keyword: false,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertVariableStatement
    fn convert_variable_statement(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let list = node.as_variable_statement().declaration_list();
        let kind = self.declaration_kind(list);
        let declarations = self.variable_declarations(list)?;
        let has_declare_keyword = has_modifier(node, Kind::DeclareKeyword);
        let decl = self.alloc(
            loc,
            NodeKind::VariableDeclaration(VariableDeclaration {
                kind,
                declarations,
                has_declare_keyword,
            }),
        );
        Ok(self.fix_exports(loc, decl))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertWhileStatement
    fn convert_while_statement(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let w = node.as_while_statement();
        let test = self.child(w.expression())?;
        let body = self.child(w.statement())?;
        Ok(self.alloc(loc, NodeKind::WhileStatement(WhileStatement { body, test })))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertWithStatement
    fn convert_with_statement(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let w = node.as_with_statement();
        let object = self.child(w.expression())?;
        let body = self.child(w.statement())?;
        Ok(self.alloc(loc, NodeKind::WithStatement(WithStatement { object, body })))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertYieldExpression
    fn convert_yield_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let y = node.as_yield_expression();
        let argument = self.child(y.expression())?;
        Ok(self.alloc(
            loc,
            NodeKind::YieldExpression(YieldExpression {
                argument,
                delegating: y.asterisk_token().is_some(),
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertStaticInitializerBlock
    fn convert_class_static_block_declaration(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let body = node.as_class_static_block_declaration().body();
        let statements = self.nodes(body.statements())?;
        let block = self.alloc(
            loc,
            NodeKind::BlockStatement(BlockStatement { body: statements }),
        );
        Ok(self.alloc(
            loc,
            NodeKind::StaticInitializer(Box::new(StaticInitializer {
                base: MemberDefinition {
                    flags: DeclarationFlags::STATIC,
                    key: None,
                    value: Some(block),
                    decorators: Vec::new(),
                },
            })),
        ))
    }

    pub(super) fn source_file(
        &mut self,
        file: P<Node>,
        statements: &'static [P<Node>],
    ) -> Res<NodeId> {
        self.enter()?;
        let loc = self.loc(file);
        let body = self.nodes(statements)?;
        let source_type = Some(self.constant("module"));
        self.leave();
        Ok(self.alloc(
            loc,
            NodeKind::Program(Box::new(Program { body, source_type })),
        ))
    }

    fn literal(&mut self, loc: LocId, kind: LiteralKind, value: LiteralValue) -> NodeId {
        let literal = self.ast.make_literal(loc, kind, value);
        self.alloc(loc, NodeKind::Literal(literal))
    }

    /// tsrs gives the name as written, without the extra underscore that TypeScript 5.9 put in
    /// front of names starting with two underscores, which Java removed again.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertIdentifier
    fn identifier(&mut self, node: P<Node>, loc: LocId) -> NodeId {
        let source = self.ast.loc(loc).source;
        let name = self.js_str(node.text(), source);
        self.alloc(loc, NodeKind::Identifier(Identifier { name }))
    }

    /// An `Identifier` for an identifier or string literal, otherwise `None`.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertNodeAsIdentifier
    fn node_as_identifier(&mut self, node: P<Node>) -> Res<Option<NodeId>> {
        let loc = self.loc(node);
        Ok(match node.kind() {
            Kind::Identifier => Some(self.identifier(node, loc)),
            Kind::StringLiteral => {
                let name = self.js_str(node.text(), None);
                Some(self.alloc(loc, NodeKind::Identifier(Identifier { name })))
            }
            _ => None,
        })
    }

    fn member(
        &mut self,
        loc: LocId,
        object: Option<NodeId>,
        property: Option<NodeId>,
        computed: bool,
        optional: bool,
    ) -> NodeId {
        let on_optional_chain = self.ast.is_on_optional_chain(optional, object);
        self.alloc(
            loc,
            NodeKind::MemberExpression(MemberExpression {
                object,
                property,
                computed,
                optional,
                on_optional_chain,
            }),
        )
    }

    fn unary(&mut self, node: P<Node>, loc: LocId, op: &'static str) -> Res<NodeId> {
        let operator = self.constant(op);
        let argument = self.child(node.expression())?;
        Ok(self.alloc(
            loc,
            NodeKind::UnaryExpression(UnaryExpression {
                operator,
                argument,
                prefix: true,
            }),
        ))
    }

    fn property(
        &mut self,
        loc: LocId,
        key: Option<NodeId>,
        value: Option<NodeId>,
        kind: PropertyKind,
        computed: bool,
        method: bool,
    ) -> NodeId {
        let property = self.ast.make_property(key, value, kind, computed, method);
        self.alloc(loc, NodeKind::Property(Box::new(property)))
    }

    fn block(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let body = self.nodes(node.statements())?;
        Ok(self.alloc(loc, NodeKind::BlockStatement(BlockStatement { body })))
    }

    /// `typeName` with `typeArguments` if there are any valid ones.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertTypeReference
    fn generic_type(
        &mut self,
        loc: LocId,
        type_name: Option<NodeId>,
        args: Option<P<NodeList>>,
    ) -> Res<Option<NodeId>> {
        let type_arguments = self.children_as_types(args)?;
        if type_arguments.is_empty() {
            return Ok(type_name);
        }
        Ok(Some(self.alloc(
            loc,
            NodeKind::GenericTypeExpr(GenericTypeExpr {
                type_name,
                type_arguments,
            }),
        )))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertExpressionWithTypeArguments
    fn with_type_arguments(
        &mut self,
        loc: LocId,
        expression: Option<NodeId>,
        args: Option<P<NodeList>>,
    ) -> Res<Option<NodeId>> {
        let type_arguments = self.children_as_types(args)?;
        if type_arguments.is_empty() {
            return Ok(expression);
        }
        Ok(Some(self.alloc(
            loc,
            NodeKind::ExpressionWithTypeArguments(ExpressionWithTypeArguments {
                expression,
                type_arguments,
            }),
        )))
    }

    /// Converts an element of a heritage clause. TypeScript 7 parses class `implements` and
    /// interface `extends` elements as `TypeReference`s (with an entity name), TypeScript 5.9 as
    /// `ExpressionWithTypeArguments` (with an expression), which Java expects.
    fn heritage_element(&mut self, node: P<Node>) -> Res<Option<NodeId>> {
        if node.kind() != Kind::TypeReference {
            return self.node(node);
        }
        self.enter()?;
        let loc = self.loc(node);
        let r = self.heritage_reference(node, loc);
        self.leave();
        r
    }

    fn heritage_reference(&mut self, node: P<Node>, loc: LocId) -> Res<Option<NodeId>> {
        let r = node.as_type_reference_node();
        let expression = self.entity_name_as_expression(r.type_name())?;
        self.with_type_arguments(loc, expression, r.type_arguments())
    }

    /// Converts an entity name as the expression TypeScript 5.9 parsed it as: a `QualifiedName`
    /// as a `PropertyAccessExpression`.
    fn entity_name_as_expression(&mut self, node: P<Node>) -> Res<Option<NodeId>> {
        if node.kind() != Kind::QualifiedName {
            return self.node(node);
        }
        self.enter()?;
        let loc = self.loc(node);
        let q = node.as_qualified_name();
        let r = self.entity_name_as_expression(q.left()).and_then(|object| {
            let property = self.child(q.right())?;
            Ok(Some(self.member(loc, object, property, false, false)))
        });
        self.leave();
        r
    }

    /// The type of a heritage clause element (see [`Self::heritage_element`]).
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertSuperInterfaceClause
    fn super_interfaces(&mut self, supers: &[P<Node>]) -> Res<Vec<NodeId>> {
        let mut result = Vec::new();
        for &t in supers {
            let (expression, args) = if t.kind() == Kind::TypeReference {
                let r = t.as_type_reference_node();
                (
                    self.entity_name_as_expression(r.type_name())?,
                    r.type_arguments(),
                )
            } else {
                let e = t.as_expression_with_type_arguments();
                (self.child(e.expression())?, e.type_arguments())
            };
            let Some(object_type) = self.as_type(expression) else {
                continue;
            };
            let type_arguments = self.children_as_types(args)?;
            if type_arguments.is_empty() {
                result.push(object_type);
            } else {
                let loc = self.loc(t);
                result.push(self.alloc(
                    loc,
                    NodeKind::GenericTypeExpr(GenericTypeExpr {
                        type_name: Some(object_type),
                        type_arguments,
                    }),
                ));
            }
        }
        Ok(result)
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertArrayBindingPattern
    fn array_binding_pattern(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let mut elements = Vec::new();
        for &element in node.elements() {
            let elt_loc = self.loc(element);
            // TypeScript 7 represents holes as empty binding elements, TypeScript 5.9 as
            // `OmittedExpression`s; Java reads neither's (absent) children.
            let (name, initializer, rest) = match element.kind() {
                Kind::BindingElement => {
                    let b = element.as_binding_element();
                    (b.name(), b.initializer(), b.dot_dot_dot_token().is_some())
                }
                _ => (None, None, false),
            };
            let mut converted = self.child(name)?;
            if let Some(init) = initializer {
                let right = required(self.child(init)?);
                converted = Some(self.assignment_pattern(elt_loc, required(converted), right));
            } else if rest {
                converted = Some(self.alloc(
                    elt_loc,
                    NodeKind::RestElement(RestElement {
                        argument: converted,
                    }),
                ));
            }
            elements.push(converted);
        }
        let pattern = self.ast.make_array_pattern(elements);
        Ok(self.alloc(loc, NodeKind::ArrayPattern(Box::new(pattern))))
    }

    fn assignment_pattern(&mut self, loc: LocId, left: NodeId, right: NodeId) -> NodeId {
        let operator = self.constant("=");
        self.alloc(
            loc,
            NodeKind::AssignmentPattern(ABinaryExpression {
                operator,
                left,
                right,
            }),
        )
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertObjectBindingPattern
    fn object_binding_pattern(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let mut properties = Vec::new();
        for &element in node.elements() {
            let b = element.as_binding_element();
            let elt_loc = self.loc(element);
            let key = match b.property_name() {
                Some(p) => self.child(p)?,
                None => self.child(b.name())?,
            };
            let value = if b.dot_dot_dot_token().is_some() {
                Some(self.alloc(
                    elt_loc,
                    NodeKind::RestElement(RestElement { argument: key }),
                ))
            } else if let Some(init) = b.initializer() {
                let left = required(self.child(b.name())?);
                let right = required(self.child(init)?);
                Some(self.assignment_pattern(elt_loc, left, right))
            } else {
                self.child(b.name())?
            };
            let computed = has_computed_name(b.property_name());
            properties.push(self.property(
                elt_loc,
                key,
                value,
                PropertyKind::Init,
                computed,
                false,
            ));
        }
        let pattern = self.ast.make_object_pattern(properties);
        Ok(self.alloc(loc, NodeKind::ObjectPattern(Box::new(pattern))))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertObjectLiteralExpression
    fn object_literal(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let mut properties = Vec::new();
        for e in self.nodes(node.properties())? {
            let e_loc = self.ast.node(e).loc;
            let property = match self.ast.kind(e) {
                NodeKind::SpreadElement(_) => {
                    self.property(e_loc, None, Some(e), PropertyKind::Init, false, false)
                }
                NodeKind::MethodDefinition(md) => {
                    let kind = match md.kind {
                        MethodKind::Get => PropertyKind::Get,
                        MethodKind::Set => PropertyKind::Set,
                        _ => PropertyKind::Init,
                    };
                    let (key, value, computed) =
                        (md.base.key, md.base.value, md.base.is_computed());
                    self.property(e_loc, key, value, kind, computed, true)
                }
                _ => e,
            };
            properties.push(property);
        }
        Ok(self.alloc(
            loc,
            NodeKind::ObjectExpression(ObjectExpression { properties }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertArrowFunction
    fn arrow_function(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let params = self.parameters(node)?;
        let body = self.child(node.body())?;
        let is_async = has_modifier(node, Kind::AsyncKeyword);
        let type_parameters = self.nodes(node.type_parameters())?;
        let parameter_types = self.parameter_types(node)?;
        let return_type = self.child_as_type(node.type_node())?;
        let mut function = self.ast.make_function(params);
        function.body = body;
        function.is_async = is_async;
        function.type_parameters = type_parameters;
        function.parameter_types = parameter_types;
        function.return_type = return_type;
        function.optional_parameter_indices = optional_parameter_indices(node);
        Ok(self.alloc(
            loc,
            NodeKind::ArrowFunctionExpression(Box::new(AFunctionExpression { function })),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertBinaryExpression
    fn binary_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let b = node.as_binary_expression();
        let left = self.child(b.left())?;
        let right = self.child(b.right())?;
        let operator = self
            .source_location(b.operator_token())
            .source
            .unwrap_or_default();
        let kind = match self.ast.text(operator) {
            "," => {
                // The operands' sequences are not reachable otherwise, so their lists are taken.
                let mut expressions = Vec::new();
                for operand in [left, right] {
                    let operand = required(operand);
                    match self.ast.get_mut::<SequenceExpression>(operand) {
                        Some(s) => expressions.append(&mut s.expressions),
                        None => expressions.push(operand),
                    }
                }
                NodeKind::SequenceExpression(SequenceExpression { expressions })
            }
            "||" | "&&" => NodeKind::LogicalExpression(ABinaryExpression {
                operator,
                left: required(left),
                right: required(right),
            }),
            "=" | "+=" | "-=" | "*=" | "**=" | "/=" | "%=" | "^=" | "&=" | "|=" | ">>=" | "<<="
            | ">>>=" | "??=" | "&&=" | "||=" => {
                let left = self.lvalue(required(left))?;
                NodeKind::AssignmentExpression(ABinaryExpression {
                    operator,
                    left,
                    right: required(right),
                })
            }
            _ => NodeKind::BinaryExpression(ABinaryExpression {
                operator,
                left: required(left),
                right: required(right),
            }),
        };
        Ok(self.alloc(loc, kind))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertCallExpression
    fn call_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let c = node.as_call_expression();
        let arguments = self.nodes(c.arguments())?;
        if !arguments.is_empty() && c.expression().kind() == Kind::ImportKeyword {
            return Ok(self.alloc(
                loc,
                NodeKind::DynamicImport(DynamicImport {
                    source: arguments.first().copied(),
                    attributes: arguments.get(1).copied(),
                }),
            ));
        }
        let callee = self.child(c.expression())?;
        let type_arguments = self.children_as_types(c.type_arguments())?;
        let optional = c.question_dot_token().is_some();
        let on_optional_chain = self.ast.is_on_optional_chain(optional, callee);
        Ok(self.alloc(
            loc,
            NodeKind::CallExpression(Box::new(InvokeExpression {
                callee,
                type_arguments,
                arguments,
                optional,
                on_optional_chain,
            })),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertNewExpression
    fn new_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let n = node.as_new_expression();
        let arguments = self.nodes(n.arguments())?;
        let type_arguments = self.children_as_types(n.type_arguments())?;
        let callee = self.child(n.expression())?;
        Ok(self.alloc(
            loc,
            NodeKind::NewExpression(Box::new(InvokeExpression {
                callee,
                type_arguments,
                arguments,
                optional: false,
                on_optional_chain: false,
            })),
        ))
    }

    /// A call, construct or index signature.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertCallSignature,
    // #convertConstructSignature and #convertIndexSignature
    fn signature(&mut self, node: P<Node>, loc: LocId, kind: MethodKind) -> Res<NodeId> {
        let function = self.implicit_function(node, loc)?;
        let flags = member_modifiers(node) | DeclarationFlags::ABSTRACT;
        Ok(self.method_definition(loc, flags, kind, None, function, Vec::new()))
    }

    fn method_definition(
        &mut self,
        loc: LocId,
        flags: i32,
        kind: MethodKind,
        key: Option<NodeId>,
        value: NodeId,
        parameter_fields: Vec<NodeId>,
    ) -> NodeId {
        self.alloc(
            loc,
            NodeKind::MethodDefinition(Box::new(MethodDefinition {
                base: MemberDefinition {
                    flags,
                    key,
                    value: Some(value),
                    decorators: Vec::new(),
                },
                kind,
                parameter_fields,
            })),
        )
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertClass
    #[allow(clippy::too_many_lines)]
    fn class(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let (name, type_parameters, heritage_clauses, members) =
            if node.kind() == Kind::ClassExpression {
                let c = node.as_class_expression();
                (
                    c.name(),
                    c.type_parameters(),
                    c.heritage_clauses(),
                    c.members(),
                )
            } else {
                let c = node.as_class_declaration();
                (
                    c.name(),
                    c.type_parameters(),
                    c.heritage_clauses(),
                    c.members(),
                )
            };
        let id = self.child(name)?;
        let type_parameters = self.nodes(type_parameters)?;
        let mut super_class = None;
        let mut super_interfaces = Vec::new();
        let l = *self.ast.loc(loc);
        let mut after_head = match id {
            None => l.start.offset + 5,
            Some(id) => self.ast.node_loc(id).end.unwrap_or_default().offset,
        };
        for &clause in heritage_clauses.slice() {
            let h = clause.as_heritage_clause();
            let supers = h.types().nodes();
            if h.token() == Kind::ExtendsKeyword {
                if let Some(&first) = supers.first() {
                    super_class = self.heritage_element(first)?;
                }
            } else {
                super_interfaces = self.super_interfaces(supers)?;
            }
            after_head =
                i32::try_from(self.utf16.get(source_offset(clause.end()))).unwrap_or(i32::MAX);
        }
        let head = self.substring(l.start.offset, after_head);
        let head_len = self.ast.text(head).len();
        let skipped = head_len + self.match_whitespace(after_head).len();
        let body_loc = self.ast.alloc_loc(l);
        self.advance(body_loc, skipped);
        let body = self.nodes(members)?;
        let body = self.alloc(body_loc, NodeKind::ClassBody(ClassBody { body }));
        let class = AClass {
            id,
            type_parameters,
            super_class,
            super_interfaces,
            body: Some(body),
            decorators: Vec::new(),
        };
        if node.kind() == Kind::ClassExpression {
            let expr = self.alloc(
                loc,
                NodeKind::ClassExpression(Box::new(ClassExpression { class })),
            );
            return Ok(self.fix_exports(loc, expr));
        }
        let has_declare_keyword = has_modifier(node, Kind::DeclareKeyword);
        let has_abstract_keyword = has_modifier(node, Kind::AbstractKeyword);
        let decorators = self.decorators(node)?;
        let class_decl = self.alloc(
            loc,
            NodeKind::ClassDeclaration(Box::new(ClassDeclaration {
                class: AClass {
                    decorators: decorators.clone(),
                    ..class
                },
                has_declare_keyword,
                has_abstract_keyword,
            })),
        );
        if !decorators.is_empty() {
            self.advance_until_after(loc, &decorators);
        }
        let exported = self.fix_exports(loc, class_decl);
        // Default-exported anonymous class declarations become class expressions.
        if exported != class_decl
            && self.ast.node_type(exported) == NodeType::ExportDefaultDeclaration
            && id.is_none()
        {
            let class = match self.ast.kind(class_decl) {
                NodeKind::ClassDeclaration(c) => c.class.clone(),
                _ => unreachable!("allocated as a class declaration above"),
            };
            let expr = self.alloc(
                loc,
                NodeKind::ClassExpression(Box::new(ClassExpression { class })),
            );
            let outer = self.ast.node(exported).loc;
            return Ok(self.alloc(
                outer,
                NodeKind::ExportDefaultDeclaration(ExportDefaultDeclaration {
                    declaration: Some(expr),
                }),
            ));
        }
        Ok(exported)
    }

    /// The decorators among the modifiers of `node`.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#getDecorators
    fn decorators(&mut self, node: P<Node>) -> Res<Vec<NodeId>> {
        let mut result = Vec::new();
        for &m in node.modifier_nodes() {
            if m.kind() == Kind::Decorator {
                result.extend(self.node(m)?);
            }
        }
        Ok(result)
    }

    fn decorator(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let expression = self.child(node.expression())?;
        Ok(self.alloc(loc, NodeKind::Decorator(Decorator { expression })))
    }

    /// The decorators of a parameter, or `None` if it has none.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#makeDecoratorList
    fn decorator_list(&mut self, param: P<Node>) -> Res<Option<NodeId>> {
        let mut decorators = Vec::new();
        let mut range = None;
        for &m in param.modifier_nodes() {
            if m.kind() == Kind::Decorator {
                let loc = self.loc(m);
                decorators.push(self.decorator(m, loc)?);
                let l = *self.ast.loc(loc);
                let start = range.map_or(l.start, |(start, _)| start);
                range = Some((start, l.end.unwrap_or_default()));
            }
        }
        let Some((start, end)) = range else {
            return Ok(None);
        };
        let loc = self.source_range(start, end);
        Ok(Some(self.alloc(
            loc,
            NodeKind::DecoratorList(DecoratorList { decorators }),
        )))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertParameterDecorators
    fn parameter_decorators(&mut self, function: P<Node>) -> Res<Vec<Option<NodeId>>> {
        proper_parameters(function)
            .iter()
            .map(|&p| self.decorator_list(p))
            .collect()
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertConstructor
    fn constructor(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let mut flags = member_modifiers(node);
        let is_computed = has_computed_name(node.name());
        let is_static = flags & DeclarationFlags::STATIC != 0;
        if is_computed {
            flags |= DeclarationFlags::COMPUTED;
        }
        // TypeScript parses static methods named `constructor` and methods with the computed name
        // `constructor` as constructors.
        let kind = if is_static || is_computed {
            MethodKind::Method
        } else {
            MethodKind::Constructor
        };
        let key = if is_computed {
            self.child(node.name().and_then(|n| n.expression()))?
        } else {
            let name = self.constant("constructor").into();
            Some(self.alloc(loc, NodeKind::Identifier(Identifier { name })))
        };
        let params = self.parameters(node)?;
        let parameter_types = self.parameter_types(node)?;
        let parameter_decorators = self.parameter_decorators(node)?;
        let body = self.child(node.body())?;
        let mut function = self.ast.make_function(params);
        function.body = body;
        function.parameter_types = parameter_types;
        function.parameter_decorators = parameter_decorators;
        function.optional_parameter_indices = optional_parameter_indices(node);
        let value = self.alloc(
            loc,
            NodeKind::FunctionExpression(Box::new(AFunctionExpression { function })),
        );
        let parameter_fields = self.parameter_fields(node);
        Ok(self.method_definition(loc, flags, kind, key, value, parameter_fields))
    }

    /// The fields declared by the parameters of a constructor. They are synthetic and contain none
    /// of the parameter's nodes: the QL library takes their name and type annotation from the
    /// parameter.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertParameterFields
    fn parameter_fields(&mut self, function: P<Node>) -> Vec<NodeId> {
        let mut result = Vec::new();
        for (index, &param) in proper_parameters(function).iter().enumerate() {
            let flags = member_modifiers(param);
            if flags == DeclarationFlags::NONE {
                continue;
            }
            let mut loc = self.source_location(param);
            if param.initializer().is_some() {
                // The field's range does not include the default value.
                let end_node = param.type_node().or_else(|| param.name());
                if let Some(end_node) = end_node {
                    let end = self.source_location(end_node).end.unwrap_or_default();
                    loc.end = Some(end);
                    loc.source = Some(self.substring(loc.start.offset, end.offset));
                }
            }
            let loc = self.ast.alloc_loc(loc);
            result.push(self.alloc(
                loc,
                NodeKind::FieldDefinition(Box::new(FieldDefinition {
                    base: MemberDefinition {
                        flags,
                        key: None,
                        value: None,
                        decorators: Vec::new(),
                    },
                    type_annotation: None,
                    field_parameter_index: to_i32(index),
                })),
            ));
        }
        result
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertParameter
    fn parameter(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let p = node.as_parameter_declaration();
        // Type annotations are converted by `parameter_types`.
        let name = self.child(p.name())?;
        if p.dot_dot_dot_token().is_some() {
            return Ok(self.alloc(loc, NodeKind::RestElement(RestElement { argument: name })));
        }
        if let Some(init) = p.initializer() {
            let right = required(self.child(init)?);
            return Ok(self.assignment_pattern(loc, required(name), right));
        }
        Ok(required(name))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertParameters
    fn parameters(&mut self, function: P<Node>) -> Res<Vec<NodeId>> {
        self.nodes(proper_parameters(function))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertParameterTypes
    fn parameter_types(&mut self, function: P<Node>) -> Res<Vec<Option<NodeId>>> {
        proper_parameters(function)
            .iter()
            .map(|&p| self.child_as_type(p.type_node()))
            .collect()
    }

    /// The type of the `this` parameter of `function`, if it has one.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertThisParameterType
    fn this_parameter_type(&mut self, function: P<Node>) -> Res<Option<NodeId>> {
        match function.parameters() {
            [first, ..] if is_this_parameter(*first) => self.child_as_type(first.type_node()),
            _ => Ok(None),
        }
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertFunctionDeclaration
    fn function_declaration(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let params = self.parameters(node)?;
        let Some(id) = self.child(node.name())? else {
            // Anonymous function declarations of default exports become function expressions.
            let function = self.function_expression(node, loc)?;
            return Ok(self.fix_exports(loc, function));
        };
        let body = self.child(node.body())?;
        let generator = has_asterisk(node);
        let is_async = has_modifier(node, Kind::AsyncKeyword);
        let has_declare_keyword = has_modifier(node, Kind::DeclareKeyword);
        let parameter_types = self.parameter_types(node)?;
        let type_parameters = self.nodes(node.type_parameters())?;
        let return_type = self.child_as_type(node.type_node())?;
        let this_parameter_type = self.this_parameter_type(node)?;
        let mut function = self.ast.make_function(params);
        function.id = Some(id);
        function.body = body;
        function.generator = generator;
        function.is_async = is_async;
        function.type_parameters = type_parameters;
        function.parameter_types = parameter_types;
        function.return_type = return_type;
        function.this_parameter_type = this_parameter_type;
        function.optional_parameter_indices = optional_parameter_indices(node);
        let decl = self.alloc(
            loc,
            NodeKind::FunctionDeclaration(Box::new(FunctionDeclaration {
                function,
                has_declare_keyword,
            })),
        );
        Ok(self.fix_exports(loc, decl))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertFunctionExpression
    fn function_expression(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let id = self.child(node.name())?;
        let params = self.parameters(node)?;
        let body = self.child(node.body())?;
        let generator = has_asterisk(node);
        let is_async = has_modifier(node, Kind::AsyncKeyword);
        let parameter_types = self.parameter_types(node)?;
        let parameter_decorators = self.parameter_decorators(node)?;
        let return_type = self.child_as_type(node.type_node())?;
        let this_parameter_type = self.this_parameter_type(node)?;
        let type_parameters = self.nodes(node.type_parameters())?;
        let mut function = self.ast.make_function(params);
        function.id = id;
        function.body = body;
        function.generator = generator;
        function.is_async = is_async;
        function.type_parameters = type_parameters;
        function.parameter_types = parameter_types;
        function.parameter_decorators = parameter_decorators;
        function.return_type = return_type;
        function.this_parameter_type = this_parameter_type;
        function.optional_parameter_indices = optional_parameter_indices(node);
        Ok(self.alloc(
            loc,
            NodeKind::FunctionExpression(Box::new(AFunctionExpression { function })),
        ))
    }

    /// The function of a method, accessor, signature or function type, which has the location of
    /// that node.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertImplicitFunction
    fn implicit_function(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let return_type = self.child_as_type(node.type_node())?;
        let parameter_types = self.parameter_types(node)?;
        let parameter_decorators = self.parameter_decorators(node)?;
        let type_parameters = self.nodes(node.type_parameters())?;
        let this_parameter_type = self.this_parameter_type(node)?;
        let params = self.parameters(node)?;
        let body = self.child(node.body())?;
        let mut function = self.ast.make_function(params);
        function.body = body;
        function.generator = has_asterisk(node);
        function.is_async = has_modifier(node, Kind::AsyncKeyword);
        function.type_parameters = type_parameters;
        function.parameter_types = parameter_types;
        function.parameter_decorators = parameter_decorators;
        function.return_type = return_type;
        function.this_parameter_type = this_parameter_type;
        function.optional_parameter_indices = optional_parameter_indices(node);
        Ok(self.alloc(
            loc,
            NodeKind::FunctionExpression(Box::new(AFunctionExpression { function })),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertMethodDeclaration
    fn method_declaration(&mut self, node: P<Node>, loc: LocId, kind: MethodKind) -> Res<NodeId> {
        let mut flags = member_modifiers(node);
        if has_computed_name(node.name()) {
            flags |= DeclarationFlags::COMPUTED;
        }
        if node.kind() == Kind::MethodSignature {
            flags |= DeclarationFlags::ABSTRACT;
        }
        let function = self.implicit_function(node, loc)?;
        let key = self.child(node.name())?;
        let method = self.method_definition(loc, flags, kind, key, function, Vec::new());
        self.add_member_decorators(node, loc, method)?;
        Ok(method)
    }

    /// Adds the decorators of `node` to its member definition `member` and moves the start of its
    /// location after them.
    fn add_member_decorators(&mut self, node: P<Node>, loc: LocId, member: NodeId) -> Res<()> {
        let decorators = self.decorators(node)?;
        if !decorators.is_empty() {
            if let Some(m) = self.ast.get_mut::<MemberDefinition>(member) {
                m.decorators.extend(&decorators);
            }
            self.advance_until_after(loc, &decorators);
        }
        Ok(())
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertPropertyDeclaration
    fn property_declaration(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let mut flags = member_modifiers(node);
        let name = node.name();
        if has_computed_name(name) {
            flags |= DeclarationFlags::COMPUTED;
        }
        if node.kind() == Kind::PropertySignature {
            flags |= DeclarationFlags::ABSTRACT;
        }
        // TypeScript 7 merged `questionToken` and `exclamationToken` into `postfixToken`.
        match node.postfix_token().map(|t| t.kind()) {
            Some(Kind::QuestionToken) => flags |= DeclarationFlags::OPTIONAL,
            Some(_) => flags |= DeclarationFlags::DEFINITE_ASSIGNMENT_ASSERTION,
            None => {}
        }
        if has_modifier(node, Kind::DeclareKeyword) {
            flags |= DeclarationFlags::DECLARE_KEYWORD;
        }
        let key = self.child(name)?;
        let value = self.child(node.initializer())?;
        let type_annotation = self.child_as_type(node.type_node())?;
        let field = self.alloc(
            loc,
            NodeKind::FieldDefinition(Box::new(FieldDefinition {
                base: MemberDefinition {
                    flags,
                    key,
                    value,
                    decorators: Vec::new(),
                },
                type_annotation,
                field_parameter_index: -1,
            })),
        );
        self.add_member_decorators(node, loc, field)?;
        Ok(field)
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertEnumDeclaration
    fn enum_declaration(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let is_const = has_modifier(node, Kind::ConstKeyword);
        let has_declare_keyword = has_modifier(node, Kind::DeclareKeyword);
        let decorators = self.decorators(node)?;
        let id = self.child(node.name())?;
        let members = self.nodes(node.members())?;
        let decl = self.alloc(
            loc,
            NodeKind::EnumDeclaration(Box::new(EnumDeclaration {
                is_const,
                has_declare_keyword,
                decorators: decorators.clone(),
                id,
                members,
            })),
        );
        self.advance_until_after(loc, &decorators);
        Ok(self.fix_exports(loc, decl))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertExportDeclaration
    fn export_declaration(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let e = node.as_export_declaration();
        let source = self.module_specifier(node, e.module_specifier())?;
        let attributes = self.child(e.attributes())?;
        let Some(clause) = e.export_clause() else {
            return Ok(self.alloc(
                loc,
                NodeKind::ExportAllDeclaration(ExportAllDeclaration { source, attributes }),
            ));
        };
        let specifiers = if clause.kind() == Kind::NamespaceExport {
            self.child(clause)?.into_iter().collect()
        } else {
            self.nodes(clause.elements())?
        };
        Ok(self.alloc(
            loc,
            NodeKind::ExportNamedDeclaration(Box::new(ExportNamedDeclaration {
                declaration: None,
                specifiers,
                source,
                attributes,
                has_type_keyword: e.is_type_only(),
            })),
        ))
    }

    /// The module specifier of an import or export declaration, which must be a literal. The
    /// TypeScript parser accepts any expression; a later compiler stage, which the extractor does
    /// not run, reports the error.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#tryConvertChild
    fn module_specifier(
        &mut self,
        decl: P<Node>,
        specifier: Option<P<Node>>,
    ) -> Res<Option<NodeId>> {
        let source = self.child(specifier)?;
        if let Some(s) = source
            && self.ast.node_type(s) != NodeType::Literal
        {
            return Err(self.unsupported(decl, "Unsupported TypeScript syntax"));
        }
        Ok(source)
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertImportDeclaration
    fn import_declaration(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let i = node.as_import_declaration();
        let source = self.module_specifier(node, Some(i.module_specifier()))?;
        let attributes = self.child(i.attributes())?;
        let mut specifiers = Vec::new();
        let mut phase_modifier = ImportPhaseModifier::None;
        if let Some(clause) = i.import_clause() {
            let c = clause.as_import_clause();
            if c.name().is_some() {
                specifiers.extend(self.node(clause)?);
            }
            if let Some(bindings) = c.named_bindings() {
                if bindings.kind() == Kind::NamespaceImport {
                    specifiers.extend(self.node(bindings)?);
                } else {
                    specifiers.extend(self.nodes(bindings.elements())?);
                }
            }
            phase_modifier = match c.phase_modifier() {
                Kind::DeferKeyword => ImportPhaseModifier::Defer,
                Kind::TypeKeyword => ImportPhaseModifier::Type,
                _ => ImportPhaseModifier::None,
            };
        }
        Ok(self.alloc(
            loc,
            NodeKind::ImportDeclaration(Box::new(ImportDeclaration {
                specifiers,
                source,
                attributes,
                phase_modifier,
            })),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertImportAttributes
    fn import_attributes(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let properties = self.nodes(node.as_import_attributes().attributes())?;
        // Skip the `with` or `assert` keyword.
        let source = self.ast.text(self.ast.loc(loc).source.unwrap_or_default());
        let skipped = keyword_and_whitespace(source, "assert")
            .or_else(|| keyword_and_whitespace(source, "with"));
        if let Some(skipped) = skipped {
            self.advance(loc, skipped);
        }
        Ok(self.alloc(
            loc,
            NodeKind::ObjectExpression(ObjectExpression { properties }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertImportType
    fn import_type(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        // `import("./foo").bar.Baz` is a qualified name with the import as its root in TypeScript,
        // but `ImportTypeExpr` is only `import("./foo")` here, with member accesses around it. A
        // `typeof import("foo")` becomes a `TypeofTypeExpr`.
        let i = node.as_import_type_node();
        let l = *self.ast.loc(loc);
        let source = self.ast.text(l.source.unwrap_or_default());
        let mut import_start = l.start;
        let mut import_end = l.end.unwrap_or_default();
        let is_typeof = i.is_type_of();
        if is_typeof && let Some(n) = keyword_and_whitespace(source, "typeof") {
            import_start = Self::advance_pos(import_start, &source[..n]);
        }
        let Some(path) = self.child_as_type(i.argument())? else {
            return Err(self.unsupported(node, "Unsupported syntax in import"));
        };
        // The closing parenthesis of `import(path)`, after whitespace.
        let path_end = self.ast.node_loc(path).end.unwrap_or_default();
        let source = self.ast.text(l.source.unwrap_or_default());
        let after_path = &source[super::utf16_prefix(
            source,
            usize::try_from(path_end.offset - l.start.offset).unwrap_or(0),
        )..];
        // `^WHITESPACE_CHAR*\)`, backtracking into comments for a `)` like Java.
        if let Some(ws) = java_whitespace_first(after_path, |ws| after_path[ws..].starts_with(')'))
        {
            import_end = Self::advance_pos(path_end, &after_path[..=ws]);
        }
        let import_loc = self.source_range(import_start, import_end);
        let import = self.alloc(
            import_loc,
            NodeKind::ImportTypeExpr(ImportTypeExpr { path: Some(path) }),
        );
        let type_name = self.qualified_type_access(import, i.qualifier())?;
        if is_typeof {
            return Ok(self.alloc(
                loc,
                NodeKind::TypeofTypeExpr(TypeofTypeExpr {
                    expression: Some(type_name),
                }),
            ));
        }
        Ok(self
            .generic_type(loc, Some(type_name), i.type_arguments())?
            .unwrap_or(type_name))
    }

    /// The member accesses of the qualified name `node` on `root`: `a.b.c` becomes `root.a.b.c`.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#buildQualifiedTypeAccess
    fn qualified_type_access(&mut self, root: NodeId, node: Option<P<Node>>) -> Res<NodeId> {
        let Some(node) = node else {
            return Ok(root);
        };
        self.enter()?;
        let r = match node.kind() {
            Kind::Identifier => {
                let name_loc = self.loc(node);
                Ok((root, Some(self.identifier(node, name_loc))))
            }
            Kind::QualifiedName => {
                let q = node.as_qualified_name();
                self.qualified_type_access(root, Some(q.left()))
                    .and_then(|base| Ok((base, self.child(q.right())?)))
            }
            _ => Err(self.unsupported(node, "Unsupported syntax in import type")),
        };
        self.leave();
        let (base, name) = r?;
        let loc = self.loc(node);
        Ok(self.alloc(
            loc,
            NodeKind::MemberExpression(MemberExpression {
                object: Some(base),
                property: name,
                computed: false,
                optional: false,
                on_optional_chain: false,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertInterfaceDeclaration
    fn interface_declaration(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let d = node.as_interface_declaration();
        let name = self.child(d.name())?;
        let type_parameters = self.nodes(d.type_parameters())?;
        let body = self.nodes(d.members())?;
        let mut super_interfaces = Vec::new();
        for &clause in d.heritage_clauses().slice() {
            let h = clause.as_heritage_clause();
            if h.token() == Kind::ExtendsKeyword {
                super_interfaces = self.super_interfaces(h.types().nodes())?;
                break;
            }
        }
        let decl = self.alloc(
            loc,
            NodeKind::InterfaceDeclaration(Box::new(InterfaceDeclaration {
                name,
                type_parameters,
                super_interfaces,
                body,
            })),
        );
        Ok(self.fix_exports(loc, decl))
    }

    /// Converts a JSX tag or attribute name.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertJSXName
    fn jsx_name(&mut self, e: Option<NodeId>) -> Option<NodeId> {
        let e = e?;
        let loc = self.ast.node(e).loc;
        let kind = match self.ast.kind(e) {
            NodeKind::Identifier(id) => NodeKind::JSXIdentifier(id.clone()),
            NodeKind::MemberExpression(m) => {
                let (object, property) = (m.object, m.property);
                let object = self.jsx_name(object);
                let property = self.jsx_name(property);
                if let Some(p) = property
                    && self.ast.node_type(p) != NodeType::JSXIdentifier
                {
                    class_cast(self.ast.node_type(p), "com.semmle.js.ast.jsx.JSXIdentifier");
                }
                NodeKind::JSXMemberExpression(JSXMemberExpression { object, property })
            }
            NodeKind::ThisExpression(_) => NodeKind::JSXThisExpr(ThisExpression),
            _ => {
                let ty = self.ast.node_type(e);
                if !ty.is(NodeClass::IJSXName) {
                    class_cast(ty, "com.semmle.js.ast.jsx.IJSXName");
                }
                return Some(e);
            }
        };
        Some(self.alloc(loc, kind))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertLiteralType
    fn literal_type(&mut self, node: P<Node>, loc: LocId) -> Res<Option<NodeId>> {
        let Some(mut literal) = self.child(node.as_literal_type_node().literal())? else {
            return Ok(None);
        };
        // A negated literal becomes a negative literal.
        if let NodeKind::UnaryExpression(u) = self.ast.kind(literal)
            && self.ast.text(u.operator) == "-"
            && let Some(arg) = u.argument
            && let NodeKind::Literal(arg) = self.ast.kind(arg)
        {
            let token_type = arg.token_type;
            let value = match arg.value {
                LiteralValue::Null => "null".to_string(),
                LiteralValue::Boolean(b) => b.to_string(),
                LiteralValue::Long(l) => l.to_string(),
                LiteralValue::Double(d) => double_to_string(d),
                LiteralValue::String(s) => self.ast.js_str(s).to_string_lossy().into_owned(),
            };
            let value = self.js_str(&format!("-{value}"), None);
            literal = self.literal(loc, token_type, LiteralValue::String(value));
        }
        if let NodeKind::TemplateLiteral(t) = self.ast.kind(literal) {
            // A literal type of a template literal without substitutions is a template literal type.
            let quasis = t.quasis.clone();
            let literal_loc = self.ast.node(literal).loc;
            let t = self.ast.make_template_literal_type(Vec::new(), quasis);
            return Ok(Some(self.alloc(
                literal_loc,
                NodeKind::TemplateLiteralTypeExpr(Box::new(t)),
            )));
        }
        Ok(Some(literal))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertMetaProperty
    fn meta_property(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let m = node.as_meta_property();
        let start = self.ast.loc(loc).start;
        let identifier = if m.keyword_token() == Kind::ImportKeyword {
            "import"
        } else {
            "new"
        };
        let len = to_i32(identifier.len());
        let end = codeql_js_ast::Position::new(start.line, start.column + len, start.offset + len);
        let text = self.constant(identifier);
        let meta_loc = self.ast.alloc_loc(SourceLocation::new(text, start, end));
        let meta = self.alloc(
            meta_loc,
            NodeKind::Identifier(Identifier { name: text.into() }),
        );
        let property = self.child(m.name())?;
        Ok(self.alloc(
            loc,
            NodeKind::MetaProperty(MetaProperty {
                meta: Some(meta),
                property,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertNamespaceDeclaration
    fn namespace_declaration(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        // In `namespace A.B`, TypeScript 5.9 marks `B` as nested and gives it no modifiers;
        // TypeScript 7 copies `export` and `declare` to it and does not always mark it.
        let nested = std::mem::take(&mut self.nested_namespace);
        let d = node.as_module_declaration();
        let name_node = self.child(d.name())?;
        let body_node = d.body();
        self.nested_namespace = body_node.is_some_and(|b| b.kind() == Kind::ModuleDeclaration);
        let b = self.child(body_node);
        self.nested_namespace = false;
        let b = b?;
        let body = match b.map(|b| self.ast.kind(b)) {
            Some(NodeKind::BlockStatement(block)) => block.body.iter().copied().map(Some).collect(),
            _ => vec![b],
        };
        if let Some(name) = name_node
            && self.ast.node_type(name) == NodeType::Literal
        {
            // `declare module "X" {...}`
            return Ok(self.alloc(
                loc,
                NodeKind::ExternalModuleDeclaration(ExternalModuleDeclaration {
                    name: Some(name),
                    body,
                }),
            ));
        }
        if d.keyword() == Kind::GlobalKeyword {
            // `declare global {...}`
            return Ok(self.alloc(
                loc,
                NodeKind::GlobalAugmentationDeclaration(GlobalAugmentationDeclaration { body }),
            ));
        }
        if let Some(name) = name_node
            && self.ast.node_type(name) != NodeType::Identifier
        {
            class_cast(self.ast.node_type(name), "com.semmle.js.ast.Identifier");
        }
        let is_instantiated = body.iter().any(|&s| self.is_instantiating(s));
        let has_declare_keyword = !nested && has_modifier(node, Kind::DeclareKeyword);
        let decl = self.alloc(
            loc,
            NodeKind::NamespaceDeclaration(NamespaceDeclaration {
                name: name_node,
                body,
                is_instantiated,
                has_declare_keyword,
            }),
        );
        if nested || node.flags().contains(NodeFlags::NestedNamespace) {
            // The nested namespace `B` of `namespace A.B` is implicitly exported.
            return Ok(self.alloc(
                loc,
                NodeKind::ExportNamedDeclaration(Box::new(ExportNamedDeclaration {
                    declaration: Some(decl),
                    specifiers: Vec::new(),
                    source: None,
                    attributes: None,
                    has_type_keyword: false,
                })),
            ));
        }
        Ok(self.fix_exports(loc, decl))
    }

    /// Whether `stmt` makes its namespace instantiated. Non-instantiated namespaces only contain
    /// interfaces, type aliases and other non-instantiated namespaces; TypeScript emits no code for
    /// them.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#isInstantiatingNamespaceMember
    fn is_instantiating(&self, stmt: Option<NodeId>) -> bool {
        let mut stmt = stmt;
        // `export` modifiers are ignored.
        while let Some(s) = stmt
            && let NodeKind::ExportNamedDeclaration(e) = self.ast.kind(s)
        {
            stmt = e.declaration;
        }
        match stmt.map(|s| self.ast.kind(s)) {
            Some(NodeKind::NamespaceDeclaration(n)) => n.is_instantiated,
            Some(NodeKind::InterfaceDeclaration(_) | NodeKind::TypeAliasDeclaration(_)) => false,
            _ => true,
        }
    }

    /// The operator of a unary expression.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#getOperator
    fn operator(&mut self, node: P<Node>, op: Kind) -> Res<codeql_js_ast::Text> {
        let s = match op {
            Kind::PlusPlusToken => "++",
            Kind::MinusMinusToken => "--",
            Kind::PlusToken => "+",
            Kind::MinusToken => "-",
            Kind::TildeToken => "~",
            Kind::ExclamationToken => "!",
            _ => {
                let message = format!("Unsupported TypeScript operator {}", op as i16);
                return Err(self.unsupported(node, &message));
            }
        };
        Ok(self.constant(s))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertTemplateElement
    fn template_element(&mut self, node: P<Node>, loc: LocId) -> NodeId {
        let tail = node.kind() == Kind::TemplateTail;
        let mut l = *self.ast.loc(loc);
        let mut source = l.source.unwrap_or_default();
        // As in Java, the adjusted positions get the column as their offset.
        let s = self.ast.text(source);
        if s.starts_with('`') || s.starts_with('}') {
            let len = s.len();
            source = self.sub_text(source, 1, len);
            l.start =
                codeql_js_ast::Position::new(l.start.line, l.start.column + 1, l.start.column + 1);
        }
        let s = self.ast.text(source);
        if s.ends_with("${") {
            let len = s.len();
            source = self.sub_text(source, 0, len - 2);
            let end = l.end.unwrap_or_default();
            l.end = Some(codeql_js_ast::Position::new(
                end.line,
                end.column - 2,
                end.column - 2,
            ));
        }
        let s = self.ast.text(source);
        if s.ends_with('`') {
            let len = s.len();
            source = self.sub_text(source, 0, len - 1);
            let end = l.end.unwrap_or_default();
            l.end = Some(codeql_js_ast::Position::new(
                end.line,
                end.column - 1,
                end.column - 1,
            ));
        }
        l.source = Some(source);
        *self.ast.loc_mut(loc) = l;
        let cooked = self.js_str(node.text(), Some(source));
        self.alloc(
            loc,
            NodeKind::TemplateElement(TemplateElement {
                cooked: Some(cooked),
                raw: source,
                tail,
            }),
        )
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertTupleType
    fn tuple_type(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let elements = node.as_tuple_type_node().elements();
        let mut element_names = Vec::new();
        for &e in elements.nodes() {
            element_names.push(if e.kind() == Kind::NamedTupleMember {
                let id = self.node(e.as_named_tuple_member().name())?;
                if let Some(id) = id
                    && self.ast.node_type(id) != NodeType::Identifier
                {
                    class_cast(self.ast.node_type(id), "com.semmle.js.ast.Identifier");
                }
                id
            } else {
                None
            });
        }
        let element_types = self.children_as_types(elements)?;
        Ok(self.alloc(
            loc,
            NodeKind::TupleTypeExpr(Box::new(TupleTypeExpr {
                element_types,
                element_names,
            })),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertTypeAssertionExpression
    fn type_assertion(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let (expression, type_node) = if node.kind() == Kind::AsExpression {
            let a = node.as_as_expression();
            (a.expression(), a.type_())
        } else {
            let a = node.as_type_assertion();
            (a.expression(), a.type_())
        };
        let mut type_annotation = self.child_as_type(type_node)?;
        // `T as const` is a cast to the keyword type `const`.
        if let Some(t) = type_annotation
            && let NodeKind::Identifier(id) = self.ast.kind(t)
            && self.ast.js_str(id.name) == "const"
        {
            let t_loc = self.ast.node(t).loc;
            let keyword = self.constant("const");
            type_annotation = Some(self.alloc(
                t_loc,
                NodeKind::KeywordTypeExpr(KeywordTypeExpr { keyword }),
            ));
        }
        let expression = self.child(expression)?;
        Ok(self.alloc(
            loc,
            NodeKind::TypeAssertion(TypeAssertion {
                expression,
                type_annotation,
                is_as_expression: false,
            }),
        ))
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertTypeOperator
    fn type_operator(&mut self, node: P<Node>, loc: LocId) -> Res<NodeId> {
        let t = node.as_type_operator_node();
        let kind = match t.operator() {
            Kind::KeyOfKeyword => UnaryTypeKind::Keyof,
            Kind::ReadonlyKeyword => UnaryTypeKind::Readonly,
            // `unique symbol` is two keywords, but one keyword type.
            Kind::UniqueKeyword => {
                let keyword = self.constant("unique symbol");
                return Ok(self.alloc(loc, NodeKind::KeywordTypeExpr(KeywordTypeExpr { keyword })));
            }
            _ => {
                let start = self.ast.loc(loc).start;
                return Err(Fail::from(ParseError::new(
                    "Unsupported TypeScript syntax",
                    start,
                )));
            }
        };
        let element_type = self.child_as_type(t.type_())?;
        Ok(self.alloc(
            loc,
            NodeKind::UnaryTypeExpr(UnaryTypeExpr { element_type, kind }),
        ))
    }

    /// `var`, `let`, `const` or `using`.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#getDeclarationKind
    fn declaration_kind(&mut self, list: P<Node>) -> codeql_js_ast::Text {
        let f = list.flags();
        let kind = if f.contains(NodeFlags::Using) {
            "using"
        } else if f.contains(NodeFlags::Let) {
            "let"
        } else if f.contains(NodeFlags::Const) {
            "const"
        } else {
            "var"
        };
        self.constant(kind)
    }

    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertVariableDeclarations
    fn variable_declarations(&mut self, list: P<Node>) -> Res<Vec<NodeId>> {
        let declarations = list.as_variable_declaration_list().declarations();
        if declarations.nodes().is_empty() {
            let end = self.source_location(list).end.unwrap_or_default();
            return Err(Fail::from(ParseError::new("Unexpected token", end)));
        }
        self.nodes(declarations)
    }

    /// Converts an expression on the left of an assignment into a pattern.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertLValue
    fn lvalue(&mut self, e: NodeId) -> Res<NodeId> {
        self.enter()?;
        let r = self.lvalue_inner(e);
        self.leave();
        r
    }

    fn lvalue_opt(&mut self, e: Option<NodeId>) -> Res<Option<NodeId>> {
        e.map(|e| self.lvalue(e)).transpose()
    }

    fn lvalue_inner(&mut self, e: NodeId) -> Res<NodeId> {
        let loc = self.ast.node(e).loc;
        let kind = match self.ast.kind(e).clone() {
            NodeKind::ArrayExpression(a) => {
                let mut elements = Vec::with_capacity(a.elements.len());
                for elt in a.elements {
                    elements.push(self.lvalue_opt(elt)?);
                }
                NodeKind::ArrayPattern(Box::new(self.ast.make_array_pattern(elements)))
            }
            NodeKind::AssignmentExpression(a) => NodeKind::AssignmentPattern(ABinaryExpression {
                left: self.lvalue(a.left)?,
                ..a
            }),
            NodeKind::ObjectExpression(o) => {
                let mut props = Vec::with_capacity(o.properties.len());
                for prop in o.properties {
                    let prop_loc = self.ast.node(prop).loc;
                    let NodeKind::Property(p) = self.ast.kind(prop).clone() else {
                        class_cast(self.ast.node_type(prop), "com.semmle.js.ast.Property");
                    };
                    let value = self.lvalue_opt(p.raw_value)?;
                    props.push(self.property(prop_loc, p.key, value, p.kind, p.computed, p.method));
                }
                NodeKind::ObjectPattern(Box::new(self.ast.make_object_pattern(props)))
            }
            NodeKind::ParenthesizedExpression(p) => {
                NodeKind::ParenthesizedExpression(ParenthesizedExpression {
                    expression: self.lvalue_opt(p.expression)?,
                })
            }
            NodeKind::SpreadElement(s) => {
                let argument = self.lvalue_opt(s.argument)?;
                if let Some(a) = argument
                    && self.ast.node_type(a) == NodeType::AssignmentPattern
                {
                    let start = self.ast.node_loc(a).start;
                    return Err(Fail::from(ParseError::new(
                        "Rest patterns cannot have a default value",
                        start,
                    )));
                }
                NodeKind::RestElement(RestElement { argument })
            }
            _ => return Ok(e),
        };
        Ok(self.alloc(loc, kind))
    }
}

/// Converts a node of a kind to its counterpart, if any.
type Convert = fn(&mut Converter, P<Node>, LocId) -> Res<Option<NodeId>>;

/// The conversion of nodes of `kind`. Choosing it in a separate function keeps the recursion's
/// stack frames small, which matters in unoptimized builds.
// Port of the dispatch of com.semmle.ts.extractor.TypeScriptASTConverter#convertNodeUntyped
#[allow(clippy::too_many_lines)]
fn converter(kind: Kind) -> Convert {
    match kind {
        Kind::AnyKeyword => |cx, _, loc| cx.keyword(loc, "any"),
        Kind::BigIntKeyword => |cx, _, loc| cx.keyword(loc, "bigint"),
        Kind::BooleanKeyword => |cx, _, loc| cx.keyword(loc, "boolean"),
        Kind::NeverKeyword => |cx, _, loc| cx.keyword(loc, "never"),
        Kind::NumberKeyword => |cx, _, loc| cx.keyword(loc, "number"),
        Kind::ObjectKeyword => |cx, _, loc| cx.keyword(loc, "object"),
        Kind::StringKeyword => |cx, _, loc| cx.keyword(loc, "string"),
        Kind::SymbolKeyword => |cx, _, loc| cx.keyword(loc, "symbol"),
        Kind::ThisType => |cx, _, loc| cx.keyword(loc, "this"),
        Kind::UndefinedKeyword => |cx, _, loc| cx.keyword(loc, "undefined"),
        Kind::UnknownKeyword => |cx, _, loc| cx.keyword(loc, "unknown"),
        Kind::VoidKeyword => |cx, _, loc| cx.keyword(loc, "void"),
        Kind::ArrayBindingPattern => |cx, node, loc| cx.array_binding_pattern(node, loc).map(Some),
        Kind::ArrayLiteralExpression => {
            |cx, node, loc| cx.convert_array_literal_expression(node, loc).map(Some)
        }
        Kind::ArrayType => |cx, node, loc| cx.convert_array_type(node, loc).map(Some),
        Kind::ArrowFunction => |cx, node, loc| cx.arrow_function(node, loc).map(Some),
        Kind::AsExpression | Kind::TypeAssertionExpression => {
            |cx, node, loc| cx.type_assertion(node, loc).map(Some)
        }
        Kind::ImportAttributes => |cx, node, loc| cx.import_attributes(node, loc).map(Some),
        Kind::ImportAttribute => |cx, _, loc| {
            // Java reads `key` and `value`, which the Node.js wrapper never serialized.
            let property = cx.property(loc, None, None, PropertyKind::Init, false, false);
            Ok(Some(property))
        },
        Kind::SatisfiesExpression => {
            |cx, node, loc| cx.convert_satisfies_expression(node, loc).map(Some)
        }
        Kind::AwaitExpression => |cx, node, loc| cx.convert_await_expression(node, loc).map(Some),
        Kind::BigIntLiteral => |cx, node, loc| cx.convert_big_int_literal(node, loc).map(Some),
        Kind::BinaryExpression => |cx, node, loc| cx.binary_expression(node, loc).map(Some),
        Kind::Block | Kind::ModuleBlock => |cx, node, loc| cx.block(node, loc).map(Some),
        Kind::BreakStatement | Kind::ContinueStatement => {
            |cx, node, loc| cx.convert_break_statement(node, loc).map(Some)
        }
        Kind::CallExpression => |cx, node, loc| cx.call_expression(node, loc).map(Some),
        Kind::CallSignature => |cx, node, loc| {
            cx.signature(node, loc, MethodKind::FunctionCallSignature)
                .map(Some)
        },
        Kind::ConstructSignature => |cx, node, loc| {
            cx.signature(node, loc, MethodKind::ConstructorCallSignature)
                .map(Some)
        },
        Kind::IndexSignature => |cx, node, loc| {
            cx.signature(node, loc, MethodKind::IndexSignature)
                .map(Some)
        },
        Kind::CaseClause | Kind::DefaultClause => {
            |cx, node, loc| cx.convert_case_clause(node, loc).map(Some)
        }
        Kind::CatchClause => |cx, node, loc| cx.convert_catch_clause(node, loc).map(Some),
        Kind::ClassDeclaration | Kind::ClassExpression => {
            |cx, node, loc| cx.class(node, loc).map(Some)
        }
        Kind::ComputedPropertyName => |cx, node, _| cx.child(node.expression()),
        Kind::ConditionalExpression => {
            |cx, node, loc| cx.convert_conditional_expression(node, loc).map(Some)
        }
        Kind::ConditionalType => |cx, node, loc| cx.convert_conditional_type(node, loc).map(Some),
        Kind::Constructor => |cx, node, loc| cx.constructor(node, loc).map(Some),
        Kind::ConstructorType | Kind::FunctionType => {
            |cx, node, loc| cx.convert_constructor_type(node, loc).map(Some)
        }
        Kind::DebuggerStatement => |cx, _, loc| {
            Ok(Some(cx.alloc(
                loc,
                NodeKind::DebuggerStatement(DebuggerStatement),
            )))
        },
        Kind::Decorator => |cx, node, loc| cx.decorator(node, loc).map(Some),
        Kind::DeleteExpression => |cx, node, loc| cx.unary(node, loc, "delete").map(Some),
        Kind::TypeOfExpression => |cx, node, loc| cx.unary(node, loc, "typeof").map(Some),
        Kind::VoidExpression => |cx, node, loc| cx.unary(node, loc, "void").map(Some),
        Kind::DoStatement => |cx, node, loc| cx.convert_do_statement(node, loc).map(Some),
        Kind::ElementAccessExpression => {
            |cx, node, loc| cx.convert_element_access_expression(node, loc).map(Some)
        }
        Kind::EmptyStatement => |cx, _, loc| {
            Ok(Some(
                cx.alloc(loc, NodeKind::EmptyStatement(EmptyStatement)),
            ))
        },
        Kind::EnumDeclaration => |cx, node, loc| cx.enum_declaration(node, loc).map(Some),
        Kind::EnumMember => |cx, node, loc| {
            let m = node.as_enum_member();
            let Some(id) = cx.node_as_identifier(m.name())? else {
                return Ok(None);
            };
            let initializer = cx.child(m.initializer())?;
            Ok(Some(cx.alloc(
                loc,
                NodeKind::EnumMember(EnumMember {
                    id: Some(id),
                    initializer,
                }),
            )))
        },
        Kind::ExportAssignment => |cx, node, loc| cx.convert_export_assignment(node, loc).map(Some),
        Kind::ExportDeclaration => |cx, node, loc| cx.export_declaration(node, loc).map(Some),
        Kind::ExportSpecifier => |cx, node, loc| cx.convert_export_specifier(node, loc).map(Some),
        Kind::NamespaceExport => |cx, node, loc| cx.convert_namespace_export(node, loc).map(Some),
        Kind::ExpressionStatement => {
            |cx, node, loc| cx.convert_expression_statement(node, loc).map(Some)
        }
        Kind::ExpressionWithTypeArguments => |cx, node, loc| {
            let e = node.as_expression_with_type_arguments();
            let expression = cx.child(e.expression())?;
            cx.with_type_arguments(loc, expression, e.type_arguments())
        },
        Kind::ExternalModuleReference => {
            |cx, node, loc| cx.convert_external_module_reference(node, loc).map(Some)
        }
        Kind::FalseKeyword => |cx, _, loc| {
            Ok(Some(cx.literal(
                loc,
                LiteralKind::False,
                LiteralValue::Boolean(false),
            )))
        },
        Kind::TrueKeyword => |cx, _, loc| {
            Ok(Some(cx.literal(
                loc,
                LiteralKind::True,
                LiteralValue::Boolean(true),
            )))
        },
        // Also the `null` type: the TypeScript AST does not tell the two uses apart.
        Kind::NullKeyword => {
            |cx, _, loc| Ok(Some(cx.literal(loc, LiteralKind::Null, LiteralValue::Null)))
        }
        Kind::NumericLiteral => |cx, node, loc| cx.convert_numeric_literal(node, loc).map(Some),
        Kind::StringLiteral => |cx, node, loc| cx.convert_string_literal(node, loc).map(Some),
        Kind::RegularExpressionLiteral => |cx, _, loc| {
            Ok(Some(cx.literal(
                loc,
                LiteralKind::Regexp,
                LiteralValue::Null,
            )))
        },
        Kind::ForStatement => |cx, node, loc| cx.convert_for_statement(node, loc).map(Some),
        Kind::ForInStatement | Kind::ForOfStatement => {
            |cx, node, loc| cx.convert_for_in_statement(node, loc).map(Some)
        }
        Kind::FunctionDeclaration => |cx, node, loc| cx.function_declaration(node, loc).map(Some),
        Kind::FunctionExpression => |cx, node, loc| cx.function_expression(node, loc).map(Some),
        Kind::Identifier | Kind::PrivateIdentifier => {
            |cx, node, loc| Ok(Some(cx.identifier(node, loc)))
        }
        Kind::IfStatement => |cx, node, loc| cx.convert_if_statement(node, loc).map(Some),
        Kind::ImportClause => |cx, node, loc| cx.convert_import_clause(node, loc).map(Some),
        Kind::ImportDeclaration => |cx, node, loc| cx.import_declaration(node, loc).map(Some),
        Kind::ImportEqualsDeclaration => {
            |cx, node, loc| cx.convert_import_equals_declaration(node, loc).map(Some)
        }
        Kind::ImportKeyword => |cx, _, loc| {
            let name = cx.constant("import").into();
            Ok(Some(
                cx.alloc(loc, NodeKind::Identifier(Identifier { name })),
            ))
        },
        Kind::ImportSpecifier => |cx, node, loc| cx.convert_import_specifier(node, loc).map(Some),
        Kind::ImportType => |cx, node, loc| cx.import_type(node, loc).map(Some),
        Kind::IndexedAccessType => {
            |cx, node, loc| cx.convert_indexed_access_type(node, loc).map(Some)
        }
        Kind::InferType => |cx, node, loc| cx.convert_infer_type(node, loc).map(Some),
        Kind::InterfaceDeclaration => |cx, node, loc| cx.interface_declaration(node, loc).map(Some),
        Kind::IntersectionType => |cx, node, loc| cx.convert_intersection_type(node, loc).map(Some),
        Kind::UnionType => |cx, node, loc| cx.convert_union_type(node, loc).map(Some),
        Kind::JsxAttribute => |cx, node, loc| cx.convert_jsx_attribute(node, loc).map(Some),
        Kind::JsxClosingElement => {
            |cx, node, loc| cx.convert_jsx_closing_element(node, loc).map(Some)
        }
        Kind::JsxElement => |cx, node, loc| cx.convert_jsx_element(node, loc).map(Some),
        Kind::JsxFragment => |cx, node, loc| cx.convert_jsx_fragment(node, loc).map(Some),
        Kind::JsxExpression => |cx, node, loc| cx.convert_jsx_expression(node, loc).map(Some),
        Kind::JsxOpeningElement => {
            |cx, node, loc| cx.convert_jsx_opening_element(node, loc).map(Some)
        }
        Kind::JsxOpeningFragment => |cx, _, loc| {
            Ok(Some(cx.alloc(
                loc,
                NodeKind::JSXOpeningElement(JSXOpeningElement {
                    name: None,
                    attributes: Vec::new(),
                    self_closing: false,
                }),
            )))
        },
        Kind::JsxClosingFragment => |cx, _, loc| {
            Ok(Some(cx.alloc(
                loc,
                NodeKind::JSXClosingElement(JSXClosingElement { name: None }),
            )))
        },
        Kind::JsxSelfClosingElement => {
            |cx, node, loc| cx.convert_jsx_self_closing_element(node, loc).map(Some)
        }
        Kind::JsxSpreadAttribute => {
            |cx, node, loc| cx.convert_jsx_spread_attribute(node, loc).map(Some)
        }
        Kind::JsxText | Kind::JsxTextAllWhiteSpaces => {
            |cx, node, loc| cx.convert_jsx_text(node, loc).map(Some)
        }
        Kind::LabeledStatement => |cx, node, loc| cx.convert_labeled_statement(node, loc).map(Some),
        Kind::LiteralType => |cx, node, loc| cx.literal_type(node, loc),
        Kind::MappedType => |cx, node, loc| cx.convert_mapped_type(node, loc).map(Some),
        Kind::MetaProperty => |cx, node, loc| cx.meta_property(node, loc).map(Some),
        Kind::GetAccessor => {
            |cx, node, loc| cx.method_declaration(node, loc, MethodKind::Get).map(Some)
        }
        Kind::SetAccessor => {
            |cx, node, loc| cx.method_declaration(node, loc, MethodKind::Set).map(Some)
        }
        Kind::MethodDeclaration | Kind::MethodSignature => |cx, node, loc| {
            cx.method_declaration(node, loc, MethodKind::Method)
                .map(Some)
        },
        Kind::ModuleDeclaration => |cx, node, loc| cx.namespace_declaration(node, loc).map(Some),
        Kind::NamespaceExportDeclaration => {
            |cx, node, loc| cx.convert_namespace_export_declaration(node, loc).map(Some)
        }
        Kind::NamespaceImport => |cx, node, loc| cx.convert_namespace_import(node, loc).map(Some),
        Kind::NewExpression => |cx, node, loc| cx.new_expression(node, loc).map(Some),
        Kind::NonNullExpression => {
            |cx, node, loc| cx.convert_non_null_expression(node, loc).map(Some)
        }
        Kind::NoSubstitutionTemplateLiteral => |cx, node, loc| {
            Ok(Some(
                cx.convert_no_substitution_template_literal(node, loc)?,
            ))
        },
        Kind::ObjectBindingPattern => {
            |cx, node, loc| cx.object_binding_pattern(node, loc).map(Some)
        }
        Kind::ObjectLiteralExpression => |cx, node, loc| cx.object_literal(node, loc).map(Some),
        Kind::OmittedExpression | Kind::SemicolonClassElement => |_cx, _, _| Ok(None),
        Kind::OptionalType => |cx, node, loc| cx.convert_optional_type(node, loc).map(Some),
        Kind::Parameter => |cx, node, loc| cx.parameter(node, loc).map(Some),
        Kind::ParenthesizedExpression => {
            |cx, node, loc| cx.convert_parenthesized_expression(node, loc).map(Some)
        }
        Kind::ParenthesizedType => {
            |cx, node, loc| cx.convert_parenthesized_type(node, loc).map(Some)
        }
        Kind::PostfixUnaryExpression => {
            |cx, node, loc| cx.convert_postfix_unary_expression(node, loc).map(Some)
        }
        Kind::PrefixUnaryExpression => {
            |cx, node, loc| cx.convert_prefix_unary_expression(node, loc).map(Some)
        }
        Kind::PropertyAccessExpression => {
            |cx, node, loc| cx.convert_property_access_expression(node, loc).map(Some)
        }
        Kind::PropertyAssignment => {
            |cx, node, loc| cx.convert_property_assignment(node, loc).map(Some)
        }
        Kind::PropertyDeclaration | Kind::PropertySignature => {
            |cx, node, loc| cx.property_declaration(node, loc).map(Some)
        }
        Kind::RestType => |cx, node, loc| cx.convert_rest_type(node, loc).map(Some),
        Kind::QualifiedName => |cx, node, loc| cx.convert_qualified_name(node, loc).map(Some),
        Kind::ReturnStatement => |cx, node, loc| cx.convert_return_statement(node, loc).map(Some),
        Kind::ShorthandPropertyAssignment => |cx, node, loc| {
            cx.convert_shorthand_property_assignment(node, loc)
                .map(Some)
        },
        Kind::SpreadAssignment | Kind::SpreadElement => {
            |cx, node, loc| cx.convert_spread_assignment(node, loc).map(Some)
        }
        Kind::SuperKeyword => |cx, _, loc| Ok(Some(cx.alloc(loc, NodeKind::Super(Super)))),
        Kind::ThisKeyword => |cx, _, loc| {
            Ok(Some(
                cx.alloc(loc, NodeKind::ThisExpression(ThisExpression)),
            ))
        },
        Kind::SwitchStatement => |cx, node, loc| cx.convert_switch_statement(node, loc).map(Some),
        Kind::TaggedTemplateExpression => {
            |cx, node, loc| cx.convert_tagged_template_expression(node, loc).map(Some)
        }
        Kind::TemplateExpression => {
            |cx, node, loc| cx.convert_template_expression(node, loc).map(Some)
        }
        Kind::TemplateHead | Kind::TemplateMiddle | Kind::TemplateTail => {
            |cx, node, loc| Ok(Some(cx.template_element(node, loc)))
        }
        Kind::TemplateLiteralType => {
            |cx, node, loc| cx.convert_template_literal_type(node, loc).map(Some)
        }
        Kind::ThrowStatement => |cx, node, loc| {
            Ok(Some(match cx.child(node.expression())? {
                None => cx.alloc(loc, NodeKind::EmptyStatement(EmptyStatement)),
                argument => cx.alloc(loc, NodeKind::ThrowStatement(ThrowStatement { argument })),
            }))
        },
        Kind::TryStatement => |cx, node, loc| cx.convert_try_statement(node, loc).map(Some),
        Kind::TupleType => |cx, node, loc| cx.tuple_type(node, loc).map(Some),
        // `tuple_type` has already taken the name.
        Kind::NamedTupleMember => |cx, node, _| cx.child(node.as_named_tuple_member().type_()),
        Kind::TypeAliasDeclaration => {
            |cx, node, loc| cx.convert_type_alias_declaration(node, loc).map(Some)
        }
        Kind::TypeLiteral => |cx, node, loc| cx.convert_type_literal(node, loc).map(Some),
        Kind::TypeOperator => |cx, node, loc| cx.type_operator(node, loc).map(Some),
        Kind::TypeParameter => |cx, node, loc| cx.convert_type_parameter(node, loc).map(Some),
        Kind::TypePredicate => |cx, node, loc| cx.convert_type_predicate(node, loc).map(Some),
        Kind::TypeReference => |cx, node, loc| {
            let t = node.as_type_reference_node();
            let type_name = cx.child(t.type_name())?;
            cx.generic_type(loc, type_name, t.type_arguments())
        },
        Kind::TypeQuery => |cx, node, loc| cx.convert_type_query(node, loc).map(Some),
        Kind::VariableDeclaration => {
            |cx, node, loc| cx.convert_variable_declaration(node, loc).map(Some)
        }
        Kind::VariableDeclarationList => {
            |cx, node, loc| cx.convert_variable_declaration_list(node, loc).map(Some)
        }
        Kind::VariableStatement => {
            |cx, node, loc| cx.convert_variable_statement(node, loc).map(Some)
        }
        Kind::WhileStatement => |cx, node, loc| cx.convert_while_statement(node, loc).map(Some),
        Kind::WithStatement => |cx, node, loc| cx.convert_with_statement(node, loc).map(Some),
        Kind::YieldExpression => |cx, node, loc| cx.convert_yield_expression(node, loc).map(Some),
        Kind::ClassStaticBlockDeclaration => |cx, node, loc| {
            cx.convert_class_static_block_declaration(node, loc)
                .map(Some)
        },
        _ => |cx, node, _| {
            let message = format!("Unsupported TypeScript syntax {}", kind_name(node.kind()));
            Err(cx.unsupported(node, &message))
        },
    }
}

/// The optional parameters among the proper parameters of `function`, by index.
// Port of com.semmle.ts.extractor.TypeScriptASTConverter#getOptionalParameterIndices
fn optional_parameter_indices(function: P<Node>) -> Vec<i32> {
    proper_parameters(function)
        .iter()
        .enumerate()
        .filter(|(_, p)| p.question_token().is_some())
        .map(|(i, _)| to_i32(i))
        .collect()
}

/// Java's failing cast of a node of type `ty` to `class`, which fails the file (see
/// `CONTRACTS.md`).
fn class_cast(ty: NodeType, class: &str) -> ! {
    let from = ty.java_class();
    panic!(
        "java.lang.ClassCastException: class {from} cannot be cast to class {class} ({from} and \
         {class} are in unnamed module of loader 'app')"
    )
}
