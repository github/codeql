//! Walking tsrs trees in the order of TypeScript's `ts.forEachChild`, as the former Node.js parser
//! wrapper did.

use tsrs_ast::{Kind, ModifierList, Node, NodeList};
use tsrs_core::P;

pub(crate) use crate::children::for_each_child;
use crate::parse::{MAX_DEPTH, NestingTooDeep};
use crate::source::{Rescan, source_offset, token_start};

/// A present child of a node (see [`for_each_child`]).
#[derive(Clone, Copy)]
pub(crate) enum Child {
    Node(P<Node>),
    List(&'static [P<Node>]),
    /// A non-empty modifier list.
    Modifiers(&'static [P<Node>]),
}

/// The values of child properties: a node, a list or a modifier list, each possibly absent.
pub(crate) trait IntoChild {
    fn into_child(self) -> Option<Child>;
}

impl IntoChild for P<Node> {
    fn into_child(self) -> Option<Child> {
        Some(Child::Node(self))
    }
}

impl IntoChild for Option<P<Node>> {
    fn into_child(self) -> Option<Child> {
        self.map(Child::Node)
    }
}

impl IntoChild for P<NodeList> {
    fn into_child(self) -> Option<Child> {
        Some(Child::List(self.nodes()))
    }
}

impl IntoChild for Option<P<NodeList>> {
    fn into_child(self) -> Option<Child> {
        self.map(|l| Child::List(l.nodes()))
    }
}

impl IntoChild for Option<P<ModifierList>> {
    fn into_child(self) -> Option<Child> {
        self.map(|m| m.nodes())
            .filter(|m| !m.is_empty())
            .map(Child::Modifiers)
    }
}

impl IntoChild for &'static [P<Node>] {
    fn into_child(self) -> Option<Child> {
        Some(Child::List(self))
    }
}

/// Passes child `v` named `name` to `f` if it is present.
pub(crate) fn c(
    f: &mut dyn FnMut(Option<&'static str>, Child),
    name: Option<&'static str>,
    v: impl IntoChild,
) {
    if let Some(v) = v.into_child() {
        f(name, v);
    }
}

/// The tokens that `ast_extractor.ts` rescans: their UTF-8 starts in the order its post-order walk
/// over the statements and all their descendants (serialized or not) met them.
///
/// Fails if the tree is deeper than [`MAX_DEPTH`].
// Port of the `forEachNode` callback in
// javascript/extractor/lib/typescript/src/ast_extractor.ts#augmentAst
pub(crate) fn collect_rescans(
    text: &str,
    statements: &[P<Node>],
) -> Result<Vec<(u32, Rescan)>, NestingTooDeep> {
    let mut walk = RescanWalk {
        text,
        rescans: Vec::new(),
        depth: 0,
        too_deep: false,
    };
    for &s in statements {
        walk.node(s);
    }
    if walk.too_deep {
        return Err(NestingTooDeep::tree());
    }
    Ok(walk.rescans)
}

struct RescanWalk<'t> {
    text: &'t str,
    rescans: Vec<(u32, Rescan)>,
    depth: usize,
    too_deep: bool,
}

impl RescanWalk<'_> {
    fn node(&mut self, node: P<Node>) {
        if self.depth >= MAX_DEPTH {
            self.too_deep = true;
            return;
        }
        self.depth += 1;
        for_each_child(node, &mut |_, child| match child {
            Child::Node(n) => self.node(n),
            Child::List(l) | Child::Modifiers(l) => {
                for &n in l {
                    self.node(n);
                }
            }
        });
        self.depth -= 1;
        self.record(node);
    }

    fn record(&mut self, node: P<Node>) {
        let (token, rescan) = match node.kind() {
            Kind::RegularExpressionLiteral => (node, Rescan::Slash),
            Kind::TemplateMiddle | Kind::TemplateTail => (node, Rescan::Template),
            Kind::BinaryExpression => {
                let op = node.as_binary_expression().operator_token();
                if !matches!(
                    op.kind(),
                    Kind::GreaterThanEqualsToken
                        | Kind::GreaterThanGreaterThanEqualsToken
                        | Kind::GreaterThanGreaterThanGreaterThanEqualsToken
                        | Kind::GreaterThanGreaterThanGreaterThanToken
                        | Kind::GreaterThanGreaterThanToken
                ) {
                    return;
                }
                (op, Rescan::GreaterThan)
            }
            _ => return,
        };
        let pos = token_start(self.text, source_offset(token.pos()));
        self.rescans.push((crate::source::offset(pos), rescan));
    }
}
