use clap::Args;
use std::path::PathBuf;

use codeql_extractor::generator::{generate, language::Language};

#[derive(Args)]
pub struct Options {
    /// Path of the generated dbscheme file
    #[arg(long)]
    dbscheme: PathBuf,

    /// Path of the generated QLL file
    #[arg(long)]
    library: PathBuf,
}

pub fn run(options: Options) -> std::io::Result<()> {
    extractor_common::extractor::set_tracing_level("ql");

    let languages = vec![
        Language::from_tree_sitter_json("QL", tree_sitter_ql::NODE_TYPES, false)?,
        Language::from_tree_sitter_json("Dbscheme", tree_sitter_ql_dbscheme::NODE_TYPES, false)?,
        Language::from_tree_sitter_json("Blame", tree_sitter_blame::NODE_TYPES, false)?,
        Language::from_tree_sitter_json("JSON", tree_sitter_json::NODE_TYPES, false)?,
    ];

    generate(
        languages,
        options.dbscheme,
        options.library,
        false, // do not use facade AST
        "run 'scripts/create-extractor-pack.sh' in ql/",
    )
}
