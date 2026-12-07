//! RUSTC_WRAPPER spike driver for rustc 1.99.0.
//! EXPN_SKIP_ANALYSIS=1: no-op `analysis` query for metadata-only (check) crates.
//! EXPN_LEAF_STOP=1: stop check-mode bin/--test units right after expansion.
//! EXPN_TIMING=<file>: append `crate kind start_s expanded_s end_s` per invocation (unix-epoch seconds).
//! EXPN_CAPTURE=<dir>: capture per-invocation expansion fragments (see capture.rs).
#![feature(rustc_private)]
extern crate rustc_driver;
extern crate rustc_interface;
extern crate rustc_middle;
extern crate rustc_session;
extern crate rustc_ast;
extern crate rustc_ast_passes;
extern crate rustc_ast_pretty;
extern crate rustc_builtin_macros;
extern crate rustc_data_structures;
extern crate rustc_expand;
extern crate rustc_hir;
extern crate rustc_metadata;
extern crate rustc_resolve;
extern crate rustc_span;
extern crate rustc_parse;
extern crate smallvec;

mod capture;
use rustc_interface::interface;
use rustc_middle::util::Providers;
use rustc_session::Session;

struct Cb {
    skip_analysis: bool,
    capture: bool,
    leaf_stop: bool,
    /// Whether this is the capture-only child of a real compile, which must not write outputs.
    capture_only: bool,
    expanded: Option<f64>,
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64()
}

fn skip_analysis(_: &Session, p: &mut Providers) {
    // Lower bound: keep def-creating queries (must precede the definitions freeze), skip
    // body typeck/borrowck/lints. Metadata encoding still computes what signatures need.
    p.queries.analysis = |tcx, ()| {
        for owner in tcx.hir_crate_items(()).owners() {
            tcx.ensure_ok().resolve_bound_vars(owner);
        }
    };
}
fn capture(_: &Session, p: &mut Providers) {
    p.queries.resolver_for_lowering_raw = capture::resolver_for_lowering_raw;
}
fn both(s: &Session, p: &mut Providers) {
    skip_analysis(s, p);
    capture(s, p);
}

impl rustc_driver::Callbacks for Cb {
    fn config(&mut self, config: &mut interface::Config) {
        config.override_queries = match (self.skip_analysis, self.capture) {
            (true, true) => Some(both),
            (true, false) => Some(skip_analysis),
            (false, true) => Some(capture),
            (false, false) => None,
        };
    }

    // Leaf units (nothing links against their metadata): stop once expansion (and hence capture)
    // is done, after writing the dep-info cargo needs for fingerprinting.
    fn after_expansion<'tcx>(
        &mut self,
        _: &interface::Compiler,
        tcx: rustc_middle::ty::TyCtxt<'tcx>,
    ) -> rustc_driver::Compilation {
        self.expanded = Some(now());
        if self.leaf_stop {
            if !self.capture_only {
                rustc_interface::passes::write_dep_info(tcx);
            }
            return rustc_driver::Compilation::Stop;
        }
        rustc_driver::Compilation::Continue
    }
}

/// Capture-mode configuration matching the extractor's rust-analyzer crate graph: `cfg(test)` for
/// every non-sysroot crate (via `--test`, so `#[test]` items stay visible), `rust_analyzer` for
/// path-local packages, and RA's sysroot overrides when `EXPN_STD` is set.
fn capture_args(args: &[String]) -> Vec<String> {
    let mut a: Vec<String> = args.to_vec();
    let std_mode = std::env::var_os("EXPN_STD").is_some();
    let mut cfgs: Vec<&str> = vec![];
    if std_mode {
        cfgs.extend(["rust_analyzer", "miri", "bootstrap", "debug_assertions"]);
    } else {
        if !a.iter().any(|x| x == "--test") {
            a.push("--test".into());
        }
        // rust-analyzer takes non-sysroot cfgs from `--print cfg -O`
        a.extend(["-C", "debug-assertions=off", "-C", "overflow-checks=off"].map(String::from));
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
        let home = std::env::var("CARGO_HOME").unwrap_or_else(|_| format!("{}/.cargo", std::env::var("HOME").unwrap_or_default()));
        if !dir.starts_with(&format!("{home}/registry/")) && !dir.starts_with(&format!("{home}/git/")) {
            cfgs.push("rust_analyzer");
        }
    }
    for c in cfgs {
        if !a.windows(2).any(|w| w[0] == "--cfg" && w[1] == c) {
            a.push("--cfg".into());
            a.push(c.into());
        }
    }
    a
}

fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    // RUSTC_WRAPPER: argv = [wrapper, rustc, args...]
    if args.len() > 1 && args[1].ends_with("rustc") {
        args.remove(1);
    }
    let is_check = args.iter().any(|a| a.starts_with("--emit=") && a.contains("metadata") && !a.contains("link"));
    let is_proc_macro = args.windows(2).any(|w| w[0] == "--crate-type" && w[1] == "proc-macro");
    let skip_analysis = is_check && !is_proc_macro && std::env::var_os("EXPN_SKIP_ANALYSIS").is_some();
    let has_test = args.iter().any(|a| a == "--test");
    let is_bin = args.windows(2).any(|w| w[0] == "--crate-type" && w[1] == "bin");
    let is_leaf = has_test || is_bin;
    let mut leaf_stop = is_check && is_leaf && std::env::var_os("EXPN_LEAF_STOP").is_some();
    let capture_dir = std::env::var_os("EXPN_CAPTURE");
    let capture_only = std::env::var_os("EXPN_CAPTURE_ONLY").is_some();
    let mut in_process_capture = capture_only;
    // the capture child only needs expansion; the real compile produces all outputs
    if capture_only {
        leaf_stop = true;
    }
    let mut child = None;
    let crate_name = args.windows(2).find(|w| w[0] == "--crate-name").map(|w| w[1].clone());
    // `rustc -vV`, `--print` probes etc. carry no crate name.
    if let (Some(dir), false, Some(name)) = (&capture_dir, capture_only, &crate_name) {
        let primary = std::env::var_os("CARGO_PRIMARY_PACKAGE").is_some();
        let build_script = name.starts_with("build_script_");
        if build_script && !primary {
            leaf_stop = is_check;
        } else if is_check && is_leaf {
            // nothing depends on check-mode leaves: capture in the real (stopped) session. This
            // includes lib/bin unit tests, which unlike the lib/bin unit see dev-dependencies, as
            // rust-analyzer does; the extractor prefers them over the lib/bin unit's capture
            args = capture_args(&args);
            in_process_capture = true;
            leaf_stop = true;
        } else if !std::env::var_os("EXPN_STD").is_some() || name != "dummy" {
            // the real compile produces metadata/binaries; capture in a fresh process so
            // process-global proc-macro state is neither split nor duplicated
            let log = std::path::Path::new(dir).join(format!(".{name}-{}.log", std::process::id()));
            let mut c = std::process::Command::new(std::env::current_exe().unwrap());
            c.args(&capture_args(&args)[1..]).env("EXPN_CAPTURE_ONLY", "1").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null());
            if let Ok(f) = std::fs::File::create(&log) {
                c.stderr(f);
            } else {
                c.stderr(std::process::Stdio::null());
            }
            child = Some((c.spawn(), log, name.clone()));
        }
    }
    rustc_driver::install_ice_hook("https://example.invalid", |_| ());
    let start = now();
    let mut cb = Cb { skip_analysis, capture: in_process_capture, leaf_stop, capture_only, expanded: None };
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rustc_driver::run_compiler(&args, &mut cb)));
    if let Some((c, log, name)) = child {
        let ok = c.and_then(|mut c| c.wait()).map(|s| s.success()).unwrap_or(false);
        if ok && std::env::var_os("EXPN_DEBUG").is_none() {
            let _ = std::fs::remove_file(&log);
        } else if let Some(dir) = &capture_dir {
            let _ = std::fs::write(std::path::Path::new(dir).join(format!("{name}-{}.fail", std::process::id())), "");
        }
    }
    if let Some(path) = std::env::var_os("EXPN_TIMING") {
        use std::io::Write;
        let arg = |k: &str| args.windows(2).find(|w| w[0] == k).map(|w| w[1].clone()).unwrap_or("-".into());
        let kind = if is_leaf { "leaf" } else if !is_check { "build" } else { "meta" };
        let exp = cb.expanded.map_or("-".into(), |t| format!("{t:.3}"));
        let line = format!("{} {} {} {start:.3} {exp} {:.3}\n", arg("--crate-name"), arg("--crate-type"), kind, now());
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(path).and_then(|mut f| f.write_all(line.as_bytes()));
    }
    if let Err(e) = res { std::panic::resume_unwind(e) }
}
