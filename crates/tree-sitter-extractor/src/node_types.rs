//! Lower a grammar's node-types.json to the shared database representation.

use extractor_common::cardinality::Cardinality;
pub use extractor_common::node_types::*;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Node {
    #[serde(flatten)]
    name: Name,
    doc: Option<String>,
    #[serde(default)]
    fields: BTreeMap<String, FieldInfo>,
    children: Option<FieldInfo>,
    #[serde(default)]
    subtypes: Vec<Name>,
}

#[derive(Deserialize)]
struct Name {
    #[serde(rename = "type")]
    kind: String,
    named: bool,
}

impl From<Name> for TypeName {
    fn from(name: Name) -> Self {
        Self::new(name.kind, name.named)
    }
}

#[derive(Deserialize)]
struct FieldInfo {
    #[serde(flatten)]
    cardinality: Cardinality,
    types: Vec<Name>,
}

impl Node {
    fn lower(self) -> Definition {
        let fields = self
            .fields
            .into_iter()
            .map(|(key, value)| (Some(key), value))
            .chain(self.children.map(|v| (None, v)))
            .map(|(name, info)| FieldDefinition {
                name,
                cardinality: info.cardinality,
                ty: ValueType::Nodes(info.types.into_iter().map(TypeName::from).collect()),
            })
            .collect();
        Definition {
            name: self.name.into(),
            doc: self.doc,
            fields,
            members: self.subtypes.into_iter().map(TypeName::from).collect(),
        }
    }
}

pub fn read_node_types_str(prefix: &str, node_types_json: &str) -> std::io::Result<NodeTypeMap> {
    let nodes = serde_json::from_str::<Vec<Node>>(node_types_json)?;
    Ok(convert_nodes(
        prefix,
        nodes.into_iter().map(Node::lower).collect(),
    ))
}
#[test]
fn unmarked_kinds_are_not_scalars() {
    let json = r#"[
      {"type": "root", "named": true, "fields": {
        "value": {"required": true, "multiple": false, "types": [{"type": "String", "named": true}]}
      }},
      {"type": "String", "named": true}
    ]"#;
    let nodes = read_node_types_str("test", json).unwrap();
    let root = &nodes[&TypeName::new("root", true)];
    let EntryKind::Table { fields, .. } = &root.kind else {
        panic!("root should be a table");
    };
    assert!(matches!(fields[0].type_info, FieldTypeInfo::Single(_)));
}

#[test]
fn token_kind_ids_follow_sorted_named_kinds() {
    let nodes = read_node_types_str(
        "test",
        r#"[
            {"type": "z", "named": true},
            {"type": "a", "named": false},
            {"type": "a", "named": true}
        ]"#,
    )
    .unwrap();
    for (kind, named, expected_id) in [("a", false, 0), ("a", true, 1), ("z", true, 2)] {
        let entry = &nodes[&TypeName::new(kind, named)];
        assert!(matches!(entry.kind, EntryKind::Token { kind_id } if kind_id == expected_id));
    }
}

#[test]
fn node_docs_are_copied_to_entries() {
    let entries = read_node_types_str("test", r#"[
        {"type":"expr","named":true,"doc":"A union.","subtypes":[{"type":"identifier","named":true}]},
        {"type":"identifier","named":true,"doc":"A token."},
        {"type":"call","named":true,"doc":"A table.","fields":{
            "callee":{"required":true,"multiple":false,"types":[{"type":"identifier","named":true}]}
        }}
    ]"#,
    )
    .unwrap();
    for (kind, doc) in [
        ("expr", "A union."),
        ("identifier", "A token."),
        ("call", "A table."),
    ] {
        assert_eq!(
            entries[&TypeName::new(kind, true)].doc.as_deref(),
            Some(doc)
        );
    }
}
