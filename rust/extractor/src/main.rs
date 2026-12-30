use crate::diagnostics::{ExtractionStep, emit_extraction_diagnostics};
use crate::rust_analyzer::{RustAnalyzerNoSemantics, path_to_file_id};
use crate::toolchain::log_project_toolchain;
use crate::translate::SourceKind;
use crate::trap::TrapId;
use anyhow::Context;
use archive::Archiver;
use configuration::{DependencyFiles, dependency_files, manifest_parent};
use itertools::Itertools;
use ra_ap_hir::Semantics;
use ra_ap_ide_db::RootDatabase;
use ra_ap_ide_db::line_index::{LineCol, LineIndex};
use ra_ap_paths::{AbsPathBuf, Utf8PathBuf};
use ra_ap_project_model::ProjectManifest;
use ra_ap_vfs::Vfs;
use rust_analyzer::{ParseResult, RustAnalyzer};
use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::Instant;
use std::{env, fs};
use tracing::{error, info, warn};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use workspaces::LoadedWorkspaces;

mod archive;
mod config;
mod configuration;
mod crate_graph;
mod diagnostics;
pub mod generated;
mod parallel;
mod qltest;
mod rust_analyzer;
mod toolchain;
mod translate;
pub mod trap;
mod util;
mod workspaces;

struct Extractor<'a> {
    archiver: &'a Archiver,
    traps: &'a trap::TrapFileProvider,
    steps: Vec<ExtractionStep>,
}

impl<'a> Extractor<'a> {
    pub fn new(archiver: &'a Archiver, traps: &'a trap::TrapFileProvider) -> Self {
        Self {
            archiver,
            traps,
            steps: Vec::new(),
        }
    }

    fn extract(&mut self, rust_analyzer: &RustAnalyzer, file: &Path, source_kind: SourceKind) {
        self.archiver.archive(file);
        let before_parse = Instant::now();
        let ParseResult {
            ast,
            text,
            errors,
            semantics_info,
        } = rust_analyzer.parse(file);
        self.steps
            .push(ExtractionStep::parse(before_parse, source_kind, file));

        let before_extract = Instant::now();
        let line_index = LineIndex::new(text.as_ref());
        let mut trap = self.traps.create("source", file);
        let label = trap.emit_file(file);
        let mut translator = translate::Translator::new(
            trap,
            file,
            label,
            line_index,
            semantics_info.as_ref().ok(),
            source_kind,
        );

        for err in errors {
            translator.emit_parse_error(&ast, &err);
        }
        let no_location = (LineCol { line: 0, col: 0 }, LineCol { line: 0, col: 0 });
        if let Err(RustAnalyzerNoSemantics { severity, reason }) = semantics_info
            && !reason.is_empty()
        {
            let message = format!("semantic analyzer unavailable ({reason})");
            let full_message = format!("{message}: macro expansion will be skipped.");
            translator.emit_diagnostic(
                severity,
                "semantics".to_owned(),
                message,
                full_message,
                no_location,
            );
        }
        translator.emit_source_file(&ast);
        if let RustAnalyzer::WithSemantics { vfs, .. } = rust_analyzer {
            for &file_id in &translator.included_files {
                if let Some(file) = vfs.file_path(file_id).as_path() {
                    let file = file.as_ref();
                    self.archiver.archive(file);
                    translator.trap.emit_file(file);
                }
            }
        }
        translator.emit_truncated_diagnostics_message();
        translator.trap.commit().unwrap_or_else(|err| {
            error!(
                "Failed to write trap file for: {}: {}",
                file.display(),
                err.to_string()
            );
        });
        self.steps
            .push(ExtractionStep::extract(before_extract, source_kind, file));
    }

