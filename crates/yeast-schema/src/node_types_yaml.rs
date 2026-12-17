/// Parses the YAML node-types format used by YEAST.
///
/// # YAML format
///
/// ```yaml
/// supertypes:
///   _expression:
///     subtypes:
///       - assignment
///       - binary
///     fields:
///       operand*: _expression
///
/// named:
///   assignment:
///     left: _lhs
///     right: _expression
///   identifier:
///
/// unnamed:
///   - "+"
///   - "end"
/// ```
///
/// See the crate-level docs for the full format specification.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use crate::cardinality::Cardinality;
use crate::{CHILD_FIELD, ScalarType};
use extractor_common::node_types::{FieldInfo, NodeInfo, NodeType};
use indexmap::IndexMap;
use serde::Deserialize;
use serde_saphyr::Commented;

// Preserve the declaration order used by the AST dump.
type YamlFields = IndexMap<String, TypeRefOrList>;

/// Top-level YAML structure.
#[derive(Deserialize, Default)]
struct YamlNodeTypes {
    #[serde(default)]
    supertypes: BTreeMap<String, Commented<YamlSupertype>>,
    #[serde(default)]
    named: BTreeMap<String, Commented<Option<YamlFields>>>,
    #[serde(default)]
    unnamed: Vec<String>,
}

/// Parse YAML and check that node kinds do not conflict with reserved scalar
/// types.
fn parse_yaml(input: &str) -> Result<YamlNodeTypes, String> {
    let yaml: YamlNodeTypes =
        serde_saphyr::from_str(input).map_err(|e| format!("Failed to parse YAML: {e}"))?;
    for name in yaml
        .named
        .keys()
        .chain(yaml.supertypes.keys())
        .chain(&yaml.unnamed)
    {
        if ScalarType::from_name(name).is_some() {
            return Err(format!("Node kind `{name}` is reserved for scalar fields"));
        }
    }
    for Commented(supertype, _) in yaml.supertypes.values() {
        for subtype in supertype.subtypes() {
            if let TypeRef::Name(name) = subtype
                && ScalarType::from_name(name).is_some()
            {
                return Err(format!("Scalar type `{name}` cannot be a subtype"));
            }
        }
    }
    Ok(yaml)
}

#[derive(Deserialize)]
#[serde(untagged)]
enum YamlSupertype {
    Subtypes(Vec<TypeRef>),
    Detailed {
        subtypes: Vec<TypeRef>,
        #[serde(default)]
        fields: YamlFields,
    },
}

impl YamlSupertype {
    fn subtypes(&self) -> &[TypeRef] {
        match self {
            Self::Subtypes(subtypes) | Self::Detailed { subtypes, .. } => subtypes,
        }
    }

    fn fields(&self) -> Option<&YamlFields> {
        match self {
            Self::Subtypes(_) => None,
            Self::Detailed { fields, .. } => Some(fields),
        }
    }
}

/// A reference to a node type. Can be:
/// - a plain string (resolved by looking up named vs unnamed)
/// - a map `{unnamed: "name"}` to force unnamed interpretation
#[derive(Deserialize, Debug, Clone)]
#[serde(untagged)]
enum TypeRef {
    Name(String),
    Explicit { unnamed: String },
}

/// A field value: either a single type ref or a list of them.
#[derive(Deserialize, Debug, Clone)]
#[serde(untagged)]
enum TypeRefOrList {
    Single(TypeRef),
    List(Vec<TypeRef>),
}

impl TypeRefOrList {
    fn into_vec(self) -> Vec<TypeRef> {
        match self {
            TypeRefOrList::Single(t) => vec![t],
            TypeRefOrList::List(v) => v,
        }
    }
}

/// Parsed field name: base name + multiplicity markers.
struct FieldSpec {
    name: Option<String>, // None for $children
    cardinality: Cardinality,
}

fn parse_field_name(raw: &str) -> FieldSpec {
    let cardinality =
        Cardinality::from_suffix(raw.chars().next_back()).unwrap_or(Cardinality::SINGLE);

    let name = if raw.strip_prefix("$children") == Some(cardinality.suffix()) {
        None
    } else {
        let base = raw.trim_end_matches(|c| Cardinality::from_suffix(Some(c)).is_some());
        Some(base.to_string())
    };

    FieldSpec { name, cardinality }
}

