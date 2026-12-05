//! Experimental extraction fast path for the fixed stable toolchain: instead of loading the
//! workspace in rust-analyzer, `cargo check` is run with a rustc driver recording every macro
//! expansion (see `capture`), and each crate is then extracted against a small per-crate database
//! where macro calls are resolved from that capture (see `unit`).
//!
//! All output is staged, and discarded if the capture is incomplete, in which case the caller
//! falls back to the rust-analyzer path.
pub mod capture;
pub mod unit;

use crate::archive::Archiver;
use crate::config::Config;
use crate::diagnostics::ExtractionStep;
use crate::rust_analyzer::{RustAnalyzer, RustAnalyzerNoSemantics};
use crate::translate::SourceKind;
use crate::{Extractor, generated, trap};
use anyhow::{Context, bail};
use capture::Capture;
use itertools::Itertools;
use ra_ap_hir::Semantics;
use ra_ap_project_model::ProjectManifest;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tracing::{info, warn};
use unit::{SysMacros, TextCache, Unit};

const DRIVER_ENV: &str = "CODEQL_EXTRACTOR_RUST_RUSTC_PROVIDER";
const STD_ENV: &str = "CODEQL_EXTRACTOR_RUST_RUSTC_PROVIDER_STD";

pub struct Provider {
    driver: PathBuf,
    std_dir: PathBuf,
}

pub struct Inputs<'a> {
    pub config: &'a Config,
    pub workspaces: Vec<(&'a ProjectManifest, &'a [&'a Path])>,
    pub source_files: &'a HashSet<PathBuf>,
    pub source_mode: SourceKind,
    pub library_mode: SourceKind,
    pub threads: usize,
}

impl Provider {
    /// The provider is only used when explicitly configured, and only for the fixed toolchain
    /// the driver is built for.
    pub fn from_env() -> Option<Provider> {
        let driver = PathBuf::from(std::env::var_os(DRIVER_ENV)?);
        let std_dir = PathBuf::from(std::env::var_os(STD_ENV)?);
        let toolchain = crate::toolchain::select_toolchain();
        if toolchain != crate::toolchain::FIXED_RUST_TOOLCHAIN {
            info!("rustc provider disabled for toolchain {toolchain}");
            return None;
        }
        Some(Provider { driver, std_dir })
    }

    /// Extracts all `inputs`, or returns an error after discarding any partial output.
    pub fn run(&self, extractor: &mut Extractor, inputs: &Inputs) -> anyhow::Result<()> {
        let stage = inputs.config.scratch_dir.join("rustc-provider");
        let _ = std::fs::remove_dir_all(&stage);
        let result = (|| {
            let traps = extractor.traps.with_dir(stage.join("trap"))?;
            let archiver = Archiver {
                root: stage.join("src"),
            };
            let steps = Run {
                provider: self,
                inputs,
                traps: &traps,
                archiver: &archiver,
                stage: &stage,
                texts: TextCache::default(),
                claimed: Mutex::default(),
                deferred: Mutex::default(),
                superseded: Mutex::default(),
                deferred_crates: Mutex::default(),
                released: Mutex::default(),
                crates: Mutex::default(),
                queue: Mutex::default(),
                ready: Condvar::new(),
                cancelled: AtomicBool::new(false),
                stats: Mutex::default(),
                library: Default::default(),
                sys_macros: Default::default(),
            }
            .run()?;
            move_tree(&stage.join("trap"), &inputs.config.trap_dir)?;
            move_tree(&stage.join("src"), &extractor.archiver.root)?;
            anyhow::Ok(steps)
        })();
        let _ = std::fs::remove_dir_all(&stage);
        if let Err(e) = &result {
            mark(|| format!("failed: {e:#}"));
        }
        extractor.steps.extend(result?);
        Ok(())
    }
}

/// Moves all files under `from` to the same relative paths under `to`.
fn move_tree(from: &Path, to: &Path) -> anyhow::Result<()> {
    let Ok(entries) = std::fs::read_dir(from) else {
        return Ok(());
    };
    std::fs::create_dir_all(to)?;
    for entry in entries {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            move_tree(&entry.path(), &dest)?;
        } else {
            std::fs::rename(entry.path(), &dest)
                .with_context(|| format!("moving {}", entry.path().display()))?;
        }
    }
    Ok(())
}

type FileTask = (Arc<Unit>, PathBuf, SourceKind);

enum Task {
    Build(PathBuf, bool),
    File(FileTask),
}

#[derive(Default)]
struct Queue {
    builds: VecDeque<(PathBuf, bool)>,
    files: Vec<FileTask>,
    busy: usize,
    /// Build tasks in progress.
    building: usize,
    producing: bool,
}

/// Crate graph information of one compiled crate.
struct CrateInfo {
    name: String,
    version: Option<String>,
    root: PathBuf,
    cfg: Vec<String>,
    /// `--extern` dependencies, as name and output file stem.
    externs: Vec<(String, String)>,
    /// The output file stem other crates refer to this crate by.
    output: String,
    implicit: Vec<&'static str>,
    sysroot: bool,
    /// For lib/bin unit tests, the key of the lib/bin unit (see [`Run::deferred`]).
    unit_test: Option<(PathBuf, String, PathBuf)>,
}

