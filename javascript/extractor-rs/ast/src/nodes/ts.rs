//! Node classes of `com.semmle.ts.ast`.

use super::js::java_enum;
use super::node_struct;
use crate::dump::Value;
use crate::{NodeId, Text};

java_enum! {
    /// Port of `com.semmle.ts.ast.UnaryTypeExpr.Kind`.
    pub enum UnaryTypeKind {
        Keyof = "KEYOF",
        Readonly = "READONLY",
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.ArrayTypeExpr`.
    pub struct ArrayTypeExpr {
        "elementType" => element_type: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.ConditionalTypeExpr`.
    pub struct ConditionalTypeExpr {
        "checkType" => check_type: Option<NodeId>,
        "extendsType" => extends_type: Option<NodeId>,
        "trueType" => true_type: Option<NodeId>,
        "falseType" => false_type: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.DecoratorList`.
    pub struct DecoratorList {
        "decorators" => decorators: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.EnumDeclaration`.
    pub struct EnumDeclaration {
        "isConst" => is_const: bool,
        "hasDeclareKeyword" => has_declare_keyword: bool,
        "decorators" => decorators: Vec<NodeId>,
        "id" => id: Option<NodeId>,
        "members" => members: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.EnumMember`.
    pub struct EnumMember {
        "id" => id: Option<NodeId>,
        "initializer" => initializer: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.ExportAsNamespaceDeclaration`.
    pub struct ExportAsNamespaceDeclaration {
        "id" => id: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.ExportWholeDeclaration`.
    pub struct ExportWholeDeclaration {
        "rhs" => rhs: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.ExpressionWithTypeArguments`.
    pub struct ExpressionWithTypeArguments {
        "expression" => expression: Option<NodeId>,
        "typeArguments" => type_arguments: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.ExternalModuleDeclaration`.
    pub struct ExternalModuleDeclaration {
        "name" => name: Option<NodeId>,
        /// The body statements; `None` stands for a missing body (`declare module "m";`).
        "body" => body: Vec<Option<NodeId>>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.ExternalModuleReference`.
    pub struct ExternalModuleReference {
        "expression" => expression: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.FunctionTypeExpr`.
    pub struct FunctionTypeExpr {
        "function" => function: Option<NodeId>,
        "isConstructor" => is_constructor: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.GenericTypeExpr`.
    pub struct GenericTypeExpr {
        "typeName" => type_name: Option<NodeId>,
        "typeArguments" => type_arguments: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.GlobalAugmentationDeclaration`.
    pub struct GlobalAugmentationDeclaration {
        /// The body statements; `None` stands for a missing body (`declare module "m";`).
        "body" => body: Vec<Option<NodeId>>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.ImportTypeExpr`.
    pub struct ImportTypeExpr {
        "path" => path: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.ImportWholeDeclaration`.
    pub struct ImportWholeDeclaration {
        "lhs" => lhs: Option<NodeId>,
        "rhs" => rhs: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.IndexedAccessTypeExpr`.
    pub struct IndexedAccessTypeExpr {
        "objectType" => object_type: Option<NodeId>,
        "indexType" => index_type: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.InferTypeExpr`.
    pub struct InferTypeExpr {
        "typeParameter" => type_parameter: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.InterfaceDeclaration`.
    pub struct InterfaceDeclaration {
        "name" => name: Option<NodeId>,
        "typeParameters" => type_parameters: Vec<NodeId>,
        "superInterfaces" => super_interfaces: Vec<NodeId>,
        "body" => body: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.InterfaceTypeExpr`.
    pub struct InterfaceTypeExpr {
        "body" => body: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.IntersectionTypeExpr`.
    pub struct IntersectionTypeExpr {
        "elementTypes" => element_types: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.KeywordTypeExpr`.
    pub struct KeywordTypeExpr {
        "keyword" => keyword: Text,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.MappedTypeExpr`.
    pub struct MappedTypeExpr {
        "typeParameter" => type_parameter: Option<NodeId>,
        "elementType" => element_type: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.NamespaceDeclaration`.
    pub struct NamespaceDeclaration {
        "name" => name: Option<NodeId>,
        /// The body statements; `None` stands for a missing body (`declare module "m";`).
        "body" => body: Vec<Option<NodeId>>,
        "isInstantiated" => is_instantiated: bool,
        "hasDeclareKeyword" => has_declare_keyword: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.NonNullAssertion`.
    pub struct NonNullAssertion {
        "expression" => expression: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.OptionalTypeExpr`.
    pub struct OptionalTypeExpr {
        "elementType" => element_type: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.ParenthesizedTypeExpr`.
    pub struct ParenthesizedTypeExpr {
        "elementType" => element_type: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.PredicateTypeExpr`.
    pub struct PredicateTypeExpr {
        "expression" => expression: Option<NodeId>,
        "type" => type_: Option<NodeId>,
        "hasAssertsKeyword" => has_asserts_keyword: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.RestTypeExpr`.
    pub struct RestTypeExpr {
        "arrayType" => array_type: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.SatisfiesExpr`.
    pub struct SatisfiesExpr {
        "expression" => expression: Option<NodeId>,
        "typeAnnotation" => type_annotation: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.TemplateLiteralTypeExpr`.
    ///
    /// Build it with [`crate::Ast::make_template_literal_type`].
    pub struct TemplateLiteralTypeExpr {
        "expressions" => expressions: Vec<NodeId>,
        "quasis" => quasis: Vec<NodeId>,
        "children" => children: Vec<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.TupleTypeExpr`.
    ///
    /// `element_names` has one entry per element, `None` for unnamed elements.
    pub struct TupleTypeExpr {
        "elementTypes" => element_types: Vec<NodeId>,
        "elementNames" => element_names: Vec<Option<NodeId>>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.TypeAliasDeclaration`.
    pub struct TypeAliasDeclaration {
        "name" => name: Option<NodeId>,
        "typeParameters" => type_parameters: Vec<NodeId>,
        "definition" => definition: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.TypeAssertion`.
    pub struct TypeAssertion {
        "expression" => expression: Option<NodeId>,
        "typeAnnotation" => type_annotation: Option<NodeId>,
        "isAsExpression" => is_as_expression: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.TypeParameter`.
    pub struct TypeParameter {
        "id" => id: Option<NodeId>,
        "bound" => bound: Option<NodeId>,
        "default_" => default: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.TypeofTypeExpr`.
    pub struct TypeofTypeExpr {
        "expression" => expression: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.UnaryTypeExpr`.
    pub struct UnaryTypeExpr {
        "elementType" => element_type: Option<NodeId>,
        "kind" => kind: UnaryTypeKind,
    }
}

node_struct! {
    /// Port of `com.semmle.ts.ast.UnionTypeExpr`.
    pub struct UnionTypeExpr {
        "elementTypes" => element_types: Vec<NodeId>,
    }
}
