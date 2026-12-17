use crate::node_types::{self, NodeInfo, NodeTypeMap};

pub struct Language {
    pub name: String,
    pub node_types: NodeTypeMap,
    pub has_trivia_tokens: bool,
}

impl Language {
    pub fn from_nodes(
        name: impl Into<String>,
        nodes: &[NodeInfo],
        has_trivia_tokens: bool,
    ) -> std::io::Result<Self> {
        let name = name.into();
        let prefix = node_types::to_snake_case(&name);
        Ok(Self {
            name,
            node_types: node_types::convert_nodes(&prefix, nodes)?,
            has_trivia_tokens,
        })
    }

    pub fn from_tree_sitter_json(
        name: impl Into<String>,
        node_types_json: &str,
        has_trivia_tokens: bool,
    ) -> std::io::Result<Self> {
        let nodes: Vec<NodeInfo> = serde_json::from_str(node_types_json)?;
        Self::from_nodes(name, &nodes, has_trivia_tokens)
    }
}
