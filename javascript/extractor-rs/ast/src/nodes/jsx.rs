//! Node classes of `com.semmle.js.ast.jsx`.
//!
//! `JSXIdentifier` and `JSXThisExpr` carry [`crate::Identifier`] and [`crate::ThisExpression`] data.

use super::{node_struct, unit_node_struct};
use crate::NodeId;

node_struct! {
    /// Port of `com.semmle.js.ast.jsx.JSXAttribute`.
    pub struct JSXAttribute {
        "name" => name: Option<NodeId>,
        "value" => value: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.jsx.JSXClosingElement`.
    pub struct JSXClosingElement {
        "name" => name: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.jsx.JSXElement`.
    pub struct JSXElement {
        "openingElement" => opening_element: Option<NodeId>,
        "children" => children: Vec<NodeId>,
        "closingElement" => closing_element: Option<NodeId>,
    }
}

unit_node_struct! {
    /// Port of `com.semmle.js.ast.jsx.JSXEmptyExpression`.
    pub struct JSXEmptyExpression;
}

node_struct! {
    /// Port of `com.semmle.js.ast.jsx.JSXExpressionContainer`.
    pub struct JSXExpressionContainer {
        "expression" => expression: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.jsx.JSXMemberExpression`.
    pub struct JSXMemberExpression {
        "object" => object: Option<NodeId>,
        "property" => property: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.jsx.JSXNamespacedName`.
    pub struct JSXNamespacedName {
        "namespace" => namespace: Option<NodeId>,
        "name" => name: Option<NodeId>,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.jsx.JSXOpeningElement`.
    pub struct JSXOpeningElement {
        "name" => name: Option<NodeId>,
        "attributes" => attributes: Vec<NodeId>,
        "selfClosing" => self_closing: bool,
    }
}

node_struct! {
    /// Port of `com.semmle.js.ast.jsx.JSXSpreadAttribute`.
    pub struct JSXSpreadAttribute {
        "argument" => argument: Option<NodeId>,
    }
}
