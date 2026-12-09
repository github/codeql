use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

use std::collections::BTreeSet as Set;
use std::fs;
use yeast::schema::Cardinality;

pub use yeast::ScalarType;

/// A lookup table from `TypeName` to `Entry`.
pub type NodeTypeMap = BTreeMap<TypeName, Entry>;

#[derive(Debug)]
pub struct Entry {
    pub dbscheme_name: String,
    pub ql_class_name: String,
    pub kind: EntryKind,
}

#[derive(Debug)]
pub enum EntryKind {
    Union {
        members: Set<TypeName>,
        fields: Vec<Field>,
    },
    Table {
        name: String,
        fields: Vec<Field>,
    },
    Token {
        kind_id: usize,
    },
}

#[derive(Clone, Debug, Ord, PartialOrd, Eq, PartialEq)]
pub struct TypeName {
    pub kind: String,
    pub named: bool,
}

#[derive(Debug)]
pub enum FieldTypeInfo {
    /// A scalar value stored directly.
    Scalar(ScalarType),

    /// The field has a single type.
    Single(TypeName),

    /// The field can take one of several types, so we also provide the name of
    /// the database union type that wraps them, and the corresponding QL class
    /// name.
    Multiple {
        types: Set<TypeName>,
        dbscheme_union: String,
        ql_class: String,
    },

    /// The field can be one of several tokens, so the db type will be an `int`
    /// with a `case @foo.kind` for each possibility.
    ReservedWordInt(BTreeMap<String, (usize, String)>),
}

impl FieldTypeInfo {
    pub fn db_type(&self) -> ScalarType {
        match self {
            Self::Scalar(scalar) => *scalar,
            // Non-scalar fields store node IDs, which are database integers.
            _ => ScalarType::Int,
        }
    }
}

#[derive(Debug)]
pub struct Field {
    pub parent: TypeName,
    pub type_info: FieldTypeInfo,
    /// The name of the field or None for the anonymous 'children'
    /// entry from `node_types.json`
    pub name: Option<String>,
    /// The name of the predicate to get this field.
    pub getter_name: String,
    /// For plural fields, the name of a convenience getter that returns
    /// any member (for example `getAnArgument` for `getArgument(i)`).
    pub any_getter_name: Option<String>,
    pub storage: Storage,
}

fn name_for_field_or_child(name: Option<&String>) -> String {
    match name {
        Some(name) => name.clone(),
        None => "child".to_owned(),
    }
}

#[derive(Debug)]
pub enum Storage {
    /// the field is stored as a column in the parent table
    Column { name: String },
    /// the field is stored in a link table
    Table {
        /// the name of the table
        name: String,
        /// the name of the column for the field in the dbscheme
        column_name: String,
        /// does it have an associated index column?
        has_index: bool,
    },
}

impl Storage {
    pub fn is_column(&self) -> bool {
        matches!(self, Storage::Column { .. })
    }
}
pub fn read_node_types(prefix: &str, node_types_path: &Path) -> std::io::Result<NodeTypeMap> {
    let file = fs::File::open(node_types_path)?;
    let node_types: Vec<NodeInfo> = serde_json::from_reader(file)?;
    convert_nodes(prefix, &node_types)
}

pub fn read_node_types_str(prefix: &str, node_types_json: &str) -> std::io::Result<NodeTypeMap> {
    let node_types: Vec<NodeInfo> = serde_json::from_str(node_types_json)?;
    convert_nodes(prefix, &node_types)
}

fn convert_type(node_type: &NodeType) -> TypeName {
    TypeName {
        kind: node_type.kind.clone(),
        named: node_type.named,
    }
}

fn convert_types(node_types: &[NodeType]) -> Set<TypeName> {
    node_types.iter().map(convert_type).collect()
}