#[derive(Default)]
struct RunStats {
    units: usize,
    matched: usize,
    matched_by_name: usize,
    synthesized: usize,
    borrowed: usize,
    unmatched_calls: usize,
    missing_defs: usize,
    unconsumed: usize,
}

struct Run<'a> {
    provider: &'a Provider,
    inputs: &'a Inputs<'a>,
    traps: &'a trap::TrapFileProvider,
    archiver: &'a Archiver,
    stage: &'a Path,
    texts: TextCache,
    /// Files claimed for extraction, and whether they were loaded as modules.
    claimed: Mutex<HashMap<PathBuf, bool>>,
    /// Captures of workspace lib/bin units, held back until cargo is done: their unit tests'
    /// captures (keyed by workspace, crate name and root), which see dev-dependencies, take precedence.
    deferred: Mutex<Vec<(PathBuf, (PathBuf, String, PathBuf))>>,
    superseded: Mutex<HashSet<(PathBuf, String, PathBuf)>>,
    /// Output stems and dependencies of the deferred lib/bin units, by key.
    deferred_crates: Mutex<HashMap<(PathBuf, String, PathBuf), Vec<(String, Vec<String>)>>>,
    released: Mutex<HashSet<PathBuf>>,
    crates: Mutex<Vec<CrateInfo>>,
    queue: Mutex<Queue>,
    ready: Condvar,
    cancelled: AtomicBool,
    stats: Mutex<RunStats>,
    /// The standard library source tree.
    library: std::sync::OnceLock<PathBuf>,
    sys_macros: std::sync::OnceLock<SysMacros>,
}

static TIMELINE: std::sync::OnceLock<Option<(Instant, Mutex<std::fs::File>)>> =
    std::sync::OnceLock::new();

/// Appends an event to the file named by `CODEQL_EXTRACTOR_RUST_RUSTC_PROVIDER_TIMELINE`, if set.
fn mark(event: impl FnOnce() -> String) {
    let timeline = TIMELINE.get_or_init(|| {
        let path = std::env::var_os("CODEQL_EXTRACTOR_RUST_RUSTC_PROVIDER_TIMELINE")?;
        let file = std::fs::File::create(path).ok()?;
        Some((Instant::now(), Mutex::new(file)))
    });
    if let Some((start, file)) = timeline {
        use std::io::Write;
        let _ = writeln!(
            file.lock().unwrap(),
            "{} {}",
            start.elapsed().as_millis(),
            event()
        );
    }
}

fn cargo_home() -> PathBuf {
    std::env::var_os("CARGO_HOME").map_or_else(
        || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cargo"),
        PathBuf::from,
    )
}

