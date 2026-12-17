use crate::diagnostics;
use crate::node_types::{self, EntryKind, Field, NodeTypeMap, ScalarType, Storage, TypeName};
use extractor_common::extractor::{location_label, populate_file};
use extractor_common::{file_paths, trap};
use std::collections::BTreeMap;
use std::collections::BTreeSet as Set;
use std::iter;
use std::path::Path;

use tree_sitter::{Language, Node, Parser, Range, Tree};

pub mod desugaring;
mod driver;
pub mod simple;

pub use driver::{LanguageExtractor, run_extractor};

/// Trait abstracting over tree-sitter and yeast node types for extraction.
trait AstNode {
    fn kind(&self) -> &str;
    fn is_named(&self) -> bool;
    fn is_missing(&self) -> bool;
    fn is_error(&self) -> bool;
    fn is_extra(&self) -> bool;
    fn start_position(&self) -> tree_sitter::Point;
    fn end_position(&self) -> tree_sitter::Point;
    fn byte_range(&self) -> std::ops::Range<usize>;
    fn end_byte(&self) -> usize {
        self.byte_range().end
    }
    /// For yeast nodes with synthetic content, return it. Otherwise None.
    fn opt_string_content(&self) -> Option<String> {
        None
    }
}

impl AstNode for Node<'_> {
    fn kind(&self) -> &str {
        Node::kind(self)
    }
    fn is_named(&self) -> bool {
        Node::is_named(self)
    }
    fn is_missing(&self) -> bool {
        Node::is_missing(self)
    }
    fn is_error(&self) -> bool {
        Node::is_error(self)
    }
    fn is_extra(&self) -> bool {
        Node::is_extra(self)
    }
    fn start_position(&self) -> tree_sitter::Point {
        Node::start_position(self)
    }
    fn end_position(&self) -> tree_sitter::Point {
        Node::end_position(self)
    }
    fn byte_range(&self) -> std::ops::Range<usize> {
        Node::byte_range(self)
    }
}

impl<I: yeast::TreeId> AstNode for yeast::Node<I> {
    fn kind(&self) -> &str {
        yeast::Node::kind_name(self)
    }
    fn is_named(&self) -> bool {
        yeast::Node::is_named(self)
    }
    fn is_missing(&self) -> bool {
        yeast::Node::is_missing(self)
    }
    fn is_error(&self) -> bool {
        yeast::Node::is_error(self)
    }
    fn is_extra(&self) -> bool {
        yeast::Node::is_extra(self)
    }
    fn start_position(&self) -> tree_sitter::Point {
        let p = yeast::Node::start_position(self);
        tree_sitter::Point {
            row: p.row,
            column: p.column,
        }
    }
    fn end_position(&self) -> tree_sitter::Point {
        let p = yeast::Node::end_position(self);
        tree_sitter::Point {
            row: p.row,
            column: p.column,
        }
    }
    fn byte_range(&self) -> std::ops::Range<usize> {
        yeast::Node::byte_range(self)
    }
    fn opt_string_content(&self) -> Option<String> {
        yeast::Node::opt_string_content(self)
    }
}

/// Extract a file with a tree-sitter grammar, walking the parse tree directly.
///
/// `path` is assumed to be canonicalized.
/// Comments and other `extra` nodes are emitted inline as tokens. This is the
/// path for languages that don't desugar their syntax tree (and hence have no
/// `extra` side channel); desugaring languages use [`desugaring::LanguageSpec`].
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
    let source_root = std::env::current_dir()
        .ok()
        .and_then(|d| d.canonicalize().ok());
    let diagnostics_path = file_paths::relativize_for_diagnostic(path, source_root.as_deref());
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
    trap_writer.comment(&format!("Auto-generated TRAP file for {path_str}"));
    let file_label = populate_file(trap_writer, path, transformer);
    let mut visitor = Visitor::new(
        source,
        diagnostics_writer,
        trap_writer,
        &diagnostics_path,
        file_label,
        language_prefix,
        schema,
    );

    traverse(&tree, &mut visitor);

    parser.reset();
}

/// A source tree produced by a parser: the raw `yeast::Ast` (pre-desugaring)
/// plus side-channel `extra` tokens (comments and similar) that are not
/// attached to the AST proper.
pub struct ParsedTree {
    pub ast: yeast::Ast,
    pub extras: Vec<ExtraToken>,
}