/// Resolve a `TypeRef` to a `(type, named)` pair, given the sets of known named
/// and unnamed types.
fn resolve_type_ref_pair(
    type_ref: &TypeRef,
    named_types: &BTreeSet<String>,
    unnamed_types: &BTreeSet<String>,
) -> (String, bool) {
    match type_ref {
        TypeRef::Explicit { unnamed } => (unnamed.clone(), false),
        TypeRef::Name(name) => {
            let is_named = named_types.contains(name);
            let is_unnamed = unnamed_types.contains(name);
            if is_named && is_unnamed {
                (name.clone(), true)
            } else if is_unnamed {
                (name.clone(), false)
            } else {
                (name.clone(), true)
            }
        }
    }
}

fn resolve_type_ref(
    type_ref: &TypeRef,
    named_types: &BTreeSet<String>,
    unnamed_types: &BTreeSet<String>,
) -> NodeType {
    let (kind, named) = resolve_type_ref_pair(type_ref, named_types, unnamed_types);
    let scalar = named && ScalarType::from_name(&kind).is_some();
    NodeType {
        kind,
        named,
        scalar,
    }
}

fn parse_fields(
    fields: Option<&YamlFields>,
    named_types: &BTreeSet<String>,
    unnamed_types: &BTreeSet<String>,
) -> (BTreeMap<String, FieldInfo>, Option<FieldInfo>) {
    let mut parsed_fields = BTreeMap::new();
    let mut parsed_children = None;

    for (raw_field_name, type_refs) in fields.into_iter().flatten() {
        let spec = parse_field_name(raw_field_name);
        let types: Vec<_> = type_refs
            .clone()
            .into_vec()
            .iter()
            .map(|t| resolve_type_ref(t, named_types, unnamed_types))
            .collect();
        let field_info = FieldInfo {
            cardinality: spec.cardinality,
            types,
        };

        if let Some(name) = spec.name {
            parsed_fields.insert(name, field_info);
        } else {
            parsed_children = Some(field_info);
        }
    }

    (parsed_fields, parsed_children)
}

/// Parse YAML node-type definitions without discarding repeated type references.
pub fn node_types_from_yaml(yaml_input: &str) -> Result<Vec<NodeInfo>, String> {
    Ok(resolve_node_types(&parse_yaml(yaml_input)?))
}

fn resolve_node_types(yaml: &YamlNodeTypes) -> Vec<NodeInfo> {
    // Build the sets of known named and unnamed types for resolution.
    let mut named_types = BTreeSet::new();
    for name in yaml.supertypes.keys() {
        named_types.insert(name.clone());
    }
    for name in yaml.named.keys() {
        named_types.insert(name.clone());
    }
    let unnamed_types: BTreeSet<String> = yaml.unnamed.iter().cloned().collect();

    let mut output = Vec::new();

    // 1. Supertypes
    for (name, Commented(supertype, doc)) in &yaml.supertypes {
        let subtypes = supertype
            .subtypes()
            .iter()
            .map(|m| resolve_type_ref(m, &named_types, &unnamed_types))
            .collect();
        let (fields, children) = parse_fields(supertype.fields(), &named_types, &unnamed_types);
        output.push(NodeInfo {
            kind: name.clone(),
            named: true,
            doc: (!doc.trim().is_empty()).then(|| doc.clone()),
            fields,
            children,
            subtypes,
        });
    }

    // 2. Named nodes
    for (name, Commented(fields_opt, doc)) in &yaml.named {
        let (fields, children) = parse_fields(fields_opt.as_ref(), &named_types, &unnamed_types);
        output.push(NodeInfo {
            kind: name.clone(),
            named: true,
            doc: (!doc.trim().is_empty()).then(|| doc.clone()),
            fields,
            children,
            subtypes: Vec::new(),
        });
    }

    // 3. Unnamed tokens
    for name in &yaml.unnamed {
        output.push(NodeInfo {
            kind: name.clone(),
            named: false,
            doc: None,
            fields: BTreeMap::new(),
            children: None,
            subtypes: Vec::new(),
        });
    }

    output
}