fn canonical(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

fn is_dependency(dir: &Path, home: &Path) -> bool {
    dir.starts_with(home.join("registry")) || dir.starts_with(home.join("git"))
}

impl Run<'_> {
    fn run(&self) -> anyhow::Result<Vec<ExtractionStep>> {
        mark(|| "start".into());
        for (manifest, _) in &self.inputs.workspaces {
            if !matches!(manifest, ProjectManifest::CargoToml(_)) {
                bail!("unsupported manifest {manifest}");
            }
        }
        let env = self.inputs.config.get_extra_env();
        let mut rustc = Command::new("rustc");
        set_env(&mut rustc, &env);
        let version = rustc.arg("--version").output()?;
        let version = String::from_utf8_lossy(&version.stdout);
        if !version.starts_with(&format!(
            "rustc {} ",
            crate::toolchain::FIXED_RUST_TOOLCHAIN
        )) {
            bail!("unsupported compiler {version}");
        }
        let mut rustc = Command::new("rustc");
        set_env(&mut rustc, &env);
        let sysroot = rustc.args(["--print", "sysroot"]).output()?;
        if !sysroot.status.success() {
            bail!("unable to determine the sysroot");
        }
        let sysroot = canonical(Path::new(String::from_utf8(sysroot.stdout)?.trim()));
        let library = sysroot.join("lib/rustlib/src/rust/library");
        let mut std_units = Vec::new();
        for entry in std::fs::read_dir(&self.provider.std_dir).context("reading std captures")? {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == "json") {
                std_units.push((path, true));
            }
        }
        if std_units.is_empty() || !library.is_dir() {
            bail!("no standard library captures or sources");
        }
        let _ = self.library.set(library.clone());
        let mut sys_macros = SysMacros::default();
        for (path, _) in &std_units {
            let file = std::fs::File::open(path)?;
            let capture: Capture = serde_json::from_reader(BufReader::new(file))
                .with_context(|| format!("reading {}", path.display()))?;
            sys_macros.add(&capture);
        }
        let _ = self.sys_macros.set(sys_macros);
        mark(|| "std macros loaded".into());
        {
            let mut queue = self.queue.lock().unwrap();
            queue.producing = true;
            queue.builds.extend(std_units);
        }
        let mut steps = Vec::new();
        let threads = self.inputs.threads.max(1);
        std::thread::scope(|scope| {
            let workers: Vec<_> = (0..threads)
                .map(|_| {
                    scope.spawn(|| {
                        let mut ex = Extractor::new(self.archiver, self.traps);
                        self.work(&mut ex);
                        ex.steps
                    })
                })
                .collect();
            let produced = self.produce(&env, &sysroot, &mut steps);
            mark(|| "cargo done".into());
            if produced.is_err() {
                self.cancelled.store(true, Ordering::Relaxed);
            } else {
                self.release_deferred();
                mark(|| "deferred released".into());
            }
            self.queue.lock().unwrap().producing = false;
            self.ready.notify_all();
            for w in workers {
                steps.extend(w.join().unwrap_or_else(|e| std::panic::resume_unwind(e)));
            }
            produced
        })?;
        if self.cancelled.load(Ordering::Relaxed) {
            bail!("extraction of captured crates failed");
        }
        mark(|| "workers done".into());
        self.finish(&library, &mut steps);
        mark(|| {
            // utime, stime, cutime, cstime in clock ticks
            let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
            let fields: Vec<&str> = stat
                .rsplit_once(')')
                .map_or(vec![], |(_, r)| r.split_whitespace().collect());
            format!(
                "finished cpu ticks self={:?} children={:?}",
                fields.get(11..13),
                fields.get(13..15)
            )
        });
        let stats = self.stats.lock().unwrap();
        info!(
            "rustc provider: {} units, {} calls matched by position, {} by name, {} synthesized, \
             {} with borrowed definitions, {} unmatched, \
             {} missing definitions, {} captured expansions unused",
            stats.units,
            stats.matched,
            stats.matched_by_name,
            stats.synthesized,
            stats.borrowed,
            stats.unmatched_calls,
            stats.missing_defs,
            stats.unconsumed
        );
        Ok(steps)
    }

    /// Runs `cargo check` with the capturing driver on each workspace, queueing captures as
    /// they appear.
    fn produce(
        &self,
        env: &ra_ap_ide_db::FxHashMap<String, Option<String>>,
        sysroot: &Path,
        steps: &mut Vec<ExtractionStep>,
    ) -> anyhow::Result<()> {
        let config = self.inputs.config;
        // Target directories used so far. Each is cleared on first use: a unit cargo considers
        // fresh is not recompiled, and hence not captured, unless an earlier workspace of this
        // run built (and captured) it.
        let mut targets = HashSet::new();
        for (i, (manifest, files)) in self.inputs.workspaces.iter().enumerate() {
            let before = Instant::now();
            let target = crate::configuration::manifest_parent(manifest)
                .join(config.cargo_target_dir())
                .join("rustc-provider");
            let shared = !targets.insert(target.clone());
            if !shared {
                match std::fs::remove_dir_all(&target) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        return Err(e).context("clearing the provider target directory");
                    }
                    _ => {}
                }
            }
            let dir = self.stage.join(format!("capture-{i}"));
            std::fs::create_dir_all(&dir)?;
            let mut cmd = Command::new("cargo");
            cmd.arg("check");
            match selected_packages(manifest, files, env)? {
                Some(packages) => cmd.args(packages.iter().flat_map(|p| ["-p", p])),
                None => cmd.arg("--workspace"),
            };
            cmd.args(["--all-targets", "--keep-going"])
                .args(["--message-format=json", "--manifest-path"])
                .arg(manifest.manifest_path().as_str())
                .arg("--ignore-rust-version");
            if config.cargo_features.is_empty() || config.cargo_features.iter().any(|f| f == "*") {
                cmd.arg("--all-features");
            } else {
                let features = config
                    .cargo_features
                    .iter()
                    .filter(|f| *f != "default")
                    .join(",");
                if !features.is_empty() {
                    cmd.args(["--features", &features]);
                }
                if !config.cargo_features.iter().any(|f| f == "default") {
                    cmd.arg("--no-default-features");
                }
            }
            if let Some(target) = &config.cargo_target {
                cmd.args(["--target", target]);
            }
            cmd.args(
                config
                    .cargo_extra_args
                    .iter()
                    .filter(|a| *a != "--ignore-rust-version"),
            );
            set_env(&mut cmd, env);
            cmd.env("CARGO_TARGET_DIR", &target)
                .env("RUSTC_WRAPPER", &self.provider.driver)
                .env("LD_LIBRARY_PATH", sysroot.join("lib"))
                .env("EXPN_CAPTURE", &dir)
                .current_dir(crate::configuration::manifest_parent(manifest))
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            let mut child = cmd.spawn().context("running cargo")?;
            let stdout = child.stdout.take().unwrap();
            let messages = std::thread::spawn(move || failing_units(stdout));
            let stderr = child.stderr.take().unwrap();
            let errors = std::thread::spawn(move || non_rustc_errors(stderr));
            let mut seen = HashSet::new();
            let status = loop {
                let exited = child.try_wait()?;
                if let Err(e) = self.scan(&dir, &mut seen) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(e);
                }
                if let Some(status) = exited {
                    break status;
                }
                if self.cancelled.load(Ordering::Relaxed) {
                    let _ = child.kill();
                    let _ = child.wait();
                    bail!("extraction of captured crates failed");
                }
                std::thread::sleep(Duration::from_millis(50));
            };
            let (failing, fresh) = messages.join().unwrap_or_default();
            let errors = errors.join().unwrap_or_default();
            steps.push(ExtractionStep::load_manifest(before, manifest));
            if fresh && !shared {
                bail!("cargo did not rebuild (and hence capture) all units of {manifest}");
            }
            if !status.success() {
                // failures outside rustc (e.g. build scripts) silently skip their dependents with
                // `--keep-going`, so the capture would be incomplete
                if !errors.is_empty() {
                    bail!("cargo check failed for {manifest}: {}", errors.join("; "));
                }
                // only leaf units (tests, binaries, ...) failing after their capture are tolerated,
                // as nothing else depends on them
                let captured: HashSet<&str> = seen
                    .iter()
                    .filter_map(|p| p.file_stem()?.to_str()?.rsplit_once('-'))
                    .map(|(name, _)| name)
                    .collect();
                if failing.is_empty()
                    || failing
                        .iter()
                        .any(|(name, leaf)| !leaf || !captured.contains(name.as_str()))
                {
                    bail!("cargo check failed for {manifest}: {failing:?}");
                }
                warn!("cargo check failed for leaf units of {manifest}: {failing:?}");
            }
        }
        Ok(())
    }

    fn scan(&self, dir: &Path, seen: &mut HashSet<PathBuf>) -> anyhow::Result<()> {
        let mut new = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.ends_with(".fail") {
                bail!("expansion capture failed: {name}");
            }
            if name.ends_with(".json") && !name.starts_with('.') && seen.insert(path.clone()) {
                mark(|| format!("captured {name}"));
                new.push((path, false));
            }
        }
        if !new.is_empty() {
            self.queue.lock().unwrap().builds.extend(new);
            self.ready.notify_all();
        }
        Ok(())
    }

    fn next(&self) -> Option<Task> {
        let mut queue = self.queue.lock().unwrap();
        loop {
            if self.cancelled.load(Ordering::Relaxed) {
                return None;
            }
            if let Some(file) = queue.files.pop() {
                queue.busy += 1;
                return Some(Task::File(file));
            }
            if let Some((path, sysroot)) = queue.builds.pop_front() {
                queue.busy += 1;
                queue.building += 1;
                return Some(Task::Build(path, sysroot));
            }
            if !queue.producing && queue.busy == 0 {
                return None;
            }
            queue = self.ready.wait(queue).unwrap();
        }
    }

    fn done(&self, files: Vec<FileTask>, build: bool) {
        let mut queue = self.queue.lock().unwrap();
        queue.busy -= 1;
        queue.building -= build as usize;
        queue.files.extend(files);
        self.ready.notify_all();
    }

    fn work(&self, ex: &mut Extractor) {
        while let Some(task) = self.next() {
            let mut files = Vec::new();
            let build = matches!(task, Task::Build(..));
            match task {
                Task::Build(path, sysroot) => match self.build(&path, sysroot) {
                    Ok(f) => {
                        mark(|| format!("built {} {} files", path.display(), f.len()));
                        files = f
                    }
                    Err(e) => {
                        warn!("rustc provider: {}: {e:#}", path.display());
                        self.cancelled.store(true, Ordering::Relaxed);
                    }
                },
                Task::File((unit, path, kind)) => {
                    let before = Instant::now();
                    let module = self.claimed.lock().unwrap().get(&path).copied();
                    if module == Some(true) {
                        let db = unit.db();
                        let semantics = Semantics::new(&db);
                        ex.extract(
                            &RustAnalyzer::Provider {
                                semantics: &semantics,
                                unit: &unit,
                            },
                            &path,
                            kind,
                        );
                    } else if self.inputs.source_files.contains(&path) {
                        // rustc also loads out-of-line modules disabled by an inner `#![cfg]`
                        let reason = if declared_as_module(&path) {
                            "not included as a module"
                        } else {
                            "not loaded as its own module, probably included by `!include`"
                        };
                        ex.extract_without_semantics(
                            &path,
                            kind,
                            RustAnalyzerNoSemantics::info(reason),
                        );
                    } else {
                        ex.extract_without_semantics(
                            &path,
                            kind,
                            RustAnalyzerNoSemantics::default(),
                        );
                    }
                    let elapsed = before.elapsed().as_millis();
                    if elapsed >= 100 {
                        mark(|| format!("file {elapsed}ms {}", path.display()));
                    }
                    if Arc::strong_count(&unit) == 1 {
                        mark(|| format!("retired {}", unit.capture.krate));
                        self.retire(&unit);
                    }
                }
            }
            self.done(files, build);
        }
    }

    /// Queues the deferred captures not superseded by a unit test's, once all captures are loaded.
    fn release_deferred(&self) {
        let mut queue = self.queue.lock().unwrap();
        while (!queue.builds.is_empty() || queue.building > 0)
            && !self.cancelled.load(Ordering::Relaxed)
        {
            queue = self.ready.wait(queue).unwrap();
        }
        let superseded = self.superseded.lock().unwrap();
        let mut released = self.released.lock().unwrap();
        for (path, key) in self.deferred.lock().unwrap().drain(..) {
            if !superseded.contains(&key) {
                released.insert(path.clone());
                queue.builds.push_back((path, false));
            }
        }
        self.ready.notify_all();
    }

    fn retire(&self, unit: &Unit) {
        if std::env::var_os("CODEQL_EXTRACTOR_RUST_RUSTC_PROVIDER_DEBUG").is_some() {
            warn!(
                "retired unit {} {:?}",
                unit.capture.krate,
                unit.capture.root_file()
            );
        }
        let mut stats = self.stats.lock().unwrap();
        stats.units += 1;
        let s = &unit.stats;
        stats.matched += s.matched.load(Ordering::Relaxed);
        stats.matched_by_name += s.matched_by_name.load(Ordering::Relaxed);
        stats.synthesized += s.synthesized.load(Ordering::Relaxed);
        stats.borrowed += s.borrowed.load(Ordering::Relaxed);
        stats.unmatched_calls += s.unmatched_calls.load(Ordering::Relaxed);
        stats.missing_defs += s.missing_defs.load(Ordering::Relaxed);
        stats.unconsumed += unit.unconsumed();
    }

    /// Loads a capture and claims the files it should be used to extract.
    fn build(&self, path: &Path, sysroot: bool) -> anyhow::Result<Vec<FileTask>> {
        let file = std::fs::File::open(path)?;
        let capture: Capture = serde_json::from_reader(BufReader::new(file))?;
        let manifest_dir = capture
            .env
            .get("CARGO_MANIFEST_DIR")
            .map(|d| canonical(Path::new(d)));
        let home = cargo_home();
        let library = sysroot
            || manifest_dir
                .as_ref()
                .is_some_and(|d| is_dependency(d, &home));
        // files generated by a dependency's build script are part of that library
        let out_dir = capture
            .env
            .get("OUT_DIR")
            .filter(|_| library)
            .map(|d| canonical(Path::new(d)));
        if !library && let Some(name) = capture.arg_after("--crate-name").next() {
            // lib/bin units are superseded by their unit test in the same workspace only
            let dir = path.parent().unwrap_or(path).to_owned();
            let key = (
                dir,
                name.to_owned(),
                capture.root_file().unwrap_or_default(),
            );
            if capture.arg_after("--crate-type").next().is_none() {
                // a lib/bin unit test (or an integration test, which supersedes nothing)
                self.superseded.lock().unwrap().insert(key);
            } else if !self.released.lock().unwrap().contains(path) {
                let info = self.crate_info(&capture, path, false);
                if let Some(info) = info {
                    let externs = info.externs.into_iter().map(|(n, _)| n).collect();
                    self.deferred_crates
                        .lock()
                        .unwrap()
                        .entry(key.clone())
                        .or_default()
                        .push((info.output, externs));
                }
                self.deferred.lock().unwrap().push((path.to_owned(), key));
                return Ok(vec![]);
            }
        }
        let mods: HashSet<usize> = capture.mods.iter().copied().collect();
        let mut wanted = Vec::new();
        for &i in &capture.local {
            // `include_str!` and the like also record non-Rust files
            let Some(file) = capture
                .files
                .get(i)
                .filter(|f| f.starts_with('/') && f.ends_with(".rs"))
            else {
                continue;
            };
            let file = canonical(Path::new(file));
            let kind = if self.inputs.source_files.contains(&file) {
                self.inputs.source_mode
            } else if library
                && (is_dependency(&file, &home)
                    || self.library.get().is_some_and(|l| file.starts_with(l))
                    || out_dir.as_ref().is_some_and(|d| file.starts_with(d)))
            {
                self.inputs.library_mode
            } else {
                continue;
            };
            wanted.push((file, kind, mods.contains(&i)));
        }
        self.record_crate(&capture, path, sysroot);
        let mut files = Vec::new();
        {
            let mut claimed = self.claimed.lock().unwrap();
            for (file, kind, module) in wanted {
                if let std::collections::hash_map::Entry::Vacant(e) = claimed.entry(file) {
                    files.push((e.key().clone(), kind));
                    e.insert(module);
                }
            }
        }
        if files.is_empty() {
            return Ok(vec![]);
        }
        let unit = Arc::new(Unit::new(
            capture,
            &self.texts,
            self.sys_macros.get().unwrap(),
        )?);
        Ok(files
            .into_iter()
            .map(|(file, kind)| (unit.clone(), file, kind))
            .collect())
    }

    fn record_crate(&self, capture: &Capture, path: &Path, sysroot: bool) {
        if let Some(info) = self.crate_info(capture, path, sysroot) {
            self.crates.lock().unwrap().push(info);
        }
    }

    fn crate_info(&self, capture: &Capture, path: &Path, sysroot: bool) -> Option<CrateInfo> {
        let root = capture.root_file()?;
        // `true` is always enabled (and listed by rust-analyzer)
        let cfg = capture
            .cfg
            .iter()
            .map(|(k, v)| match v {
                None => k.clone(),
                Some(v) => format!("{k} = {v:?}"),
            })
            .chain(["true".to_owned()])
            .sorted()
            .dedup()
            .collect();
        let stem = |p: &str| {
            Path::new(p)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
        };
        let externs = capture
            .arg_after("--extern")
            .filter_map(|e| {
                let (name, path) = e.split_once('=')?;
                // strip options such as `priv:` or `noprelude:`
                let name = name.rsplit_once(':').map_or(name, |(_, n)| n);
                Some((name.to_owned(), stem(path)?))
            })
            .collect();
        let extra = capture
            .arg_after("-C")
            .find_map(|a| a.strip_prefix("extra-filename="))
            .unwrap_or("");
        // rust-analyzer gives every non-sysroot crate these sysroot dependencies
        let implicit = if sysroot {
            vec![]
        } else {
            vec!["proc_macro", "alloc", "core", "std", "test"]
        };
        let name = match capture.krate.as_str() {
            "build_script_build" => "build-script-build".to_owned(),
            name => target_name(capture, &root).unwrap_or_else(|| name.to_owned()),
        };
        let unit_test =
            (!sysroot && capture.arg_after("--crate-type").next().is_none()).then(|| {
                let dir = path.parent().unwrap_or(path).to_owned();
                (dir, capture.krate.clone(), root.clone())
            });
        Some(CrateInfo {
            name,
            version: capture.env.get("CARGO_PKG_VERSION").cloned(),
            root: canonical(&root),
            cfg,
            externs,
            output: format!("lib{}{extra}", capture.krate),
            implicit,
            sysroot,
            unit_test,
        })
    }

    /// Extracts input files no crate loaded, unused files of dependencies (mirroring
    /// rust-analyzer, which extracts every file under a library root) and the crate graph.
    fn finish(&self, library: &Path, steps: &mut Vec<ExtractionStep>) {
        let claimed = self.claimed.lock().unwrap();
        let mut rest: Vec<(PathBuf, SourceKind, RustAnalyzerNoSemantics)> = Vec::new();
        for (_, files) in &self.inputs.workspaces {
            for file in *files {
                if !claimed.contains_key(*file) {
                    rest.push((
                        file.to_path_buf(),
                        self.inputs.source_mode,
                        RustAnalyzerNoSemantics::info("not included as a module"),
                    ));
                }
            }
        }
        let home = cargo_home();
        // like rust-analyzer, treat the whole standard library source tree as a library root
        let roots: HashSet<PathBuf> = self
            .crates
            .lock()
            .unwrap()
            .iter()
            .filter_map(|c| package_root(&c.root))
            .filter(|r| is_dependency(r, &home))
            .chain([library.to_owned()])
            .collect();
        let mut seen = HashSet::new();
        for root in roots {
            // like rust-analyzer, only library targets of dependencies are loaded
            let skip: Vec<PathBuf> = if root == library {
                vec![]
            } else {
                ["tests", "examples", "benches", "target"]
                    .iter()
                    .map(|d| root.join(d))
                    .collect()
            };
            for file in rust_files(&root) {
                if skip.iter().any(|d| file.starts_with(d)) {
                    continue;
                }
                if !claimed.contains_key(&file)
                    && !self.inputs.source_files.contains(&file)
                    && seen.insert(file.clone())
                {
                    rest.push((
                        file,
                        self.inputs.library_mode,
                        RustAnalyzerNoSemantics::default(),
                    ));
                }
            }
        }
        drop(claimed);
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            let workers: Vec<_> = (0..self.inputs.threads.max(1))
                .map(|_| {
                    scope.spawn(|| {
                        let mut ex = Extractor::new(self.archiver, self.traps);
                        while let Some((file, kind, reason)) =
                            rest.get(next.fetch_add(1, Ordering::Relaxed))
                        {
                            ex.extract_without_semantics(file, *kind, reason.clone());
                        }
                        ex.steps
                    })
                })
                .collect();
            for w in workers {
                steps.extend(w.join().unwrap_or_else(|e| std::panic::resume_unwind(e)));
            }
        });
        let before = Instant::now();
        self.emit_crates();
        steps.push(ExtractionStep::crate_graph(before));
    }

    fn emit_crates(&self) {
        let crates = self.crates.lock().unwrap();
        // unit tests standing in for their lib/bin unit take its identity; dev-dependencies
        // depending on that lib are dropped, as rust-analyzer does to keep the graph acyclic
        let deferred = self.deferred_crates.lock().unwrap();
        let mut lib_externs: HashMap<usize, HashSet<&str>> = HashMap::new();
        let mut aliases: Vec<(&str, usize)> = vec![];
        for (i, c) in crates.iter().enumerate() {
            for (output, externs) in c
                .unit_test
                .as_ref()
                .and_then(|k| deferred.get(k))
                .into_iter()
                .flatten()
            {
                aliases.push((output, i));
                lib_externs
                    .entry(i)
                    .or_default()
                    .extend(externs.iter().map(String::as_str));
            }
        }
        let by_output: HashMap<&str, usize> = crates
            .iter()
            .enumerate()
            .map(|(i, c)| (c.output.as_str(), i))
            .chain(aliases)
            .collect();
        let by_name: HashMap<&str, usize> = crates
            .iter()
            .enumerate()
            .filter(|(_, c)| c.sysroot)
            .map(|(i, c)| (c.name.as_str(), i))
            .collect();
        // rust-analyzer replaces the `rustc-std-workspace-*` shims with the crates they re-export
        let shim = |i: usize| {
            crates[i]
                .name
                .strip_prefix("rustc_std_workspace_")
                .and_then(|n| by_name.get(n).copied())
        };
        let resolve = |i: usize| shim(i).unwrap_or(i);
        // like rust-analyzer, implicit sysroot dependencies come before `--extern` ones
        let deps: Vec<Vec<(String, usize)>> = crates
            .iter()
            .map(|c| {
                let implicit = c
                    .implicit
                    .iter()
                    .filter_map(|name| Some((name.to_string(), *by_name.get(*name)?)));
                implicit
                    .chain(c.externs.iter().filter_map(|(name, stem)| {
                        let Some(d) = by_output.get(stem.as_str()) else {
                            if std::env::var_os("CODEQL_EXTRACTOR_RUST_RUSTC_PROVIDER_DEBUG")
                                .is_some()
                            {
                                tracing::info!("unresolved extern {} {name}={stem}", c.name);
                            }
                            return None;
                        };
                        Some((name.clone(), resolve(*d)))
                    }))
                    .collect()
            })
            .collect();
        let reaches = |from: usize, to: usize| {
            let mut seen = HashSet::new();
            let mut stack = vec![from];
            while let Some(i) = stack.pop() {
                if i == to {
                    return true;
                }
                if seen.insert(i) {
                    stack.extend(deps[i].iter().map(|(_, d)| *d));
                }
            }
            false
        };
        let deps: Vec<Vec<(String, usize)>> = deps
            .iter()
            .enumerate()
            .map(|(i, ds)| match lib_externs.get(&i) {
                Some(lib) => ds
                    .iter()
                    .filter(|(name, d)| lib.contains(name.as_str()) || !reaches(*d, i))
                    .cloned()
                    .collect(),
                None => ds.clone(),
            })
            .collect();
        let mut hashes: Vec<Option<u64>> = vec![None; crates.len()];
        fn hash_of(
            i: usize,
            crates: &[CrateInfo],
            deps: &[Vec<(String, usize)>],
            hashes: &mut [Option<u64>],
            depth: usize,
        ) -> u64 {
            if let Some(h) = hashes[i] {
                return h;
            }
            let mut hasher = std::hash::DefaultHasher::new();
            crates[i].cfg.hash(&mut hasher);
            if depth < 64 {
                deps[i]
                    .iter()
                    .map(|(_, d)| {
                        (
                            crates[*d].root.clone(),
                            hash_of(*d, crates, deps, hashes, depth + 1),
                        )
                    })
                    .sorted()
                    .for_each(|x| x.hash(&mut hasher));
            }
            let h = hasher.finish();
            hashes[i] = Some(h);
            h
        }
        for i in 0..crates.len() {
            hash_of(i, &crates, &deps, &mut hashes, 0);
        }
        for (i, krate) in crates.iter().enumerate() {
            if shim(i).is_some() {
                continue;
            }
            let hash = hashes[i].unwrap_or_default();
            let path = krate.root.join(format!("{hash:0>16x}"));
            let mut trap = self.traps.create("crates", path.as_path());
            if trap.path.exists() {
                continue;
            }
            let named_dependencies = deps[i]
                .iter()
                .map(|(name, d)| {
                    let label = trap.label(
                        format!(
                            "{}:{}",
                            crates[*d].root.display(),
                            hashes[*d].unwrap_or_default()
                        )
                        .into(),
                    );
                    trap.emit(generated::NamedCrate {
                        id: trap::TrapId::Star,
                        name: name.clone(),
                        crate_: label,
                    })
                })
                .collect();
            let label = trap.emit(generated::Crate {
                id: trap::TrapId::Key(format!("{}:{hash}", krate.root.display())),
                name: Some(krate.name.clone()),
                version: krate.version.clone(),
                cfg_options: krate.cfg.clone(),
                named_dependencies,
            });
            let file_label = trap.emit_file(&krate.root);
            trap.emit_file_only_location(file_label, label);
            if let Err(e) = trap.commit() {
                warn!("failed to write crate trap file: {e}");
            }
        }
    }
}

