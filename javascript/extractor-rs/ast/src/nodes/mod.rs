//! The node classes of the AST.
//!
//! Every concrete Java node class is a [`NodeKind`] variant (and a [`NodeType`]). The variant's data
//! is a struct named after the Java class whose fields are the Java fields. Classes whose Java
//! superclass declares all their fields share that superclass's struct (for example `CallExpression`
//! and `NewExpression` both carry an [`InvokeExpression`]), and classes that add fields to an abstract
//! superclass embed its struct as `base` (for example [`ForInStatement`] embeds an
//! [`EnhancedForStatement`]). [`crate::Ast::get`] returns such shared or embedded structs for every
//! class of the family, like a Java cast to the superclass.
//!
//! Java fields holding a single node are `Option<NodeId>` (Java allows `null` almost everywhere),
//! node lists are `Vec<NodeId>`, or `Vec<Option<NodeId>>` where producers store `null` elements. A
//! `null` list is represented by an empty one. Java `String` fields are [`Text`], or [`JsStr`] for
//! values that can contain unpaired surrogates.
//!
//! The TypeScript symbol and type-id fields (`symbol`, `typeSymbol`, `staticTypeId`, ...) are not
//! ported: the TypeScript parser wrapper never provides them, so they are always `-1` in Java.

use std::borrow::{Borrow, BorrowMut};

use crate::dump::{Fields, Value};

mod js;
mod jsx;
mod methods;
mod ts;

pub use js::*;
pub use jsx::*;
pub use ts::*;

/// Defines a node data struct and its [`Fields`] (Java field names and values, used by the dump).
///
/// `"javaName" => field: Type` declares a field; `[conv]` after the type renders it with `conv`
/// instead of `Value::from`. `base field: Type,` embeds the struct of an abstract superclass.
macro_rules! node_struct {
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $(base $base:ident : $base_ty:ty,)?
            $(
                $(#[$fmeta:meta])*
                $jname:literal => $field:ident : $ty:ty $([$conv:path])?
            ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Debug)]
        pub struct $name {
            $(pub $base: $base_ty,)?
            $(
                $(#[$fmeta])*
                pub $field: $ty,
            )*
        }

        impl $crate::dump::Fields for $name {
            #[allow(unused_mut)]
            fn fields(&self) -> Vec<(&'static str, $crate::dump::Value<'_>)> {
                let mut fields: Vec<(&'static str, $crate::dump::Value<'_>)> = Vec::new();
                $(fields.extend($crate::dump::Fields::fields(&self.$base));)?
                $(fields.push(($jname, $crate::nodes::node_struct!(@value self.$field $(, $conv)?)));)*
                fields
            }
        }

        impl $crate::load::FromFields for $name {
            fn from_fields(
                cx: &mut $crate::load::Loader<'_>,
                obj: $crate::load::JsonId,
            ) -> Result<Self, $crate::load::LoadError> {
                Ok($name {
                    $($base: $crate::load::FromFields::from_fields(cx, obj)?,)?
                    $($field: cx.field(obj, $jname)?,)*
                })
            }
        }
    };
    (@value $e:expr) => { $crate::dump::Value::from(&$e) };
    (@value $e:expr, $conv:path) => { $conv(&$e) };
}

