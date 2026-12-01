//! CFG nodes, successor sets and the successor information passed down the AST.

use codeql_js_ast::NodeId;
use codeql_js_trap::Label;

/// A node of the control-flow graph: an AST node, a synthetic entry, exit or guard node (labelled
/// when it is created), or Java's `null`, which `First` returns for some class declarations and
/// which Java can put into successor sets and label like any other object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CfgNode {
    Null,
    Ast(NodeId),
    Synthetic(Label),
}

impl CfgNode {
    pub(super) fn is_null(self) -> bool {
        self == CfgNode::Null
    }
}

impl From<Option<NodeId>> for CfgNode {
    fn from(id: Option<NodeId>) -> Self {
        id.map_or(CfgNode::Null, CfgNode::Ast)
    }
}

impl From<NodeId> for CfgNode {
    fn from(id: NodeId) -> Self {
        CfgNode::Ast(id)
    }
}

/// An ordered collection of CFG nodes (Java `Collection<Node>`; a Java `null` collection is empty).
pub(super) type Nodes = Vec<CfgNode>;

/// Java `Collections.singleton(x)`, which keeps a `null` element.
pub(super) fn one(x: CfgNode) -> Nodes {
    vec![x]
}

/// Port of com.semmle.js.extractor.CFGExtractor#union(Node, Collection).
pub(super) fn union_node_nodes(x: CfgNode, ys: Nodes) -> Nodes {
    if x.is_null() {
        return ys;
    }
    let mut result = Vec::with_capacity(ys.len() + 1);
    result.push(x);
    result.extend(ys.into_iter().filter(|&y| y != x));
    result
}

/// Port of com.semmle.js.extractor.CFGExtractor#union(Collection, Node).
pub(super) fn union_nodes_node(mut xs: Nodes, y: CfgNode) -> Nodes {
    if !y.is_null() && !xs.contains(&y) {
        xs.push(y);
    }
    xs
}

/// An order-preserving concatenation of `xs` and the elements of `ys` not seen before.
///
/// Port of com.semmle.js.extractor.CFGExtractor#union(Collection, Collection).
pub(super) fn union(xs: Nodes, ys: Nodes) -> Nodes {
    if xs.is_empty() {
        return ys;
    }
    let mut result = xs;
    for y in ys {
        if !result.contains(&y) {
            result.push(y);
        }
    }
    result
}

/// The possible successors of a CFG node during extraction: for expressions (and catch clauses),
/// the successors when it evaluates to a truthy and to a falsy value may differ.
///
/// Port of com.semmle.js.extractor.CFGExtractor.SuccessorInfo and its subclasses
/// `SimpleSuccessorInfo` and `SplitSuccessorInfo`; `getGuardedSuccessors` writes guard nodes and is
/// `WriteSuccessors::guarded_successors`.
#[derive(Clone, Debug)]
pub(super) enum SuccessorInfo {
    Simple(Nodes),
    Split { on_true: Nodes, on_false: Nodes },
}

impl SuccessorInfo {
    /// Port of SuccessorInfo#getAllSuccessors.
    pub(super) fn all(&self) -> Nodes {
        match self {
            SuccessorInfo::Simple(succs) => succs.clone(),
            SuccessorInfo::Split { on_true, on_false } => union(on_true.clone(), on_false.clone()),
        }
    }

    /// Port of SuccessorInfo#getSuccessors.
    pub(super) fn get(&self, edge: bool) -> Nodes {
        match self {
            SuccessorInfo::Simple(succs) => succs.clone(),
            SuccessorInfo::Split { on_true, .. } if edge => on_true.clone(),
            SuccessorInfo::Split { on_false, .. } => on_false.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use codeql_js_ast::{Ast, NodeKind, SourceLocation, Super};

    #[test]
    fn unions_follow_java() {
        let mut ast = Ast::new("".into());
        let mut node =
            || CfgNode::Ast(ast.alloc_at(SourceLocation::default(), NodeKind::Super(Super)));
        let (a, b, c) = (node(), node(), node());
        // union(Node, Collection) moves an existing element to the front.
        assert_eq!(union_node_nodes(b, vec![a, b, c]), vec![b, a, c]);
        assert_eq!(union_node_nodes(CfgNode::Null, vec![a]), vec![a]);
        assert_eq!(union_node_nodes(a, vec![]), vec![a]);
        assert_eq!(union_nodes_node(vec![a, b], b), vec![a, b]);
        assert_eq!(union_nodes_node(vec![a], CfgNode::Null), vec![a]);
        assert_eq!(union_nodes_node(vec![], c), vec![c]);
        // union(Collection, Collection) keeps duplicates of `xs` but drops repeated ones of `ys`.
        assert_eq!(union(vec![a, a], vec![b, a, b, c]), vec![a, a, b, c]);
        assert_eq!(union(vec![], vec![b, b]), vec![b, b]);
        // A `null` element of a singleton stays, as in Java.
        assert_eq!(union(vec![a], one(CfgNode::Null)), vec![a, CfgNode::Null]);
    }
}
