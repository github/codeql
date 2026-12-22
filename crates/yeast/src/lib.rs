//! Arena storage and translation of generated syntax trees.

use extractor_common::extractor::Emitter;
use extractor_common::node_types::{EntryKind, NodeTypeMap, Storage, TypeName};
use extractor_common::{diagnostics, trap};
use std::ops::Index;

pub mod build;
pub use build::ContextNodeId;
pub use extractor_common::{Point, Range};
pub use yeast_macros::{input_ast, output_ast};
pub use yeast_schema::{ScalarType, Schema};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputId(pub usize);

pub trait TreeId: Copy {
    fn index(self) -> usize;
    fn new(index: usize) -> Self;
}

impl TreeId for Id {
    fn index(self) -> usize {
        self.0
    }
    fn new(index: usize) -> Self {
        Self(index)
    }
}

impl TreeId for OutputId {
    fn index(self) -> usize {
        self.0
    }
    fn new(index: usize) -> Self {
        Self(index)
    }
}

/// Implemented by the generated enums. Fields borrow the actual child slots.
pub trait Shape {
    type Id: TreeId;
    fn kind(&self) -> &'static str;
    fn fields<'a>(&'a self, visit: impl FnMut(&'static str, &'a [Self::Id]));
    fn text(&self) -> Option<&str> {
        None
    }
    fn scalar(&self) -> Option<ScalarType> {
        None
    }
}

pub struct Node<N> {
    pub data: N,
    range: Option<Range>,
    value: Option<String>,
}

impl<N: Shape> Node<N> {
    pub fn kind_name(&self) -> &str {
        self.data.kind()
    }
    pub fn source_range(&self) -> Option<Range> {
        self.range
    }
    pub fn text(&self) -> Option<&str> {
        self.data.text().or(self.value.as_deref())
    }
    fn content<'a>(&'a self, source: &'a str) -> &'a str {
        self.text()
            .filter(|s| !s.is_empty())
            .or_else(|| {
                let range = self.range?;
                source.get(range.start_byte..range.end_byte)
            })
            .unwrap_or_default()
    }
}

pub struct Ast<N: Shape> {
    nodes: Vec<Node<N>>,
    root: Option<N::Id>,
    source: String,
}

impl<N: Shape> Default for Ast<N> {
    fn default() -> Self {
        Self {
            nodes: vec![],
            root: None,
            source: String::new(),
        }
    }
}

impl<N: Shape> Index<N::Id> for Ast<N> {
    type Output = Node<N>;
    fn index(&self, index: N::Id) -> &Node<N> {
        &self.nodes[index.index()]
    }
}

impl<N: Shape> Ast<N> {
    pub fn get_root(&self) -> N::Id {
        self.root.expect("tree has no root")
    }
    pub fn nodes(&self) -> &[Node<N>] {
        &self.nodes
    }
    pub fn source_text(&self, id: N::Id) -> String {
        self[id].content(&self.source).to_owned()
    }

    fn push(&mut self, data: N, range: Option<Range>, value: Option<String>) -> N::Id {
        let id = N::Id::new(self.nodes.len());
        self.nodes.push(Node { data, range, value });
        id
    }

    pub fn reachable_node_ids(&self) -> Vec<N::Id> {
        let mut seen = vec![false; self.nodes.len()];
        let mut stack = vec![self.get_root()];
        let mut result = Vec::new();
        while let Some(id) = stack.pop() {
            if !std::mem::replace(&mut seen[id.index()], true) {
                result.push(id);
                self[id].data.fields(|_, ids| stack.extend_from_slice(ids));
            }
        }
        result
    }
}

impl<N: Shape<Id = Id>> Ast<N> {
    pub fn insert(&mut self, data: N, range: Option<Range>, value: Option<String>) -> Id {
        self.push(data, range, value)
    }
    pub fn set_root(&mut self, root: Id) {
        self.root = Some(root);
    }
    pub fn set_source(&mut self, source: &str) {
        source.clone_into(&mut self.source);
    }
    pub fn literal_value(&self, id: Id) -> Option<&str> {
        self[id].value.as_deref()
    }
}