/// Defines a node data struct for a class without fields.
macro_rules! unit_node_struct {
    ($(#[$meta:meta])* pub struct $name:ident;) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug)]
        pub struct $name;

        impl $crate::dump::Fields for $name {
            fn fields(&self) -> Vec<(&'static str, $crate::dump::Value<'_>)> {
                Vec::new()
            }
        }

        impl $crate::load::FromFields for $name {
            fn from_fields(
                _: &mut $crate::load::Loader<'_>,
                _: $crate::load::JsonId,
            ) -> Result<Self, $crate::load::LoadError> {
                Ok($name)
            }
        }
    };
}

pub(crate) use {node_struct, unit_node_struct};

/// Abstract Java classes and interfaces, and concrete classes that have subclasses, for `instanceof`
/// tests with [`NodeType::is`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeClass {
    Expression,
    Statement,
    TypeExpression,
    ABinaryExpression,
    AFunctionExpression,
    InvokeExpression,
    Loop,
    EnhancedForStatement,
    JumpStatement,
    ExportDeclaration,
    MemberDefinition,
    IFunction,
    IPattern,
    DestructuringPattern,
    ITypeExpression,
    Chainable,
    IStatementContainer,
    IJSXName,
    IJSXAttribute,
    IJSXExpression,
    JSXBoundaryElement,
    Identifier,
    ThisExpression,
    ExportSpecifier,
    ImportSpecifier,
}

/// Defines [`NodeKind`], [`NodeType`] and their per-class tables.
///
/// Each row is `Class(Data) "getType()" [superclasses and interfaces, transitively]`.
macro_rules! node_kinds {
    ($($class:ident($data:ty) $java_type:literal [$($super:ident),*],)*) => {
        /// The class and data of a node.
        #[derive(Clone, Debug)]
        pub enum NodeKind {
            $($class($data),)*
        }

        /// The concrete Java class of a node.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum NodeType {
            $($class,)*
        }

        impl NodeKind {
            pub fn node_type(&self) -> NodeType {
                match self {
                    $(NodeKind::$class(_) => NodeType::$class,)*
                }
            }

            /// The Java fields of this node, other than `loc` and `type`.
            pub fn fields(&self) -> Vec<(&'static str, Value<'_>)> {
                match self {
                    $(NodeKind::$class(data) => Fields::fields(data),)*
                }
            }

            /// Loads the fields of a dumped node of the given Java class; `None` for an unknown class.
            pub(crate) fn load(
                class: &str,
                cx: &mut $crate::load::Loader<'_>,
                obj: $crate::load::JsonId,
            ) -> Result<Option<Self>, $crate::load::LoadError> {
                use $crate::load::FromFields;
                Ok(Some(match class {
                    $(stringify!($class) => NodeKind::$class(<$data>::from_fields(cx, obj)?),)*
                    _ => return Ok(None),
                }))
            }
        }

        impl NodeType {
            /// The simple name of the Java class.
            pub fn class_name(self) -> &'static str {
                match self {
                    $(NodeType::$class => stringify!($class),)*
                }
            }

            /// The Java `Node.getType()` tag; this differs from [`Self::class_name`] for
            /// `JSXIdentifier` and `JSXThisExpr`.
            pub fn java_type(self) -> &'static str {
                match self {
                    $(NodeType::$class => $java_type,)*
                }
            }

            /// Java `instanceof` for abstract classes, interfaces and subclassed classes.
            pub fn is(self, class: NodeClass) -> bool {
                let supers: &[NodeClass] = match self {
                    $(NodeType::$class => &[$(NodeClass::$super),*],)*
                };
                supers.contains(&class)
            }
        }
    };
}

/// Node data that can be read from a [`NodeKind`]: the data of one class, or data shared by or
/// embedded in the classes of a family.
pub trait NodeData: Sized {
    fn from_kind(kind: &NodeKind) -> Option<&Self>;
    fn from_kind_mut(kind: &mut NodeKind) -> Option<&mut Self>;
}

/// Implements [`NodeData`]: `Data: Class | Class, ...;`, or `Data: Class.base | ...;` for a
/// superclass struct embedded as `base`.
macro_rules! node_data {
    ($($data:ty : $($class:ident $(.$base:ident)?)|+;)*) => {
        $(
            impl NodeData for $data {
                fn from_kind(kind: &NodeKind) -> Option<&Self> {
                    match kind {
                        $(NodeKind::$class(d) => Some(Borrow::<$data>::borrow(&(*d) $(.$base)?)),)+
                        _ => None,
                    }
                }

                fn from_kind_mut(kind: &mut NodeKind) -> Option<&mut Self> {
                    match kind {
                        $(NodeKind::$class(d) => {
                            Some(BorrowMut::<$data>::borrow_mut(&mut (*d) $(.$base)?))
                        })+
                        _ => None,
                    }
                }
            }
        )*
    };
}

