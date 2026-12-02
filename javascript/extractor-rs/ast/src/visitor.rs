//! Visitors over the AST with the dispatch of Java's `Visitor` and `DefaultVisitor`.
//!
//! [`accept`] calls the `visit_*` method of the node's concrete class, like Java's `INode#accept`.
//! Each method's default implementation forwards like `com.semmle.js.ast.DefaultVisitor`, ending in
//! the required [`Visitor::visit_node`]. A visitor overrides the methods it needs; to run the
//! default of an overridden method (Java `super.visit(nd, c)`), it calls the corresponding `super_*`
//! function. Which children are visited, and in which order, is up to the visitor, as in Java.
//!
//! Methods of concrete classes, and of abstract classes whose data is shared or embedded (see
//! [`crate::NodeData`]), also receive the node's data.

#[allow(clippy::wildcard_imports)]
use crate::nodes::*;
use crate::{Ast, NodeId};

/// Defines [`Visitor`], [`accept`] and the `super_*` functions.
///
/// Each row is `Class => visit_method, super_function |v, ast, id, c[, nd: Data]| default`, where
/// `default` is the body of `super_function`: the forwarding of `DefaultVisitor#visit(Class)`.
/// `accept` dispatches on the classes of the `concrete` rows.
macro_rules! visitor {
    (
        abstract { $($aclass:ident => $avisit:ident, $asuper:ident
            |$av:ident, $aast:ident, $aid:ident, $ac:ident $(, $and:ident: $adata:ty)?| $abody:expr;)* }
        concrete { $($class:ident => $visit:ident, $super:ident
            |$v:ident, $ast:ident, $id:ident, $c:ident, $nd:ident: $data:ty| $body:expr;)* }
    ) => {
        /// Port of `com.semmle.js.ast.Visitor` and `com.semmle.js.ast.DefaultVisitor`.
        pub trait Visitor<'a, C, R> {
            /// The catch-all for nodes (Java `DefaultVisitor#visit(Node)`).
            fn visit_node(&mut self, ast: &'a Ast, id: NodeId, c: C) -> R;

            $(
                fn $avisit(&mut self, $aast: &'a Ast, $aid: NodeId, $($and: &'a $adata,)? $ac: C) -> R {
                    $asuper(self, $aast, $aid, $($and,)? $ac)
                }
            )*
            $(
                fn $visit(&mut self, $ast: &'a Ast, $id: NodeId, $nd: &'a $data, $c: C) -> R {
                    $super(self, $ast, $id, $nd, $c)
                }
            )*
        }

        /// Calls the `visit_*` method of the class of node `id` (Java `INode#accept`).
        pub fn accept<'a, C, R, V: Visitor<'a, C, R> + ?Sized>(
            v: &mut V,
            ast: &'a Ast,
            id: NodeId,
            c: C,
        ) -> R {
            match ast.kind(id) {
                $(NodeKind::$class(d) => v.$visit(ast, id, d, c),)*
            }
        }

        $(
            #[doc = concat!("The default of [`Visitor::", stringify!($avisit),
                "`] (Java `DefaultVisitor#visit(", stringify!($aclass), ")`).")]
            #[allow(unused_variables)]
            pub fn $asuper<'a, C, R, V: Visitor<'a, C, R> + ?Sized>(
                $av: &mut V, $aast: &'a Ast, $aid: NodeId, $($and: &'a $adata,)? $ac: C,
            ) -> R {
                $abody
            }
        )*
        $(
            #[doc = concat!("The default of [`Visitor::", stringify!($visit),
                "`] (Java `DefaultVisitor#visit(", stringify!($class), ")`).")]
            #[allow(unused_variables)]
            pub fn $super<'a, C, R, V: Visitor<'a, C, R> + ?Sized>(
                $v: &mut V, $ast: &'a Ast, $id: NodeId, $nd: &'a $data, $c: C,
            ) -> R {
                $body
            }
        )*
    };
}

