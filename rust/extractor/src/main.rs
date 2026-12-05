use crate::diagnostics::{ExtractionStep, emit_extraction_diagnostics};
use crate::rust_analyzer::{RustAnalyzerNoSemantics, path_to_file_id};
use crate::toolchain::log_project_toolchain;
use crate::translate::SourceKind;
use crate::trap::TrapId;
use anyhow::Context;
use archive::Archiver;
use configuration::{DependencyFiles, dependency_files, manifest_parent};
use ra_ap_hir::Semantics;
use ra_ap_ide_db::RootDatabase;
use ra_ap_ide_db::line_index::{LineCol, LineIndex};
use ra_ap_load_cargo::LoadCargoConfig;
use ra_ap_paths::{AbsPathBuf, Utf8PathBuf};
use ra_ap_project_model::{CargoConfig, ProjectManifest};
use ra_ap_vfs::Vfs;
use rust_analyzer::{ParseResult, RustAnalyzer};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;
use std::{env, fs};
use tracing::{error, info, warn};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

mod archive;
mod config;
mod configuration;
mod crate_graph;
mod diagnostics;
pub mod generated;
mod provider;
mod qltest;
mod rust_analyzer;
mod toolchain;
mod translate;
pub mod trap;
mod util;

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

    pub fn load_manifest(
        &mut self,
        project: &ProjectManifest,
        config: &CargoConfig,
        load_config: &LoadCargoConfig,
    ) -> Option<(RootDatabase, Vfs)> {
        let before = Instant::now();
        let ret = RustAnalyzer::load_workspace(project, config, load_config);
        self.steps
            .push(ExtractionStep::load_manifest(before, project));
        ret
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

    /// Runs `work` on each item using up to `threads` workers, each with its own `Semantics` over
    /// a clone of `db` (sharing the underlying query storage, so e.g. def maps computed by one
    /// worker are reused by the others).
    fn run_parallel<T: Sync, R: Send>(
        &mut self,
        db: &RootDatabase,
        vfs: &Vfs,
        threads: usize,
        items: &[T],
        work: impl for<'s> Fn(&mut Extractor<'a>, &'s Semantics<'s, RootDatabase>, &'s Vfs, &T) -> R
        + Sync,
    ) -> Vec<R> {
        let next = AtomicUsize::new(0);
        let threads = threads.clamp(1, items.len().max(1));
        let (archiver, traps) = (self.archiver, self.traps);
        let (next, work) = (&next, &work);
        let outputs: Vec<_> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..threads)
                .map(|_| {
                    let db = db.clone();
                    scope.spawn(move || {
                        let semantics = Semantics::new(&db);
                        let mut extractor = Extractor::new(archiver, traps);
                        let mut results = Vec::new();
                        loop {
                            let i = next.fetch_add(1, AtomicOrdering::Relaxed);
                            let Some(item) = items.get(i) else { break };
                            results.push(work(&mut extractor, &semantics, vfs, item));
                        }
                        (extractor.steps, results)
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                .collect()
        });
        let mut ret = Vec::with_capacity(items.len());
        for (steps, results) in outputs {
            self.steps.extend(steps);
            ret.extend(results);
        }
        ret
    }

    pub fn find_manifests(&mut self, files: &[PathBuf]) -> anyhow::Result<Vec<ProjectManifest>> {
        let before = Instant::now();
        let ret = rust_analyzer::find_project_manifests(files);
        self.steps.push(ExtractionStep::find_manifests(before));
        ret
    }

    fn group_files<'b>(
        &mut self,
        manifests: &'b [ProjectManifest],
        files: &'b [PathBuf],
    ) -> BTreeMap<&'b Path, (&'b ProjectManifest, Vec<&'b Path>)> {
        let mut workspaces: BTreeMap<&Path, (&ProjectManifest, Vec<&Path>)> = manifests
            .iter()
            .map(|manifest| (manifest_parent(manifest), (manifest, Vec::new())))
            .collect();

        'outer: for file in files {
            for ancestor in file.as_path().ancestors() {
                if let Some((_, files)) = workspaces.get_mut(ancestor) {
                    files.push(file);
                    continue 'outer;
                }
            }
            self.extract_without_semantics(
                file,
                SourceKind::Source,
                RustAnalyzerNoSemantics::warning("no manifest found"),
            );
        }

        workspaces.retain(|_, (_, files)| !files.is_empty());
        workspaces
    }
}

