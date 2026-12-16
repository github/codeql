use crate::languages;
use clap::Args;
use codeql_extractor::extractor::run_extractor;
use extractor_common::trap;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::path::PathBuf;
use std::{env, fs};
#[derive(Args)]
pub struct Options {
    /// Sets a custom source archive folder
    #[arg(long)]
    source_archive_dir: PathBuf,

    /// Sets a custom trap folder
    #[arg(long)]
    output_dir: PathBuf,

    /// A text file containing the paths of the files to extract
    #[arg(long)]
    file_list: PathBuf,
}

pub fn run(options: Options) -> std::io::Result<()> {
    extractor_common::extractor::set_tracing_level("unified");

    // The generated dbscheme/QL library uses the unified_* relation namespace.
    // Keep per-language specs for parser/rules/file globs, but normalize the
    // extraction table prefix so emitted TRAP relations match the dbscheme.
    let mut languages = languages::all_language_specs();
    for lang in &mut languages {
        lang.prefix = "unified";
    }

    let mut file_lists = vec![options.file_list];
    for line in BufReader::new(fs::File::open(&file_lists[0])?).lines() {
        let line = line?;
        if matches!(
            Path::new(&line).extension().and_then(|e| e.to_str()),
            Some("swift" | "swiftinterface")
        ) {
            file_lists.push(swift_builtins_list()?);
            break;
        }
    }

    run_extractor(
        "unified",
        &languages,
        &options.output_dir,
        &options.source_archive_dir,
        &file_lists,
        trap::Compression::from_env(
            "CODEQL_EXTRACTOR_UNIFIED_OPTION_TRAP_COMPRESSION",
            trap::Compression::Zstd,
        ),
    )
}

fn swift_builtins_list() -> std::io::Result<PathBuf> {
    let scratch_dir = env::var("CODEQL_EXTRACTOR_UNIFIED_SCRATCH_DIR")
        .expect("failed to read CODEQL_EXTRACTOR_UNIFIED_SCRATCH_DIR environment variable");
    let builtins_path = env::var("CODEQL_EXTRACTOR_UNIFIED_ROOT")
        .map(|path| Path::new(&path).join("tools").join("builtins"))
        .expect("failed to read CODEQL_EXTRACTOR_UNIFIED_ROOT environment variable");
    let builtins_dir = fs::read_dir(builtins_path)?;
    let builtins_list = Path::new(&scratch_dir).join("builtins.list");
    let mut builtins_list_file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&builtins_list)?;
    for entry in builtins_dir {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "swift") {
            writeln!(builtins_list_file, "{}", path.display())?;
        }
    }
    Ok(builtins_list)
}