impl<N: Shape<Id = OutputId>> Ast<N> {
    /// Write the tree's TRAP rows, driven by the lowered schema.
    pub fn emit(&self, schema: &NodeTypeMap, out: &mut Emitter<'_>) {
        self.emit_node(self.get_root(), None, schema, out);
    }

    // Visit occurrences, not unique IDs: a shared subtree needs fresh labels.
    fn emit_node(
        &self,
        id: OutputId,
        parent: Option<(trap::Label, usize)>,
        schema: &NodeTypeMap,
        out: &mut Emitter<'_>,
    ) -> trap::Label {
        let node = &self[id];
        let label = out.fresh_id();
        let mut values = Vec::new();
        let mut index = 0;
        node.data.fields(|field, ids| {
            for &child in ids {
                let value = if let Some(scalar) = self[child].data.scalar() {
                    let Some(value) = parse_scalar(scalar, self[child].text().unwrap()) else {
                        out.parse_error(
                            self[child].range.unwrap_or_default(),
                            "Invalid {} scalar value.",
                            &[diagnostics::MessageArg::Code(scalar.name())],
                            false,
                        );
                        continue;
                    };
                    value
                } else {
                    index += 1;
                    trap::Arg::Label(self.emit_node(child, Some((label, index - 1)), schema, out))
                };
                values.push((field, value));
            }
        });
        let range = node.range.unwrap_or_default();
        let loc = out.location(range);
        let kind = node.data.kind();
        match &schema[&TypeName::new(kind, true)].kind {
            EntryKind::Token { kind_id } => {
                out.node(label, loc, parent);
                out.token(label, *kind_id, node.text().unwrap_or_default().to_owned());
            }
            EntryKind::Table { name, fields } => {
                let mut columns = vec![trap::Arg::Label(label)];
                let mut valid = true;
                for field in fields {
                    let field_name = field.name.as_deref();
                    let mut values = values.iter().filter(|(f, _)| Some(*f) == field_name);
                    match &field.storage {
                        Storage::Column { name: column } => {
                            if let Some((_, value)) = values.next() {
                                columns.push(value.clone());
                            } else {
                                valid = false;
                                let message = format!("Missing value for field: {kind}::{column}");
                                out.parse_error(range, &message, &[], false);
                            }
                        }
                        Storage::Table {
                            name, has_index, ..
                        } => {
                            for (i, (_, value)) in values.enumerate() {
                                let index = has_index.then_some(trap::Arg::Int(i));
                                let row = [trap::Arg::Label(label)].into_iter().chain(index);
                                out.trap_writer.add_tuple(name, row.chain([value.clone()]));
                            }
                        }
                    }
                }
                if valid {
                    out.node(label, loc, parent);
                    out.trap_writer.add_tuple(name, columns);
                }
            }
            EntryKind::Union { .. } => panic!("cannot emit supertype {kind}"),
        }
        label
    }
}