/// Computes the def maps of all crates in dependency order, using `threads` workers.
///
/// Def maps are otherwise computed lazily by whichever extraction worker first needs one,
/// recursively including dependencies, which mostly serializes the workers on them.
fn prime_def_maps(db: &RootDatabase, threads: usize) {
    struct State {
        ready: Vec<usize>,
        missing_deps: Vec<usize>,
        running: usize,
    }
    if threads <= 1 {
        return;
    }
    let before = Instant::now();
    let crates = ra_ap_hir::Crate::all(db);
    let index: HashMap<_, _> = crates.iter().enumerate().map(|(i, c)| (*c, i)).collect();
    let mut missing_deps = vec![0usize; crates.len()];
    let mut rev_deps = vec![Vec::new(); crates.len()];
    for (i, krate) in crates.iter().enumerate() {
        for dep in krate.dependencies(db) {
            if let Some(&j) = index.get(&dep.krate) {
                missing_deps[i] += 1;
                rev_deps[j].push(i);
            }
        }
    }
    let ready = (0..crates.len())
        .filter(|&i| missing_deps[i] == 0)
        .collect();
    let state = Mutex::new(State {
        ready,
        missing_deps,
        running: 0,
    });
    let wakeup = Condvar::new();
    let dbs: Vec<RootDatabase> = (0..threads).map(|_| db.clone()).collect();
    std::thread::scope(|scope| {
        for db in dbs {
            let (crates, rev_deps, state, wakeup) = (&crates, &rev_deps, &state, &wakeup);
            scope.spawn(move || {
                loop {
                    let i = {
                        let mut st = state.lock().unwrap();
                        loop {
                            if let Some(i) = st.ready.pop() {
                                st.running += 1;
                                break i;
                            }
                            // nothing ready and nothing running: done (or a dependency cycle)
                            if st.running == 0 {
                                return;
                            }
                            st = wakeup.wait(st).unwrap();
                        }
                    };
                    // failures will resurface (and be handled) during extraction
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        crates[i].root_module(&db);
                    }));
                    let mut st = state.lock().unwrap();
                    st.running -= 1;
                    for &r in &rev_deps[i] {
                        st.missing_deps[r] -= 1;
                        if st.missing_deps[r] == 0 {
                            st.ready.push(r);
                        }
                    }
                    wakeup.notify_all();
                }
            });
        }
    });
    info!(
        "computed def maps of {} crates in {:?}",
        crates.len(),
        before.elapsed()
    );
}

type LoadResult = (Option<(RootDatabase, Vfs)>, ExtractionStep);

/// Loaded workspaces, shared by all manifests loading to the same workspace (for example
/// members of the same cargo workspace) and kept around (up to a bound) so that they need not
/// be reloaded when extracting dependencies.
struct LoadedWorkspaces<'m> {
    /// Most recently used last.
    workspaces: Vec<(u64, RootDatabase, Vfs)>,
    fingerprints: HashMap<&'m ProjectManifest, u64>,
    /// The next workspace to be used, loading in the background while the current one is processed.
    prefetched: Option<(&'m ProjectManifest, JoinHandle<LoadResult>)>,
    cargo_config: Arc<CargoConfig>,
    load_cargo_config: Arc<LoadCargoConfig>,
    threads: usize,
}

impl<'m> LoadedWorkspaces<'m> {
    const MAX_LOADED: usize = 2;

    fn new(cargo_config: CargoConfig, load_cargo_config: LoadCargoConfig, threads: usize) -> Self {
        Self {
            workspaces: Vec::new(),
            fingerprints: HashMap::new(),
            prefetched: None,
            cargo_config: Arc::new(cargo_config),
            load_cargo_config: Arc::new(load_cargo_config),
            threads,
        }
    }

    fn contains(&self, manifest: &ProjectManifest) -> bool {
        self.fingerprints
            .get(manifest)
            .is_some_and(|fp| self.workspaces.iter().any(|(f, ..)| f == fp))
    }

    fn load(
        &mut self,
        extractor: &mut Extractor,
        manifest: &ProjectManifest,
    ) -> Option<(RootDatabase, Vfs)> {
        if self
            .prefetched
            .as_ref()
            .is_some_and(|(m, _)| *m == manifest)
        {
            let (_, handle) = self.prefetched.take()?;
            let (ret, step) = handle
                .join()
                .unwrap_or_else(|e| std::panic::resume_unwind(e));
            extractor.steps.push(step);
            return ret;
        }
        extractor.load_manifest(manifest, &self.cargo_config, &self.load_cargo_config)
    }

