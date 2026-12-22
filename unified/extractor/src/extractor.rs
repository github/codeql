use crate::{generator, languages};
use clap::Args;
use extractor_common::extractor::{Emitter, LanguageExtractor, run_extractor};
use extractor_common::node_types::NodeTypeMap;
use extractor_common::{diagnostics, trap};
use std::path::{Path, PathBuf};
use std::{env, fs};

struct Swift {
    globs: [String; 2],
}

impl LanguageExtractor for Swift {
    fn file_globs(&self) -> &[String] {
        &self.globs
    }

    fn build_schema(&self) -> std::io::Result<NodeTypeMap> {
        generator::output_node_types()
    }

    fn extract_file(
        &self,
        schema: &NodeTypeMap,
        diagnostics_writer: &mut diagnostics::LogWriter,
        trap_writer: &mut trap::Writer,
        path: &Path,
        source: &[u8],
    ) -> Result<(), String> {
        let _span = tracing::trace_span!("extract", file = %path.display()).entered();
        let parsed = languages::parse_swift(source)?;
        let ast = languages::desugar(parsed.ast)?;
        let mut out = Emitter::new(
            "unified",
            diagnostics_writer,
            trap_writer,
            None,
            path,
            source,
        );
        ast.emit(schema, &mut out);
        for extra in parsed.extras {
            let id = out.fresh_id();
            let loc = out.location(extra.range);
            out.node(id, loc, None);
            let row = [
                trap::Arg::Label(id),
                trap::Arg::Int(extra.kind),
                trap::Arg::String(extra.text),
            ];
            out.trap_writer.add_tuple("unified_trivia_tokeninfo", row);
        }
        Ok(())
    }
}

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

    let scratch_dir = std::env::var("CODEQL_EXTRACTOR_UNIFIED_SCRATCH_DIR")
        .expect("failed to read CODEQL_EXTRACTOR_UNIFIED_SCRATCH_DIR environment variable");
    let builtins_path = env::var("CODEQL_EXTRACTOR_UNIFIED_ROOT")
        .map(|path| Path::new(&path).join("tools").join("builtins"))
        .expect("failed to read CODEQL_EXTRACTOR_UNIFIED_ROOT environment variable");
    let builtins_dir = fs::read_dir(builtins_path).expect("failed to read builtins directory");
    let mut builtins_list = PathBuf::new();
    builtins_list.push(scratch_dir);
    builtins_list.push("builtins");
    builtins_list.set_extension("list");

    let mut builtins_list_file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&builtins_list)
        .expect("failed to open file list");
    for entry in builtins_dir {
        let entry = entry.expect("failed to read builtins directory");
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "swift") {
            use std::io::Write;
            writeln!(builtins_list_file, "{}", path.display())
                .expect("failed to write to file list");
        }
    }
    drop(builtins_list_file);

    run_extractor(
        "unified",
        &[Swift {
            globs: ["*.swift".into(), "*.swiftinterface".into()],
        }],
        &options.output_dir,
        &options.source_archive_dir,
        &[options.file_list, builtins_list],
        trap::Compression::from_env(
            "CODEQL_EXTRACTOR_UNIFIED_OPTION_TRAP_COMPRESSION",
            trap::Compression::Zstd,
        ),
    )
}