/// The workspace members owning `files`, or `None` if that is all of them (or none, when
/// `--workspace` is the conservative choice). Unlike rust-analyzer, which only builds what is
/// needed for expansion, `cargo check --workspace` checks every member, which in large
/// workspaces is both slower and more likely to hit unrelated build failures.
fn selected_packages(
    manifest: &ProjectManifest,
    files: &[&Path],
    env: &ra_ap_ide_db::FxHashMap<String, Option<String>>,
) -> anyhow::Result<Option<Vec<String>>> {
    let mut cmd = Command::new("cargo");
    cmd.args([
        "metadata",
        "--no-deps",
        "--format-version=1",
        "--manifest-path",
    ])
    .arg(manifest.manifest_path().as_str())
    .stdin(Stdio::null())
    .stderr(Stdio::null());
    set_env(&mut cmd, env);
    let output = cmd.output().context("running cargo metadata")?;
    if !output.status.success() {
        bail!("cargo metadata failed for {manifest}");
    }
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let members: HashSet<&str> = metadata["workspace_members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m.as_str())
        .collect();
    let packages: Vec<(&str, &Path)> = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some((
                p["id"].as_str()?,
                Path::new(p["manifest_path"].as_str()?).parent()?,
            ))
        })
        .filter(|(id, _)| members.contains(id))
        .collect();
    let selected: HashSet<&str> = files
        .iter()
        .filter_map(|file| {
            packages
                .iter()
                .filter(|(_, dir)| file.starts_with(dir))
                .max_by_key(|(_, dir)| dir.as_os_str().len())
                .map(|(id, _)| *id)
        })
        .collect();
    if selected.is_empty() || selected.len() == members.len() {
        return Ok(None);
    }
    Ok(Some(
        selected.into_iter().sorted().map(String::from).collect(),
    ))
}