    /// Starts loading `next` in the background, unless it is already available.
    fn prefetch(&mut self, next: Option<&'m ProjectManifest>) {
        let Some(next) = next else { return };
        if self.prefetched.is_some() || self.contains(next) {
            return;
        }
        let (manifest, config, load_config) = (
            next.clone(),
            Arc::clone(&self.cargo_config),
            Arc::clone(&self.load_cargo_config),
        );
        let handle = std::thread::spawn(move || {
            let before = Instant::now();
            let ret = RustAnalyzer::load_workspace(&manifest, &config, &load_config);
            (ret, ExtractionStep::load_manifest(before, &manifest))
        });
        self.prefetched = Some((next, handle));
    }

    /// Returns the workspace for `manifest`, loading it if needed, and whether it was already
    /// loaded. `next` is the manifest that is going to be requested next, if known.
    fn get(
        &mut self,
        extractor: &mut Extractor,
        manifest: &'m ProjectManifest,
        next: Option<&'m ProjectManifest>,
    ) -> Option<(&RootDatabase, &Vfs, bool)> {
        let known = self
            .fingerprints
            .get(manifest)
            .and_then(|fp| self.workspaces.iter().position(|(f, ..)| f == fp));
        let (index, reused) = if let Some(index) = known {
            self.prefetch(next);
            (index, true)
        } else {
            let loaded = self.load(extractor, manifest);
            self.prefetch(next);
            let (db, vfs) = loaded?;
            let fingerprint = configuration::workspace_fingerprint(&db, &vfs);
            self.fingerprints.insert(manifest, fingerprint);
            if let Some(index) = self.workspaces.iter().position(|(f, ..)| *f == fingerprint) {
                (index, true)
            } else {
                prime_def_maps(&db, self.threads);
                if self.workspaces.len() == Self::MAX_LOADED {
                    self.workspaces.remove(0);
                }
                self.workspaces.push((fingerprint, db, vfs));
                (self.workspaces.len() - 1, false)
            }
        };
        let entry = self.workspaces.remove(index);
        self.workspaces.push(entry);
        let (_, db, vfs) = self.workspaces.last()?;
        Some((db, vfs, reused))
    }
}

impl Drop for LoadedWorkspaces<'_> {
    fn drop(&mut self) {
        // do not leave cargo processes behind
        if let Some((_, handle)) = self.prefetched.take() {
            let _ = handle.join();
        }
    }
}

/// Number of extraction worker threads, following the CLI's `--threads` (`CODEQL_THREADS`):
/// `0` means one per available core, negative values leave that many cores free.
fn extraction_threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    match env::var("CODEQL_THREADS")
        .ok()
        .and_then(|t| t.trim().parse::<isize>().ok())
    {
        None => 1,
        Some(0) => cores,
        Some(n) if n < 0 => cores.saturating_sub(n.unsigned_abs()).max(1),
        Some(n) => n.unsigned_abs(),
    }
}

