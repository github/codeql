use crate::cardinality::Cardinality;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
pub struct NodeInfo {
    #[serde(rename = "type")]
    pub kind: String,
    pub named: bool,
    #[serde(default)]
    pub doc: Option<String>,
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
    /// Marks a scalar reference rather than a node kind.
    #[serde(default)]
    pub scalar: bool,
}

#[derive(Deserialize)]
pub struct FieldInfo {
    #[serde(flatten)]
    pub cardinality: Cardinality,
    pub types: Vec<NodeType>,
}
