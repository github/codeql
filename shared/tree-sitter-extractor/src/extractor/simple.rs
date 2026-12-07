use extractor_common::trap;

use crate::diagnostics;
use crate::extractor::LanguageExtractor;
use crate::node_types::{self, NodeTypeMap};

/// A tree-sitter language extracted directly from its parse tree, with no
/// desugaring.
///
/// Comments and other `extra` nodes are emitted inline as tokens.
/// Languages that rewrite their syntax tree use
/// [`crate::extractor::desugaring`] instead.
pub struct LanguageSpec {
    pub prefix: &'static str,
    pub ts_language: tree_sitter::Language,
    pub node_types: &'static str,
    pub file_globs: Vec<String>,
}

impl LanguageExtractor for LanguageSpec {
    fn file_globs(&self) -> &[String] {
        &self.file_globs
    }

    fn build_schema(&self) -> std::io::Result<NodeTypeMap> {
        node_types::read_node_types_str(self.prefix, self.node_types)
    }

    fn extract_file(
        &self,
        schema: &NodeTypeMap,
        diagnostics_writer: &mut diagnostics::LogWriter,
        trap_writer: &mut trap::Writer,
        path: &std::path::Path,
        source: &[u8],
    ) -> Result<(), String> {
        crate::extractor::extract(
            &self.ts_language,
            self.prefix,
            schema,
            diagnostics_writer,
            trap_writer,
            None,
            path,
            source,
            &[],
        );
        Ok(())
    }
}