fn cwd() -> anyhow::Result<AbsPathBuf> {
    let path = std::env::current_dir().context("current directory")?;
    let utf8_path = Utf8PathBuf::from_path_buf(path)
        .map_err(|p| anyhow::anyhow!("{} is not a valid UTF-8 path", p.display()))?;
    let abs_path = AbsPathBuf::try_from(utf8_path)
        .map_err(|p| anyhow::anyhow!("{} is not absolute", p.as_str()))?;
    Ok(abs_path)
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
        .with(codeql_extractor::extractor::default_subscriber_with_level(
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
    let files = inputs
        .iter()
        .map(|file| {
            let file = std::path::absolute(file).unwrap_or_else(|_| file.clone());
            // On Windows, rust analyzer expects non-`//?/` prefixed paths (see [1]), which is what
            // `std::fs::canonicalize` returns. So we use `dunce::canonicalize` instead.
            // [1]: https://github.com/rust-lang/rust-analyzer/issues/18894#issuecomment-2580014730
            dunce::canonicalize(&file).unwrap_or(file)
        })
        .collect::<Vec<_>>();
    let manifests = extractor.find_manifests(&files)?;
    let workspaces = extractor.group_files(&manifests, &files);
    let cwd = cwd()?;
    log_project_toolchain();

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
    let threads = extraction_threads();
    info!("extraction threads: {threads}");
    // proc macro expansion requests from parallel workers are spread over a few server processes
    let (cargo_config, load_cargo_config) = config.to_cargo_config(&cwd, threads.clamp(1, 4));

    let mut dependencies = DependencyFiles::default();

    // When there more than one workspace, it's not a priori clear in which
    // workspace a dependency file should be extracted.
    let dependency_extraction_ambiguity = workspaces.len() == 1;
    let mut loaded = LoadedWorkspaces::new(cargo_config, load_cargo_config, threads);

    // without a Cargo workspace there is nothing to compile; loose files are extracted below
    let provider = provider::Provider::from_env().filter(|_| !workspaces.is_empty());
    let provided = provider.is_some_and(|provider| {
        let inputs = provider::Inputs {
            config: &config,
            workspaces: workspaces
                .values()
                .map(|(manifest, files)| (*manifest, files.as_slice()))
                .collect(),
            source_files: &source_files,
            source_mode,
            library_mode,
            threads,
        };
        provider
            .run(&mut extractor, &inputs)
            .inspect_err(|e| warn!("rustc provider failed, using rust-analyzer instead: {e:#}"))
            .is_ok()
    });
    let mut workspaces = workspaces.values().filter(|_| !provided).peekable();
    while let Some((manifest, files)) = workspaces.next() {
        let next = workspaces.peek().map(|(m, _)| *m);
        if let Some((db, vfs, reused)) = loaded.get(&mut extractor, manifest, next) {
            // a reused workspace has the same crate graph, which was already extracted
            if !reused {
                let before_crate_graph = Instant::now();
                crate_graph::extract_crate_graph(extractor.traps, db, vfs);
                extractor
                    .steps
                    .push(ExtractionStep::crate_graph(before_crate_graph));
            }
            let mut items: Vec<(&Path, bool)> = files.iter().map(|f| (*f, true)).collect();
            // Fast path when there is no ambiguity in dependency extraction.
            if dependency_extraction_ambiguity {
                items.extend(dependency_files(db, vfs, &source_files).map(|(_, f)| (f, false)));
            }
            extractor.run_parallel(
                db,
                vfs,
                threads,
                &items,
                |ex, semantics, vfs, &(file, is_source)| {
                    if is_source {
                        match ex.load_source(file, semantics, vfs) {
                            Ok(()) => ex.extract_with_semantics(file, semantics, vfs, source_mode),
                            Err(e) => ex.extract_without_semantics(file, source_mode, e),
                        }
                    } else {
                        ex.extract_with_semantics(file, semantics, vfs, library_mode);
                    }
                },
            );
            if !dependency_extraction_ambiguity {
                let semantics = Semantics::new(db);
                dependencies.add_manifest(manifest, &semantics, vfs, &source_files);
            }
        } else {
            for file in files {
                extractor.extract_without_semantics(
                    file,
                    SourceKind::Source,
                    RustAnalyzerNoSemantics::warning("unable to load manifest"),
                );
            }
        }
    }

    // For each manifest, extract the dependency files for which it is
    // preferred. Note that when `dependency_extraction_ambiguity` is true then
    // `selected` below is empty.
    loop {
        let mut selected = dependencies.by_manifests().into_iter().collect::<Vec<_>>();
        if selected.is_empty() {
            break;
        }
        // the order is irrelevant for the result, start with workspaces that are still loaded
        selected.sort_by_key(|(manifest, _)| !loaded.contains(manifest));
        let next_manifests: Vec<_> = selected.iter().skip(1).map(|(m, _)| *m).collect();
        for ((manifest, files), next) in selected.into_iter().zip(
            next_manifests
                .into_iter()
                .map(Some)
                .chain(std::iter::once(None)),
        ) {
            if let Some((db, vfs, _)) = loaded.get(&mut extractor, manifest, next) {
                let items: Vec<(PathBuf, bool)> = files
                    .into_iter()
                    .map(|file| {
                        let has_alternative = dependencies.has_alternative(&file);
                        (file, has_alternative)
                    })
                    .collect();
                let extracted = extractor.run_parallel(
                    db,
                    vfs,
                    threads,
                    &items,
                    |ex, semantics, vfs, (file, has_alternative)| {
                        // A richer configuration can disable a file when using cfg
                        // options like `#[cfg(not(feature = "foo"))]`. When this is
                        // the case `file_to_module_def` will return `None` for the
                        // file. When this is the case and there are alternatives we
                        // do not extract the file yet. Instead the file will be
                        // considered again in the next iteration of the loop.
                        (!has_alternative
                            || path_to_file_id(file, vfs)
                                .and_then(|id| semantics.file_to_module_def(id))
                                .is_some())
                        .then(|| {
                            ex.extract_with_semantics(file, semantics, vfs, library_mode);
                            file.clone()
                        })
                    },
                );
                for file in extracted.into_iter().flatten() {
                    dependencies.extracted(&file);
                }
            } else {
                for file in files {
                    extractor.extract_without_semantics(
                        &file,
                        library_mode,
                        RustAnalyzerNoSemantics::warning("unable to reload manifest"),
                    );
                    dependencies.extracted(&file);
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