/// A piece of side-channel `extra` content (a comment or unexpected text)
/// recovered by a parser.
///
/// `kind` is a language-defined id written verbatim into the
/// `<lang>_trivia_tokeninfo` table (the tree-sitter parser uses the
/// grammar's node kind id here; a custom parser supplies its own stable
/// enumeration).
pub struct ExtraToken {
    pub kind: usize,
    pub range: yeast::Range,
    pub text: String,
}

/// Build a parser closure that produces a [`ParsedTree`] using a tree-sitter language.
///
/// Parses `source` with `language`, producing a `yeast::Ast` (via [`yeast::Ast::from_tree`])
/// plus the `extra` nodes (comments and similar) recovered as side-channel
/// tokens. This lets a tree-sitter language plug into the same
/// `ParsedTree`-producing interface as a custom parser.
pub fn tree_sitter_parser(
    language: tree_sitter::Language,
) -> impl Fn(&[u8]) -> Result<ParsedTree, String> + Send + Sync {
    move |source: &[u8]| {
        let mut parser = Parser::new();
        parser
            .set_language(&language)
            .map_err(|e| format!("failed to set tree-sitter language: {e}"))?;
        let tree = parser
            .parse(source, None)
            .ok_or_else(|| "tree-sitter failed to parse".to_string())?;
        let ast = yeast::Ast::from_tree_with_schema_and_source(
            yeast::schema::from_language(&language),
            &tree,
            &language,
            source.to_vec(),
        );
        let mut extras = Vec::new();
        collect_extras(tree.root_node(), source, &mut extras);
        Ok(ParsedTree { ast, extras })
    }
}

/// Collect `extra` nodes (comments and similar) under `node` into `out` as
/// [`ExtraToken`]s, keyed by the grammar's node kind id, for a desugaring
/// language whose rewritten AST won't retain them.
fn collect_extras(node: Node<'_>, source: &[u8], out: &mut Vec<ExtraToken>) {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.is_extra() {
            let text = String::from_utf8_lossy(&source[child.byte_range()]).into_owned();
            out.push(ExtraToken {
                kind: child.kind_id() as usize,
                range: child.range().into(),
                text,
            });
        } else {
            collect_extras(child, source, out);
        }
    }
}

/// Extract a desugared YEAST AST and its side-channel `extra` tokens.
///
/// Returns every TRAP label allocated for each reachable [`yeast::OutputId`].
/// A single output id may have multiple labels when it occurs in multiple
/// structural positions.
#[allow(clippy::too_many_arguments)]
pub fn extract_output_ast(
    language_prefix: &str,
    schema: &NodeTypeMap,
    diagnostics_writer: &mut diagnostics::LogWriter,
    trap_writer: &mut trap::Writer,
    transformer: Option<&file_paths::PathTransformer>,
    path: &Path,
    source: &[u8],
    ast: &yeast::OutputAst,
    extras: &[ExtraToken],
) -> Result<BTreeMap<yeast::OutputId, Vec<trap::Label>>, String> {
    let path_str = file_paths::normalize_and_transform_path(path, transformer);
    let source_root = std::env::current_dir()
        .ok()
        .and_then(|d| d.canonicalize().ok());
    let diagnostics_path = file_paths::relativize_for_diagnostic(path, source_root.as_deref());

    trap_writer.comment(&format!("Auto-generated TRAP file for {path_str}"));
    let file_label = populate_file(trap_writer, path, transformer);
    let mut visitor = Visitor::new(
        source,
        diagnostics_writer,
        trap_writer,
        &diagnostics_path,
        file_label,
        language_prefix,
        schema,
    );

    traverse_yeast(ast, &mut visitor);
    // Comments and other `extra` tokens are not part of the desugared AST; emit
    // them directly from the parser's side channel.
    for extra in extras {
        visitor.emit_extra(extra);
    }
    Ok(visitor.output_labels)
}

/// A lightweight [`AstNode`] over a piece of side-channel `extra` content
/// recovered by a custom parser, so it can reuse the tree-sitter location
/// machinery.
struct ExtraNode {
    range: yeast::Range,
    text: String,
}

impl AstNode for ExtraNode {
    fn kind(&self) -> &'static str {
        "extra"
    }
    fn is_named(&self) -> bool {
        false
    }
    fn is_missing(&self) -> bool {
        false
    }
    fn is_error(&self) -> bool {
        false
    }
    fn is_extra(&self) -> bool {
        true
    }
    fn start_position(&self) -> tree_sitter::Point {
        tree_sitter::Point {
            row: self.range.start_point.row,
            column: self.range.start_point.column,
        }
    }
    fn end_position(&self) -> tree_sitter::Point {
        tree_sitter::Point {
            row: self.range.end_point.row,
            column: self.range.end_point.column,
        }
    }
    fn byte_range(&self) -> std::ops::Range<usize> {
        self.range.start_byte..self.range.end_byte
    }
    fn opt_string_content(&self) -> Option<String> {
        Some(self.text.clone())
    }
}

