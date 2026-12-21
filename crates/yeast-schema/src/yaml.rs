use std::fmt;

use serde::de::{self, value};
use serde::{Deserialize, Deserializer};
use serde_saphyr::Commented;

use super::{
    BTreeMap, Cardinality, Field, FieldType, IndexMap, Node, ScalarType, Schema, Supertype,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Yaml {
    #[serde(default)]
    supertypes: BTreeMap<String, Commented<SupertypeDeclaration>>,
    #[serde(default)]
    named: BTreeMap<String, Commented<Option<Fields>>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Union {
    subtypes: Vec<String>,
    #[serde(default)]
    fields: Fields,
}

// An untagged enum would buffer the mapping and lose the comments on its fields.
impl<'de> Deserialize<'de> for SupertypeDeclaration {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> de::Visitor<'de> for Visitor {
            type Value = SupertypeDeclaration;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a list of subtypes or a mapping with subtypes and fields")
            }

            fn visit_seq<A: de::SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
                Ok(SupertypeDeclaration(Union {
                    subtypes: Vec::deserialize(value::SeqAccessDeserializer::new(seq))?,
                    fields: Fields::new(),
                }))
            }

            fn visit_map<A: de::MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                Union::deserialize(value::MapAccessDeserializer::new(map)).map(SupertypeDeclaration)
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

struct SupertypeDeclaration(Union);

type Fields = IndexMap<String, Commented<Types>>;

#[derive(Deserialize)]
#[serde(untagged)]
enum Types {
    Single(String),
    List(Vec<String>),
}

fn documentation(doc: String) -> Option<String> {
    (!doc.trim().is_empty()).then_some(doc)
}

impl Schema {
    /// Read a YEAST YAML schema. `named` maps concrete nodes to their fields;
    /// `supertypes` groups nodes and may also declare common fields.
    pub fn parse(input: &str) -> Result<Self, String> {
        let yaml: Yaml =
            serde_saphyr::from_str(input).map_err(|e| format!("Failed to parse YAML: {e}"))?;
        for name in yaml.named.keys().chain(yaml.supertypes.keys()) {
            if ScalarType::from_name(name).is_some() {
                return Err(format!("Node kind `{name}` is reserved for scalar fields"));
            }
        }
        let mut nodes = BTreeMap::new();
        for (name, Commented(fields, doc)) in yaml.named {
            let node = Node {
                fields: parse_fields(&name, fields.unwrap_or_default())?,
                doc: documentation(doc),
            };
            nodes.insert(name, node);
        }
        let mut supertypes = BTreeMap::new();
        for (name, Commented(SupertypeDeclaration(union), doc)) in yaml.supertypes {
            if nodes.contains_key(&name) {
                return Err(format!("`{name}` is both a node and a supertype"));
            }
            let Union { subtypes, fields } = union;
            if subtypes.is_empty() {
                return Err(format!("Supertype `{name}` has no subtypes"));
            }
            for subtype in &subtypes {
                if ScalarType::from_name(subtype).is_some() {
                    return Err(format!("Scalar type `{subtype}` cannot be a subtype"));
                }
            }
            let supertype = Supertype {
                subtypes,
                fields: parse_fields(&name, fields)?,
                doc: documentation(doc),
            };
            supertypes.insert(name, supertype);
        }
        Ok(Self { nodes, supertypes })
    }
}

fn parse_fields(parent: &str, fields: Fields) -> Result<IndexMap<String, Field>, String> {
    let mut result = IndexMap::new();
    for (raw, Commented(types, doc)) in fields {
        let cardinality =
            Cardinality::from_suffix(raw.chars().next_back()).unwrap_or(Cardinality::SINGLE);
        let name = raw.strip_suffix(cardinality.suffix()).unwrap();
        if name.is_empty() || name.contains(['?', '*', '+', '$']) || result.contains_key(name) {
            return Err(format!("Invalid or repeated field `{parent}.{raw}`"));
        }
        let types = match types {
            Types::Single(name) => vec![name],
            Types::List(types) => types,
        };
        let ty = if types.is_empty() {
            return Err(format!("Field `{parent}.{name}` has no types"));
        } else if let Some(scalar) = types.iter().find_map(|t| ScalarType::from_name(t)) {
            if types.len() != 1 {
                return Err(format!(
                    "scalar field {parent}.{name} must have exactly one type"
                ));
            }
            FieldType::Scalar(scalar)
        } else {
            FieldType::Node(types)
        };
        result.insert(
            name.to_owned(),
            Field {
                cardinality,
                ty,
                doc: documentation(doc),
            },
        );
    }
    Ok(result)
}
