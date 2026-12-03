use clap::Parser;

mod autobuilder;
mod extractor;
mod generator;

#[cfg(not(windows))]
#[global_allocator]
static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

/// Routes tree-sitter's C allocations to the same (prefixed) jemalloc as Rust allocations.
#[cfg(not(windows))]
fn use_jemalloc_for_tree_sitter() {
    use std::ffi::c_void;
    unsafe extern "C" {
        fn _rjem_malloc(size: usize) -> *mut c_void;
        fn _rjem_calloc(count: usize, size: usize) -> *mut c_void;
        fn _rjem_realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
        fn _rjem_free(ptr: *mut c_void);
    }
    // SAFETY: called first thing in `main`, before tree-sitter allocates anything.
    unsafe {
        tree_sitter::set_allocator(
            Some(_rjem_malloc),
            Some(_rjem_calloc),
            Some(_rjem_realloc),
            Some(_rjem_free),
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
    #[cfg(not(windows))]
    use_jemalloc_for_tree_sitter();
    let cli = Cli::parse();

    match cli {
        Cli::Extract(options) => extractor::run(&options),
        Cli::Generate(options) => generator::run(options),
        Cli::Autobuild(options) => autobuilder::run(options),
    }
}
