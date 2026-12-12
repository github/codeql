use clap::Parser;

mod autobuilder;
mod extractor;
mod generator;
mod languages;

#[cfg(codeql_jemalloc)]
#[global_allocator]
static GLOBAL: codeql_jemalloc::Jemalloc = codeql_jemalloc::Jemalloc;

// With jemalloc's default per-thread arenas, peak RSS was ~60% above the system allocator here;
// a single arena brings it below that at no measured CPU cost.
#[cfg(codeql_jemalloc)]
#[unsafe(export_name = "_rjem_malloc_conf")]
static MALLOC_CONF: &[u8; 10] = b"narenas:1\0";

#[derive(Parser)]
#[command(author, version, about)]
enum Cli {
    Extract(extractor::Options),
    Generate(generator::Options),
    Autobuild(autobuilder::Options),
}

fn main() -> std::io::Result<()> {
    let cli = Cli::parse();

    match cli {
        Cli::Extract(options) => extractor::run(options),
        Cli::Generate(options) => generator::run(options),
        Cli::Autobuild(options) => autobuilder::run(options),
    }
}
