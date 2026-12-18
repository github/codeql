//! Extraction for languages that rewrite their syntax tree before extraction.
//!
//! Unlike [`crate::extractor::simple`] (direct tree-sitter extraction), a
//! desugaring language parses source into a [`ParsedTree`] — a `yeast::Ast`
//! plus side-channel `extra` tokens (comments and similar) — and rewrites the
//! AST through a [`yeast::Desugarer`] before emitting TRAP. The parser is a
//! closure, so both tree-sitter grammars (via
//! [`crate::extractor::tree_sitter_parser`]) and fully custom parsers plug in
//! the same way.

use extractor_common::trap;

use crate::diagnostics;
use crate::extractor::LanguageExtractor;
use crate::extractor::ParsedTree;
use crate::node_types::{self, NodeTypeMap};
use extractor_common::file_paths;

/// A parser turns source bytes into a [`ParsedTree`]. Tree-sitter grammars plug
/// in via [`crate::extractor::tree_sitter_parser`]; custom (non-tree-sitter)
/// parsers supply their own closure.
pub type Parser = Box<dyn Fn(&[u8]) -> Result<ParsedTree, String> + Send + Sync>;

pub struct LanguageSpec {
    pub prefix: &'static str,
    pub parser: Parser,
    pub desugarer: Box<dyn yeast::Desugarer>,
    pub file_globs: Vec<String>,
}

impl LanguageSpec {
    pub fn parse(&self, source: &[u8]) -> Result<ParsedTree, String> {
        (self.parser)(source)
    }

    pub fn desugar(&self, ast: yeast::Ast) -> Result<yeast::OutputAst, String> {
        self.desugarer.run_from_ast(ast)
    }
}

impl LanguageExtractor for LanguageSpec {
    fn file_globs(&self) -> &[String] {
        &self.file_globs
    }

    fn build_schema(&self) -> std::io::Result<NodeTypeMap> {
        let output_node_types_yaml = self.desugarer.output_node_types_yaml().ok_or_else(|| {
            std::io::Error::other("a desugaring language requires output_node_types_yaml to be set")
        })?;
        let effective_node_types = yeast::node_types_yaml::convert(output_node_types_yaml)
            .map_err(|e| {
                std::io::Error::other(format!(
                    "Failed to convert YAML node-types to JSON for {}: {e}",
                    self.prefix
                ))
            })?;
        node_types::read_node_types_str(self.prefix, &effective_node_types)
    }

    fn extract_file(
        &self,
        schema: &NodeTypeMap,
        diagnostics_writer: &mut diagnostics::LogWriter,
        trap_writer: &mut trap::Writer,
        path: &std::path::Path,
        source: &[u8],
    ) -> Result<(), String> {
        let path_str = file_paths::normalize_and_transform_path(path, None);
        let span = tracing::span!(tracing::Level::TRACE, "extract", file = %path_str);
        let _enter = span.enter();
        tracing::debug!("extracting: {}", path_str);

        let parsed = self
            .parse(source)
            .map_err(|error| format!("Parsing failed: {error}"))?;
        let ast = self
            .desugar(parsed.ast)
            .map_err(|error| format!("Desugaring failed: {error}"))?;
        crate::extractor::extract_output_ast(
            self.prefix,
            schema,
            diagnostics_writer,
            trap_writer,
            None,
            path,
            source,
            &ast,
            &parsed.extras,
        );
        Ok(())
    }
}
