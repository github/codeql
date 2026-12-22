use clap::Args;
use std::path::PathBuf;

use extractor_common::generator::{generate, language::Language};

use extractor_common::node_types::NodeTypeMap;

pub fn output_node_types() -> std::io::Result<NodeTypeMap> {
    Ok(yeast::Schema::parse(include_str!("../ast_types.yml"))
        .map_err(std::io::Error::other)?
        .lower("unified"))
}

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
    let languages = vec![Language {
        name: "Unified".into(),
        node_types: output_node_types()?,
        has_trivia_tokens: true,
    }];

    generate(
        languages,
        &dbscheme,
        library,
        true, // use facade AST
        "run unified/scripts/create-extractor-pack.sh",
    )
}