node_kinds! {
    AngularPipeRef(AngularPipeRef) "AngularPipeRef" [Expression],
    ArrayExpression(ArrayExpression) "ArrayExpression" [Expression],
    ArrayPattern(Box<ArrayPattern>) "ArrayPattern" [Expression, DestructuringPattern, IPattern],
    ArrowFunctionExpression(Box<AFunctionExpression>) "ArrowFunctionExpression"
        [Expression, AFunctionExpression, IFunction, IStatementContainer],
    AssignmentExpression(ABinaryExpression) "AssignmentExpression" [Expression, ABinaryExpression],
    AssignmentPattern(ABinaryExpression) "AssignmentPattern" [Expression, ABinaryExpression, IPattern],
    AwaitExpression(AwaitExpression) "AwaitExpression" [Expression],
    BinaryExpression(ABinaryExpression) "BinaryExpression" [Expression, ABinaryExpression],
    BindExpression(BindExpression) "BindExpression" [Expression],
    BlockStatement(BlockStatement) "BlockStatement" [Statement],
    BreakStatement(JumpStatement) "BreakStatement" [Statement, JumpStatement],
    CallExpression(Box<InvokeExpression>) "CallExpression" [Expression, InvokeExpression, Chainable],
    CatchClause(CatchClause) "CatchClause" [Statement],
    ClassBody(ClassBody) "ClassBody" [],
    ClassDeclaration(Box<ClassDeclaration>) "ClassDeclaration" [Statement],
    ClassExpression(Box<ClassExpression>) "ClassExpression" [Expression],
    ComprehensionBlock(ComprehensionBlock) "ComprehensionBlock" [Expression],
    ComprehensionExpression(Box<ComprehensionExpression>) "ComprehensionExpression" [Expression],
    ConditionalExpression(ConditionalExpression) "ConditionalExpression" [Expression],
    ContinueStatement(JumpStatement) "ContinueStatement" [Statement, JumpStatement],
    DebuggerStatement(DebuggerStatement) "DebuggerStatement" [Statement],
    Decorator(Decorator) "Decorator" [Expression],
    DoWhileStatement(DoWhileStatement) "DoWhileStatement" [Statement, Loop],
    DynamicImport(DynamicImport) "DynamicImport" [Expression],
    EmptyStatement(EmptyStatement) "EmptyStatement" [Statement],
    ExportAllDeclaration(ExportAllDeclaration) "ExportAllDeclaration" [Statement, ExportDeclaration],
    ExportDefaultDeclaration(ExportDefaultDeclaration) "ExportDefaultDeclaration"
        [Statement, ExportDeclaration],
    ExportDefaultSpecifier(ExportSpecifier) "ExportDefaultSpecifier" [Expression, ExportSpecifier],
    ExportNamedDeclaration(Box<ExportNamedDeclaration>) "ExportNamedDeclaration"
        [Statement, ExportDeclaration],
    ExportNamespaceSpecifier(ExportSpecifier) "ExportNamespaceSpecifier"
        [Expression, ExportSpecifier],
    ExportSpecifier(ExportSpecifier) "ExportSpecifier" [Expression, ExportSpecifier],
    ExpressionStatement(ExpressionStatement) "ExpressionStatement" [Statement],
    FieldDefinition(Box<FieldDefinition>) "FieldDefinition" [MemberDefinition],
    ForInStatement(ForInStatement) "ForInStatement" [Statement, Loop, EnhancedForStatement],
    ForOfStatement(ForOfStatement) "ForOfStatement" [Statement, Loop, EnhancedForStatement],
    ForStatement(ForStatement) "ForStatement" [Statement, Loop],
    FunctionDeclaration(Box<FunctionDeclaration>) "FunctionDeclaration"
        [Statement, IFunction, IStatementContainer],
    FunctionExpression(Box<AFunctionExpression>) "FunctionExpression"
        [Expression, AFunctionExpression, IFunction, IStatementContainer],
    GeneratedCodeExpr(GeneratedCodeExpr) "GeneratedCodeExpr" [Expression],
    Identifier(Identifier) "Identifier" [Expression, Identifier, IPattern, ITypeExpression],
    IfStatement(IfStatement) "IfStatement" [Statement],
    ImportDeclaration(Box<ImportDeclaration>) "ImportDeclaration" [Statement],
    ImportDefaultSpecifier(ImportSpecifier) "ImportDefaultSpecifier" [Expression, ImportSpecifier],
    ImportNamespaceSpecifier(ImportSpecifier) "ImportNamespaceSpecifier"
        [Expression, ImportSpecifier],
    ImportSpecifier(ImportSpecifier) "ImportSpecifier" [Expression, ImportSpecifier],
    LabeledStatement(LabeledStatement) "LabeledStatement" [Statement],
    LetExpression(LetExpression) "LetExpression" [Expression],
    LetStatement(LetStatement) "LetStatement" [Statement],
    Literal(Literal) "Literal" [Expression, ITypeExpression],
    LogicalExpression(ABinaryExpression) "LogicalExpression" [Expression, ABinaryExpression],
    MemberExpression(MemberExpression) "MemberExpression" [Expression, ITypeExpression, Chainable],
    MetaProperty(MetaProperty) "MetaProperty" [Expression],
    MethodDefinition(Box<MethodDefinition>) "MethodDefinition" [MemberDefinition],
    NewExpression(Box<InvokeExpression>) "NewExpression" [Expression, InvokeExpression, Chainable],
    ObjectExpression(ObjectExpression) "ObjectExpression" [Expression],
    ObjectPattern(Box<ObjectPattern>) "ObjectPattern" [Expression, DestructuringPattern, IPattern],
    ParenthesizedExpression(ParenthesizedExpression) "ParenthesizedExpression" [Expression],
    Program(Box<Program>) "Program" [IStatementContainer],
    Property(Box<Property>) "Property" [],
    RestElement(RestElement) "RestElement" [Expression, IPattern],
    ReturnStatement(ReturnStatement) "ReturnStatement" [Statement],
    SequenceExpression(SequenceExpression) "SequenceExpression" [Expression],
    SpreadElement(SpreadElement) "SpreadElement" [Expression],
    StaticInitializer(Box<StaticInitializer>) "StaticInitializer" [MemberDefinition],
    Super(Super) "Super" [Expression],
    SwitchCase(SwitchCase) "SwitchCase" [Statement],
    SwitchStatement(SwitchStatement) "SwitchStatement" [Statement],
    TaggedTemplateExpression(TaggedTemplateExpression) "TaggedTemplateExpression" [Expression],
    TemplateElement(TemplateElement) "TemplateElement" [Expression],
    TemplateLiteral(Box<TemplateLiteral>) "TemplateLiteral" [Expression],
    ThisExpression(ThisExpression) "ThisExpression" [Expression, ThisExpression],
    ThrowStatement(ThrowStatement) "ThrowStatement" [Statement],
    TryStatement(Box<TryStatement>) "TryStatement" [Statement],
    UnaryExpression(UnaryExpression) "UnaryExpression" [Expression],
    UpdateExpression(UpdateExpression) "UpdateExpression" [Expression],
    VariableDeclaration(VariableDeclaration) "VariableDeclaration" [Statement],
    VariableDeclarator(VariableDeclarator) "VariableDeclarator" [Expression],
    WhileStatement(WhileStatement) "WhileStatement" [Statement, Loop],
    WithStatement(WithStatement) "WithStatement" [Statement],
    XMLAnyName(XMLAnyName) "XMLAnyName" [Expression],
    XMLAttributeSelector(XMLAttributeSelector) "XMLAttributeSelector" [Expression],
    XMLDotDotExpression(XMLDotDotExpression) "XMLDotDotExpression" [Expression],
    XMLFilterExpression(XMLFilterExpression) "XMLFilterExpression" [Expression],
    XMLQualifiedIdentifier(XMLQualifiedIdentifier) "XMLQualifiedIdentifier" [Expression],
    YieldExpression(YieldExpression) "YieldExpression" [Expression],

    // com.semmle.js.ast.jsx
    JSXAttribute(JSXAttribute) "JSXAttribute" [IJSXAttribute],
    JSXClosingElement(JSXClosingElement) "JSXClosingElement" [JSXBoundaryElement],
    JSXElement(JSXElement) "JSXElement" [Expression],
    JSXEmptyExpression(JSXEmptyExpression) "JSXEmptyExpression" [IJSXExpression],
    JSXExpressionContainer(JSXExpressionContainer) "JSXExpressionContainer" [IJSXExpression],
    JSXIdentifier(Identifier) "Identifier"
        [Expression, Identifier, IPattern, ITypeExpression, IJSXName],
    JSXMemberExpression(JSXMemberExpression) "JSXMemberExpression" [Expression, IJSXName],
    JSXNamespacedName(JSXNamespacedName) "JSXNamespacedName" [Expression, IJSXName],
    JSXOpeningElement(JSXOpeningElement) "JSXOpeningElement" [JSXBoundaryElement],
    JSXSpreadAttribute(JSXSpreadAttribute) "JSXSpreadAttribute" [IJSXAttribute],
    JSXThisExpr(ThisExpression) "ThisExpression" [Expression, ThisExpression, IJSXName],

    // com.semmle.ts.ast
    ArrayTypeExpr(ArrayTypeExpr) "ArrayTypeExpr" [TypeExpression, ITypeExpression],
    ConditionalTypeExpr(ConditionalTypeExpr) "ConditionalTypeExpr"
        [TypeExpression, ITypeExpression],
    DecoratorList(DecoratorList) "DecoratorList" [Expression],
    EnumDeclaration(Box<EnumDeclaration>) "EnumDeclaration" [Statement],
    EnumMember(EnumMember) "EnumMember" [],
    ExportAsNamespaceDeclaration(ExportAsNamespaceDeclaration) "ExportAsNamespaceDeclaration"
        [Statement],
    ExportWholeDeclaration(ExportWholeDeclaration) "ExportWholeDeclaration" [Statement],
    ExpressionWithTypeArguments(ExpressionWithTypeArguments) "ExpressionWithTypeArguments"
        [Expression],
    ExternalModuleDeclaration(ExternalModuleDeclaration) "ExternalModuleDeclaration" [Statement],
    ExternalModuleReference(ExternalModuleReference) "ExternalModuleReference" [Expression],
    FunctionTypeExpr(FunctionTypeExpr) "FunctionTypeExpr" [TypeExpression, ITypeExpression],
    GenericTypeExpr(GenericTypeExpr) "GenericTypeExpr" [TypeExpression, ITypeExpression],
    GlobalAugmentationDeclaration(GlobalAugmentationDeclaration) "GlobalAugmentationDeclaration"
        [Statement],
    ImportTypeExpr(ImportTypeExpr) "ImportTypeExpr" [Expression, ITypeExpression],
    ImportWholeDeclaration(ImportWholeDeclaration) "ImportWholeDeclaration" [Statement],
    IndexedAccessTypeExpr(IndexedAccessTypeExpr) "IndexedAccessTypeExpr"
        [TypeExpression, ITypeExpression],
    InferTypeExpr(InferTypeExpr) "InferTypeExpr" [TypeExpression, ITypeExpression],
    InterfaceDeclaration(Box<InterfaceDeclaration>) "InterfaceDeclaration" [Statement],
    InterfaceTypeExpr(InterfaceTypeExpr) "InterfaceTypeExpr" [TypeExpression, ITypeExpression],
    IntersectionTypeExpr(IntersectionTypeExpr) "IntersectionTypeExpr"
        [TypeExpression, ITypeExpression],
    KeywordTypeExpr(KeywordTypeExpr) "KeywordTypeExpr" [TypeExpression, ITypeExpression],
    MappedTypeExpr(MappedTypeExpr) "MappedTypeExpr" [TypeExpression, ITypeExpression],
    NamespaceDeclaration(NamespaceDeclaration) "NamespaceDeclaration" [Statement],
    NonNullAssertion(NonNullAssertion) "NonNullAssertion" [Expression],
    OptionalTypeExpr(OptionalTypeExpr) "OptionalTypeExpr" [TypeExpression, ITypeExpression],
    ParenthesizedTypeExpr(ParenthesizedTypeExpr) "ParenthesizedTypeExpr"
        [TypeExpression, ITypeExpression],
    PredicateTypeExpr(PredicateTypeExpr) "PredicateTypeExpr" [TypeExpression, ITypeExpression],
    RestTypeExpr(RestTypeExpr) "RestTypeExpr" [TypeExpression, ITypeExpression],
    SatisfiesExpr(SatisfiesExpr) "SatisfiesExpr" [Expression],
    TemplateLiteralTypeExpr(Box<TemplateLiteralTypeExpr>) "TemplateLiteralTypeExpr"
        [TypeExpression, ITypeExpression],
    TupleTypeExpr(Box<TupleTypeExpr>) "TupleTypeExpr" [TypeExpression, ITypeExpression],
    TypeAliasDeclaration(TypeAliasDeclaration) "TypeAliasDeclaration" [Statement],
    TypeAssertion(TypeAssertion) "TypeAssertion" [Expression],
    TypeParameter(TypeParameter) "TypeParameter" [TypeExpression, ITypeExpression],
    TypeofTypeExpr(TypeofTypeExpr) "TypeofTypeExpr" [TypeExpression, ITypeExpression],
    UnaryTypeExpr(UnaryTypeExpr) "UnaryTypeExpr" [TypeExpression, ITypeExpression],
    UnionTypeExpr(UnionTypeExpr) "UnionTypeExpr" [TypeExpression, ITypeExpression],
}

