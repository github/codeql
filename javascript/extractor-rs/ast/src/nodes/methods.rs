//! Ported Java node methods that compute something from the node's fields.

use super::{
    AFunction, ClassBody, FieldDefinition, Identifier, Literal, MemberDefinition, MethodDefinition,
    MethodKind, NodeClass, NodeKind, NodeType, Property, VariableDeclaration,
};
use crate::flags::DeclarationFlags;
use crate::literal::{LiteralKind, LiteralValue};
use crate::{Ast, JavaString, NodeId};
use codeql_js_java::fmt::double_to_string;

impl Literal {
    // Port of com.semmle.js.ast.Literal#isRegExp.
    pub fn is_regexp(&self) -> bool {
        self.token_type == LiteralKind::Regexp
    }

    // Port of com.semmle.js.ast.Literal#isStringLiteral.
    pub fn is_string_literal(&self) -> bool {
        self.token_type == LiteralKind::String
    }

    /// The value as Java's `String.valueOf` renders it (the raw text for regular expressions; Java
    /// `null` if a regular expression has no raw text).
    ///
    /// Port of com.semmle.js.ast.Literal#getStringValue.
    pub fn string_value<'a>(&self, ast: &'a Ast) -> Option<JavaString<'a>> {
        if self.is_regexp() {
            return self.raw.map(|raw| JavaString::from(ast.text(raw)));
        }
        Some(match self.value {
            LiteralValue::Null => JavaString::from("null"),
            LiteralValue::Boolean(b) => JavaString::from(if b { "true" } else { "false" }),
            LiteralValue::Long(l) => JavaString::from(l.to_string()),
            LiteralValue::Double(d) => JavaString::from(double_to_string(d)),
            LiteralValue::String(s) => ast.js_str(s),
        })
    }

    /// Java's notion of a falsy literal: numbers are falsy if their `intValue()` is 0, so `0.5` and
    /// `4294967296` are falsy too.
    ///
    /// Port of com.semmle.js.ast.Literal#isFalsy.
    pub fn is_falsy(&self, ast: &Ast) -> bool {
        if self.is_regexp() {
            return false;
        }
        match self.value {
            LiteralValue::Null | LiteralValue::Boolean(false) => true,
            LiteralValue::Boolean(true) => false,
            LiteralValue::Long(l) => l as i32 == 0,
            LiteralValue::Double(d) => d as i32 == 0,
            LiteralValue::String(s) => ast.js_str(s).is_empty(),
        }
    }

    // Port of com.semmle.js.ast.Literal#isTruthy.
    pub fn is_truthy(&self, ast: &Ast) -> bool {
        !self.is_falsy(ast)
    }
}

impl Property {
    // Port of com.semmle.js.ast.Property#isShorthand.
    pub fn is_shorthand(&self, ast: &Ast) -> bool {
        match (self.key, self.value) {
            (Some(key), Some(value)) => ast.node_loc(key) == ast.node_loc(value),
            _ => false,
        }
    }
}

impl MemberDefinition {
    pub fn is_static(&self) -> bool {
        self.flags & DeclarationFlags::STATIC != 0
    }

    pub fn is_computed(&self) -> bool {
        self.flags & DeclarationFlags::COMPUTED != 0
    }

    pub fn is_abstract(&self) -> bool {
        self.flags & DeclarationFlags::ABSTRACT != 0
    }

    pub fn has_declare_keyword(&self) -> bool {
        self.flags & DeclarationFlags::DECLARE_KEYWORD != 0
    }

    /// The name of the member, if it can be determined.
    ///
    /// Port of com.semmle.js.ast.MemberDefinition#getName.
    pub fn name<'a>(&self, ast: &'a Ast) -> Option<JavaString<'a>> {
        let key = self.key?;
        if let Some(id) = ast.get::<Identifier>(key)
            && !self.is_computed()
        {
            return Some(ast.js_str(id.name));
        }
        ast.get::<Literal>(key)
            .and_then(|lit| lit.string_value(ast))
    }
}

impl MethodDefinition {
    // Port of com.semmle.js.ast.MethodDefinition#isCallSignature.
    pub fn is_call_signature(&self) -> bool {
        matches!(
            self.kind,
            MethodKind::FunctionCallSignature | MethodKind::ConstructorCallSignature
        )
    }

    // Port of com.semmle.js.ast.MethodDefinition#isIndexSignature.
    pub fn is_index_signature(&self) -> bool {
        self.kind == MethodKind::IndexSignature
    }

    // Port of com.semmle.js.ast.MethodDefinition#isConstructor.
    pub fn is_constructor(&self, ast: &Ast) -> bool {
        !self.base.is_static()
            && !self.base.is_computed()
            && self.base.name(ast).is_some_and(|n| n == "constructor")
    }