struct ChildNode {
    field_name: Option<&'static str>,
    value: trap::Arg,
    type_name: TypeName,
}

struct Visitor<'a> {
    /// A path suitable for diagnostic locations: relative to the source root if possible,
    /// otherwise a file: URI
    diagnostics_path: &'a str,
    /// The label to use whenever we need to refer to the `@file` entity of this
    /// source file.
    file_label: trap::Label,
    /// The source code as a UTF-8 byte array
    source: &'a [u8],
    /// A `diagnostics::LogWriter` to write diagnostic messages
    diagnostics_writer: &'a mut diagnostics::LogWriter,
    /// A `trap::Writer` to accumulate trap entries
    trap_writer: &'a mut trap::Writer,
    /// Language-specific name of the AST location table
    ast_node_location_table_name: String,
    /// Language-specific name of the AST parent table
    ast_node_parent_table_name: String,
    /// Language-specific name of the tokeninfo table
    tokeninfo_table_name: String,
    /// Language-specific name of the trivia tokeninfo table
    trivia_tokeninfo_table_name: String,
    /// A lookup table from type name to node types
    schema: &'a NodeTypeMap,
    /// A stack for gathering information from child nodes. Whenever a node is
    /// entered the parent's [Label], child counter, and an empty list is pushed.
    /// All children append their data to the list. When the visitor leaves a
    /// node the list containing the child data is popped from the stack and
    /// matched against the dbscheme for the node. If the expectations are met
    /// the corresponding row definitions are added to the trap output.
    stack: Vec<(trap::Label, usize, Vec<ChildNode>)>,
    output_labels: BTreeMap<yeast::OutputId, Vec<trap::Label>>,
}