impl NodeType {
    /// The fully qualified name of the Java class.
    pub fn java_class(self) -> String {
        let package = match self {
            NodeType::JSXAttribute
            | NodeType::JSXClosingElement
            | NodeType::JSXElement
            | NodeType::JSXEmptyExpression
            | NodeType::JSXExpressionContainer
            | NodeType::JSXIdentifier
            | NodeType::JSXMemberExpression
            | NodeType::JSXNamespacedName
            | NodeType::JSXOpeningElement
            | NodeType::JSXSpreadAttribute
            | NodeType::JSXThisExpr => "com.semmle.js.ast.jsx",
            NodeType::ArrayTypeExpr
            | NodeType::ConditionalTypeExpr
            | NodeType::DecoratorList
            | NodeType::EnumDeclaration
            | NodeType::EnumMember
            | NodeType::ExportAsNamespaceDeclaration
            | NodeType::ExportWholeDeclaration
            | NodeType::ExpressionWithTypeArguments
            | NodeType::ExternalModuleDeclaration
            | NodeType::ExternalModuleReference
            | NodeType::FunctionTypeExpr
            | NodeType::GenericTypeExpr
            | NodeType::GlobalAugmentationDeclaration
            | NodeType::ImportTypeExpr
            | NodeType::ImportWholeDeclaration
            | NodeType::IndexedAccessTypeExpr
            | NodeType::InferTypeExpr
            | NodeType::InterfaceDeclaration
            | NodeType::InterfaceTypeExpr
            | NodeType::IntersectionTypeExpr
            | NodeType::KeywordTypeExpr
            | NodeType::MappedTypeExpr
            | NodeType::NamespaceDeclaration
            | NodeType::NonNullAssertion
            | NodeType::OptionalTypeExpr
            | NodeType::ParenthesizedTypeExpr
            | NodeType::PredicateTypeExpr
            | NodeType::RestTypeExpr
            | NodeType::SatisfiesExpr
            | NodeType::TemplateLiteralTypeExpr
            | NodeType::TupleTypeExpr
            | NodeType::TypeAliasDeclaration
            | NodeType::TypeAssertion
            | NodeType::TypeParameter
            | NodeType::TypeofTypeExpr
            | NodeType::UnaryTypeExpr
            | NodeType::UnionTypeExpr => "com.semmle.ts.ast",
            _ => "com.semmle.js.ast",
        };
        format!("{package}.{}", self.class_name())
    }
}

