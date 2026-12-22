use crate::node_types::NodeTypeMap;

pub struct Language {
    pub name: String,
    pub node_types: NodeTypeMap,
    pub has_trivia_tokens: bool,
}