impl<'a> Visitor<'a> {
    fn new(
        source: &'a [u8],
        diagnostics_writer: &'a mut diagnostics::LogWriter,
        trap_writer: &'a mut trap::Writer,
        diagnostics_path: &'a str,
        file_label: trap::Label,
        language_prefix: &str,
        schema: &'a NodeTypeMap,
    ) -> Visitor<'a> {
        Visitor {
            diagnostics_path,
            file_label,
            source,
            diagnostics_writer,
            trap_writer,
            ast_node_location_table_name: format!("{language_prefix}_ast_node_location"),
            ast_node_parent_table_name: format!("{language_prefix}_ast_node_parent"),
            tokeninfo_table_name: format!("{language_prefix}_tokeninfo"),
            trivia_tokeninfo_table_name: format!("{language_prefix}_trivia_tokeninfo"),
            schema,
            stack: Vec::new(),
            output_labels: BTreeMap::new(),
        }
    }

    fn enter_output_node<N: AstNode>(&mut self, id: yeast::OutputId, node: &N) -> bool {
        if scalar_type(node).is_some() {
            return false;
        }
        let recurse = self.enter_node(node);
        if recurse {
            let label = self.stack.last().expect("entered node must be on stack").0;
            self.output_labels.entry(id).or_default().push(label);
        }
        recurse
    }

    /// Emit an `extra` token (a location row plus a `trivia_tokeninfo` row) for
    /// any [`AstNode`], with an explicit `kind` id. Shared by the tree-sitter
    /// path (kind = the grammar's node kind id) and the custom-parser path
    /// (kind = a language-defined `extra` kind id).
    fn emit_extra_from<N: AstNode>(&mut self, node: &N, kind: usize) {
        let id = self.trap_writer.fresh_id();
        let loc = location_for(self, self.file_label, node);
        let loc_label = location_label(self.trap_writer, loc);
        self.trap_writer.add_tuple(
            &self.ast_node_location_table_name,
            [trap::Arg::Label(id), trap::Arg::Label(loc_label)],
        );
        self.trap_writer.add_tuple(
            &self.trivia_tokeninfo_table_name,
            [
                trap::Arg::Label(id),
                trap::Arg::Int(kind),
                sliced_source_arg(self.source, node),
            ],
        );
    }

    /// Emit an `extra` token recovered from a parser's side channel.
    fn emit_extra(&mut self, extra: &ExtraToken) {
        let node = ExtraNode {
            range: extra.range,
            text: extra.text.clone(),
        };
        self.emit_extra_from(&node, extra.kind);
    }

    fn record_parse_error(&mut self, loc: trap::Label, mesg: &diagnostics::DiagnosticMessage) {
        self.diagnostics_writer.write(mesg);
        let id = self.trap_writer.fresh_id();
        let full_error_message = mesg.full_error_message();
        let severity_code = match mesg.severity {
            Some(diagnostics::Severity::Error) => 40,
            Some(diagnostics::Severity::Warning) => 30,
            Some(diagnostics::Severity::Note) => 20,
            None => 10,
        };
        self.trap_writer.add_tuple(
            "diagnostics",
            [
                trap::Arg::Label(id),
                trap::Arg::Int(severity_code),
                trap::Arg::String("parse_error".to_string()),
                trap::Arg::String(mesg.plaintext_message.clone()),
                trap::Arg::String(full_error_message),
                trap::Arg::Label(loc),
            ],
        );
    }

    fn record_parse_error_for_node<N: AstNode>(
        &mut self,
        message: &str,
        args: &[diagnostics::MessageArg],
        node: &N,
        status_page: bool,
    ) {
        let loc = location_for(self, self.file_label, node);
        let loc_label = location_label(self.trap_writer, loc);
        let mut mesg = self.diagnostics_writer.new_entry(
            "parse-error",
            "Could not process some files due to syntax errors",
        );
        mesg.severity(diagnostics::Severity::Warning)
            .location(
                self.diagnostics_path,
                loc.start_line,
                loc.start_column,
                loc.end_line,
                loc.end_column,
            )
            .message(message, args);
        if status_page {
            mesg.status_page();
        }
        self.record_parse_error(loc_label, &mesg);
    }

    fn enter_node<N: AstNode>(&mut self, node: &N) -> bool {
        if node.is_missing() {
            self.record_parse_error_for_node(
                "A parse error occurred (expected {} symbol). Check the syntax of the file. If the file is invalid, correct the error or {} the file from analysis.",
                &[diagnostics::MessageArg::Code(node.kind()), diagnostics::MessageArg::Link("exclude", "https://docs.github.com/en/code-security/code-scanning/automatically-scanning-your-code-for-vulnerabilities-and-errors/customizing-code-scanning")],
                node,
                true,
            );
            return false;
        }
        if node.is_error() {
            self.record_parse_error_for_node(
                "A parse error occurred. Check the syntax of the file. If the file is invalid, correct the error or {} the file from analysis.",
                &[diagnostics::MessageArg::Link("exclude", "https://docs.github.com/en/code-security/code-scanning/automatically-scanning-your-code-for-vulnerabilities-and-errors/customizing-code-scanning")],
                node,
                true,
            );
            return false;
        }

        let id = self.trap_writer.fresh_id();

        self.stack.push((id, 0, Vec::new()));
        true
    }

    /// Leave YEAST output note. A wrapper around `leave_node` that handles
    /// scalar values.
    fn leave_output_node<N: AstNode>(&mut self, field_name: Option<&'static str>, node: &N) {
        if let Some(scalar) = scalar_type(node) {
            let text = node.opt_string_content().unwrap_or_else(|| {
                String::from_utf8_lossy(&self.source[node.byte_range()]).into_owned()
            });
            let Some(value) = parse_scalar(scalar, text) else {
                self.record_parse_error_for_node(
                    "Invalid {} scalar value.",
                    &[diagnostics::MessageArg::Code(node.kind())],
                    node,
                    false,
                );
                return;
            };
            if let Some(parent) = self.stack.last_mut() {
                parent.2.push(ChildNode {
                    field_name,
                    value,
                    type_name: TypeName {
                        kind: node.kind().to_owned(),
                        named: true,
                    },
                });
            }
        } else {
            self.leave_node(field_name, node);
        }
    }

    #[allow(clippy::too_many_lines)]
    fn leave_node<N: AstNode>(&mut self, field_name: Option<&'static str>, node: &N) {
        if node.is_error() || node.is_missing() {
            return;
        }
        let (id, _, child_nodes) = self.stack.pop().expect("Vistor: empty stack");
        let loc = location_for(self, self.file_label, node);
        let loc_label = location_label(self.trap_writer, loc);
        let type_name = TypeName {
            kind: node.kind().to_owned(),
            named: node.is_named(),
        };
        let table = self
            .schema
            .get(&type_name)
            .unwrap_or_else(|| panic!("missing extractor schema entry for {type_name:?}"));
        let mut valid = true;
        let parent_info = match self.stack.last_mut() {
            Some(p) if !node.is_extra() => {
                p.1 += 1;
                Some((p.0, p.1 - 1))
            }
            _ => None,
        };
        match &table.kind {
            EntryKind::Token { kind_id, .. } => {
                self.trap_writer.add_tuple(
                    &self.ast_node_location_table_name,
                    [trap::Arg::Label(id), trap::Arg::Label(loc_label)],
                );
                if let Some((parent_id, parent_index)) = parent_info {
                    self.trap_writer.add_tuple(
                        &self.ast_node_parent_table_name,
                        [
                            trap::Arg::Label(id),
                            trap::Arg::Label(parent_id),
                            trap::Arg::Int(parent_index),
                        ],
                    );
                }
                self.trap_writer.add_tuple(
                    &self.tokeninfo_table_name,
                    [
                        trap::Arg::Label(id),
                        trap::Arg::Int(*kind_id),
                        sliced_source_arg(self.source, node),
                    ],
                );
            }
            EntryKind::Table {
                fields,
                name: table_name,
            } => {
                if let Some(args) = self.complex_node(node, fields, &child_nodes, id) {
                    self.trap_writer.add_tuple(
                        &self.ast_node_location_table_name,
                        [trap::Arg::Label(id), trap::Arg::Label(loc_label)],
                    );
                    if let Some((parent_id, parent_index)) = parent_info {
                        self.trap_writer.add_tuple(
                            &self.ast_node_parent_table_name,
                            [
                                trap::Arg::Label(id),
                                trap::Arg::Label(parent_id),
                                trap::Arg::Int(parent_index),
                            ],
                        );
                    }
                    self.trap_writer
                        .add_tuple(table_name, iter::once(trap::Arg::Label(id)).chain(args));
                }
            }
            EntryKind::Union { .. } => {
                self.record_parse_error(
                    loc_label,
                    self.diagnostics_writer
                        .new_entry(
                            "parse-error",
                            "Could not process some files due to syntax errors",
                        )
                        .severity(diagnostics::Severity::Warning)
                        .location(
                            self.diagnostics_path,
                            loc.start_line,
                            loc.start_column,
                            loc.end_line,
                            loc.end_column,
                        )
                        .message(
                            "Unknown table type: {}",
                            &[diagnostics::MessageArg::Code(node.kind())],
                        ),
                );

                valid = false;
            }
        }
        if valid && !node.is_extra() {
            // Extra nodes are independent root nodes and do not belong to the parent node
            // Therefore we should not register them in the parent vector
            if let Some(parent) = self.stack.last_mut() {
                parent.2.push(ChildNode {
                    field_name,
                    value: trap::Arg::Label(id),
                    type_name: TypeName {
                        kind: node.kind().to_owned(),
                        named: node.is_named(),
                    },
                });
            }
        }
    }

    fn complex_node<N: AstNode>(
        &mut self,
        node: &N,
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
                //TODO: handle error and missing nodes
                if self.type_matches(&child_node.type_name, &field.type_info) {
                    if let node_types::FieldTypeInfo::ReservedWordInt(int_mapping) =
                        &field.type_info
                    {
                        // We can safely unwrap because type_matches checks the key is in the map.
                        let (int_value, _) = int_mapping.get(&child_node.type_name.kind).unwrap();
                        values.push(trap::Arg::Int(*int_value));
                    } else {
                        values.push(child_node.value.clone());
                    }
                } else if field.name.is_some() {
                    self.record_parse_error_for_node(
                        "Type mismatch for field {}::{} with type {} != {}",
                        &[
                            diagnostics::MessageArg::Code(node.kind()),
                            diagnostics::MessageArg::Code(child_node.field_name.unwrap_or("child")),
                            diagnostics::MessageArg::Code(&format!("{:?}", child_node.type_name)),
                            diagnostics::MessageArg::Code(&format!("{:?}", field.type_info)),
                        ],
                        node,
                        false,
                    );
                }
            } else if child_node.field_name.is_some() || child_node.type_name.named {
                self.record_parse_error_for_node(
                    "Value for unknown field: {}::{} and type {}",
                    &[
                        diagnostics::MessageArg::Code(node.kind()),
                        diagnostics::MessageArg::Code(child_node.field_name.unwrap_or("child")),
                        diagnostics::MessageArg::Code(&format!("{:?}", child_node.type_name)),
                    ],
                    node,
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
                        self.record_parse_error_for_node(&error_message, &[], node, false);
                    }
                }
                Storage::Table {
                    name: table_name,
                    has_index,
                    ..
                } => {
                    for (index, child_value) in child_values.iter().enumerate() {
                        if !*has_index && index > 0 {
                            self.record_parse_error_for_node(
                                "Too many values for field: {}::{}",
                                &[
                                    diagnostics::MessageArg::Code(node.kind()),
                                    diagnostics::MessageArg::Code(table_name),
                                ],
                                node,
                                false,
                            );
                            break;
                        }
                        self.trap_writer.add_tuple(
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

    fn type_matches(&self, tp: &TypeName, type_info: &node_types::FieldTypeInfo) -> bool {
        match type_info {
            node_types::FieldTypeInfo::Scalar(scalar) => {
                return tp.named && ScalarType::from_name(&tp.kind) == Some(*scalar);
            }
            node_types::FieldTypeInfo::Single(single_type) => {
                if tp == single_type {
                    return true;
                }
                if let EntryKind::Union { members, .. } =
                    &self.schema.get(single_type).unwrap().kind
                    && self.type_matches_set(tp, members)
                {
                    return true;
                }
            }
            node_types::FieldTypeInfo::Multiple { types, .. } => {
                return self.type_matches_set(tp, types);
            }

            node_types::FieldTypeInfo::ReservedWordInt(int_mapping) => {
                return !tp.named && int_mapping.contains_key(&tp.kind);
            }
        }
        false
    }

    fn type_matches_set(&self, tp: &TypeName, types: &Set<TypeName>) -> bool {
        if types.contains(tp) {
            return true;
        }
        for other in types {
            if let EntryKind::Union { members, .. } = &self.schema.get(other).unwrap().kind
                && self.type_matches_set(tp, members)
            {
                return true;
            }
        }
        false
    }
}

fn scalar_type(node: &impl AstNode) -> Option<ScalarType> {
    if node.is_named() {
        ScalarType::from_name(node.kind())
    } else {
        None
    }
}

fn parse_scalar(scalar: ScalarType, text: String) -> Option<trap::Arg> {
    match scalar {
        ScalarType::String => Some(trap::Arg::String(text)),
        ScalarType::Int => text.parse().ok().map(trap::Arg::Int),
        ScalarType::Float => text.parse().ok().map(trap::Arg::Float),
        ScalarType::Boolean => text.parse().ok().map(trap::Arg::Boolean),
    }
}

// Emit a slice of a source file as an Arg.
fn sliced_source_arg<N: AstNode>(source: &[u8], n: &N) -> trap::Arg {
    trap::Arg::String(n.opt_string_content().unwrap_or_else(|| {
        let range = n.byte_range();
        String::from_utf8_lossy(&source[range]).into_owned()
    }))
}

// Emit a pair of `TrapEntry`s for the provided node, appropriately calibrated.
// The first is the location and label definition, and the second is the
// 'Located' entry.
fn location_for<N: AstNode>(
    visitor: &mut Visitor,
    file_label: trap::Label,
    n: &N,
) -> trap::Location {
    // Tree-sitter row, column values are 0-based while CodeQL starts
    // counting at 1. In addition Tree-sitter's row and column for the
    // end position are exclusive while CodeQL's end positions are inclusive.
    // This means that all values should be incremented by 1 and in addition the
    // end position needs to be shift 1 to the left. In most cases this means
    // simply incrementing all values except the end column except in cases where
    // the end column is 0 (start of a line). In such cases the end position must be
    // set to the end of the previous line.
    let start_line = n.start_position().row + 1;
    let start_column = n.start_position().column + 1;
    let mut end_line = n.end_position().row + 1;
    let mut end_column = n.end_position().column;
    if start_line > end_line || start_line == end_line && start_column > end_column {
        // the range is empty, clip it to sensible values
        end_line = start_line;
        end_column = start_column - 1;
    } else if end_column == 0 {
        let source = visitor.source;
        // end_column = 0 means that we are at the start of a line
        // unfortunately 0 is invalid as column number, therefore
        // we should update the end location to be the end of the
        // previous line
        let mut index = n.end_byte();
        if index > 0 && index <= source.len() {
            index -= 1;
            if source[index] != b'\n' {
                visitor.diagnostics_writer.write(
                    visitor
                        .diagnostics_writer
                        .new_entry("internal-error", "Internal error")
                        .message("Expecting a line break symbol, but none found while correcting end column value", &[])
                        .severity(diagnostics::Severity::Error),
                );
            }
            end_line -= 1;
            end_column = 1;
            while index > 0 && source[index - 1] != b'\n' {
                index -= 1;
                end_column += 1;
            }
        } else {
            visitor.diagnostics_writer.write(
                visitor
                    .diagnostics_writer
                    .new_entry("internal-error", "Internal error")
                    .message(
                        "Cannot correct end column value: end_byte index {} is not in range [1,{}].",
                        &[
                            diagnostics::MessageArg::Code(&index.to_string()),
                            diagnostics::MessageArg::Code(&source.len().to_string()),
                        ],
                    )
                    .severity(diagnostics::Severity::Error),
            );
        }
    }
    trap::Location {
        file_label,
        start_line,
        start_column,
        end_line,
        end_column,
    }
}

fn traverse(tree: &Tree, visitor: &mut Visitor) {
    let cursor = &mut tree.walk();
    visitor.enter_node(&cursor.node());
    let mut recurse = true;
    loop {
        if recurse && cursor.goto_first_child() {
            recurse = visitor.enter_node(&cursor.node());
        } else {
            visitor.leave_node(cursor.field_name(), &cursor.node());

            if cursor.goto_next_sibling() {
                recurse = visitor.enter_node(&cursor.node());
            } else if cursor.goto_parent() {
                recurse = false;
            } else {
                break;
            }
        }
    }
}

fn traverse_yeast(tree: &yeast::OutputAst, visitor: &mut Visitor) {
    let node = |id| tree.get_node(id).expect("child id must be in the AST");
    let root = tree.get_root();
    visitor.enter_output_node(root, node(root));

    // Use an explicit stack to visit all nodes in depth-first order. We
    // could've used recursion, but this avoids overflowing the call stack on
    // deeply nested input.
    let mut stack = vec![(None, root, tree.children(root))];
    while let Some((_, _, children)) = stack.last_mut() {
        if let Some((field_name, child)) = children.next() {
            if visitor.enter_output_node(child, node(child)) {
                stack.push((field_name, child, tree.children(child)));
            } else {
                visitor.leave_output_node(field_name, node(child));
            }
        } else if let Some((field_name, id, _)) = stack.pop() {
            visitor.leave_output_node(field_name, node(id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_scalar_values_report_diagnostics() {
        for (scalar, text, valid) in [
            ("Int", "-1", "0"),
            ("Int", "1.5", "0"),
            ("Float", "not a float", "0"),
            ("Boolean", "True", "false"),
            ("Boolean", "1", "false"),
        ] {
            let (trap, _, _) = extract_scalar_fields(scalar, text, valid);
            assert!(
                trap.contains(&format!("Invalid {scalar} scalar value.")),
                "{trap}"
            );
            assert!(!trap.contains("test_string_literal_def("), "{trap}");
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
            let (trap, root_label, child_label) = extract_scalar_fields(scalar, value, other);
            assert!(!trap.contains("diagnostics("), "{trap}");
            assert!(
                trap.contains(&format!(
                    "test_string_literal_def({root_label},{child_label},{other_expected},{expected})"
                )),
                "{trap}"
            );
            assert!(
                trap.contains(&format!(
                    "test_string_literal_annotation({root_label},{other_expected})"
                )),
                "{trap}"
            );
            for index in 0..2 {
                assert!(
                    trap.contains(&format!(
                        "test_string_literal_part({root_label},{index},{other_expected})"
                    )),
                    "{trap}"
                );
            }
            assert!(trap.contains(&format!(
                "test_ast_node_parent({child_label},{root_label},0)"
            )));
        }
    }

    fn extract_scalar_fields(
        scalar: &'static str,
        value: &str,
        other: &str,
    ) -> (String, trap::Label, trap::Label) {
        let yaml = format!(
            r"
named:
  string_literal:
    value: {scalar}
    semantic_value: {scalar}
    part*: {scalar}
    annotation?: {scalar}
    identifier: identifier
  identifier:
"
        );
        let output_schema = yeast::node_types_yaml::schema_from_yaml(&yaml).unwrap();
        let nodes = yeast::node_types_yaml::node_types_from_yaml(&yaml).unwrap();
        let node_types = node_types::convert_nodes("test", &nodes).unwrap();
        let input = yeast::Ast::with_schema(output_schema.clone());
        let mut ast = yeast::OutputAst::with_schema(output_schema);
        let mut context = ();
        let mut ctx = yeast::build::BuildCtx::new(&input, &mut ast, &mut context);
        let value = ctx.literal(scalar, value);
        let other = ctx.literal(scalar, other);
        let child = ctx.literal("identifier", "child");
        let root = ctx.node(
            "string_literal",
            vec![
                ("value", vec![value]),
                ("semantic_value", vec![other]),
                ("part", vec![other, other]),
                ("annotation", vec![other]),
                ("identifier", vec![child]),
            ],
        );
        ast.set_root(root);

        let mut diagnostics_writer = diagnostics::DiagnosticLoggers::new("test").logger();
        let mut writer = trap::Writer::new();
        let labels = extract_output_ast(
            "test",
            &node_types,
            &mut diagnostics_writer,
            &mut writer,
            None,
            Path::new("test.swift"),
            b"",
            &ast,
            &[],
        )
        .unwrap();
        assert_eq!(labels.len(), 2);
        let root_label = labels[&root][0];
        let child_label = labels[&child][0];
        let trap_path = std::env::temp_dir().join(format!(
            "codeql-scalar-fields-{}.trap",
            rand::random::<u64>()
        ));
        writer
            .write_to_file(&trap_path, trap::Compression::None)
            .unwrap();
        let trap = std::fs::read_to_string(&trap_path).unwrap();
        std::fs::remove_file(trap_path).unwrap();

        (trap, root_label, child_label)
    }

    #[test]
    fn reused_output_node_gets_label_for_each_occurrence() {
        let json = r#"[
          {"type": "root", "named": true,
           "fields": {
             "node": {"multiple": true, "required": false, "types": [{"type": "container", "named": true}]}
           }},
          {"type": "container", "named": true,
           "fields": {
             "value": {"multiple": false, "required": true, "types": [{"type": "string_literal", "named": true}]}
           }},
          {"type": "string_literal", "named": true}
        ]"#;
        let node_types = node_types::read_node_types_str("test", json).unwrap();
        let mut ast = yeast::OutputAst::with_schema(yeast::schema::Schema::new());
        let node_field = ast.register_field("node");
        let value_field = ast.register_field("value");
        let container_kind = ast.register_kind("container");
        let root_kind = ast.register_kind("root");
        ast.register_kind("string_literal");

        let literal = ast.create_named_token("string_literal", "value".to_owned());
        let first_container = ast.create_node(
            container_kind,
            yeast::NodeContent::DynamicString(String::new()),
            BTreeMap::from([(value_field, vec![literal])]),
            true,
        );
        let second_container = ast.create_node(
            container_kind,
            yeast::NodeContent::DynamicString(String::new()),
            BTreeMap::from([(value_field, vec![literal])]),
            true,
        );
        let root = ast.create_node(
            root_kind,
            yeast::NodeContent::DynamicString(String::new()),
            BTreeMap::from([(node_field, vec![first_container, second_container])]),
            true,
        );
        ast.set_root(root);

        let mut diagnostics_writer = diagnostics::DiagnosticLoggers::new("test").logger();
        let mut trap_writer = trap::Writer::new();
        let labels = extract_output_ast(
            "test",
            &node_types,
            &mut diagnostics_writer,
            &mut trap_writer,
            None,
            Path::new("test.swift"),
            b"",
            &ast,
            &[],
        )
        .unwrap();

        let literal_labels = &labels[&literal];
        assert_eq!(literal_labels.len(), 2);
        assert_ne!(literal_labels[0], literal_labels[1]);
        let root_label = labels[&root][0];
        let first_container_label = labels[&first_container][0];
        let second_container_label = labels[&second_container][0];

        for label in literal_labels {
            trap_writer.add_tuple(
                "test_string_literal_interpreted",
                [(*label).into(), "value".into()],
            );
        }

        let trap_path = std::env::temp_dir().join(format!(
            "codeql-output-reuse-{}.trap",
            rand::random::<u64>()
        ));
        trap_writer
            .write_to_file(&trap_path, trap::Compression::None)
            .unwrap();
        let trap = std::fs::read_to_string(&trap_path).unwrap();
        std::fs::remove_file(trap_path).unwrap();

        assert!(trap.contains(&format!(
            "test_ast_node_parent({first_container_label},{root_label},0)"
        )));
        assert!(trap.contains(&format!(
            "test_ast_node_parent({second_container_label},{root_label},1)"
        )));
        assert!(trap.contains(&format!(
            "test_ast_node_parent({},{first_container_label},0)",
            literal_labels[0]
        )));
        assert!(trap.contains(&format!(
            "test_ast_node_parent({},{second_container_label},0)",
            literal_labels[1]
        )));
        assert!(trap.contains(&format!(
            "test_string_literal_interpreted({},\"value\")",
            literal_labels[0]
        )));
        assert!(trap.contains(&format!(
            "test_string_literal_interpreted({},\"value\")",
            literal_labels[1]
        )));
    }
}