node_data! {
    AngularPipeRef: AngularPipeRef;
    ArrayExpression: ArrayExpression;
    ArrayPattern: ArrayPattern;
    AFunctionExpression: ArrowFunctionExpression | FunctionExpression;
    ABinaryExpression: AssignmentExpression | AssignmentPattern | BinaryExpression | LogicalExpression;
    AwaitExpression: AwaitExpression;
    BindExpression: BindExpression;
    BlockStatement: BlockStatement;
    JumpStatement: BreakStatement | ContinueStatement;
    InvokeExpression: CallExpression | NewExpression;
    CatchClause: CatchClause;
    ClassBody: ClassBody;
    ClassDeclaration: ClassDeclaration;
    ClassExpression: ClassExpression;
    ComprehensionBlock: ComprehensionBlock;
    ComprehensionExpression: ComprehensionExpression;
    ConditionalExpression: ConditionalExpression;
    DebuggerStatement: DebuggerStatement;
    Decorator: Decorator;
    DoWhileStatement: DoWhileStatement;
    DynamicImport: DynamicImport;
    EmptyStatement: EmptyStatement;
    ExportAllDeclaration: ExportAllDeclaration;
    ExportDefaultDeclaration: ExportDefaultDeclaration;
    ExportSpecifier: ExportDefaultSpecifier | ExportNamespaceSpecifier | ExportSpecifier;
    ExportNamedDeclaration: ExportNamedDeclaration;
    ExpressionStatement: ExpressionStatement;
    FieldDefinition: FieldDefinition;
    MemberDefinition: FieldDefinition.base | MethodDefinition.base | StaticInitializer.base;
    ForInStatement: ForInStatement;
    ForOfStatement: ForOfStatement;
    EnhancedForStatement: ForInStatement.base | ForOfStatement.base;
    ForStatement: ForStatement;
    FunctionDeclaration: FunctionDeclaration;
    GeneratedCodeExpr: GeneratedCodeExpr;
    Identifier: Identifier | JSXIdentifier;
    IfStatement: IfStatement;
    ImportDeclaration: ImportDeclaration;
    ImportSpecifier: ImportDefaultSpecifier | ImportNamespaceSpecifier | ImportSpecifier;
    LabeledStatement: LabeledStatement;
    LetExpression: LetExpression;
    LetStatement: LetStatement;
    Literal: Literal;
    MemberExpression: MemberExpression;
    MetaProperty: MetaProperty;
    MethodDefinition: MethodDefinition;
    ObjectExpression: ObjectExpression;
    ObjectPattern: ObjectPattern;
    ParenthesizedExpression: ParenthesizedExpression;
    Program: Program;
    Property: Property;
    RestElement: RestElement;
    ReturnStatement: ReturnStatement;
    SequenceExpression: SequenceExpression;
    SpreadElement: SpreadElement;
    StaticInitializer: StaticInitializer;
    Super: Super;
    SwitchCase: SwitchCase;
    SwitchStatement: SwitchStatement;
    TaggedTemplateExpression: TaggedTemplateExpression;
    TemplateElement: TemplateElement;
    TemplateLiteral: TemplateLiteral;
    ThisExpression: ThisExpression | JSXThisExpr;
    ThrowStatement: ThrowStatement;
    TryStatement: TryStatement;
    UnaryExpression: UnaryExpression;
    UpdateExpression: UpdateExpression;
    VariableDeclaration: VariableDeclaration;
    VariableDeclarator: VariableDeclarator;
    WhileStatement: WhileStatement;
    WithStatement: WithStatement;
    XMLAnyName: XMLAnyName;
    XMLAttributeSelector: XMLAttributeSelector;
    XMLDotDotExpression: XMLDotDotExpression;
    XMLFilterExpression: XMLFilterExpression;
    XMLQualifiedIdentifier: XMLQualifiedIdentifier;
    YieldExpression: YieldExpression;
    JSXAttribute: JSXAttribute;
    JSXClosingElement: JSXClosingElement;
    JSXElement: JSXElement;
    JSXEmptyExpression: JSXEmptyExpression;
    JSXExpressionContainer: JSXExpressionContainer;
    JSXMemberExpression: JSXMemberExpression;
    JSXNamespacedName: JSXNamespacedName;
    JSXOpeningElement: JSXOpeningElement;
    JSXSpreadAttribute: JSXSpreadAttribute;
    ArrayTypeExpr: ArrayTypeExpr;
    ConditionalTypeExpr: ConditionalTypeExpr;
    DecoratorList: DecoratorList;
    EnumDeclaration: EnumDeclaration;
    EnumMember: EnumMember;
    ExportAsNamespaceDeclaration: ExportAsNamespaceDeclaration;
    ExportWholeDeclaration: ExportWholeDeclaration;
    ExpressionWithTypeArguments: ExpressionWithTypeArguments;
    ExternalModuleDeclaration: ExternalModuleDeclaration;
    ExternalModuleReference: ExternalModuleReference;
    FunctionTypeExpr: FunctionTypeExpr;
    GenericTypeExpr: GenericTypeExpr;
    GlobalAugmentationDeclaration: GlobalAugmentationDeclaration;
    ImportTypeExpr: ImportTypeExpr;
    ImportWholeDeclaration: ImportWholeDeclaration;
    IndexedAccessTypeExpr: IndexedAccessTypeExpr;
    InferTypeExpr: InferTypeExpr;
    InterfaceDeclaration: InterfaceDeclaration;
    InterfaceTypeExpr: InterfaceTypeExpr;
    IntersectionTypeExpr: IntersectionTypeExpr;
    KeywordTypeExpr: KeywordTypeExpr;
    MappedTypeExpr: MappedTypeExpr;
    NamespaceDeclaration: NamespaceDeclaration;
    NonNullAssertion: NonNullAssertion;
    OptionalTypeExpr: OptionalTypeExpr;
    ParenthesizedTypeExpr: ParenthesizedTypeExpr;
    PredicateTypeExpr: PredicateTypeExpr;
    RestTypeExpr: RestTypeExpr;
    SatisfiesExpr: SatisfiesExpr;
    TemplateLiteralTypeExpr: TemplateLiteralTypeExpr;
    TupleTypeExpr: TupleTypeExpr;
    TypeAliasDeclaration: TypeAliasDeclaration;
    TypeAssertion: TypeAssertion;
    TypeParameter: TypeParameter;
    TypeofTypeExpr: TypeofTypeExpr;
    UnaryTypeExpr: UnaryTypeExpr;
    UnionTypeExpr: UnionTypeExpr;
}
