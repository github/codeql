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
    extractor_common::extractor::set_tracing_level("ruby");

    let languages = vec![
        Language::from_tree_sitter_json("Ruby", tree_sitter_ruby::NODE_TYPES, false)?,
        Language::from_tree_sitter_json("Erb", tree_sitter_embedded_template::NODE_TYPES, false)?,
    ];

    generate(
        languages,
        options.dbscheme,
        options.library,
        false, // do not use facade AST
        "run 'make dbscheme' in ql/ruby/",
    )
}