/// Apply YAML node-type definitions to a mutable Schema.
///
/// Registers all types, fields, and allowed types from the YAML into the
/// schema. Public so callers can layer YAML node-types onto a Schema that
/// already has fields/kinds preregistered from another source (e.g. a
/// tree-sitter language).
pub fn extend_schema_from_yaml(
    schema: &mut crate::schema::Schema,
    yaml_input: &str,
) -> Result<(), String> {
    let yaml = parse_yaml(yaml_input)?;
    apply_yaml_to_schema(&yaml, schema);
    Ok(())
}

fn apply_yaml_to_schema(yaml: &YamlNodeTypes, schema: &mut crate::schema::Schema) {
    // Register all supertypes as node kinds
    for name in yaml.supertypes.keys() {
        schema.register_kind(name);
    }

    // Register named node kinds and their fields
    for (name, Commented(fields, _)) in &yaml.named {
        schema.register_kind(name);
        register_fields(schema, fields.as_ref());
    }
    for Commented(supertype, _) in yaml.supertypes.values() {
        register_fields(schema, supertype.fields());
    }

    // Register unnamed tokens as node kinds
    for name in &yaml.unnamed {
        schema.register_unnamed_kind(name);
    }

    let mut named_types = BTreeSet::new();
    for name in yaml.supertypes.keys() {
        named_types.insert(name.clone());
    }
    for name in yaml.named.keys() {
        named_types.insert(name.clone());
    }
    let unnamed_types: BTreeSet<String> = yaml.unnamed.iter().cloned().collect();

    for (supertype, Commented(declaration, _)) in &yaml.supertypes {
        let node_types = declaration
            .subtypes()
            .iter()
            .map(|m| {
                let (kind, named) = resolve_type_ref_pair(m, &named_types, &unnamed_types);
                crate::schema::NodeType { kind, named }
            })
            .collect();
        schema.set_supertype_members(supertype, node_types);
    }

    // Register allowed field child types for type checking.
    for (parent_kind, Commented(fields_opt, _)) in &yaml.named {
        apply_fields_to_schema(
            schema,
            parent_kind,
            fields_opt.as_ref(),
            &named_types,
            &unnamed_types,
        );
    }
    for (parent_kind, Commented(supertype, _)) in &yaml.supertypes {
        apply_fields_to_schema(
            schema,
            parent_kind,
            supertype.fields(),
            &named_types,
            &unnamed_types,
        );
    }
}

fn register_fields(schema: &mut crate::schema::Schema, fields: Option<&YamlFields>) {
    if let Some(fields) = fields {
        // Keep field IDs independent of declaration order, as raw AST dumps use them.
        let mut names: Vec<_> = fields.keys().collect();
        names.sort_unstable();
        for raw_name in names {
            if let Some(name) = parse_field_name(raw_name).name {
                schema.register_field(&name);
            }
        }
    }
}

fn apply_fields_to_schema(
    schema: &mut crate::schema::Schema,
    parent_kind: &str,
    fields: Option<&YamlFields>,
    named_types: &BTreeSet<String>,
    unnamed_types: &BTreeSet<String>,
) {
    let Some(fields) = fields else { return };
    let mut order = Vec::new();
    for (raw_field_name, type_refs) in fields {
        let spec = parse_field_name(raw_field_name);
        let field_id = match &spec.name {
            Some(name) => {
                let id = schema.register_field(name);
                order.push(id);
                id
            }
            None => CHILD_FIELD,
        };
        let mut node_types = type_refs
            .clone()
            .into_vec()
            .into_iter()
            .map(|type_ref| {
                let (kind, named) = resolve_type_ref_pair(&type_ref, named_types, unnamed_types);
                crate::schema::NodeType { kind, named }
            })
            .collect::<Vec<_>>();
        node_types.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.named.cmp(&b.named)));
        node_types.dedup_by(|a, b| a.kind == b.kind && a.named == b.named);
        // Scalar values reuse the AST's leaf representation, but are not database nodes.
        for node_type in &node_types {
            if node_type.named && ScalarType::from_name(&node_type.kind).is_some() {
                schema.register_kind(&node_type.kind);
            }
        }
        schema.set_field_types(parent_kind, field_id, node_types);
        schema.set_field_cardinality(parent_kind, field_id, spec.cardinality);
    }
    schema.set_field_order(parent_kind, order);
}

