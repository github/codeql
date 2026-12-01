//! Node classes of `com.semmle.js.ast`.

use super::{node_struct, unit_node_struct};
use crate::dump::{Value, tagged_str};
use crate::literal::{LiteralKind, LiteralValue};
use crate::{JsStr, NodeId, Text};

/// Defines a Java enum ported as a fieldless Rust enum, rendered by its Java constant name.
macro_rules! java_enum {
    ($(#[$meta:meta])* pub enum $name:ident { $($variant:ident = $java:literal),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name {
            $($variant,)*
        }

        impl $name {
            /// The Java constant name (`Enum#name()`).
            pub fn java_name(self) -> &'static str {
                match self {
                    $($name::$variant => $java,)*
                }
            }
        }

        impl From<&$name> for Value<'_> {
            fn from(v: &$name) -> Self {
                Value::Label(v.java_name())
            }
        }

        impl $crate::load::FromJson for $name {
            fn from_json(
                cx: &mut $crate::load::Loader<'_>,
                v: $crate::load::JsonId,
            ) -> Result<Self, $crate::load::LoadError> {
                match cx.label(v)?.as_str() {
                    $($java => Ok($name::$variant),)*
                    other => Err($crate::load::LoadError::new(format!(
                        "unknown {} constant {other:?}",
                        stringify!($name)
                    ))),
                }
            }
        }
    };
}

pub(crate) use java_enum;

node_struct! {
    /// The function data shared by function declarations and expressions; not a node.
    ///
    /// Port of `com.semmle.js.ast.AFunction`; build it with [`crate::Ast::make_function`], which
    /// splits the raw parameters like the Java constructor.
    pub struct AFunction {
        "id" => id: Option<NodeId>,
        "params" => params: Vec<NodeId>,
        "allParams" => all_params: Vec<NodeId>,
        "rawParams" => raw_params: Vec<NodeId>,
        /// The default value of each parameter in `params`, or `None`.
        "defaults" => defaults: Vec<Option<NodeId>>,
        "rest" => rest: Option<NodeId>,
        "body" => body: Option<NodeId>,
        "generator" => generator: bool,
        "async" => is_async: bool,
        "typeParameters" => type_parameters: Vec<NodeId>,
        "returnType" => return_type: Option<NodeId>,
        /// The type annotation of each parameter, or `None`.
        "parameterTypes" => parameter_types: Vec<Option<NodeId>>,
        "thisParameterType" => this_parameter_type: Option<NodeId>,
        /// The `DecoratorList` of each parameter, or `None`.
        "parameterDecorators" => parameter_decorators: Vec<Option<NodeId>>,
        "optionalParameterIndices" => optional_parameter_indices: Vec<i32>,
    }
}

impl AFunction {
    // Port of com.semmle.js.ast.AFunction#hasDefault/getDefault.
    pub fn default(&self, i: usize) -> Option<NodeId> {
        self.defaults.get(i).copied().flatten()
    }

    // Port of com.semmle.js.ast.AFunction#getParameterType.
    pub fn parameter_type(&self, i: usize) -> Option<NodeId> {
        self.parameter_types.get(i).copied().flatten()
    }
}

