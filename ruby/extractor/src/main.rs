use clap::Parser;

mod autobuilder;
mod extractor;
mod generator;

#[cfg(codeql_jemalloc)]
#[global_allocator]
static GLOBAL: codeql_jemalloc::Jemalloc = codeql_jemalloc::Jemalloc;

/// Routes tree-sitter's C allocations to the same (prefixed) jemalloc as Rust allocations.
#[cfg(codeql_jemalloc)]
fn use_jemalloc_for_tree_sitter() {
    // SAFETY: called first thing in `main`, before tree-sitter allocates anything.
    unsafe {
        tree_sitter::set_allocator(
            Some(codeql_jemalloc::malloc),
            Some(codeql_jemalloc::calloc),
            Some(codeql_jemalloc::realloc),
            Some(codeql_jemalloc::free),
        );
    }
}

#[derive(Parser)]
#[command(author, version, about)]
enum Cli {
    Extract(extractor::Options),
    Generate(generator::Options),
    Autobuild(autobuilder::Options),
}

fn main() -> std::io::Result<()> {
    #[cfg(codeql_jemalloc)]
    use_jemalloc_for_tree_sitter();
    let cli = Cli::parse();

    match cli {
        Cli::Extract(options) => extractor::run(&options),
        Cli::Generate(options) => generator::run(options),
        Cli::Autobuild(options) => autobuilder::run(options),
    }
}