pub fn schema_from_yaml(yaml_input: &str) -> Result<crate::schema::Schema, String> {
    let mut schema = crate::schema::Schema::new();
    extend_schema_from_yaml(&mut schema, yaml_input)?;
    Ok(schema)
}

/// Return the named node kinds that declare no fields.
pub fn leaf_kinds_from_yaml(yaml_input: &str) -> Result<BTreeSet<String>, String> {
    let yaml = parse_yaml(yaml_input)?;
    Ok(yaml
        .named
        .into_iter()
        .filter_map(|(name, Commented(fields, _))| fields.is_none().then_some(name))
        .collect())
}

// ---------------------------------------------------------------------------
// JSON → YAML conversion
// ---------------------------------------------------------------------------

/// JSON node-types structures (mirrors tree-sitter's format).
#[derive(Deserialize)]
struct JsonNodeInfo {
    #[serde(rename = "type")]
    kind: String,
    named: bool,
    #[serde(default)]
    fields: BTreeMap<String, JsonFieldInfo>,
    children: Option<JsonFieldInfo>,
    #[serde(default)]
    subtypes: Vec<JsonNodeType>,
}

#[derive(Deserialize)]
struct JsonNodeType {
    #[serde(rename = "type")]
    kind: String,
    named: bool,
}

#[derive(Deserialize)]
struct JsonFieldInfo {
    #[serde(flatten)]
    cardinality: Cardinality,
    types: Vec<JsonNodeType>,
}

struct JsonSupertype {
    subtypes: Vec<JsonNodeType>,
    fields: BTreeMap<String, JsonFieldInfo>,
    children: Option<JsonFieldInfo>,
}

/// Convert a tree-sitter node-types.json string to the YAML format.
pub fn convert_from_json(json_input: &str) -> Result<String, String> {
    let nodes: Vec<JsonNodeInfo> =
        serde_json::from_str(json_input).map_err(|e| format!("Failed to parse JSON: {e}"))?;

    // Collect all named and unnamed types for disambiguation decisions.
    let mut all_named: BTreeSet<String> = BTreeSet::new();
    let mut all_unnamed: BTreeSet<String> = BTreeSet::new();
    for node in &nodes {
        if node.named {
            all_named.insert(node.kind.clone());
        } else {
            all_unnamed.insert(node.kind.clone());
        }
    }

    let mut supertypes: BTreeMap<String, JsonSupertype> = BTreeMap::new();
    let mut named: BTreeMap<String, Option<BTreeMap<String, JsonFieldInfo>>> = BTreeMap::new();
    let mut unnamed: Vec<String> = Vec::new();

    for node in nodes {
        if !node.named {
            unnamed.push(node.kind);
            continue;
        }

        if !node.subtypes.is_empty() {
            supertypes.insert(
                node.kind,
                JsonSupertype {
                    subtypes: node.subtypes,
                    fields: node.fields,
                    children: node.children,
                },
            );
            continue;
        }

        if node.fields.is_empty() && node.children.is_none() {
            // Leaf token
            named.insert(node.kind, None);
        } else {
            let mut fields = BTreeMap::new();
            for (name, info) in node.fields {
                fields.insert(name, info);
            }
            if let Some(children) = node.children {
                fields.insert("$children".to_string(), children);
            }
            named.insert(node.kind, Some(fields));
        }
    }

    // Now emit YAML
    let mut out = String::new();

    // Supertypes
    if !supertypes.is_empty() {
        writeln!(out, "supertypes:").unwrap();
        for (name, supertype) in &supertypes {
            if supertype.fields.is_empty() && supertype.children.is_none() {
                writeln!(out, "  {name}:").unwrap();
            } else {
                writeln!(out, "  {name}:").unwrap();
                writeln!(out, "    subtypes:").unwrap();
            }
            let indent = if supertype.fields.is_empty() && supertype.children.is_none() {
                "    "
            } else {
                "      "
            };
            for member in &supertype.subtypes {
                let ref_str = format_type_ref(&member.kind, member.named, &all_named, &all_unnamed);
                writeln!(out, "{indent}- {ref_str}").unwrap();
            }
            if !supertype.fields.is_empty() || supertype.children.is_some() {
                writeln!(out, "    fields:").unwrap();
                write_json_fields(
                    &mut out,
                    &supertype.fields,
                    supertype.children.as_ref(),
                    "      ",
                    &all_named,
                    &all_unnamed,
                );
            }
        }

        writeln!(out).unwrap();
    }

    // Named
    if !named.is_empty() {
        writeln!(out, "named:").unwrap();
        for (name, fields_opt) in &named {
            match fields_opt {
                None => {
                    writeln!(out, "  {name}:").unwrap();
                }
                Some(fields) => {
                    writeln!(out, "  {name}:").unwrap();
                    write_json_fields(&mut out, fields, None, "    ", &all_named, &all_unnamed);
                }
            }
        }
        writeln!(out).unwrap();
    }

    // Unnamed
    if !unnamed.is_empty() {
        writeln!(out, "unnamed:").unwrap();
        for name in &unnamed {
            writeln!(out, "  - {}", force_quote(name)).unwrap();
        }
    }

    Ok(out)
}

