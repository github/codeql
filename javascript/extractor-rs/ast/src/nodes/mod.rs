//! The node classes of the AST.
//!
//! Every concrete Java node class is a [`NodeKind`] variant (and a [`NodeType`]). The variant's data
//! is a struct named after the Java class whose fields are the Java fields. Classes whose Java
//! superclass declares all their fields share that superclass's struct (for example `CallExpression`
//! and `NewExpression` both carry an [`InvokeExpression`]), and classes that add fields to an abstract
//! superclass embed its struct as `base` (for example [`ForInStatement`] embeds an
//! [`EnhancedForStatement`]). [`crate::Ast::get`] returns such shared or embedded structs for every
//! class of the family, like a Java cast to the superclass. Classes whose fields (Java names, types
//! and order) match those of an unrelated class are type aliases of its struct (for example
//! `ThrowStatement` of [`ReturnStatement`]); structs read with `get` are not aliased.
//!
//! Java fields holding a single node are `Option<NodeId>` (Java allows `null` almost everywhere),
//! node lists are `Vec<NodeId>`, or `Vec<Option<NodeId>>` where producers store `null` elements. A
//! `null` list is represented by an empty one. Java `String` fields are [`Text`], or [`JsStr`] for
//! values that can contain unpaired surrogates.
//!
//! The TypeScript symbol and type-id fields (`symbol`, `typeSymbol`, `staticTypeId`, ...) are not
//! ported: the extractor runs no type checker, so there are no checker symbols or types (Java's
//! fields are always `-1`).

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
    };
}

pub(crate) use {node_struct, unit_node_struct};

/// Abstract Java classes and interfaces, for `instanceof` tests with [`NodeType::is`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeClass {
    Expression,
    Statement,
    AFunctionExpression,
    Loop,
    ExportDeclaration,
    IFunction,
    IPattern,
    DestructuringPattern,
    ITypeExpression,
    Chainable,
    IJSXName,
}

