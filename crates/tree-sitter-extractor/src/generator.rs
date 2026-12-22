pub use extractor_common::generator::generate;

pub mod language {
    use crate::node_types;
    use extractor_common::generator::language;

    /// Build a generator language from a grammar's `node-types.json`.
    pub struct Language;

    impl Language {
        pub fn from_tree_sitter_json(
            name: impl Into<String>,
            node_types_json: &str,
            has_trivia_tokens: bool,
        ) -> std::io::Result<language::Language> {
            let name = name.into();
            let prefix = node_types::to_snake_case(&name);
            Ok(language::Language {
                name,
                node_types: node_types::read_node_types_str(&prefix, node_types_json)?,
                has_trivia_tokens,
            })
        }
    }
}
