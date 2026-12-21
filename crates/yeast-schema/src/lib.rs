//! The YAML schema used to generate YEAST ASTs and database tables.

use std::collections::{BTreeMap, BTreeSet};

pub use extractor_common::cardinality::Cardinality;
pub use extractor_common::node_types::ScalarType;
use extractor_common::node_types::{
    self, Definition, FieldDefinition, NodeTypeMap, TypeName, ValueType,
};
use indexmap::IndexMap;

mod yaml;

#[derive(Debug)]
pub struct Schema {
    pub nodes: BTreeMap<String, Node>,
    pub supertypes: BTreeMap<String, Supertype>,
}

#[derive(Debug)]
pub struct Node {
    pub doc: Option<String>,
    /// Fields in traversal order, as declared in the YAML.
    pub fields: IndexMap<String, Field>,
}

#[derive(Debug)]
pub struct Supertype {
    pub doc: Option<String>,
    pub subtypes: Vec<String>,
    pub fields: IndexMap<String, Field>,
}

#[derive(Debug)]
pub struct Field {
    pub doc: Option<String>,
    pub cardinality: Cardinality,
    pub ty: FieldType,
}

#[derive(Debug, PartialEq, Eq)]
pub enum FieldType {
    Scalar(ScalarType),
    Node(Vec<String>),
}

impl Schema {
    /// Check a field's value, expanding unions of supertypes transitively.
    pub fn accepts(&self, ty: &FieldType, kind: &str) -> bool {
        match ty {
            FieldType::Scalar(scalar) => scalar.name() == kind,
            FieldType::Node(types) => {
                let mut pending: Vec<_> = types.iter().collect();
                let mut seen = BTreeSet::new();
                while let Some(name) = pending.pop() {
                    if name == kind {
                        return true;
                    }
                    if let Some(supertype) = self.supertypes.get(name)
                        && seen.insert(name)
                    {
                        pending.extend(&supertype.subtypes);
                    }
                }
                false
            }
        }
    }

    /// Lower the schema for QL and TRAP generation. Database fields are sorted
    /// by name, independently of AST traversal order.
    pub fn lower(&self, prefix: &str) -> NodeTypeMap {
        let definitions = self
            .supertypes
            .iter()
            .map(|(name, ty)| definition(name, ty.doc.as_deref(), &ty.fields, &ty.subtypes))
            .chain(
                self.nodes
                    .iter()
                    .map(|(name, node)| definition(name, node.doc.as_deref(), &node.fields, &[])),
            )
            .collect();
        node_types::convert_nodes(prefix, definitions)
    }
}

fn definition(
    name: &str,
    doc: Option<&str>,
    fields: &IndexMap<String, Field>,
    subtypes: &[String],
) -> Definition {
    let node = |kind: &String| TypeName::new(kind, true);
    let mut fields: Vec<_> = fields
        .iter()
        .map(|(key, field)| FieldDefinition {
            name: Some(key.clone()),
            cardinality: field.cardinality,
            ty: match &field.ty {
                FieldType::Node(types) => ValueType::Nodes(types.iter().map(node).collect()),
                FieldType::Scalar(scalar) => ValueType::Scalar(*scalar),
            },
        })
        .collect();
    fields.sort_by(|a, b| a.name.cmp(&b.name));
    Definition {
        name: TypeName::new(name, true),
        doc: doc.map(str::to_owned),
        members: subtypes.iter().map(node).collect(),
        fields,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use node_types::{EntryKind, FieldTypeInfo};

    #[test]
    fn declaration_order_and_database_order_are_independent() {
        let schema = Schema::parse(
            r"
    supertypes:
      # An expression.
      expr: [identifier, callable]
      callable:
        subtypes: [call]
        fields:
          # A common field.
          receiver?: expr
          argument*: expr
    named:
      # A leaf.
      identifier:
      # A call.
      # Second line.
      call:
        # The receiver.
        receiver?: expr
        argument*: expr
        name: String
        values+: [identifier, call]
    ",
        )
        .unwrap();
        let fields = &schema.nodes["call"].fields;
        assert_eq!(
            schema.supertypes["callable"].fields["receiver"]
                .doc
                .as_deref(),
            Some("A common field.")
        );
        assert!(
            fields
                .keys()
                .map(String::as_str)
                .eq(["receiver", "argument", "name", "values"])
        );
        assert_eq!(fields["receiver"].doc.as_deref(), Some("The receiver."));
        assert_eq!(fields["receiver"].cardinality, Cardinality::OPTIONAL);
        assert_eq!(fields["argument"].cardinality, Cardinality::ZERO_OR_MORE);
        assert_eq!(fields["name"].cardinality, Cardinality::SINGLE);
        assert_eq!(fields["values"].cardinality, Cardinality::ONE_OR_MORE);
        assert_eq!(fields["name"].ty, FieldType::Scalar(ScalarType::String));
        assert!(schema.accepts(&fields["name"].ty, "String"));
        assert!(schema.accepts(&fields["argument"].ty, "call"));
        assert!(!schema.accepts(&fields["argument"].ty, "String"));
        let nodes = schema.lower("test");
        let node = |name: &str| &nodes[&TypeName::new(name, true)];
        assert_eq!(node("expr").doc.as_deref(), Some("An expression."));
        assert_eq!(node("identifier").doc.as_deref(), Some("A leaf."));
        assert_eq!(node("call").doc.as_deref(), Some("A call.\nSecond line."));
        let EntryKind::Union { members, fields } = &node("callable").kind else {
            panic!()
        };
        assert!(members.contains(&TypeName::new("call", true)));
        assert!(matches!(&fields[1].type_info, FieldTypeInfo::Single(t) if t.kind == "expr"));
        let EntryKind::Table { fields, .. } = &node("call").kind else {
            panic!()
        };
        assert_eq!(fields[0].name.as_deref(), Some("argument"));
        assert!(matches!(
            fields[1].type_info,
            FieldTypeInfo::Scalar(ScalarType::String)
        ));
    }

    #[test]
    fn scalar_names_are_reserved() {
        for yaml in ["named:\n  String:\n", "supertypes:\n  Int: [identifier]\n"] {
            let error = Schema::parse(yaml).unwrap_err();
            assert!(error.contains("reserved for scalar fields"), "{error}");
        }
        let error = Schema::parse("supertypes:\n  expr: [Boolean]\n").unwrap_err();
        assert!(error.contains("cannot be a subtype"), "{error}");
        for types in ["[Int, String]", "[expr, Float]"] {
            let error = Schema::parse(&format!("named:\n  root:\n    value: {types}")).unwrap_err();
            assert!(error.contains("scalar field root.value"), "{error}");
        }
    }

    #[test]
    fn cyclic_supertypes_terminate() {
        let schema = Schema::parse(
            "supertypes:\n  first: [second]\n  second: [first, leaf]\nnamed:\n  leaf:\n",
        )
        .unwrap();
        let ty = FieldType::Node(vec!["first".into()]);
        assert!(schema.accepts(&ty, "leaf"));
        assert!(!schema.accepts(&ty, "other"));
    }
}