/// Defines [`NodeKind`], [`NodeType`] and their per-class tables.
///
/// Rows `Class(Data) [superclasses and interfaces, transitively]` follow the Java package of their
/// classes.
macro_rules! node_kinds {
    ($($package:literal: $($class:ident($data:ty) [$($super:ident),*],)*)*) => {
        /// The class and data of a node.
        #[derive(Clone, Debug)]
        pub enum NodeKind {
            $($($class($data),)*)*
        }

        /// The concrete Java class of a node.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum NodeType {
            $($($class,)*)*
        }

        impl NodeKind {
            pub fn node_type(&self) -> NodeType {
                match self {
                    $($(NodeKind::$class(_) => NodeType::$class,)*)*
                }
            }

            /// The Java fields of this node, other than `loc` and `type`.
            pub fn fields(&self) -> Vec<(&'static str, Value<'_>)> {
                match self {
                    $($(NodeKind::$class(data) => Fields::fields(data),)*)*
                }
            }
        }

        impl NodeType {
            /// The simple name of the Java class.
            pub fn class_name(self) -> &'static str {
                match self {
                    $($(NodeType::$class => stringify!($class),)*)*
                }
            }

            /// The fully qualified name of the Java class.
            pub fn java_class(self) -> String {
                let package = match self {
                    $($(NodeType::$class)|* => $package,)*
                };
                format!("{package}.{}", self.class_name())
            }

            /// Java `instanceof` for abstract classes and interfaces.
            pub fn is(self, class: NodeClass) -> bool {
                let supers: &[NodeClass] = match self {
                    $($(NodeType::$class => &[$(NodeClass::$super),*],)*)*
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
    "com.semmle.js.ast":
    AngularPipeRef(AngularPipeRef) [Expression],
    ArrayExpression(ArrayExpression) [Expression],
    ArrayPattern(Box<ArrayPattern>) [Expression, DestructuringPattern, IPattern],
    ArrowFunctionExpression(Box<AFunctionExpression>) [Expression, AFunctionExpression, IFunction],
    AssignmentExpression(ABinaryExpression) [Expression],
    AssignmentPattern(ABinaryExpression) [Expression, IPattern],
    AwaitExpression(AwaitExpression) [Expression],
    BinaryExpression(ABinaryExpression) [Expression],
    BindExpression(BindExpression) [Expression],
    BlockStatement(BlockStatement) [Statement],
    BreakStatement(JumpStatement) [Statement],
    CallExpression(Box<InvokeExpression>) [Expression, Chainable],
    CatchClause(CatchClause) [Statement],
    ClassBody(ClassBody) [],
    ClassDeclaration(Box<ClassDeclaration>) [Statement],
    ClassExpression(Box<ClassExpression>) [Expression],
    ComprehensionBlock(ComprehensionBlock) [Expression],
    ComprehensionExpression(Box<ComprehensionExpression>) [Expression],
    ConditionalExpression(ConditionalExpression) [Expression],
    ContinueStatement(JumpStatement) [Statement],
    DebuggerStatement(DebuggerStatement) [Statement],
    Decorator(Decorator) [Expression],
    DoWhileStatement(DoWhileStatement) [Statement, Loop],
    DynamicImport(DynamicImport) [Expression],
    EmptyStatement(EmptyStatement) [Statement],
    ExportAllDeclaration(ExportAllDeclaration) [Statement, ExportDeclaration],
    ExportDefaultDeclaration(ExportDefaultDeclaration) [Statement, ExportDeclaration],
    ExportDefaultSpecifier(ExportSpecifier) [Expression],
    ExportNamedDeclaration(Box<ExportNamedDeclaration>) [Statement, ExportDeclaration],
    ExportNamespaceSpecifier(ExportSpecifier) [Expression],
    ExportSpecifier(ExportSpecifier) [Expression],
    ExpressionStatement(ExpressionStatement) [Statement],
    FieldDefinition(Box<FieldDefinition>) [],
    ForInStatement(ForInStatement) [Statement, Loop],
    ForOfStatement(ForOfStatement) [Statement, Loop],
    ForStatement(ForStatement) [Statement, Loop],
    FunctionDeclaration(Box<FunctionDeclaration>) [Statement, IFunction],
    FunctionExpression(Box<AFunctionExpression>) [Expression, AFunctionExpression, IFunction],
    GeneratedCodeExpr(GeneratedCodeExpr) [Expression],
    Identifier(Identifier) [Expression, IPattern, ITypeExpression],
    IfStatement(IfStatement) [Statement],
    ImportDeclaration(Box<ImportDeclaration>) [Statement],
    ImportDefaultSpecifier(ImportSpecifier) [Expression],
    ImportNamespaceSpecifier(ImportSpecifier) [Expression],
    ImportSpecifier(ImportSpecifier) [Expression],
    LabeledStatement(LabeledStatement) [Statement],
    LetExpression(LetExpression) [Expression],
    LetStatement(LetStatement) [Statement],
    Literal(Literal) [Expression, ITypeExpression],
    LogicalExpression(ABinaryExpression) [Expression],
    MemberExpression(MemberExpression) [Expression, ITypeExpression, Chainable],
    MetaProperty(MetaProperty) [Expression],
    MethodDefinition(Box<MethodDefinition>) [],
    NewExpression(Box<InvokeExpression>) [Expression, Chainable],
    ObjectExpression(ObjectExpression) [Expression],
    ObjectPattern(Box<ObjectPattern>) [Expression, DestructuringPattern, IPattern],
    ParenthesizedExpression(ParenthesizedExpression) [Expression],
    Program(Box<Program>) [],
    Property(Box<Property>) [],
    RestElement(RestElement) [Expression, IPattern],
    ReturnStatement(ReturnStatement) [Statement],
    SequenceExpression(SequenceExpression) [Expression],
    SpreadElement(SpreadElement) [Expression],
    StaticInitializer(Box<StaticInitializer>) [],
    Super(Super) [Expression],
    SwitchCase(SwitchCase) [Statement],
    SwitchStatement(SwitchStatement) [Statement],
    TaggedTemplateExpression(TaggedTemplateExpression) [Expression],
    TemplateElement(TemplateElement) [Expression],
    TemplateLiteral(Box<TemplateLiteral>) [Expression],
    ThisExpression(ThisExpression) [Expression],
    ThrowStatement(ThrowStatement) [Statement],
    TryStatement(Box<TryStatement>) [Statement],
    UnaryExpression(UnaryExpression) [Expression],
    UpdateExpression(UpdateExpression) [Expression],
    VariableDeclaration(VariableDeclaration) [Statement],
    VariableDeclarator(VariableDeclarator) [Expression],
    WhileStatement(WhileStatement) [Statement, Loop],
    WithStatement(WithStatement) [Statement],
    XMLAnyName(XMLAnyName) [Expression],
    XMLAttributeSelector(XMLAttributeSelector) [Expression],
    XMLDotDotExpression(XMLDotDotExpression) [Expression],
    XMLFilterExpression(XMLFilterExpression) [Expression],
    YieldExpression(YieldExpression) [Expression],

    "com.semmle.js.ast.jsx":
    JSXAttribute(JSXAttribute) [],
    JSXClosingElement(JSXClosingElement) [],
    JSXElement(JSXElement) [Expression],
    JSXEmptyExpression(JSXEmptyExpression) [],
    JSXExpressionContainer(JSXExpressionContainer) [],
    JSXIdentifier(Identifier) [Expression, IPattern, ITypeExpression, IJSXName],
    JSXMemberExpression(JSXMemberExpression) [Expression, IJSXName],
    JSXNamespacedName(JSXNamespacedName) [Expression, IJSXName],
    JSXOpeningElement(JSXOpeningElement) [],
    JSXSpreadAttribute(JSXSpreadAttribute) [],
    JSXThisExpr(ThisExpression) [Expression, IJSXName],

    "com.semmle.ts.ast":
    ArrayTypeExpr(ArrayTypeExpr) [ITypeExpression],
    ConditionalTypeExpr(ConditionalTypeExpr) [ITypeExpression],
    DecoratorList(DecoratorList) [Expression],
    EnumDeclaration(Box<EnumDeclaration>) [Statement],
    EnumMember(EnumMember) [],
    ExportAsNamespaceDeclaration(ExportAsNamespaceDeclaration) [Statement],
    ExportWholeDeclaration(ExportWholeDeclaration) [Statement],
    ExpressionWithTypeArguments(ExpressionWithTypeArguments) [Expression],
    ExternalModuleDeclaration(ExternalModuleDeclaration) [Statement],
    ExternalModuleReference(ExternalModuleReference) [Expression],
    FunctionTypeExpr(FunctionTypeExpr) [ITypeExpression],
    GenericTypeExpr(GenericTypeExpr) [ITypeExpression],
    GlobalAugmentationDeclaration(GlobalAugmentationDeclaration) [Statement],
    ImportTypeExpr(ImportTypeExpr) [Expression, ITypeExpression],
    ImportWholeDeclaration(ImportWholeDeclaration) [Statement],
    IndexedAccessTypeExpr(IndexedAccessTypeExpr) [ITypeExpression],
    InferTypeExpr(InferTypeExpr) [ITypeExpression],
    InterfaceDeclaration(Box<InterfaceDeclaration>) [Statement],
    InterfaceTypeExpr(InterfaceTypeExpr) [ITypeExpression],
    IntersectionTypeExpr(IntersectionTypeExpr) [ITypeExpression],
    KeywordTypeExpr(KeywordTypeExpr) [ITypeExpression],
    MappedTypeExpr(MappedTypeExpr) [ITypeExpression],
    NamespaceDeclaration(NamespaceDeclaration) [Statement],
    NonNullAssertion(NonNullAssertion) [Expression],
    OptionalTypeExpr(OptionalTypeExpr) [ITypeExpression],
    ParenthesizedTypeExpr(ParenthesizedTypeExpr) [ITypeExpression],
    PredicateTypeExpr(PredicateTypeExpr) [ITypeExpression],
    RestTypeExpr(RestTypeExpr) [ITypeExpression],
    SatisfiesExpr(SatisfiesExpr) [Expression],
    TemplateLiteralTypeExpr(Box<TemplateLiteral>) [ITypeExpression],
    TupleTypeExpr(Box<TupleTypeExpr>) [ITypeExpression],
    TypeAliasDeclaration(TypeAliasDeclaration) [Statement],
    TypeAssertion(TypeAssertion) [Expression],
    TypeParameter(TypeParameter) [ITypeExpression],
    TypeofTypeExpr(TypeofTypeExpr) [ITypeExpression],
    UnaryTypeExpr(UnaryTypeExpr) [ITypeExpression],
    UnionTypeExpr(UnionTypeExpr) [ITypeExpression],
}

impl NodeType {
    /// The Java `Node.getType()` tag; this differs from [`Self::class_name`] for `JSXIdentifier`
    /// and `JSXThisExpr`.
    pub fn java_type(self) -> &'static str {
        match self {
            NodeType::JSXIdentifier => "Identifier",
            NodeType::JSXThisExpr => "ThisExpression",
            _ => self.class_name(),
        }
    }
}

/// Java's failing cast of a node of type `ty` to `class`. It fails the extraction of the file in
/// Java, so this panics with the `toString()` of Java's `ClassCastException` (see `CONTRACTS.md`).
pub fn class_cast(ty: NodeType, class: &str) -> ! {
    let from = ty.java_class();
    panic!(
        "java.lang.ClassCastException: class {from} cannot be cast to class {class} ({from} and \
         {class} are in unnamed module of loader 'app')"
    )
}

node_data! {
    ArrayExpression: ArrayExpression;
    AFunctionExpression: ArrowFunctionExpression | FunctionExpression;
    ABinaryExpression: AssignmentExpression | AssignmentPattern | BinaryExpression | LogicalExpression;
    BlockStatement: BlockStatement;
    JumpStatement: BreakStatement | ContinueStatement;
    InvokeExpression: CallExpression | NewExpression;
    CatchClause: CatchClause;
    ClassBody: ClassBody;
    ClassExpression: ClassExpression;
    ComprehensionBlock: ComprehensionBlock;
    Decorator: Decorator;
    ExportSpecifier: ExportDefaultSpecifier | ExportNamespaceSpecifier | ExportSpecifier;
    ExpressionStatement: ExpressionStatement;
    MemberDefinition: FieldDefinition.base | MethodDefinition.base | StaticInitializer.base;
    ForOfStatement: ForOfStatement;
    EnhancedForStatement: ForInStatement.base | ForOfStatement.base;
    FunctionDeclaration: FunctionDeclaration;
    Identifier: Identifier | JSXIdentifier;
    ImportDeclaration: ImportDeclaration;
    ImportSpecifier: ImportDefaultSpecifier | ImportNamespaceSpecifier | ImportSpecifier;
    Literal: Literal;
    MethodDefinition: MethodDefinition;
    Property: Property;
    SequenceExpression: SequenceExpression;
    SwitchCase: SwitchCase;
    TemplateElement: TemplateElement;
    ThisExpression: ThisExpression | JSXThisExpr;
    VariableDeclaration: VariableDeclaration;
    VariableDeclarator: VariableDeclarator;
    JSXOpeningElement: JSXOpeningElement;
    EnumMember: EnumMember;
    TypeParameter: TypeParameter;
}
