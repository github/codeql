use crate::diagnostics;
use crate::node_types::NodeTypeMap;
use extractor_common::extractor::Emitter;
pub use extractor_common::extractor::{LanguageExtractor, run_extractor};
use extractor_common::node_types::{EntryKind, Field, FieldTypeInfo, Storage, TypeName};
use extractor_common::{Point, file_paths, trap};
use std::collections::BTreeMap;
use std::collections::BTreeSet as Set;
use std::iter;
use std::path::Path;
use tree_sitter::{Language, Node, Parser, Range};

pub mod simple;

/// Extract a file with a tree-sitter grammar, walking the parse tree directly.
///
/// `path` is assumed to be canonicalized.
/// Comments and other `extra` nodes are emitted inline as tokens.
#[allow(clippy::too_many_arguments)]
pub fn extract(
    language: &Language,
    language_prefix: &str,
    schema: &NodeTypeMap,
    diagnostics_writer: &mut diagnostics::LogWriter,
    trap_writer: &mut trap::Writer,
    transformer: Option<&file_paths::PathTransformer>,
    path: &Path,
    source: &[u8],
    ranges: &[Range],
) {
    let path_str = file_paths::normalize_and_transform_path(path, transformer);
    let span = tracing::span!(
        tracing::Level::TRACE,
        "extract",
        file = %path_str
    );

    let _enter = span.enter();

    tracing::debug!("extracting: {}", path_str);

    let mut parser = Parser::new();
    parser.set_language(language).unwrap();
    parser.set_included_ranges(ranges).unwrap();
    let tree = parser.parse(source, None).expect("Failed to parse file");
    let mut visitor = Visitor {
        out: Emitter::new(
            language_prefix,
            diagnostics_writer,
            trap_writer,
            transformer,
            path,
            source,
        ),
        source,
        schema,
        stack: Vec::new(),
    };
    let cursor = &mut tree.walk();
    visitor.enter_node(cursor.node());
    let mut recurse = true;
    loop {
        if recurse && cursor.goto_first_child() {
            recurse = visitor.enter_node(cursor.node());
        } else {
            visitor.leave_node(cursor.field_name(), cursor.node());

            if cursor.goto_next_sibling() {
                recurse = visitor.enter_node(cursor.node());
            } else if cursor.goto_parent() {
                recurse = false;
            } else {
                break;
            }
        }
    }
}

fn range(node: Node) -> extractor_common::Range {
    let range = node.range();
    extractor_common::Range {
        start_byte: range.start_byte,
        end_byte: range.end_byte,
        start_point: Point::new(range.start_point.row, range.start_point.column),
        end_point: Point::new(range.end_point.row, range.end_point.column),
    }
}

struct ChildNode {
    field_name: Option<&'static str>,
    value: trap::Arg,
    type_name: TypeName,
}

struct Visitor<'a> {
    out: Emitter<'a>,
    source: &'a [u8],
    schema: &'a NodeTypeMap,
    /// For each node being visited: its label, child counter and the values of
    /// its children, which are matched against the schema when it is left.
    stack: Vec<(trap::Label, usize, Vec<ChildNode>)>,
}

const EXCLUDE_LINK: diagnostics::MessageArg = diagnostics::MessageArg::Link(
    "exclude",
    "https://docs.github.com/en/code-security/code-scanning/automatically-scanning-your-code-for-vulnerabilities-and-errors/customizing-code-scanning",
);