    pub fn extract_with_semantics<'db>(
        &mut self,
        file: &Path,
        semantics: &'db Semantics<'db, RootDatabase>,
        vfs: &'db Vfs,
        source_kind: SourceKind,
    ) {
        self.extract(&RustAnalyzer::new(vfs, semantics), file, source_kind);
    }

    pub fn extract_without_semantics(
        &mut self,
        file: &Path,
        source_kind: SourceKind,
        err: RustAnalyzerNoSemantics,
    ) {
        self.extract(&RustAnalyzer::from(err), file, source_kind);
    }

    pub fn load_source(
        &mut self,
        file: &Path,
        semantics: &Semantics<'_, RootDatabase>,
        vfs: &Vfs,
    ) -> Result<(), RustAnalyzerNoSemantics> {
        let before = Instant::now();
        let Some(id) = path_to_file_id(file, vfs) else {
            return Err(RustAnalyzerNoSemantics::warning(
                "not included in files loaded from manifest",
            ));
        };
        match semantics.file_to_module_def(id) {
            None => {
                return Err(RustAnalyzerNoSemantics::info("not included as a module"));
            }
            Some(module)
                if module
                    .as_source_file_id(semantics.db)
                    .is_none_or(|mod_file_id| mod_file_id.file_id(semantics.db) != id) =>
            {
                return Err(RustAnalyzerNoSemantics::info(
                    "not loaded as its own module, probably included by `!include`",
                ));
            }
            _ => {}
        }
        self.steps.push(ExtractionStep::load_source(before, file));
        Ok(())
    }

    pub fn emit_extraction_diagnostics(
        self,
        start: Instant,
        cfg: &config::Config,
    ) -> anyhow::Result<()> {
        emit_extraction_diagnostics(start, cfg, &self.steps)?;
        let mut trap = self.traps.create("diagnostics", "extraction");
        for step in self.steps {
            let file = step.file.as_ref().map(|f| trap.emit_file(f));
            let duration_ms = usize::try_from(step.ms).unwrap_or_else(|_e| {
                warn!("extraction step duration overflowed ({step:?})");
                i32::MAX as usize
            });
            trap.emit(generated::ExtractorStep {
                id: TrapId::Star,
                action: format!("{:?}", step.action),
                file,
                duration_ms,
            });
        }
        trap.commit()?;
        Ok(())
    }

    /// Runs `work` on `items` using up to `threads` workers, each with its own `Extractor` and
    /// `Semantics` over a clone of `db` (sharing its query storage). Returns results in item order.
    fn run_parallel<T: Sync, R: Send>(
        &mut self,
        db: &RootDatabase,
        vfs: &Vfs,
        threads: usize,
        items: &[T],
        work: impl for<'s> Fn(&mut Extractor<'a>, &'s Semantics<'s, RootDatabase>, &'s Vfs, &T) -> R
        + Sync,
    ) -> Vec<R> {
        let (archiver, traps) = (self.archiver, self.traps);
        let (steps, results) = parallel::parallel_map(
            threads,
            items,
            || db.clone(),
            |db, drive| {
                let semantics = Semantics::new(&db);
                let mut extractor = Extractor::new(archiver, traps);
                drive(&mut |item| work(&mut extractor, &semantics, vfs, item));
                extractor.steps
            },
        );
        self.steps.extend(steps.into_iter().flatten());
        results
    }

    /// Runs `extract_without_semantics` on `files` using up to `threads` workers.
    fn extract_without_semantics_parallel<P: AsRef<Path> + Sync>(
        &mut self,
        threads: usize,
        files: &[P],
        source_kind: SourceKind,
        err: &RustAnalyzerNoSemantics,
    ) {
        let (archiver, traps) = (self.archiver, self.traps);
        let (steps, _) = parallel::parallel_map(
            threads,
            files,
            || (),
            |(), drive| {
                let mut extractor = Extractor::new(archiver, traps);
                drive(&mut |file| {
                    extractor.extract_without_semantics(file.as_ref(), source_kind, err.clone());
                });
                extractor.steps
            },
        );
        self.steps.extend(steps.into_iter().flatten());
    }

    pub fn find_manifests(&mut self, files: &[PathBuf]) -> anyhow::Result<Vec<ProjectManifest>> {
        let before = Instant::now();
        let ret = rust_analyzer::find_project_manifests(files);
        self.steps.push(ExtractionStep::find_manifests(before));
        ret
    }

    /// Groups `files` by workspace, also returning the files that belong to none.
    #[allow(clippy::type_complexity)]
    fn group_files<'b>(
        manifests: &'b [ProjectManifest],
        files: &'b [PathBuf],
    ) -> (
        BTreeMap<&'b Path, (&'b ProjectManifest, Vec<&'b Path>)>,
        Vec<&'b Path>,
    ) {
        let mut workspaces: BTreeMap<&Path, (&ProjectManifest, Vec<&Path>)> = manifests
            .iter()
            .map(|manifest| (manifest_parent(manifest), (manifest, Vec::new())))
            .collect();
        let mut unmanaged = Vec::new();

        'outer: for file in files {
            for ancestor in file.as_path().ancestors() {
                if let Some((_, files)) = workspaces.get_mut(ancestor) {
                    files.push(file);
                    continue 'outer;
                }
            }
            unmanaged.push(file.as_path());
        }

        workspaces.retain(|_, (_, files)| !files.is_empty());
        (workspaces, unmanaged)
    }
}