fn parse_scalar(scalar: ScalarType, text: &str) -> Option<trap::Arg> {
    match scalar {
        ScalarType::String => Some(trap::Arg::String(text.to_owned())),
        ScalarType::Int => text.parse().ok().map(trap::Arg::Int),
        ScalarType::Float => text.parse().ok().map(trap::Arg::Float),
        ScalarType::Boolean => text.parse().ok().map(trap::Arg::Boolean),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// A node of the given kind; scalar kinds take their text from the arena.
    struct T(&'static str, Vec<(&'static str, Vec<OutputId>)>);

    impl Shape for T {
        type Id = OutputId;
        fn kind(&self) -> &'static str {
            self.0
        }
        fn fields<'a>(&'a self, mut visit: impl FnMut(&'static str, &'a [OutputId])) {
            self.1.iter().for_each(|(name, ids)| visit(name, ids));
        }
        fn scalar(&self) -> Option<ScalarType> {
            ScalarType::from_name(self.0)
        }
    }

    fn emit(yaml: &str, build: impl FnOnce(&mut Ast<T>) -> OutputId) -> String {
        let schema = Schema::parse(yaml).unwrap().lower("test");
        let mut ast = Ast::default();
        ast.root = Some(build(&mut ast));
        let mut diagnostics = diagnostics::DiagnosticLoggers::new("test").logger();
        let mut writer = trap::Writer::new();
        let path = Path::new("test.swift");
        let mut out = Emitter::new("test", &mut diagnostics, &mut writer, None, path, b"");
        ast.emit(&schema, &mut out);
        writer.into_string()
    }

    fn emit_scalars(scalar: &'static str, value: &str, other: &str) -> String {
        let yaml = format!(
            "named:\n  identifier:\n  literal:\n    annotation?: {scalar}\n    \
             identifier: identifier\n    part*: {scalar}\n    other: {scalar}\n    value: {scalar}\n"
        );
        emit(&yaml, |ast| {
            let mut scalar = |text: &str| ast.push(T(scalar, vec![]), None, Some(text.into()));
            let fields = vec![
                ("value", vec![scalar(value)]),
                ("other", vec![scalar(other)]),
                ("part", vec![scalar(other), scalar(other)]),
                ("annotation", vec![scalar(other)]),
            ];
            let identifier = ast.push(T("identifier", vec![]), None, None);
            let fields = [fields, vec![("identifier", vec![identifier])]].concat();
            ast.push(T("literal", fields), None, None)
        })
    }

    #[test]
    fn invalid_scalar_values_report_diagnostics() {
        for (scalar, text) in [
            ("Int", "-1"),
            ("Int", "1.5"),
            ("Float", "not a float"),
            ("Boolean", "True"),
            ("Boolean", "1"),
        ] {
            let trap = emit_scalars(scalar, text, "0");
            assert!(trap.contains(&format!("Invalid {scalar} scalar value.")));
            assert!(trap.contains("Missing value for field: literal::value"));
            assert!(!trap.contains("test_literal_def("), "{trap}");
        }
    }

    #[test]
    fn scalar_fields_are_values_not_child_nodes() {
        for (scalar, value, other, expected, other_expected) in [
            ("String", "\"raw\"", "", "\"\"\"raw\"\"\"", "\"\""),
            ("Int", "123", "456", "123", "456"),
            ("Float", "-1.25e2", "0", "-125.0", "0.0"),
            ("Float", "NaN", "inf", "NaN", "Infinity"),
            ("Float", "-inf", "1e999", "-1e999", "Infinity"),
            ("Boolean", "true", "false", "true", "false"),
        ] {
            let trap = emit_scalars(scalar, value, other);
            for row in [
                format!("test_literal_def(#2,#3,{other_expected},{expected})"),
                format!("test_literal_annotation(#2,{other_expected})"),
                format!("test_literal_part(#2,0,{other_expected})"),
                format!("test_literal_part(#2,1,{other_expected})"),
                "test_ast_node_parent(#3,#2,0)".into(),
            ] {
                assert!(trap.contains(&row), "{row} not in {trap}");
            }
            assert!(!trap.contains("diagnostics("), "{trap}");
            assert_eq!(trap.matches("test_ast_node_location(").count(), 2);
        }
    }

    #[test]
    fn reused_output_node_gets_label_for_each_occurrence() {
        let yaml =
            "named:\n  root:\n    node*: container\n  container:\n    value: leaf\n  leaf:\n";
        let trap = emit(yaml, |ast| {
            let leaf = ast.push(T("leaf", vec![]), None, None);
            let container = ast.push(T("container", vec![("value", vec![leaf])]), None, None);
            ast.push(T("root", vec![("node", vec![container; 2])]), None, None)
        });
        for row in [
            "test_container_def(#3,#4)",
            "test_container_def(#6,#7)",
            "test_ast_node_parent(#4,#3,0)",
            "test_ast_node_parent(#7,#6,0)",
            "test_ast_node_parent(#3,#2,0)",
            "test_ast_node_parent(#6,#2,1)",
            "test_root_node(#2,0,#3)",
            "test_root_node(#2,1,#6)",
        ] {
            assert!(trap.contains(row), "{row} not in {trap}");
        }
    }
}