node_struct! {
    /// The class data shared by class declarations and expressions; not a node.
    ///
    /// Port of `com.semmle.js.ast.AClass`.
    pub struct AClass {
        "id" => id: Option<NodeId>,
        "typeParameters" => type_parameters: Vec<NodeId>,
        "superClass" => super_class: Option<NodeId>,
        "superInterfaces" => super_interfaces: Vec<NodeId>,
        "body" => body: Option<NodeId>,
        "decorators" => decorators: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.AngularPipeRef`.
    pub struct AngularPipeRef {
        "identifier" => identifier: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ArrayExpression`; omitted elements are `None`.
    pub struct ArrayExpression {
        "elements" => elements: Vec<Option<NodeId>>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ArrayPattern`; build it with [`crate::Ast::make_array_pattern`].
    pub struct ArrayPattern {
        "elements" => elements: Vec<Option<NodeId>>,
        "rawElements" => raw_elements: Vec<Option<NodeId>>,
        "defaults" => defaults: Vec<Option<NodeId>>,
        "restPattern" => rest_pattern: Option<NodeId>,
    }
}

node_struct! {
    /// Data of `FunctionExpression` and `ArrowFunctionExpression`.
    ///
    /// Port of `com.semmle.js.ast.AFunctionExpression`.
    pub struct AFunctionExpression {
        "fn" => function: AFunction,
    }
}

node_struct! {
    /// Data of `AssignmentExpression`, `AssignmentPattern`, `BinaryExpression` and
    /// `LogicalExpression`.
    ///
    /// Port of `com.semmle.js.ast.ABinaryExpression`.
    pub struct ABinaryExpression {
        "operator" => operator: Text,
        "left" => left: NodeId,
        "right" => right: NodeId,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.AwaitExpression`.
    pub struct AwaitExpression {
        "argument" => argument: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.BindExpression`.
    pub struct BindExpression {
        "object" => object: Option<NodeId>,
        "callee" => callee: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.BlockStatement`.
    pub struct BlockStatement {
        "body" => body: Vec<NodeId>,
    }
}

node_struct! {
    /// Data of `BreakStatement` and `ContinueStatement`.
    ///
    /// Port of `com.semmle.js.ast.JumpStatement`.
    pub struct JumpStatement {
        "label" => label: Option<NodeId>,
    }
}

node_struct! {
    /// Data of `CallExpression` and `NewExpression`.
    ///
    /// Port of `com.semmle.js.ast.InvokeExpression`.
    pub struct InvokeExpression {
        "callee" => callee: Option<NodeId>,
        "typeArguments" => type_arguments: Vec<NodeId>,
        "arguments" => arguments: Vec<NodeId>,
        "optional" => optional: bool,
        "onOptionalChain" => on_optional_chain: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.CatchClause`.
    pub struct CatchClause {
        "param" => param: Option<NodeId>,
        "guard" => guard: Option<NodeId>,
        "body" => body: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ClassBody`.
    pub struct ClassBody {
        "body" => body: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ClassDeclaration`.
    pub struct ClassDeclaration {
        "klass" => class: AClass,
        "hasDeclareKeyword" => has_declare_keyword: bool,
        "hasAbstractKeyword" => has_abstract_keyword: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ClassExpression`.
    pub struct ClassExpression {
        "klass" => class: AClass,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ComprehensionBlock`.
    pub struct ComprehensionBlock {
        "left" => left: Option<NodeId>,
        "right" => right: Option<NodeId>,
        "of" => of: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ComprehensionExpression`.
    pub struct ComprehensionExpression {
        "body" => body: Option<NodeId>,
        "blocks" => blocks: Vec<NodeId>,
        "filter" => filter: Option<NodeId>,
        "generator" => generator: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ConditionalExpression`.
    pub struct ConditionalExpression {
        "test" => test: Option<NodeId>,
        "consequent" => consequent: Option<NodeId>,
        "alternate" => alternate: Option<NodeId>,
    }
}

unit_node_struct! {
    /// Port of `com.semmle.js.ast.DebuggerStatement`.
    pub struct DebuggerStatement;
}

node_struct! {
    /// Port of `com.semmle.js.ast.Decorator`.
    pub struct Decorator {
        "expression" => expression: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.DoWhileStatement`.
    pub struct DoWhileStatement {
        "body" => body: Option<NodeId>,
        "test" => test: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.DynamicImport`.
    pub struct DynamicImport {
        "source" => source: Option<NodeId>,
        "attributes" => attributes: Option<NodeId>,
    }
}

unit_node_struct! {
    /// Port of `com.semmle.js.ast.EmptyStatement`.
    pub struct EmptyStatement;
}

node_struct! {
    /// Port of `com.semmle.js.ast.ExportAllDeclaration`.
    pub struct ExportAllDeclaration {
        "source" => source: Option<NodeId>,
        "attributes" => attributes: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ExportDefaultDeclaration`.
    pub struct ExportDefaultDeclaration {
        "declaration" => declaration: Option<NodeId>,
    }
}

node_struct! {
    /// Data of `ExportSpecifier`, `ExportDefaultSpecifier` and `ExportNamespaceSpecifier`; build it
    /// with [`crate::Ast::make_export_specifier`].
    ///
    /// Port of `com.semmle.js.ast.ExportSpecifier`.
    pub struct ExportSpecifier {
        "local" => local: Option<NodeId>,
        "exported" => exported: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ExportNamedDeclaration`.
    pub struct ExportNamedDeclaration {
        "declaration" => declaration: Option<NodeId>,
        "specifiers" => specifiers: Vec<NodeId>,
        "source" => source: Option<NodeId>,
        "attributes" => attributes: Option<NodeId>,
        "hasTypeKeyword" => has_type_keyword: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ExpressionStatement`.
    pub struct ExpressionStatement {
        "expression" => expression: Option<NodeId>,
    }
}

node_struct! {
    /// The data shared by member definitions, embedded as `base` in [`MethodDefinition`],
    /// [`FieldDefinition`] and [`StaticInitializer`].
    ///
    /// Port of `com.semmle.js.ast.MemberDefinition`.
    pub struct MemberDefinition {
        /// A bitmask of [`crate::DeclarationFlags`].
        "flags" => flags: i32,
        "key" => key: Option<NodeId>,
        "value" => value: Option<NodeId>,
        "decorators" => decorators: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.FieldDefinition`.
    pub struct FieldDefinition {
        base base: MemberDefinition,
        "typeAnnotation" => type_annotation: Option<NodeId>,
        /// The index of the constructor parameter this field is declared by, or -1.
        "fieldParameterIndex" => field_parameter_index: i32,
    }
}

java_enum! {
    /// Port of `com.semmle.js.ast.MethodDefinition.Kind`.
    pub enum MethodKind {
        Constructor = "CONSTRUCTOR",
        Method = "METHOD",
        Get = "GET",
        Set = "SET",
        FunctionCallSignature = "FUNCTION_CALL_SIGNATURE",
        ConstructorCallSignature = "CONSTRUCTOR_CALL_SIGNATURE",
        IndexSignature = "INDEX_SIGNATURE",
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.MethodDefinition`.
    pub struct MethodDefinition {
        base base: MemberDefinition,
        "kind" => kind: MethodKind,
        "parameterFields" => parameter_fields: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.StaticInitializer`; its `value` is the block.
    pub struct StaticInitializer {
        base base: MemberDefinition,
    }
}

node_struct! {
    /// The data shared by `for-in` and `for-of` statements, embedded as `base`; build it with
    /// [`crate::Ast::make_enhanced_for`].
    ///
    /// Port of `com.semmle.js.ast.EnhancedForStatement` (and the `body` of `Loop`).
    pub struct EnhancedForStatement {
        "body" => body: Option<NodeId>,
        "left" => left: Option<NodeId>,
        "defaultValue" => default_value: Option<NodeId>,
        "right" => right: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ForInStatement`.
    pub struct ForInStatement {
        base base: EnhancedForStatement,
        "each" => each: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ForOfStatement`.
    pub struct ForOfStatement {
        base base: EnhancedForStatement,
        "isAwait" => is_await: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ForStatement`.
    pub struct ForStatement {
        "body" => body: Option<NodeId>,
        "init" => init: Option<NodeId>,
        "test" => test: Option<NodeId>,
        "update" => update: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.FunctionDeclaration`.
    pub struct FunctionDeclaration {
        "fn" => function: AFunction,
        "hasDeclareKeyword" => has_declare_keyword: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.GeneratedCodeExpr`.
    pub struct GeneratedCodeExpr {
        "openingDelimiter" => opening_delimiter: Text,
        "closingDelimiter" => closing_delimiter: Text,
        "body" => body: Text,
    }
}

node_struct! {
    /// Data of `Identifier` and `JSXIdentifier`.
    ///
    /// Port of `com.semmle.js.ast.Identifier`.
    pub struct Identifier {
        "name" => name: JsStr,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.IfStatement`.
    pub struct IfStatement {
        "test" => test: Option<NodeId>,
        "consequent" => consequent: Option<NodeId>,
        "alternate" => alternate: Option<NodeId>,
    }
}

java_enum! {
    /// Port of `com.semmle.js.ast.ImportPhaseModifier`.
    pub enum ImportPhaseModifier {
        None = "NONE",
        Defer = "DEFER",
        Type = "TYPE",
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ImportDeclaration`.
    pub struct ImportDeclaration {
        "specifiers" => specifiers: Vec<NodeId>,
        "source" => source: Option<NodeId>,
        "attributes" => attributes: Option<NodeId>,
        "phaseModifier" => phase_modifier: ImportPhaseModifier,
    }
}

node_struct! {
    /// Data of `ImportSpecifier`, `ImportDefaultSpecifier` and `ImportNamespaceSpecifier`; build it
    /// with [`crate::Ast::make_import_specifier`].
    ///
    /// Port of `com.semmle.js.ast.ImportSpecifier`.
    pub struct ImportSpecifier {
        "imported" => imported: Option<NodeId>,
        "local" => local: Option<NodeId>,
        "isTypeOnly" => is_type_only: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.LabeledStatement`.
    pub struct LabeledStatement {
        "label" => label: Option<NodeId>,
        "body" => body: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.LetExpression`.
    pub struct LetExpression {
        "head" => head: Vec<NodeId>,
        "body" => body: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.LetStatement`.
    pub struct LetStatement {
        "head" => head: Vec<NodeId>,
        "body" => body: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.Literal`; build it with [`crate::Ast::make_literal`].
    pub struct Literal {
        "tokenType" => token_type: LiteralKind,
        "value" => value: LiteralValue,
        /// The source text of the location when the literal was created.
        "raw" => raw: Option<Text>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.MemberExpression`.
    pub struct MemberExpression {
        "object" => object: Option<NodeId>,
        "property" => property: Option<NodeId>,
        "computed" => computed: bool,
        "optional" => optional: bool,
        "onOptionalChain" => on_optional_chain: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.MetaProperty`.
    pub struct MetaProperty {
        "meta" => meta: Option<NodeId>,
        "property" => property: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ObjectExpression`.
    pub struct ObjectExpression {
        "properties" => properties: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ObjectPattern`; build it with [`crate::Ast::make_object_pattern`].
    pub struct ObjectPattern {
        "rawProperties" => raw_properties: Vec<NodeId>,
        "properties" => properties: Vec<NodeId>,
        "restPattern" => rest_pattern: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ParenthesizedExpression`.
    pub struct ParenthesizedExpression {
        "expression" => expression: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.Program`.
    pub struct Program {
        "body" => body: Vec<NodeId>,
        /// `script` or `module`; `None` for ECMAScript 5 and earlier.
        "sourceType" => source_type: Option<Text>,
    }
}

java_enum! {
    /// Port of `com.semmle.js.ast.Property.Kind`.
    pub enum PropertyKind {
        Init = "INIT",
        Get = "GET",
        Set = "SET",
    }
}

impl PropertyKind {
    // Port of com.semmle.js.ast.Property.Kind#isAccessor.
    pub fn is_accessor(self) -> bool {
        self != PropertyKind::Init
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.Property`; build it with [`crate::Ast::make_property`].
    pub struct Property {
        "key" => key: Option<NodeId>,
        "value" => value: Option<NodeId>,
        "rawValue" => raw_value: Option<NodeId>,
        "defaultValue" => default_value: Option<NodeId>,
        "kind" => kind: PropertyKind,
        "computed" => computed: bool,
        "method" => method: bool,
        "decorators" => decorators: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.RestElement`.
    pub struct RestElement {
        "argument" => argument: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.ReturnStatement`.
    pub struct ReturnStatement {
        "argument" => argument: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.SequenceExpression`.
    pub struct SequenceExpression {
        "expressions" => expressions: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.SpreadElement`.
    pub struct SpreadElement {
        "argument" => argument: Option<NodeId>,
    }
}

unit_node_struct! {
    /// Port of `com.semmle.js.ast.Super`.
    pub struct Super;
}

node_struct! {
    /// Port of `com.semmle.js.ast.SwitchCase`.
    pub struct SwitchCase {
        "test" => test: Option<NodeId>,
        "consequent" => consequent: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.SwitchStatement`.
    pub struct SwitchStatement {
        "discriminant" => discriminant: Option<NodeId>,
        "cases" => cases: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.TaggedTemplateExpression`.
    pub struct TaggedTemplateExpression {
        "tag" => tag: Option<NodeId>,
        "quasi" => quasi: Option<NodeId>,
        "typeArguments" => type_arguments: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.TemplateElement`.
    pub struct TemplateElement {
        /// The cooked value; `None` for a template with an invalid escape sequence.
        "cooked" => cooked: Option<JsStr> [tagged_str],
        "raw" => raw: Text,
        "tail" => tail: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.TemplateLiteral`; build it with
    /// [`crate::Ast::make_template_literal`].
    pub struct TemplateLiteral {
        "expressions" => expressions: Vec<NodeId>,
        "quasis" => quasis: Vec<NodeId>,
        /// Expressions and non-empty quasis in source order.
        "children" => children: Vec<NodeId>,
    }
}

unit_node_struct! {
    /// Data of `ThisExpression` and `JSXThisExpr`.
    ///
    /// Port of `com.semmle.js.ast.ThisExpression`.
    pub struct ThisExpression;
}

node_struct! {
    /// Port of `com.semmle.js.ast.ThrowStatement`.
    pub struct ThrowStatement {
        "argument" => argument: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.TryStatement`; build it with [`crate::Ast::make_try_statement`].
    pub struct TryStatement {
        "block" => block: Option<NodeId>,
        "handler" => handler: Option<NodeId>,
        "guardedHandlers" => guarded_handlers: Vec<NodeId>,
        /// The guarded handlers followed by the handler.
        "allHandlers" => all_handlers: Vec<NodeId>,
        "finalizer" => finalizer: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.UnaryExpression`.
    pub struct UnaryExpression {
        "operator" => operator: Text,
        "argument" => argument: Option<NodeId>,
        "prefix" => prefix: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.UpdateExpression`.
    pub struct UpdateExpression {
        "operator" => operator: Text,
        "argument" => argument: Option<NodeId>,
        "prefix" => prefix: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.VariableDeclaration`.
    pub struct VariableDeclaration {
        /// `var`, `let`, `const` or `using`.
        "kind" => kind: Text,
        "declarations" => declarations: Vec<NodeId>,
        "hasDeclareKeyword" => has_declare_keyword: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.VariableDeclarator`.
    pub struct VariableDeclarator {
        "id" => id: Option<NodeId>,
        "init" => init: Option<NodeId>,
        "typeAnnotation" => type_annotation: Option<NodeId>,
        /// A bitmask of [`crate::DeclarationFlags`].
        "flags" => flags: i32,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.WhileStatement`.
    pub struct WhileStatement {
        "body" => body: Option<NodeId>,
        "test" => test: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.WithStatement`.
    pub struct WithStatement {
        "object" => object: Option<NodeId>,
        "body" => body: Option<NodeId>,
    }
}

unit_node_struct! {
    /// Port of `com.semmle.js.ast.XMLAnyName`.
    pub struct XMLAnyName;
}

node_struct! {
    /// Port of `com.semmle.js.ast.XMLAttributeSelector`.
    pub struct XMLAttributeSelector {
        "attribute" => attribute: Option<NodeId>,
        "computed" => computed: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.XMLDotDotExpression`.
    pub struct XMLDotDotExpression {
        "left" => left: Option<NodeId>,
        "right" => right: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.XMLFilterExpression`.
    pub struct XMLFilterExpression {
        "left" => left: Option<NodeId>,
        "right" => right: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.XMLQualifiedIdentifier`.
    pub struct XMLQualifiedIdentifier {
        "left" => left: Option<NodeId>,
        "right" => right: Option<NodeId>,
        "computed" => computed: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.YieldExpression`.
    pub struct YieldExpression {
        "argument" => argument: Option<NodeId>,
        "delegating" => delegating: bool,
    }
}