visitor! {
abstract {
    Expression => visit_expression, super_expression |v, ast, id, c| v.visit_node(ast, id, c);
    Statement => visit_statement, super_statement |v, ast, id, c| v.visit_node(ast, id, c);
    TypeExpression => visit_type_expression, super_type_expression |v, ast, id, c| v.visit_node(ast, id, c);
    Loop => visit_loop, super_loop |v, ast, id, c| v.visit_statement(ast, id, c);
    EnhancedForStatement => visit_enhanced_for_statement, super_enhanced_for_statement |v, ast, id, c, nd: EnhancedForStatement| v.visit_loop(ast, id, c);
    InvokeExpression => visit_invoke_expression, super_invoke_expression |v, ast, id, c, nd: InvokeExpression| v.visit_expression(ast, id, c);
    IFunction => visit_function, super_function |v, ast, id, c| {
        if ast.node_type(id).is(NodeClass::Statement) {
            v.visit_statement(ast, id, c)
        } else {
            v.visit_expression(ast, id, c)
        }
    };
    AFunctionExpression => visit_a_function_expression, super_a_function_expression |v, ast, id, c, nd: AFunctionExpression| v.visit_function(ast, id, c);
    JumpStatement => visit_jump_statement, super_jump_statement |v, ast, id, c, nd: JumpStatement| v.visit_statement(ast, id, c);
    MemberDefinition => visit_member_definition, super_member_definition |v, ast, id, c, nd: MemberDefinition| v.visit_node(ast, id, c);
    ExportDeclaration => visit_export_declaration, super_export_declaration |v, ast, id, c| v.visit_statement(ast, id, c);
    IJSXAttribute => visit_ijsx_attribute, super_ijsx_attribute |v, ast, id, c| v.visit_node(ast, id, c);
    IJSXName => visit_ijsx_name, super_ijsx_name |v, ast, id, c| v.visit_expression(ast, id, c);
    IJSXExpression => visit_ijsx_expression, super_ijsx_expression |v, ast, id, c| v.visit_node(ast, id, c);
    JSXBoundaryElement => visit_jsx_boundary_element, super_jsx_boundary_element |v, ast, id, c| v.visit_node(ast, id, c);
}
concrete {
    AngularPipeRef => visit_angular_pipe_ref, super_angular_pipe_ref |v, ast, id, c, nd: AngularPipeRef| v.visit_expression(ast, id, c);
    ArrayExpression => visit_array_expression, super_array_expression |v, ast, id, c, nd: ArrayExpression| v.visit_expression(ast, id, c);
    ArrayPattern => visit_array_pattern, super_array_pattern |v, ast, id, c, nd: ArrayPattern| v.visit_expression(ast, id, c);
    ArrowFunctionExpression => visit_arrow_function_expression, super_arrow_function_expression |v, ast, id, c, nd: AFunctionExpression| v.visit_a_function_expression(ast, id, nd, c);
    AssignmentExpression => visit_assignment_expression, super_assignment_expression |v, ast, id, c, nd: ABinaryExpression| v.visit_expression(ast, id, c);
    // Assignment patterns only reach visitors in malformed programs (defaults in parameters and
    // destructuring patterns are split off beforehand); the AST extractor reports a parse error
    // for them, and other visitors just visit the left operand.
    AssignmentPattern => visit_assignment_pattern, super_assignment_pattern |v, ast, id, c, nd: ABinaryExpression| v.visit_expression(ast, nd.left, c);
    AwaitExpression => visit_await_expression, super_await_expression |v, ast, id, c, nd: AwaitExpression| v.visit_expression(ast, id, c);
    BinaryExpression => visit_binary_expression, super_binary_expression |v, ast, id, c, nd: ABinaryExpression| v.visit_expression(ast, id, c);
    BindExpression => visit_bind_expression, super_bind_expression |v, ast, id, c, nd: BindExpression| v.visit_expression(ast, id, c);
    BlockStatement => visit_block_statement, super_block_statement |v, ast, id, c, nd: BlockStatement| v.visit_statement(ast, id, c);
    BreakStatement => visit_break_statement, super_break_statement |v, ast, id, c, nd: JumpStatement| v.visit_jump_statement(ast, id, nd, c);
    CallExpression => visit_call_expression, super_call_expression |v, ast, id, c, nd: InvokeExpression| v.visit_invoke_expression(ast, id, nd, c);
    CatchClause => visit_catch_clause, super_catch_clause |v, ast, id, c, nd: CatchClause| v.visit_statement(ast, id, c);
    ClassBody => visit_class_body, super_class_body |v, ast, id, c, nd: ClassBody| v.visit_node(ast, id, c);
    ClassDeclaration => visit_class_declaration, super_class_declaration |v, ast, id, c, nd: ClassDeclaration| v.visit_statement(ast, id, c);
    ClassExpression => visit_class_expression, super_class_expression |v, ast, id, c, nd: ClassExpression| v.visit_expression(ast, id, c);
    ComprehensionBlock => visit_comprehension_block, super_comprehension_block |v, ast, id, c, nd: ComprehensionBlock| v.visit_expression(ast, id, c);
    ComprehensionExpression => visit_comprehension_expression, super_comprehension_expression |v, ast, id, c, nd: ComprehensionExpression| v.visit_expression(ast, id, c);
    ConditionalExpression => visit_conditional_expression, super_conditional_expression |v, ast, id, c, nd: ConditionalExpression| v.visit_expression(ast, id, c);
    ContinueStatement => visit_continue_statement, super_continue_statement |v, ast, id, c, nd: JumpStatement| v.visit_jump_statement(ast, id, nd, c);
    DebuggerStatement => visit_debugger_statement, super_debugger_statement |v, ast, id, c, nd: DebuggerStatement| v.visit_statement(ast, id, c);
    Decorator => visit_decorator, super_decorator |v, ast, id, c, nd: Decorator| v.visit_expression(ast, id, c);
    DoWhileStatement => visit_do_while_statement, super_do_while_statement |v, ast, id, c, nd: DoWhileStatement| v.visit_loop(ast, id, c);
    DynamicImport => visit_dynamic_import, super_dynamic_import |v, ast, id, c, nd: DynamicImport| v.visit_expression(ast, id, c);
    EmptyStatement => visit_empty_statement, super_empty_statement |v, ast, id, c, nd: EmptyStatement| v.visit_statement(ast, id, c);
    ExportAllDeclaration => visit_export_all_declaration, super_export_all_declaration |v, ast, id, c, nd: ExportAllDeclaration| v.visit_export_declaration(ast, id, c);
    ExportDefaultDeclaration => visit_export_default_declaration, super_export_default_declaration |v, ast, id, c, nd: ExportDefaultDeclaration| v.visit_export_declaration(ast, id, c);
    ExportDefaultSpecifier => visit_export_default_specifier, super_export_default_specifier |v, ast, id, c, nd: ExportSpecifier| v.visit_export_specifier(ast, id, nd, c);
    ExportNamedDeclaration => visit_export_named_declaration, super_export_named_declaration |v, ast, id, c, nd: ExportNamedDeclaration| v.visit_export_declaration(ast, id, c);
    ExportNamespaceSpecifier => visit_export_namespace_specifier, super_export_namespace_specifier |v, ast, id, c, nd: ExportSpecifier| v.visit_export_specifier(ast, id, nd, c);
    ExportSpecifier => visit_export_specifier, super_export_specifier |v, ast, id, c, nd: ExportSpecifier| v.visit_expression(ast, id, c);
    ExpressionStatement => visit_expression_statement, super_expression_statement |v, ast, id, c, nd: ExpressionStatement| v.visit_statement(ast, id, c);
    FieldDefinition => visit_field_definition, super_field_definition |v, ast, id, c, nd: FieldDefinition| v.visit_member_definition(ast, id, &nd.base, c);
    ForInStatement => visit_for_in_statement, super_for_in_statement |v, ast, id, c, nd: ForInStatement| v.visit_enhanced_for_statement(ast, id, &nd.base, c);
    ForOfStatement => visit_for_of_statement, super_for_of_statement |v, ast, id, c, nd: ForOfStatement| v.visit_enhanced_for_statement(ast, id, &nd.base, c);
    ForStatement => visit_for_statement, super_for_statement |v, ast, id, c, nd: ForStatement| v.visit_loop(ast, id, c);
    FunctionDeclaration => visit_function_declaration, super_function_declaration |v, ast, id, c, nd: FunctionDeclaration| v.visit_function(ast, id, c);
    FunctionExpression => visit_function_expression, super_function_expression |v, ast, id, c, nd: AFunctionExpression| v.visit_a_function_expression(ast, id, nd, c);
    GeneratedCodeExpr => visit_generated_code_expr, super_generated_code_expr |v, ast, id, c, nd: GeneratedCodeExpr| v.visit_expression(ast, id, c);
    Identifier => visit_identifier, super_identifier |v, ast, id, c, nd: Identifier| v.visit_expression(ast, id, c);
    IfStatement => visit_if_statement, super_if_statement |v, ast, id, c, nd: IfStatement| v.visit_statement(ast, id, c);
    ImportDeclaration => visit_import_declaration, super_import_declaration |v, ast, id, c, nd: ImportDeclaration| v.visit_statement(ast, id, c);
    ImportDefaultSpecifier => visit_import_default_specifier, super_import_default_specifier |v, ast, id, c, nd: ImportSpecifier| v.visit_import_specifier(ast, id, nd, c);
    ImportNamespaceSpecifier => visit_import_namespace_specifier, super_import_namespace_specifier |v, ast, id, c, nd: ImportSpecifier| v.visit_import_specifier(ast, id, nd, c);
    ImportSpecifier => visit_import_specifier, super_import_specifier |v, ast, id, c, nd: ImportSpecifier| v.visit_expression(ast, id, c);
    LabeledStatement => visit_labeled_statement, super_labeled_statement |v, ast, id, c, nd: LabeledStatement| v.visit_statement(ast, id, c);
    LetExpression => visit_let_expression, super_let_expression |v, ast, id, c, nd: LetExpression| v.visit_expression(ast, id, c);
    LetStatement => visit_let_statement, super_let_statement |v, ast, id, c, nd: LetStatement| v.visit_statement(ast, id, c);
    Literal => visit_literal, super_literal |v, ast, id, c, nd: Literal| v.visit_expression(ast, id, c);
    LogicalExpression => visit_logical_expression, super_logical_expression |v, ast, id, c, nd: ABinaryExpression| v.visit_expression(ast, id, c);
    MemberExpression => visit_member_expression, super_member_expression |v, ast, id, c, nd: MemberExpression| v.visit_expression(ast, id, c);
    MetaProperty => visit_meta_property, super_meta_property |v, ast, id, c, nd: MetaProperty| v.visit_expression(ast, id, c);
    MethodDefinition => visit_method_definition, super_method_definition |v, ast, id, c, nd: MethodDefinition| v.visit_member_definition(ast, id, &nd.base, c);
    NewExpression => visit_new_expression, super_new_expression |v, ast, id, c, nd: InvokeExpression| v.visit_invoke_expression(ast, id, nd, c);
    ObjectExpression => visit_object_expression, super_object_expression |v, ast, id, c, nd: ObjectExpression| v.visit_expression(ast, id, c);
    ObjectPattern => visit_object_pattern, super_object_pattern |v, ast, id, c, nd: ObjectPattern| v.visit_expression(ast, id, c);
    ParenthesizedExpression => visit_parenthesized_expression, super_parenthesized_expression |v, ast, id, c, nd: ParenthesizedExpression| v.visit_expression(ast, id, c);
    Program => visit_program, super_program |v, ast, id, c, nd: Program| v.visit_node(ast, id, c);
    Property => visit_property, super_property |v, ast, id, c, nd: Property| v.visit_node(ast, id, c);
    RestElement => visit_rest_element, super_rest_element |v, ast, id, c, nd: RestElement| {
        // Java throws a CatastrophicError, which fails the extraction of the file; the message is
        // its `toString()`.
        panic!(
            "com.semmle.util.exception.CatastrophicError: Rest elements should not appear in the AST."
        )
    };
    ReturnStatement => visit_return_statement, super_return_statement |v, ast, id, c, nd: ReturnStatement| v.visit_statement(ast, id, c);
    SequenceExpression => visit_sequence_expression, super_sequence_expression |v, ast, id, c, nd: SequenceExpression| v.visit_expression(ast, id, c);
    SpreadElement => visit_spread_element, super_spread_element |v, ast, id, c, nd: SpreadElement| v.visit_expression(ast, id, c);
    StaticInitializer => visit_static_initializer, super_static_initializer |v, ast, id, c, nd: StaticInitializer| v.visit_member_definition(ast, id, &nd.base, c);
    Super => visit_super, super_super |v, ast, id, c, nd: Super| v.visit_expression(ast, id, c);
    SwitchCase => visit_switch_case, super_switch_case |v, ast, id, c, nd: SwitchCase| v.visit_statement(ast, id, c);
    SwitchStatement => visit_switch_statement, super_switch_statement |v, ast, id, c, nd: SwitchStatement| v.visit_statement(ast, id, c);
    TaggedTemplateExpression => visit_tagged_template_expression, super_tagged_template_expression |v, ast, id, c, nd: TaggedTemplateExpression| v.visit_expression(ast, id, c);
    TemplateElement => visit_template_element, super_template_element |v, ast, id, c, nd: TemplateElement| v.visit_expression(ast, id, c);
    TemplateLiteral => visit_template_literal, super_template_literal |v, ast, id, c, nd: TemplateLiteral| v.visit_expression(ast, id, c);
    ThisExpression => visit_this_expression, super_this_expression |v, ast, id, c, nd: ThisExpression| v.visit_expression(ast, id, c);
    ThrowStatement => visit_throw_statement, super_throw_statement |v, ast, id, c, nd: ThrowStatement| v.visit_statement(ast, id, c);
    TryStatement => visit_try_statement, super_try_statement |v, ast, id, c, nd: TryStatement| v.visit_statement(ast, id, c);
    UnaryExpression => visit_unary_expression, super_unary_expression |v, ast, id, c, nd: UnaryExpression| v.visit_expression(ast, id, c);
    UpdateExpression => visit_update_expression, super_update_expression |v, ast, id, c, nd: UpdateExpression| v.visit_expression(ast, id, c);
    VariableDeclaration => visit_variable_declaration, super_variable_declaration |v, ast, id, c, nd: VariableDeclaration| v.visit_statement(ast, id, c);
    VariableDeclarator => visit_variable_declarator, super_variable_declarator |v, ast, id, c, nd: VariableDeclarator| v.visit_expression(ast, id, c);
    WhileStatement => visit_while_statement, super_while_statement |v, ast, id, c, nd: WhileStatement| v.visit_loop(ast, id, c);
    WithStatement => visit_with_statement, super_with_statement |v, ast, id, c, nd: WithStatement| v.visit_statement(ast, id, c);
    XMLAnyName => visit_xml_any_name, super_xml_any_name |v, ast, id, c, nd: XMLAnyName| v.visit_expression(ast, id, c);
    XMLAttributeSelector => visit_xml_attribute_selector, super_xml_attribute_selector |v, ast, id, c, nd: XMLAttributeSelector| v.visit_expression(ast, id, c);
    XMLDotDotExpression => visit_xml_dot_dot_expression, super_xml_dot_dot_expression |v, ast, id, c, nd: XMLDotDotExpression| v.visit_expression(ast, id, c);
    XMLFilterExpression => visit_xml_filter_expression, super_xml_filter_expression |v, ast, id, c, nd: XMLFilterExpression| v.visit_expression(ast, id, c);
    YieldExpression => visit_yield_expression, super_yield_expression |v, ast, id, c, nd: YieldExpression| v.visit_expression(ast, id, c);
    JSXAttribute => visit_jsx_attribute, super_jsx_attribute |v, ast, id, c, nd: JSXAttribute| v.visit_ijsx_attribute(ast, id, c);
    JSXClosingElement => visit_jsx_closing_element, super_jsx_closing_element |v, ast, id, c, nd: JSXClosingElement| v.visit_jsx_boundary_element(ast, id, c);
    JSXElement => visit_jsx_element, super_jsx_element |v, ast, id, c, nd: JSXElement| v.visit_expression(ast, id, c);
    JSXEmptyExpression => visit_jsx_empty_expression, super_jsx_empty_expression |v, ast, id, c, nd: JSXEmptyExpression| v.visit_ijsx_expression(ast, id, c);
    JSXExpressionContainer => visit_jsx_expression_container, super_jsx_expression_container |v, ast, id, c, nd: JSXExpressionContainer| v.visit_ijsx_expression(ast, id, c);
    JSXIdentifier => visit_jsx_identifier, super_jsx_identifier |v, ast, id, c, nd: Identifier| v.visit_ijsx_name(ast, id, c);
    JSXMemberExpression => visit_jsx_member_expression, super_jsx_member_expression |v, ast, id, c, nd: JSXMemberExpression| v.visit_ijsx_name(ast, id, c);
    JSXNamespacedName => visit_jsx_namespaced_name, super_jsx_namespaced_name |v, ast, id, c, nd: JSXNamespacedName| v.visit_ijsx_name(ast, id, c);
    JSXOpeningElement => visit_jsx_opening_element, super_jsx_opening_element |v, ast, id, c, nd: JSXOpeningElement| v.visit_jsx_boundary_element(ast, id, c);
    JSXSpreadAttribute => visit_jsx_spread_attribute, super_jsx_spread_attribute |v, ast, id, c, nd: JSXSpreadAttribute| v.visit_ijsx_attribute(ast, id, c);
    JSXThisExpr => visit_jsx_this_expr, super_jsx_this_expr |v, ast, id, c, nd: ThisExpression| v.visit_ijsx_name(ast, id, c);
    ArrayTypeExpr => visit_array_type_expr, super_array_type_expr |v, ast, id, c, nd: ArrayTypeExpr| v.visit_type_expression(ast, id, c);
    ConditionalTypeExpr => visit_conditional_type_expr, super_conditional_type_expr |v, ast, id, c, nd: ConditionalTypeExpr| v.visit_type_expression(ast, id, c);
    DecoratorList => visit_decorator_list, super_decorator_list |v, ast, id, c, nd: DecoratorList| v.visit_expression(ast, id, c);
    EnumDeclaration => visit_enum_declaration, super_enum_declaration |v, ast, id, c, nd: EnumDeclaration| v.visit_statement(ast, id, c);
    EnumMember => visit_enum_member, super_enum_member |v, ast, id, c, nd: EnumMember| v.visit_node(ast, id, c);
    ExportAsNamespaceDeclaration => visit_export_as_namespace_declaration, super_export_as_namespace_declaration |v, ast, id, c, nd: ExportAsNamespaceDeclaration| v.visit_statement(ast, id, c);
    ExportWholeDeclaration => visit_export_whole_declaration, super_export_whole_declaration |v, ast, id, c, nd: ExportWholeDeclaration| v.visit_statement(ast, id, c);
    ExpressionWithTypeArguments => visit_expression_with_type_arguments, super_expression_with_type_arguments |v, ast, id, c, nd: ExpressionWithTypeArguments| v.visit_expression(ast, id, c);
    ExternalModuleDeclaration => visit_external_module_declaration, super_external_module_declaration |v, ast, id, c, nd: ExternalModuleDeclaration| v.visit_statement(ast, id, c);
    ExternalModuleReference => visit_external_module_reference, super_external_module_reference |v, ast, id, c, nd: ExternalModuleReference| v.visit_expression(ast, id, c);
    FunctionTypeExpr => visit_function_type_expr, super_function_type_expr |v, ast, id, c, nd: FunctionTypeExpr| v.visit_type_expression(ast, id, c);
    GenericTypeExpr => visit_generic_type_expr, super_generic_type_expr |v, ast, id, c, nd: GenericTypeExpr| v.visit_type_expression(ast, id, c);
    GlobalAugmentationDeclaration => visit_global_augmentation_declaration, super_global_augmentation_declaration |v, ast, id, c, nd: GlobalAugmentationDeclaration| v.visit_statement(ast, id, c);
    ImportTypeExpr => visit_import_type_expr, super_import_type_expr |v, ast, id, c, nd: ImportTypeExpr| v.visit_expression(ast, id, c);
    ImportWholeDeclaration => visit_import_whole_declaration, super_import_whole_declaration |v, ast, id, c, nd: ImportWholeDeclaration| v.visit_statement(ast, id, c);
    IndexedAccessTypeExpr => visit_indexed_access_type_expr, super_indexed_access_type_expr |v, ast, id, c, nd: IndexedAccessTypeExpr| v.visit_type_expression(ast, id, c);
    InferTypeExpr => visit_infer_type_expr, super_infer_type_expr |v, ast, id, c, nd: InferTypeExpr| v.visit_type_expression(ast, id, c);
    InterfaceDeclaration => visit_interface_declaration, super_interface_declaration |v, ast, id, c, nd: InterfaceDeclaration| v.visit_statement(ast, id, c);
    InterfaceTypeExpr => visit_interface_type_expr, super_interface_type_expr |v, ast, id, c, nd: InterfaceTypeExpr| v.visit_type_expression(ast, id, c);
    IntersectionTypeExpr => visit_intersection_type_expr, super_intersection_type_expr |v, ast, id, c, nd: IntersectionTypeExpr| v.visit_type_expression(ast, id, c);
    KeywordTypeExpr => visit_keyword_type_expr, super_keyword_type_expr |v, ast, id, c, nd: KeywordTypeExpr| v.visit_type_expression(ast, id, c);
    MappedTypeExpr => visit_mapped_type_expr, super_mapped_type_expr |v, ast, id, c, nd: MappedTypeExpr| v.visit_type_expression(ast, id, c);
    NamespaceDeclaration => visit_namespace_declaration, super_namespace_declaration |v, ast, id, c, nd: NamespaceDeclaration| v.visit_statement(ast, id, c);
    NonNullAssertion => visit_non_null_assertion, super_non_null_assertion |v, ast, id, c, nd: NonNullAssertion| v.visit_expression(ast, id, c);
    OptionalTypeExpr => visit_optional_type_expr, super_optional_type_expr |v, ast, id, c, nd: OptionalTypeExpr| v.visit_type_expression(ast, id, c);
    ParenthesizedTypeExpr => visit_parenthesized_type_expr, super_parenthesized_type_expr |v, ast, id, c, nd: ParenthesizedTypeExpr| v.visit_type_expression(ast, id, c);
    PredicateTypeExpr => visit_predicate_type_expr, super_predicate_type_expr |v, ast, id, c, nd: PredicateTypeExpr| v.visit_type_expression(ast, id, c);
    RestTypeExpr => visit_rest_type_expr, super_rest_type_expr |v, ast, id, c, nd: RestTypeExpr| v.visit_type_expression(ast, id, c);
    SatisfiesExpr => visit_satisfies_expr, super_satisfies_expr |v, ast, id, c, nd: SatisfiesExpr| v.visit_expression(ast, id, c);
    TemplateLiteralTypeExpr => visit_template_literal_type_expr, super_template_literal_type_expr |v, ast, id, c, nd: TemplateLiteralTypeExpr| v.visit_type_expression(ast, id, c);
    TupleTypeExpr => visit_tuple_type_expr, super_tuple_type_expr |v, ast, id, c, nd: TupleTypeExpr| v.visit_type_expression(ast, id, c);
    TypeAliasDeclaration => visit_type_alias_declaration, super_type_alias_declaration |v, ast, id, c, nd: TypeAliasDeclaration| v.visit_statement(ast, id, c);
    TypeAssertion => visit_type_assertion, super_type_assertion |v, ast, id, c, nd: TypeAssertion| v.visit_expression(ast, id, c);
    TypeParameter => visit_type_parameter, super_type_parameter |v, ast, id, c, nd: TypeParameter| v.visit_type_expression(ast, id, c);
    TypeofTypeExpr => visit_typeof_type_expr, super_typeof_type_expr |v, ast, id, c, nd: TypeofTypeExpr| v.visit_type_expression(ast, id, c);
    UnaryTypeExpr => visit_unary_type_expr, super_unary_type_expr |v, ast, id, c, nd: UnaryTypeExpr| v.visit_type_expression(ast, id, c);
    UnionTypeExpr => visit_union_type_expr, super_union_type_expr |v, ast, id, c, nd: UnionTypeExpr| v.visit_type_expression(ast, id, c);
}
}