#[allow(clippy::too_many_lines)]
pub fn convert_nodes(prefix: &str, nodes: &[NodeInfo]) -> std::io::Result<NodeTypeMap> {
    let mut entries = NodeTypeMap::new();
    let mut token_kinds = Set::new();

    // First, find all the token kinds
    for node in nodes {
        if node.subtypes.is_empty() && node.fields.is_empty() && node.children.is_none() {
            let type_name = TypeName {
                kind: node.kind.clone(),
                named: node.named,
            };
            token_kinds.insert(type_name);
        }
    }

    for node in nodes {
        let flattened_name = &node_type_name(&node.kind, node.named);
        let dbscheme_name = escape_name(flattened_name);
        let ql_class_name = dbscheme_name_to_class_name(&dbscheme_name);
        let dbscheme_name = format!("{prefix}_{dbscheme_name}");
        let subtypes = &node.subtypes;
        if !subtypes.is_empty() {
            // It's a tree-sitter supertype node, for which we create a union
            // type.
            let type_name = TypeName {
                kind: node.kind.clone(),
                named: node.named,
            };
            let mut fields = Vec::new();
            for (field_name, field_info) in &node.fields {
                add_field(
                    prefix,
                    &type_name,
                    Some(field_name.clone()),
                    field_info,
                    &mut fields,
                    &token_kinds,
                )?;
            }
            if let Some(children) = &node.children {
                add_field(
                    prefix,
                    &type_name,
                    None,
                    children,
                    &mut fields,
                    &token_kinds,
                )?;
            }
            entries.insert(
                type_name,
                Entry {
                    dbscheme_name,
                    ql_class_name,
                    kind: EntryKind::Union {
                        members: convert_types(subtypes),
                        fields,
                    },
                },
            );
        } else if node.fields.is_empty() && node.children.is_none() {
            // Token kind, handled above.
        } else {
            // It's a product type, defined by a table.
            let type_name = TypeName {
                kind: node.kind.clone(),
                named: node.named,
            };
            let table_name = escape_name(&(format!("{flattened_name}_def")));
            let table_name = format!("{prefix}_{table_name}");

            let mut fields = Vec::new();

            // If the type also has fields or children, then we create either
            // auxiliary tables or columns in the defining table for them.
            for (field_name, field_info) in &node.fields {
                add_field(
                    prefix,
                    &type_name,
                    Some(field_name.clone()),
                    field_info,
                    &mut fields,
                    &token_kinds,
                )?;
            }
            if let Some(children) = &node.children {
                // Treat children as if they were a field called 'child'.
                add_field(
                    prefix,
                    &type_name,
                    None,
                    children,
                    &mut fields,
                    &token_kinds,
                )?;
            }
            entries.insert(
                type_name,
                Entry {
                    dbscheme_name,
                    ql_class_name,
                    kind: EntryKind::Table {
                        name: table_name,
                        fields,
                    },
                },
            );
        }
    }
    let mut counter = 0;
    for type_name in token_kinds {
        let entry = if type_name.named {
            counter += 1;
            let unprefixed_name = node_type_name(&type_name.kind, true);
            Entry {
                dbscheme_name: escape_name(&format!("{prefix}_token_{unprefixed_name}")),
                ql_class_name: dbscheme_name_to_class_name(&escape_name(&unprefixed_name)),
                kind: EntryKind::Token { kind_id: counter },
            }
        } else {
            Entry {
                dbscheme_name: format!("{prefix}_reserved_word"),
                ql_class_name: "ReservedWord".to_owned(),
                kind: EntryKind::Token { kind_id: 0 },
            }
        };
        entries.insert(type_name, entry);
    }
    Ok(entries)
}