fn write_json_fields(
    out: &mut String,
    fields: &BTreeMap<String, JsonFieldInfo>,
    children: Option<&JsonFieldInfo>,
    indent: &str,
    all_named: &BTreeSet<String>,
    all_unnamed: &BTreeSet<String>,
) {
    for (field_name, info) in fields
        .iter()
        .map(|(name, info)| (Some(name.as_str()), info))
        .chain(children.map(|info| (None, info)))
    {
        let suffix = info.cardinality.suffix();
        let yaml_name = match field_name {
            Some(name) => format!("{name}{suffix}"),
            None => format!("$children{suffix}"),
        };
        let type_refs: Vec<String> = info
            .types
            .iter()
            .map(|t| format_type_ref(&t.kind, t.named, all_named, all_unnamed))
            .collect();

        if type_refs.len() == 1 {
            writeln!(out, "{indent}{yaml_name}: {}", type_refs[0]).unwrap();
        } else {
            writeln!(out, "{indent}{yaml_name}: [{}]", type_refs.join(", ")).unwrap();
        }
    }
}

/// Format a type reference for YAML output. Uses the disambiguation rule:
/// plain string if unambiguous, `{unnamed: name}` if the name exists as both
/// named and unnamed and we need the unnamed interpretation.
fn format_type_ref(
    kind: &str,
    named: bool,
    all_named: &BTreeSet<String>,
    _all_unnamed: &BTreeSet<String>,
) -> String {
    if named {
        quote_yaml(kind)
    } else {
        let is_also_named = all_named.contains(kind);
        if is_also_named {
            format!("{{unnamed: {}}}", force_quote(kind))
        } else {
            force_quote(kind)
        }
    }
}