impl Visitor<'_> {
    /// Returns whether to visit children. Always follow with `leave_node`.
    fn enter_node(&mut self, node: Node) -> bool {
        if node.is_missing() {
            self.out.parse_error(
                range(node),
                "A parse error occurred (expected {} symbol). Check the syntax of the file. If the file is invalid, correct the error or {} the file from analysis.",
                &[diagnostics::MessageArg::Code(node.kind()), EXCLUDE_LINK],
                true,
            );
            return false;
        }
        if node.is_error() {
            self.out.parse_error(
                range(node),
                "A parse error occurred. Check the syntax of the file. If the file is invalid, correct the error or {} the file from analysis.",
                &[EXCLUDE_LINK],
                true,
            );
            return false;
        }
        let id = self.out.fresh_id();
        self.stack.push((id, 0, Vec::new()));
        true
    }

    fn leave_node(&mut self, field_name: Option<&'static str>, node: Node) {
        if node.is_error() || node.is_missing() {
            return;
        }
        let (id, _, child_nodes) = self.stack.pop().expect("Vistor: empty stack");
        let loc = self.out.location(range(node));
        let type_name = TypeName::new(node.kind(), node.is_named());
        let table = self
            .schema
            .get(&type_name)
            .unwrap_or_else(|| panic!("missing extractor schema entry for {type_name:?}"));
        let parent = match self.stack.last_mut() {
            Some(p) if !node.is_extra() => {
                p.1 += 1;
                Some((p.0, p.1 - 1))
            }
            _ => None,
        };
        match &table.kind {
            EntryKind::Token { kind_id } => {
                self.out.node(id, loc, parent);
                let text = &self.source[node.start_byte()..node.end_byte()];
                self.out
                    .token(id, *kind_id, String::from_utf8_lossy(text).into_owned());
            }
            EntryKind::Table { fields, name } => {
                if let Some(args) = self.complex_node(node, fields, &child_nodes, id) {
                    self.out.node(id, loc, parent);
                    self.out
                        .trap_writer
                        .add_tuple(name, iter::once(trap::Arg::Label(id)).chain(args));
                }
            }
            EntryKind::Union { .. } => {
                self.out.parse_error(
                    range(node),
                    "Unknown table type: {}",
                    &[diagnostics::MessageArg::Code(node.kind())],
                    false,
                );
                return;
            }
        }
        // Extra nodes are independent roots and do not belong to the parent.
        if let Some(parent) = self.stack.last_mut().filter(|_| !node.is_extra()) {
            parent.2.push(ChildNode {
                field_name,
                value: trap::Arg::Label(id),
                type_name,
            });
        }
    }

    fn complex_node(
        &mut self,
        node: Node,
        fields: &[Field],
        child_nodes: &[ChildNode],
        parent_id: trap::Label,
    ) -> Option<Vec<trap::Arg>> {
        let mut map: BTreeMap<&Option<String>, (&Field, Vec<trap::Arg>)> = BTreeMap::new();
        for field in fields {
            map.insert(&field.name, (field, Vec::new()));
        }
        for child_node in child_nodes {
            if let Some((field, values)) = map.get_mut(&child_node.field_name.map(|x| x.to_owned()))
            {
                if self.type_matches(&child_node.type_name, &field.type_info) {
                    if let FieldTypeInfo::ReservedWordInt(int_mapping) = &field.type_info {
                        // We can safely unwrap because type_matches checks the key is in the map.
                        let (int_value, _) = int_mapping.get(&child_node.type_name.kind).unwrap();
                        values.push(trap::Arg::Int(*int_value));
                    } else {
                        values.push(child_node.value.clone());
                    }
                } else if field.name.is_some() {
                    self.out.parse_error(
                        range(node),
                        "Type mismatch for field {}::{} with type {} != {}",
                        &[
                            diagnostics::MessageArg::Code(node.kind()),
                            diagnostics::MessageArg::Code(child_node.field_name.unwrap_or("child")),
                            diagnostics::MessageArg::Code(&format!("{:?}", child_node.type_name)),
                            diagnostics::MessageArg::Code(&format!("{:?}", field.type_info)),
                        ],
                        false,
                    );
                }
            } else if child_node.field_name.is_some() || child_node.type_name.named {
                self.out.parse_error(
                    range(node),
                    "Value for unknown field: {}::{} and type {}",
                    &[
                        diagnostics::MessageArg::Code(node.kind()),
                        diagnostics::MessageArg::Code(child_node.field_name.unwrap_or("child")),
                        diagnostics::MessageArg::Code(&format!("{:?}", child_node.type_name)),
                    ],
                    false,
                );
            }
        }
        let mut args = Vec::new();
        let mut is_valid = true;
        for field in fields {
            let child_values = &map.get(&field.name).unwrap().1;
            match &field.storage {
                Storage::Column { name: column_name } => {
                    if child_values.len() == 1 {
                        args.push(child_values.first().unwrap().clone());
                    } else {
                        is_valid = false;
                        let error_message = format!(
                            "{} for field: {}::{}",
                            if child_values.is_empty() {
                                "Missing value"
                            } else {
                                "Too many values"
                            },
                            node.kind(),
                            column_name
                        );
                        self.out
                            .parse_error(range(node), &error_message, &[], false);
                    }
                }
                Storage::Table {
                    name: table_name,
                    has_index,
                    ..
                } => {
                    for (index, child_value) in child_values.iter().enumerate() {
                        if !*has_index && index > 0 {
                            self.out.parse_error(
                                range(node),
                                "Too many values for field: {}::{}",
                                &[
                                    diagnostics::MessageArg::Code(node.kind()),
                                    diagnostics::MessageArg::Code(table_name),
                                ],
                                false,
                            );
                            break;
                        }
                        self.out.trap_writer.add_tuple(
                            table_name,
                            iter::once(trap::Arg::Label(parent_id))
                                .chain(has_index.then_some(trap::Arg::Int(index)))
                                .chain(iter::once(child_value.clone())),
                        );
                    }
                }
            }
        }
        is_valid.then_some(args)
    }

    fn type_matches(&self, tp: &TypeName, type_info: &FieldTypeInfo) -> bool {
        match type_info {
            FieldTypeInfo::Single(single_type) => {
                tp == single_type
                    || matches!(&self.schema[single_type].kind,
                        EntryKind::Union { members, .. } if self.type_matches_set(tp, members))
            }
            FieldTypeInfo::Multiple { types, .. } => self.type_matches_set(tp, types),
            FieldTypeInfo::ReservedWordInt(int_mapping) => {
                !tp.named && int_mapping.contains_key(&tp.kind)
            }
            // Tree-sitter grammars have no scalar fields.
            FieldTypeInfo::Scalar(_) => false,
        }
    }

    fn type_matches_set(&self, tp: &TypeName, types: &Set<TypeName>) -> bool {
        types.contains(tp)
            || types.iter().any(|other| {
                matches!(&self.schema[other].kind,
                    EntryKind::Union { members, .. } if self.type_matches_set(tp, members))
            })
    }
}