/// Computes the def maps of the crates of `files` and their dependencies in dependency order on
/// `threads` threads.
///
/// Otherwise extraction workers compute them lazily, recursively including dependencies, which
/// mostly serializes the workers on them.
fn prime_def_maps<'a>(
    db: &RootDatabase,
    vfs: &Vfs,
    files: impl IntoIterator<Item = &'a Path>,
    threads: usize,
) {
    if threads <= 1 {
        return;
    }
    let before = Instant::now();
    let roots = files
        .into_iter()
        .filter_map(|file| path_to_file_id(file, vfs))
        .flat_map(|file_id| ra_ap_base_db::relevant_crates(db, file_id))
        .map(|&krate| ra_ap_hir::Crate::from(krate));
    let (crates, deps) = parallel::dependency_closure(roots, |krate| {
        krate.dependencies(db).into_iter().map(|dep| dep.krate)
    });
    parallel::for_each_in_dependency_order(
        threads,
        &deps,
        || db.clone(),
        |db, i| {
            // a failure resurfaces (and is handled) when extraction needs the same def map
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crates[i].root_module(db);
            }));
        },
    );
    info!(
        "considered {} crates for def-map priming in {:?}",
        crates.len(),
        before.elapsed()
    );
}

fn cwd() -> anyhow::Result<AbsPathBuf> {
    let path = std::env::current_dir().context("current directory")?;
    let utf8_path = Utf8PathBuf::from_path_buf(path)
        .map_err(|p| anyhow::anyhow!("{} is not a valid UTF-8 path", p.display()))?;
    let abs_path = AbsPathBuf::try_from(utf8_path)
        .map_err(|p| anyhow::anyhow!("{} is not absolute", p.as_str()))?;
    Ok(abs_path)
}

/// Canonicalizes `inputs`, dropping repeated files.
fn canonical_files(inputs: &[PathBuf]) -> Vec<PathBuf> {
    inputs
        .iter()
        .map(|file| {
            let file = std::path::absolute(file).unwrap_or_else(|_| file.clone());
            // On Windows, rust analyzer expects non-`//?/` prefixed paths (see [1]), which is what
            // `std::fs::canonicalize` returns. So we use `dunce::canonicalize` instead.
            // [1]: https://github.com/rust-lang/rust-analyzer/issues/18894#issuecomment-2580014730
            dunce::canonicalize(&file).unwrap_or(file)
        })
        // each file must be extracted at most once at a time, as trap and archive writes are not atomic
        .unique()
        .collect()
}