fn add_field(
    prefix: &str,
    parent_type_name: &TypeName,
    field_name: Option<String>,
    field_info: &FieldInfo,
    fields: &mut Vec<Field>,
    token_kinds: &Set<TypeName>,
) -> std::io::Result<()> {
    let parent_flattened_name = node_type_name(&parent_type_name.kind, parent_type_name.named);
    let column_name = escape_name(&name_for_field_or_child(field_name.as_ref()));
    let storage = if field_info.cardinality == Cardinality::SINGLE {
        // This field must appear exactly once, so we add it as
        // a column to the main table for the node type.
        Storage::Column { name: column_name }
    } else {
        // Put the field in an auxiliary table.
        let has_index = field_info.cardinality.multiple;
        let field_table_name = escape_name(&format!(
            "{}_{}_{}",
            prefix,
            parent_flattened_name,
            name_for_field_or_child(field_name.as_ref())
        ));
        Storage::Table {
            has_index,
            name: field_table_name,
            column_name,
        }
    };
    let converted_types = convert_types(&field_info.types);
    let scalar = field_info
        .types
        .iter()
        .filter(|t| t.scalar)
        .find_map(|t| ScalarType::from_name(&t.kind));
    let type_info = if let Some(scalar) = scalar {
        if converted_types.len() != 1 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "scalar field {}.{} must have exactly one type",
                    parent_type_name.kind,
                    name_for_field_or_child(field_name.as_ref())
                ),
            ));
        }
        FieldTypeInfo::Scalar(scalar)
    } else if storage.is_column()
        && field_info
            .types
            .iter()
            .all(|t| !t.named && token_kinds.contains(&convert_type(t)))
    {
        // All possible types for this field are reserved words. The db
        // representation will be an `int` with a `case @foo.field = ...` to
        // enumerate the possible values.
        let mut field_token_ints: BTreeMap<String, (usize, String)> = BTreeMap::new();
        for (counter, t) in converted_types.into_iter().enumerate() {
            let dbscheme_variant_name =
                escape_name(&format!("{}_{}_{}", prefix, parent_flattened_name, t.kind));
            field_token_ints.insert(t.kind, (counter, dbscheme_variant_name));
        }
        FieldTypeInfo::ReservedWordInt(field_token_ints)
    } else if field_info.types.len() == 1 {
        FieldTypeInfo::Single(converted_types.into_iter().next().unwrap())
    } else {
        // The dbscheme type for this field will be a union. In QL, it'll just be AstNode.
        FieldTypeInfo::Multiple {
            types: converted_types,
            dbscheme_union: format!(
                "{}_{}_{}_type",
                prefix,
                parent_flattened_name,
                name_for_field_or_child(field_name.as_ref())
            ),
            ql_class: "AstNode".to_owned(),
        }
    };
    let getter_name = format!(
        "get{}",
        dbscheme_name_to_class_name(&escape_name(&name_for_field_or_child(field_name.as_ref())))
    );
    let getter_suffix = getter_name.strip_prefix("get").unwrap_or(&getter_name);
    let article = match getter_suffix.chars().next().map(|c| c.to_ascii_lowercase()) {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "An",
        _ => "A",
    };
    let any_getter_name = field_info
        .cardinality
        .multiple
        .then(|| format!("get{article}{getter_suffix}"));
    fields.push(Field {
        parent: TypeName {
            kind: parent_type_name.kind.clone(),
            named: parent_type_name.named,
        },
        type_info,
        name: field_name,
        getter_name,
        any_getter_name,
        storage,
    });
    Ok(())
}
#[derive(Deserialize)]
pub struct NodeInfo {
    #[serde(rename = "type")]
    pub kind: String,
    pub named: bool,
    #[serde(skip_serializing_if = "BTreeMap::is_empty", default)]
    pub fields: BTreeMap<String, FieldInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<FieldInfo>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub subtypes: Vec<NodeType>,
}

#[derive(Deserialize)]
pub struct NodeType {
    #[serde(rename = "type")]
    pub kind: String,
    pub named: bool,
    /// Set only for scalar references generated from YEAST YAML.
    #[serde(default)]
    scalar: bool,
}

#[derive(Deserialize)]
pub struct FieldInfo {
    #[serde(flatten)]
    pub cardinality: Cardinality,
    pub types: Vec<NodeType>,
}

/// Given a tree-sitter node type's (kind, named) pair, returns a single string
/// representing the (unescaped) name we'll use to refer to corresponding QL
/// type.
fn node_type_name(kind: &str, named: bool) -> String {
    if named {
        kind.to_string()
    } else {
        format!("{kind}_unnamed")
    }
}

const RESERVED_KEYWORDS: [&str; 14] = [
    "boolean", "case", "date", "float", "int", "key", "of", "order", "ref", "string", "subtype",
    "type", "unique", "varchar",
];

/// Returns a string that's a copy of `name` but suitably escaped to be a valid
/// QL identifier.
fn escape_name(name: &str) -> String {
    let mut result = String::new();

    // If there's a leading underscore, replace it with 'underscore_'.
    if let Some(c) = name.chars().next()
        && c == '_'
    {
        result.push_str("underscore");
    }
    for c in name.chars() {
        match c {
            '{' => result.push_str("lbrace"),
            '}' => result.push_str("rbrace"),
            '<' => result.push_str("langle"),
            '>' => result.push_str("rangle"),
            '[' => result.push_str("lbracket"),
            ']' => result.push_str("rbracket"),
            '(' => result.push_str("lparen"),
            ')' => result.push_str("rparen"),
            '|' => result.push_str("pipe"),
            '=' => result.push_str("equal"),
            '~' => result.push_str("tilde"),
            '?' => result.push_str("question"),
            '`' => result.push_str("backtick"),
            '^' => result.push_str("caret"),
            '!' => result.push_str("bang"),
            '#' => result.push_str("hash"),
            '%' => result.push_str("percent"),
            '&' => result.push_str("ampersand"),
            '.' => result.push_str("dot"),
            ',' => result.push_str("comma"),
            '/' => result.push_str("slash"),
            ':' => result.push_str("colon"),
            ';' => result.push_str("semicolon"),
            '"' => result.push_str("dquote"),
            '\'' => result.push_str("squote"),
            '*' => result.push_str("star"),
            '+' => result.push_str("plus"),
            '-' => result.push_str("minus"),
            '@' => result.push_str("at"),
            _ if c.is_uppercase() => {
                result.push('_');
                result.push_str(&c.to_lowercase().to_string());
            }
            _ => result.push(c),
        }
    }

    for &keyword in &RESERVED_KEYWORDS {
        if result == keyword {
            result.push_str("__");
            break;
        }
    }

    result
}