fn set_env(cmd: &mut Command, env: &ra_ap_ide_db::FxHashMap<String, Option<String>>) {
    for (k, v) in env {
        match v {
            Some(v) => cmd.env(k, v),
            None => cmd.env_remove(k),
        };
    }
}

/// The package directory (containing `Cargo.toml`) of a crate root file.
fn package_root(root: &Path) -> Option<PathBuf> {
    root.ancestors()
        .skip(1)
        .find(|d| d.join("Cargo.toml").is_file())
        .map(Path::to_owned)
}

fn rust_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_owned()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let Ok(ty) = entry.file_type() else { continue };
            if ty.is_dir() {
                if !name.to_string_lossy().starts_with('.') {
                    stack.push(path);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(canonical(&path));
            }
        }
    }
    out
}

/// `error:` lines of cargo's stderr not due to rustc diagnostics (which are handled via
/// `failing_units`)
fn non_rustc_errors(stderr: impl std::io::Read) -> Vec<String> {
    std::io::BufReader::new(stderr)
        .lines()
        .map_while(Result::ok)
        .filter(|l| l.starts_with("error") && !l.starts_with("error: could not compile `"))
        .collect()
}

/// Reads cargo's JSON messages, returning the failing units (by crate name, and whether they are
/// leaves) and whether any unit was fresh.
fn failing_units(stdout: impl std::io::Read) -> (Vec<(String, bool)>, bool) {
    let mut out = Vec::new();
    let mut fresh = false;
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        let Ok(msg) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        fresh |= msg["reason"] == "compiler-artifact" && msg["fresh"] == true;
        if msg["reason"] != "compiler-message" || msg["message"]["level"] != "error" {
            continue;
        }
        let target = &msg["target"];
        let name = target["name"]
            .as_str()
            .unwrap_or_default()
            .replace('-', "_");
        let leaf = target["kind"].as_array().is_some_and(|kinds| {
            kinds
                .iter()
                .all(|k| matches!(k.as_str(), Some("bin" | "test" | "bench" | "example")))
        });
        if !out.contains(&(name.clone(), leaf)) {
            out.push((name, leaf));
        }
    }
    (out, fresh)
}

