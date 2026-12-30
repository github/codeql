use std::collections::BTreeMap;
use tree_sitter::{Language, Tree};

use crate::{Ast, CHILD_FIELD, Id, Node};

#[derive(Debug)]
struct VisitorNode {
    inner: Node<Id>,
    parent: Option<Id>,
}

/// A type that can walk a TS tree and produce an `Ast`.
#[derive(Debug)]
pub(crate) struct Visitor {
    nodes: Vec<VisitorNode>,
    current: Option<Id>,
    language: Language,
}

impl Visitor {
    pub fn new(language: Language) -> Self {
        Self {
            nodes: Vec::new(),
            current: None,
            language,
        }
    }

    pub fn visit(&mut self, tree: &Tree) {
        let cursor = &mut tree.walk();
        loop {
            self.enter_node(cursor.node());
            if cursor.goto_first_child() {
                continue;
            }
            loop {
                self.leave_node(cursor.field_name());
                if cursor.goto_next_sibling() {
                    break;
                }
                if !cursor.goto_parent() {
                    return;
                }
            }
        }
    }

    pub fn build_with_schema(self, schema: crate::schema::Schema) -> Ast {
        Ast {
            root: Id(0),
            schema,
            nodes: self.nodes.into_iter().map(|n| n.inner).collect(),
            source: Vec::new(),
        }
    }

    fn enter_node(&mut self, n: tree_sitter::Node<'_>) {
        let id = self.nodes.len();
        self.nodes.push(VisitorNode {
            inner: Node {
                kind: self.language.id_for_node_kind(n.kind(), n.is_named()),
                kind_name: n.kind(),
                content: n.range().into(),
                fields: BTreeMap::new(),
                is_missing: n.is_missing(),
                is_named: n.is_named(),
                is_extra: n.is_extra(),
                is_error: n.is_error(),
                source_range: None,
            },
            parent: self.current,
        });
        self.current = Some(Id(id));
    }

    fn leave_node(&mut self, field_name: Option<&'static str>) {
        let node_id = self.current.unwrap();
        let node_parent = self.nodes[node_id.0].parent;

        if let Some(parent_id) = node_parent {
            let parent = self.nodes.get_mut(parent_id.0).unwrap();
            let field_id = field_name.map_or(CHILD_FIELD, |field| {
                self.language.field_id_for_name(field).unwrap().get()
            });
            parent
                .inner
                .fields
                .entry(field_id)
                .or_default()
                .push(node_id);
        }

        self.current = node_parent;
    }
}