pub fn to_snake_case(word: &str) -> String {
    let mut prev_upper = true;
    let mut result = String::new();
    for c in word.chars() {
        if c.is_uppercase() {
            if !prev_upper {
                result.push('_');
            }
            prev_upper = true;
            result.push(c.to_ascii_lowercase());
        } else {
            prev_upper = false;
            result.push(c);
        }
    }
    result
}
/// Given a valid dbscheme name (i.e. in `snake_case`), produces the equivalent QL
/// name (i.e. in `CamelCase`). For example, `foo_bar_baz` becomes `FooBarBaz`.
fn dbscheme_name_to_class_name(dbscheme_name: &str) -> String {
    fn to_title_case(word: &str) -> String {
        let mut first = true;
        let mut result = String::new();
        for c in word.chars() {
            if first {
                first = false;
                result.push(c.to_ascii_uppercase());
            } else {
                result.push(c);
            }
        }
        result
    }
    dbscheme_name
        .split('_')
        .map(to_title_case)
        .collect::<String>()
}

#[test]
fn raw_tree_sitter_kinds_are_not_scalars() {
    let json = r#"[
      {"type": "root", "named": true, "fields": {
        "value": {"required": true, "multiple": false, "types": [{"type": "String", "named": true}]}
      }},
      {"type": "String", "named": true}
    ]"#;
    let nodes = read_node_types_str("test", json).unwrap();
    let root = &nodes[&TypeName {
        kind: "root".to_owned(),
        named: true,
    }];
    let EntryKind::Table { fields, .. } = &root.kind else {
        panic!("root should be a table");
    };
    assert!(matches!(fields[0].type_info, FieldTypeInfo::Single(_)));
}

#[test]
fn scalar_fields_cannot_mix_types() {
    for types in ["[Int, String]", "[Int, identifier]"] {
        let json = yeast::node_types_yaml::convert(&format!(
            "named:\n  root:\n    value: {types}\n  identifier:\n"
        ))
        .unwrap();
        let error = read_node_types_str("test", &json).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("scalar field root.value"));
    }
}

#[test]
fn escape_name_quotes_test() {
    assert_eq!("dquote", escape_name("\""));
    assert_eq!("squote", escape_name("'"));
}

#[test]
fn to_snake_case_test() {
    assert_eq!("ruby", to_snake_case("Ruby"));
    assert_eq!("erb", to_snake_case("ERB"));
    assert_eq!("embedded_template", to_snake_case("EmbeddedTemplate"));
}

#[test]
fn supertype_fields_are_preserved() {
    let yaml = r"
supertypes:
  callable:
    subtypes: [function]
    fields:
      parameter*: parameter
      body?: block
named:
  function:
  parameter:
  block:
";
    let json = yeast::node_types_yaml::convert(yaml).unwrap();
    let nodes = read_node_types_str("test", &json).unwrap();
    let callable = nodes
        .get(&TypeName {
            kind: "callable".to_owned(),
            named: true,
        })
        .unwrap();
    let EntryKind::Union { fields, .. } = &callable.kind else {
        panic!("callable should be a union");
    };

    assert_eq!(fields.len(), 2);
    assert_eq!(fields[0].getter_name, "getBody");
    assert!(matches!(
        fields[0].storage,
        Storage::Table {
            has_index: false,
            ..
        }
    ));
    assert_eq!(fields[1].getter_name, "getParameter");
    assert_eq!(fields[1].any_getter_name.as_deref(), Some("getAParameter"));
    assert!(matches!(
        fields[1].storage,
        Storage::Table {
            has_index: true,
            ..
        }
    ));
}