/// Always wrap in double quotes. Used for unnamed node references so they're
/// visually distinct from named ones — YAML treats both forms as equivalent strings.
fn force_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Quote a YAML string value if it contains special characters or could be
/// misinterpreted.
fn quote_yaml(s: &str) -> String {
    let needs_quoting = s.is_empty()
        || s.contains(|c: char| {
            matches!(
                c,
                ':' | '{'
                    | '}'
                    | '['
                    | ']'
                    | ','
                    | '&'
                    | '*'
                    | '#'
                    | '?'
                    | '|'
                    | '-'
                    | '<'
                    | '>'
                    | '='
                    | '!'
                    | '%'
                    | '@'
                    | '`'
                    | '"'
                    | '\''
            )
        })
        || s.starts_with(' ')
        || s.ends_with(' ')
        || s == "true"
        || s == "false"
        || s == "null"
        || s == "yes"
        || s == "no"
        || s.parse::<f64>().is_ok();

    if needs_quoting {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attaches_docs_to_node_entries() {
        let nodes = node_types_from_yaml(
            r"
supertypes:
  # A list supertype.
  expr: [identifier]
  # A mapping supertype.
  callable:
    subtypes: [call]
named:
  # A leaf.
  identifier:
  # A call.
  # Second line.
  call:
    # This documents the field, not the class.
    callee: expr
  undocumented: {}
",
        )
        .unwrap();
        let docs = nodes
            .into_iter()
            .filter_map(|node| node.doc.map(|doc| (node.kind, doc)))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            docs,
            BTreeMap::from([
                ("expr".into(), "A list supertype.".into()),
                ("callable".into(), "A mapping supertype.".into()),
                ("identifier".into(), "A leaf.".into()),
                ("call".into(), "A call.\nSecond line.".into()),
            ])
        );
    }

    #[test]
    fn scalar_names_are_reserved() {
        for yaml in [
            "named:\n  String:\n",
            "supertypes:\n  Int: [identifier]\n",
            "unnamed: [Float]\n",
        ] {
            let error = node_types_from_yaml(yaml).err().unwrap();
            assert!(error.contains("reserved for scalar fields"), "{error}");
        }
        let error = node_types_from_yaml("supertypes:\n  expr: [Boolean]\n")
            .err()
            .unwrap();
        assert!(error.contains("cannot be a subtype"), "{error}");
    }

    #[test]
    fn test_basic_yaml_parsing() {
        let yaml = r#"
supertypes:
  _expression:
    - assignment
    - binary

named:
  assignment:
    left: _lhs
    right: _expression
  binary:
    left: [_expression, _simple_numeric, _expression]
    operator: ["!=", "+"]
    right: _expression
  argument_list:
    $children*: [_expression, block_argument]
  identifier:

unnamed:
  - "!="
  - "+"
  - "end"
"#;

        let result = node_types_from_yaml(yaml).unwrap();

        // Check supertype
        let expr = &result[0];
        assert_eq!(expr.kind, "_expression");
        assert!(expr.named);
        assert_eq!(expr.subtypes.len(), 2);

        // Check assignment
        let assign = result.iter().find(|n| n.kind == "assignment").unwrap();
        let left = &assign.fields["left"];
        assert!(left.cardinality.required);
        assert!(!left.cardinality.multiple);
        assert_eq!(left.types[0].kind, "_lhs");
        assert!(left.types[0].named);

        // Check binary.operator — "!=" and "+" should resolve to unnamed
        let binary = result.iter().find(|n| n.kind == "binary").unwrap();
        let left_types = &binary.fields["left"].types;
        assert_eq!(
            left_types
                .iter()
                .map(|t| t.kind.as_str())
                .collect::<Vec<_>>(),
            ["_expression", "_simple_numeric", "_expression"]
        );
        let op_types = &binary.fields["operator"].types;
        assert_eq!(op_types[0].kind, "!=");
        assert!(!op_types[0].named);
        assert_eq!(op_types[1].kind, "+");
        assert!(!op_types[1].named);

        // Check argument_list has children, not a field
        let arg_list = result.iter().find(|n| n.kind == "argument_list").unwrap();
        let children = arg_list.children.as_ref().unwrap();
        assert!(children.cardinality.multiple);
        assert!(!children.cardinality.required);

        // Check identifier is a leaf
        let ident = result.iter().find(|n| n.kind == "identifier").unwrap();
        assert!(ident.fields.is_empty());

        // Check unnamed tokens
        let end = result.iter().find(|n| n.kind == "end").unwrap();
        assert!(!end.named);
    }

    #[test]
    fn test_leaf_kinds_from_yaml() {
        let leaf_kinds = leaf_kinds_from_yaml(
            r"
named:
  identifier:
  empty_fields: {}
  call:
    callee: identifier
",
        )
        .unwrap();

        assert!(leaf_kinds.contains("identifier"));
        assert!(!leaf_kinds.contains("empty_fields"));
        assert!(!leaf_kinds.contains("call"));
    }

    #[test]
    fn test_explicit_unnamed_disambiguation() {
        let yaml = r"
named:
  foo:
    field: [{unnamed: bar}]

unnamed:
  - bar
";

        let result = node_types_from_yaml(yaml).unwrap();
        let foo = result.iter().find(|n| n.kind == "foo").unwrap();
        assert!(!foo.fields["field"].types[0].named);
    }

    #[test]
    fn test_field_suffixes() {
        let yaml = r"
named:
  test_node:
    required_single: foo
    optional_single?: foo
    required_multiple+: foo
    optional_multiple*: foo
";

        let result = node_types_from_yaml(yaml).unwrap();
        let node = result.iter().find(|n| n.kind == "test_node").unwrap();
        let fields = &node.fields;

        assert!(fields["required_single"].cardinality.required);
        assert!(!fields["required_single"].cardinality.multiple);

        assert!(!fields["optional_single"].cardinality.required);
        assert!(!fields["optional_single"].cardinality.multiple);

        assert!(fields["required_multiple"].cardinality.required);
        assert!(fields["required_multiple"].cardinality.multiple);

        assert!(!fields["optional_multiple"].cardinality.required);
        assert!(fields["optional_multiple"].cardinality.multiple);
    }

    #[test]
    fn test_supertype_fields() {
        let yaml = r"
supertypes:
  callable:
    subtypes:
      - function
      - closure
    fields:
      parameter*: parameter
      body?: block

named:
  function:
    parameter*: parameter
    $children*: block
    body?: block
  closure:
  parameter:
  block:
";

        let result = node_types_from_yaml(yaml).unwrap();
        let callable = result.iter().find(|n| n.kind == "callable").unwrap();
        assert_eq!(callable.subtypes.len(), 2);
        assert!(callable.fields["parameter"].cardinality.multiple);
        assert!(!callable.fields["parameter"].cardinality.required);
        assert!(!callable.fields["body"].cardinality.multiple);
        assert!(!callable.fields["body"].cardinality.required);

        let schema = schema_from_yaml(yaml).unwrap();
        let parameter = schema.field_id_for_name("parameter").unwrap();
        assert!(schema.field_types("callable", parameter).is_some());
        assert_eq!(
            schema.field_cardinality("callable", parameter),
            Some(Cardinality::ZERO_OR_MORE)
        );
        let order = vec![parameter, schema.field_id_for_name("body").unwrap()];
        assert_eq!(schema.field_order("callable"), Some(&order));
        assert_eq!(schema.field_order("function"), Some(&order));
    }

    #[test]
    fn test_json_to_yaml() {
        let json = r#"[
            {"type": "_expression", "named": true, "subtypes": [
                {"type": "assignment", "named": true},
                {"type": "identifier", "named": true}
            ]},
            {"type": "assignment", "named": true, "fields": {
                "left": {"multiple": false, "required": true, "types": [
                    {"type": "_expression", "named": true}
                ]},
                "right": {"multiple": false, "required": false, "types": [
                    {"type": "_expression", "named": true}
                ]}
            }, "children": {
                "multiple": true, "required": false, "types": [
                    {"type": "identifier", "named": true}
                ]
            }},
            {"type": "identifier", "named": true, "fields": {}},
            {"type": "=", "named": false},
            {"type": "end", "named": false}
        ]"#;

        let yaml = convert_from_json(json).unwrap();

        // Verify key structures are present
        assert!(yaml.contains("supertypes:"));
        assert!(yaml.contains("_expression:"));
        assert!(yaml.contains("named:"));
        assert!(yaml.contains("assignment:"));
        assert!(yaml.contains("left:"));
        assert!(yaml.contains("right?:"));
        assert!(yaml.contains("$children*:"));
        assert!(yaml.contains("identifier:"));
        assert!(yaml.contains("unnamed:"));
        assert!(yaml.contains("\"=\""));
        assert!(yaml.contains("end"));
    }

    #[test]
    fn test_json_import_preserves_supertype_fields() {
        let yaml = convert_from_json(
            r#"[
            {"type": "callable", "named": true, "subtypes": [
                {"type": "function", "named": true}
            ], "fields": {
                "body": {"multiple": false, "required": false, "types": [
                    {"type": "block", "named": true}
                ]}
            }},
            {"type": "function", "named": true},
            {"type": "block", "named": true}
        ]"#,
        )
        .unwrap();
        let nodes = node_types_from_yaml(&yaml).unwrap();
        let callable = nodes.iter().find(|n| n.kind == "callable").unwrap();
        assert_eq!(callable.subtypes[0].kind, "function");
        assert_eq!(callable.fields["body"].types[0].kind, "block");
        assert!(!callable.fields["body"].cardinality.required);
    }
}