/// The Cargo target name of a non-library crate (e.g. `my-bin`), which rust-analyzer uses as
/// display name where rustc has the normalized crate name (`my_bin`).
fn target_name(capture: &Capture, root: &Path) -> Option<String> {
    const LIB: &[&str] = &["lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"];
    if capture.types.iter().any(|t| LIB.contains(&t.as_str())) {
        return None;
    }
    let stem = root.file_stem().map(|s| s.to_string_lossy().into_owned());
    let dir = root
        .parent()
        .and_then(Path::file_name)
        .map(|s| s.to_string_lossy().into_owned());
    capture
        .env
        .get("CARGO_BIN_NAME")
        .cloned()
        .into_iter()
        .chain(stem)
        .chain(dir)
        .find(|n| n.contains('-') && n.replace('-', "_") == capture.krate)
}

/// Whether `file` is the target of an out-of-line `mod` declaration in a likely parent module.
fn declared_as_module(file: &Path) -> bool {
    let (Some(stem), Some(dir)) = (file.file_stem(), file.parent()) else {
        return false;
    };
    let (name, parents) = if stem == "mod" {
        let (Some(name), Some(up)) = (dir.file_name(), dir.parent()) else {
            return false;
        };
        let parents = ["mod.rs", "lib.rs", "main.rs"]
            .map(|p| up.join(p))
            .into_iter()
            .chain([up.with_extension("rs")]);
        (name, parents.collect::<Vec<_>>())
    } else {
        let parents = ["mod.rs", "lib.rs", "main.rs"]
            .map(|p| dir.join(p))
            .into_iter()
            .chain([dir.with_extension("rs")]);
        (stem, parents.collect())
    };
    let Some(name) = name.to_str() else {
        return false;
    };
    let decl = format!("mod {name};");
    parents.iter().any(|p| {
        std::fs::read_to_string(p).is_ok_and(|text| {
            text.lines()
                .any(|l| l.split("//").next().unwrap_or("").contains(&decl))
        })
    })
}