    // Port of com.semmle.js.ast.MethodDefinition#isConcrete.
    pub fn is_concrete(&self, ast: &Ast) -> bool {
        self.base
            .value
            .and_then(|f| ast.function(f))
            .is_some_and(|f| f.body.is_some())
    }
}

impl FieldDefinition {
    // Port of com.semmle.js.ast.FieldDefinition#isConcrete.
    pub fn is_concrete(&self) -> bool {
        !self.base.is_abstract()
    }

    // Port of com.semmle.js.ast.FieldDefinition#isParameterField.
    pub fn is_parameter_field(&self) -> bool {
        self.field_parameter_index != -1
    }
}

impl ClassBody {
    /// The first member that is a constructor.
    ///
    /// Port of com.semmle.js.ast.ClassBody#getConstructor.
    pub fn constructor(&self, ast: &Ast) -> Option<NodeId> {
        self.body.iter().copied().find(|&md| match ast.kind(md) {
            NodeKind::MethodDefinition(m) => m.is_constructor(ast),
            _ => false,
        })
    }
}

impl VariableDeclaration {
    /// Whether the declaration is block-scoped; `const` only is from ECMAScript 2015 on.
    ///
    /// Port of com.semmle.js.ast.VariableDeclaration#isBlockScoped.
    pub fn is_block_scoped(&self, ast: &Ast, ecma2015_or_later: bool) -> bool {
        let kind = ast.text(self.kind);
        kind == "let" || kind == "using" || ecma2015_or_later && kind == "const"
    }
}

impl Ast {
    /// Whether `id` is a type expression the TypeScript converter accepts as one (Java
    /// `instanceof ITypeExpression && isValidTypeExpression()`): a member expression only is if its
    /// innermost object is a valid type expression or a dynamic import.
    ///
    /// Port of com.semmle.ts.ast.ITypeExpression#isValidTypeExpression and
    /// com.semmle.js.ast.MemberExpression#isValidTypeExpression.
    pub fn is_valid_type_expression(&self, mut id: NodeId) -> bool {
        loop {
            match self.kind(id) {
                NodeKind::MemberExpression(m) => match m.object {
                    Some(object) if self.node_type(object) == NodeType::DynamicImport => {
                        return true;
                    }
                    Some(object) => id = object,
                    None => return false,
                },
                _ => return self.node_type(id).is(NodeClass::ITypeExpression),
            }
        }
    }

    /// Whether a chainable node with the given `optional` flag and callee or object `base` is on an
    /// optional chain.
    ///
    /// Port of com.semmle.js.ast.Chainable#isOnOptionalChain(boolean, Expression).
    pub fn is_on_optional_chain(&self, optional: bool, base: Option<NodeId>) -> bool {
        optional
            || base.is_some_and(|b| match self.kind(b) {
                NodeKind::CallExpression(i) | NodeKind::NewExpression(i) => i.on_optional_chain,
                NodeKind::MemberExpression(m) => m.on_optional_chain,
                _ => false,
            })
    }

    /// The function data of a `FunctionDeclaration`, `FunctionExpression` or
    /// `ArrowFunctionExpression` (Java `IFunction`).
    pub fn function(&self, id: NodeId) -> Option<&AFunction> {
        match self.kind(id) {
            NodeKind::FunctionDeclaration(f) => Some(&f.function),
            NodeKind::FunctionExpression(f) | NodeKind::ArrowFunctionExpression(f) => {
                Some(&f.function)
            }
            _ => None,
        }
    }

    /// The body of a loop (Java `Loop#getBody`).
    pub fn loop_body(&self, id: NodeId) -> Option<NodeId> {
        match self.kind(id) {
            NodeKind::DoWhileStatement(s) => s.body,
            NodeKind::WhileStatement(s) => s.body,
            NodeKind::ForStatement(s) => s.body,
            NodeKind::ForInStatement(s) => s.base.body,
            NodeKind::ForOfStatement(s) => s.base.body,
            _ => None,
        }
    }

    /// The node a `continue` in the body of a loop jumps to.
    ///
    /// Port of com.semmle.js.ast.Loop#getContinueTarget.
    pub fn continue_target(&self, id: NodeId) -> Option<NodeId> {
        match self.kind(id) {
            NodeKind::DoWhileStatement(s) => s.test,
            NodeKind::WhileStatement(s) => s.test,
            NodeKind::ForStatement(s) => s.update.or(s.test).or(s.body),
            NodeKind::ForInStatement(_) | NodeKind::ForOfStatement(_) => Some(id),
            _ => None,
        }
    }
}
