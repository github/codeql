use clap::Args;
use std::path::PathBuf;

use codeql_extractor::generator::{generate, language::Language};

use crate::languages;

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
    extractor_common::extractor::set_tracing_level("unified");
    let Options { dbscheme, library } = options;

    // The QL-visible schema is the unified output AST, not the per-language
    // input grammars.
    let nodes = languages::output_node_types().map_err(std::io::Error::other)?;
    let languages = vec![Language::from_nodes("Unified", &nodes, true)?];

    generate(
        languages,
        &dbscheme,
        library,
        true, // use facade AST
        "run unified/scripts/create-extractor-pack.sh",
    )
}