#[allow(clippy::too_many_lines)]
fn main() -> anyhow::Result<()> {
    let start = Instant::now();
    let config = config::Config::extract().context("failed to load configuration")?;
    let inputs = if config.qltest {
        qltest::prepare(&config)?
    } else if let Some(path) = &config.file_list {
        let file =
            File::open(path).with_context(|| format!("opening file list {}", path.display()))?;
        BufReader::new(file)
            .lines()
            .map(|line| line.map(PathBuf::from))
            .collect::<io::Result<Vec<_>>>()
            .with_context(|| format!("reading file list {}", path.display()))?
    } else {
        Vec::new()
    };
    let (flame_layer, _flush_guard) = if let Some(path) = &config.logging_flamegraph {
        tracing_flame::FlameLayer::with_file(path)
            .ok()
            .map_or((None, None), |(a, b)| (Some(a), Some(b)))
    } else {
        (None, None)
    };

    tracing_subscriber::registry()
        .with(extractor_common::extractor::default_subscriber_with_level(
            "single_arch",
            &config.logging_verbosity,
        ))
        .with(flame_layer)
        .init();
    info!("{config:#?}\n");
    info!("number of inputs: {}", inputs.len());

    let traps = trap::TrapFileProvider::new(&config).context("failed to set up trap files")?;
    let archiver = archive::Archiver {
        root: config.source_archive_dir.clone(),
    };
    let mut extractor = Extractor::new(&archiver, &traps);
    let files = canonical_files(&inputs);
    let manifests = extractor.find_manifests(&files)?;
    let (workspaces, unmanaged) = Extractor::group_files(&manifests, &files);
    let cwd = cwd()?;
    log_project_toolchain();
    let (cargo_config, load_cargo_config) = config.to_cargo_config(&cwd);
    let library_mode = if config.extract_dependencies_as_source {
        SourceKind::Source
    } else {
        SourceKind::Library
    };
    let source_mode = if config.force_library_mode {
        library_mode
    } else {
        SourceKind::Source
    };
    let source_files = HashSet::from_iter(files.iter().cloned());
    let threads = parallel::extraction_threads();
    info!("extraction threads: {threads}");
    extractor.extract_without_semantics_parallel(
        threads,
        &unmanaged,
        SourceKind::Source,
        &RustAnalyzerNoSemantics::warning("no manifest found"),
    );

    let mut dependencies = DependencyFiles::default();

    // When there more than one workspace, it's not a priori clear in which
    // workspace a dependency file should be extracted.
    let dependency_extraction_ambiguity = workspaces.len() == 1;

    // loading in the background needs a thread beyond the sequential extraction one
    let mut loaded = LoadedWorkspaces::new(threads > 1, move |manifest| {
        RustAnalyzer::load_workspace(manifest, &cargo_config, &load_cargo_config)
    });
    let mut workspaces = workspaces.values().peekable();
    while let Some((manifest, files)) = workspaces.next() {
        let next = workspaces.peek().map(|(next, _)| *next);
        if let Some((db, vfs)) = loaded.get(manifest, next, &mut extractor.steps) {
            let before_crate_graph = Instant::now();
            crate_graph::extract_crate_graph(extractor.traps, db, vfs);
            extractor
                .steps
                .push(ExtractionStep::crate_graph(before_crate_graph));
            let mut items: Vec<(&Path, bool)> = files.iter().map(|f| (*f, true)).collect();
            // Fast path when there is no ambiguity in dependency extraction.
            if dependency_extraction_ambiguity {
                items.extend(dependency_files(db, vfs, &source_files).map(|(_, f)| (f, false)));
            }
            prime_def_maps(db, vfs, items.iter().map(|(f, _)| *f), threads);
            debug_assert!(items.iter().map(|(f, _)| f).all_unique());
            extractor.run_parallel(
                db,
                vfs,
                threads,
                &items,
                |extractor, semantics, vfs, &(file, is_source)| {
                    if !is_source {
                        extractor.extract_with_semantics(file, semantics, vfs, library_mode);
                        return;
                    }
                    match extractor.load_source(file, semantics, vfs) {
                        Ok(()) => {
                            extractor.extract_with_semantics(file, semantics, vfs, source_mode);
                        }
                        Err(e) => extractor.extract_without_semantics(file, source_mode, e),
                    }
                },
            );
            if !dependency_extraction_ambiguity {
                let semantics = Semantics::new(db);
                dependencies.add_manifest(manifest, &semantics, vfs, &source_files);
            }
        } else {
            extractor.extract_without_semantics_parallel(
                threads,
                files,
                SourceKind::Source,
                &RustAnalyzerNoSemantics::warning("unable to load manifest"),
            );
        }
    }

    // For each manifest, extract the dependency files for which it is
    // preferred. Note that when `dependency_extraction_ambiguity` is true then
    // `selected` below is empty.
    loop {
        let mut selected = dependencies.by_manifests().into_iter().collect_vec();
        if selected.is_empty() {
            break;
        }
        // The order does not affect what is extracted: start with the workspaces still loaded.
        selected
            .sort_by_key(|&(manifest, _)| (!loaded.contains(manifest), manifest_parent(manifest)));
        let mut selected = selected.into_iter().peekable();
        while let Some((manifest, files)) = selected.next() {
            let next = selected.peek().map(|(next, _)| *next);
            if let Some((db, vfs)) = loaded.get(manifest, next, &mut extractor.steps) {
                // `has_alternative` is evaluated upfront, which is equivalent to evaluating it
                // just before each extraction as each file occurs at most once in `selected`.
                let items: Vec<_> = files
                    .into_iter()
                    .map(|file| {
                        let has_alternative = dependencies.has_alternative(&file);
                        (file, has_alternative)
                    })
                    .collect();
                debug_assert!(items.iter().map(|(f, _)| f).all_unique());
                let extracted = extractor.run_parallel(
                    db,
                    vfs,
                    threads,
                    &items,
                    |extractor, semantics, vfs, (file, has_alternative)| {
                        // A richer configuration can disable a file when using cfg
                        // options like `#[cfg(not(feature = "foo"))]`. When this is
                        // the case `file_to_module_def` will return `None` for the
                        // file. When this is the case and there are alternatives we
                        // do not extract the file yet. Instead the file will be
                        // considered again in the next iteration of the loop.
                        let extract = !has_alternative
                            || path_to_file_id(file, vfs)
                                .and_then(|id| semantics.file_to_module_def(id))
                                .is_some();
                        if extract {
                            extractor.extract_with_semantics(file, semantics, vfs, library_mode);
                        }
                        extract
                    },
                );
                for ((file, _), extracted) in items.iter().zip(extracted) {
                    if extracted {
                        dependencies.extracted(file);
                    }
                }
            } else {
                extractor.extract_without_semantics_parallel(
                    threads,
                    &files,
                    library_mode,
                    &RustAnalyzerNoSemantics::warning("unable to reload manifest"),
                );
                for file in &files {
                    dependencies.extracted(file);
                }
            }
        }
    }
    drop(loaded);

    let builtins_dir = env::var("CODEQL_EXTRACTOR_RUST_ROOT")
        .map(|path| Path::new(&path).join("tools").join("builtins"))?;
    let builtins = fs::read_dir(builtins_dir).context("failed to read builtins directory")?;
    for entry in builtins {
        let entry = entry.context("failed to read builtins directory")?;
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "rs") {
            extractor.extract_without_semantics(
                &path,
                SourceKind::Library,
                RustAnalyzerNoSemantics::default(),
            );
        }
    }

    extractor.emit_extraction_diagnostics(start, &config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_files_drops_repeated_and_aliased_inputs() {
        let dir = env::temp_dir().join(format!(
            "codeql-rust-canonical-files-{}",
            std::process::id()
        ));
        fs::create_dir_all(dir.join("sub")).unwrap();
        let file = dir.join("a.rs");
        fs::write(&file, "").unwrap();
        let missing = dir.join("missing.rs");
        let files = canonical_files(&[
            file.clone(),
            dir.join("sub").join("..").join("a.rs"),
            dir.join(".").join("a.rs"),
            file,
            missing.clone(),
            missing,
        ]);
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(files.len(), 2, "{files:?}");
        assert!(files[0].ends_with("a.rs") && files[1].ends_with("missing.rs"));
    }
}
