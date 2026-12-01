//! Running the per-file extractor over the planned files: the thread pool, the per-file log
//! lines and diagnostics, and the failure policy.
//!
//! Port of `AutoBuild#extract`, `#doExtract`, `#startThreadPool` and the diagnostics writing of
//! `com.semmle.js.extractor.AutoBuild`.

use std::collections::HashMap;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, ThreadId};
use std::time::Instant;

use codeql_js_java::string::trim_units;
use codeql_js_trap::diagnostics::{DiagnosticLevel, DiagnosticLocation, DiagnosticWriter};
use codeql_js_trap::paths::java_file_path;

use super::filetype::FileType;
use super::java;
use super::output::Output;

/// The stack size of the threads that extract files.
///
/// Java runs with `-Xss16m`; Rust frames are larger, so the threads get a much larger stack, of
/// which only the used part is committed. It is sized from the stack budget in `CONTRACTS.md`:
/// the parsers' nesting guards fail like Java's `StackOverflowError` within it (deviation D5). The
/// largest budget in release builds is the TypeScript parser's; unoptimised builds need about four
/// times as much stack for jcorn and the AST extractor.
pub const WORKER_STACK_SIZE: usize = if cfg!(debug_assertions) {
    2 << 30
} else {
    1 << 30
};

// Workers call the TypeScript parser (`codeql_js_ts::parse::with_source_file`) directly, and
// parse JavaScript with jcorn before extracting its AST.
const _: () = assert!(WORKER_STACK_SIZE >= codeql_js_ts::parse::PARSER_STACK_SIZE);
const _: () = assert!(
    WORKER_STACK_SIZE >= codeql_js_parser::jcorn::STACK_SIZE + crate::extract::ast::AST_STACK_SIZE
);

/// A failure to start a thread with a [`WORKER_STACK_SIZE`] stack, typically because a limit on
/// virtual memory (`ulimit -v`) or strict overcommit accounting does not allow reserving it.
#[derive(Debug)]
pub struct StackError(std::io::Error);

impl std::fmt::Display for StackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Could not start an extraction thread with a stack of {} MiB: {}. The JavaScript \
             extractor reserves this much virtual memory for each extraction thread and only \
             commits what it uses; raise the virtual memory limit (ulimit -v) or allow the \
             system to overcommit memory.",
            WORKER_STACK_SIZE >> 20,
            self.0
        )
    }
}

impl std::error::Error for StackError {}

/// A file scheduled for extraction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedFile {
    pub path: PathBuf,
    /// The type it is extracted as; `None` if it is not recognised (Java then fails on it).
    pub file_type: Option<FileType>,
    /// Whether the type comes from `LGTM_INDEX_FILETYPES`.
    pub forced_type: bool,
}

/// A file to extract, as passed to the [`FileExtractor`].
#[derive(Debug, Clone, Copy)]
pub struct FileJob<'a> {
    pub file: &'a Path,
    /// The type to extract the file as (Java: `FileExtractor#getFileType`; `None` if the file is
    /// no longer recognised).
    pub file_type: Option<FileType>,
    /// Whether the type was set with `LGTM_INDEX_FILETYPES` (Java: `ExtractorConfig#hasFileType`).
    pub forced_type: bool,
    /// Whether the file is one of the bundled externs (Java: `ExtractorConfig#isExterns`).
    pub externs: bool,
}

/// A syntax error reported for an extracted file. Port of the parts of
/// `com.semmle.js.parser.ParseError` the driver uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// The message as a Java string (UTF-16 code units, possibly with unpaired surrogates).
    pub message: Vec<u16>,
    /// 1-based line.
    pub line: i32,
    /// 0-based column.
    pub column: i32,
}

/// The result of extracting a file. Port of `ParseResultInfo` as the driver sees it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileOutcome {
    /// The lines of code, or `None` if the output was taken from the TRAP cache.
    pub lines_of_code: Option<u32>,
    pub parse_errors: Vec<ParseError>,
}

/// A failure to extract a file, which ends the extraction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileError {
    /// Java: any other `Throwable`; the text is its `toString`.
    Exception(String),
    /// Java: a `UserError` (e.g. a syntax error that is not tolerated), with its message, which
    /// is also its `toString`.
    User(String),
    /// Java: `OutOfMemoryError`.
    OutOfMemory,
}

/// Extracts single files; implemented by the extraction pipeline.
pub trait FileExtractor: Sync {
    fn extract(&self, job: &FileJob<'_>) -> Result<FileOutcome, FileError>;

    /// The virtual files of the TypeScript scripts that HTML extraction has set aside so far
    /// (Java: `ExtractorState#getSnippets`), in a stable order.
    fn typescript_snippets(&self) -> Vec<PathBuf> {
        Vec::new()
    }

    /// Prepares the extraction of the bundled externs, which follow the source files; the error
    /// is the text of the exception that ends the run.
    fn prepare_externs(&self) -> Result<(), String> {
        Ok(())
    }
}

/// Port of `AutoBuild.JSDiagnosticKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticKind {
    ParseError,
    InternalError,
}

impl DiagnosticKind {
    fn id(self) -> &'static str {
        match self {
            DiagnosticKind::ParseError => "js/parse-error",
            DiagnosticKind::InternalError => "js/internal-error",
        }
    }

    fn name(self) -> &'static str {
        match self {
            DiagnosticKind::ParseError => "Could not process some files due to syntax errors",
            DiagnosticKind::InternalError => "Internal error",
        }
    }

    fn level(self) -> DiagnosticLevel {
        match self {
            DiagnosticKind::ParseError => DiagnosticLevel::Warning,
            DiagnosticKind::InternalError => DiagnosticLevel::Debug,
        }
    }
}

/// One diagnostics file per thread, `autobuilder-<n>.jsonl`, numbered in the order in which the
/// threads first write a diagnostic (Java: a `ThreadLocal<DiagnosticWriter>`).
pub struct Diagnostics {
    dir: Option<String>,
    count: AtomicUsize,
    writers: Mutex<HashMap<ThreadId, Option<DiagnosticWriter>>>,
}

impl Diagnostics {
    /// `dir` is `CODEQL_EXTRACTOR_JAVASCRIPT_DIAGNOSTIC_DIR`.
    pub fn new(dir: Option<String>) -> Self {
        Diagnostics {
            dir,
            count: AtomicUsize::new(0),
            writers: Mutex::new(HashMap::new()),
        }
    }

    /// Port of `AutoBuild#writeDiagnostics`. The message is a Java string (UTF-16 code units).
    pub fn write(
        &self,
        out: &dyn Output,
        message: &[u16],
        kind: DiagnosticKind,
        location: Option<&DiagnosticLocation>,
    ) -> std::io::Result<()> {
        let mut writers = self.writers.lock().unwrap_or_else(|e| e.into_inner());
        let writer = writers
            .entry(thread::current().id())
            .or_insert_with(|| self.open(self.count.fetch_add(1, Ordering::Relaxed) + 1, out));
        match writer {
            None => {
                // Java's `System.err` encodes an unpaired surrogate as `?`.
                let message: String = char::decode_utf16(message.iter().copied())
                    .map(|c| c.unwrap_or('?'))
                    .collect();
                out.err(&format!(
                    "No diagnostics directory, so not writing diagnostic: {message}"
                ));
                Ok(())
            }
            Some(writer) => writer.write_markdown(
                kind.level(),
                "javascript",
                kind.id(),
                kind.name(),
                message,
                location,
            ),
        }
    }

    /// Whether a thread tried to write a diagnostic without a diagnostics file. Java then keeps
    /// a `null` writer, and closing the writers at the end of `AutoBuild#run` fails with a
    /// `NullPointerException`.
    pub fn has_missing_writer(&self) -> bool {
        let writers = self.writers.lock().unwrap_or_else(|e| e.into_inner());
        writers.values().any(Option::is_none)
    }

    /// Port of `AutoBuild#initDiagnosticsWriter`.
    fn open(&self, count: usize, out: &dyn Output) -> Option<DiagnosticWriter> {
        let dir = self.dir.as_deref()?;
        if !Path::new(dir).is_dir() {
            out.err(&format!("Diagnostics directory {dir} does not exist"));
            return None;
        }
        let file = java_file_path(&format!("{dir}/autobuilder-{count}.jsonl"));
        DiagnosticWriter::create(Path::new(&file))
            .inspect_err(|_| out.err(&format!("Failed to open diagnostics file {file}")))
            .ok()
    }
}

/// Runs the extractor over files, on a pool of `threads` threads if there is more than one.
pub struct Runner<'a> {
    pub out: &'a dyn Output,
    pub diagnostics: &'a Diagnostics,
    /// `LGTM_SRC`, against which diagnostic locations are relative.
    pub src: &'a Path,
    /// `GITHUB_ACTIONS`.
    pub github_actions: bool,
    pool: Option<rayon::ThreadPool>,
    seen_code: AtomicBool,
    seen_files: AtomicBool,
}

impl<'a> Runner<'a> {
    /// Port of `AutoBuild#startThreadPool`.
    pub fn new(
        threads: i32,
        out: &'a dyn Output,
        diagnostics: &'a Diagnostics,
        src: &'a Path,
        github_actions: bool,
    ) -> Result<Self, StackError> {
        let pool = if threads > 1 {
            out.out(&format!("Parallel extraction with {threads} threads."));
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(threads as usize)
                .stack_size(WORKER_STACK_SIZE)
                .thread_name(|i| format!("extractor-{i}"))
                .build()
                .map_err(|e| StackError(std::io::Error::other(e.to_string())))?;
            Some(pool)
        } else {
            out.out("Single-threaded extraction.");
            None
        };
        Ok(Runner {
            out,
            diagnostics,
            src,
            github_actions,
            pool,
            seen_code: AtomicBool::new(false),
            seen_files: AtomicBool::new(false),
        })
    }

    /// Whether a non-externs file with code (or from the TRAP cache) was extracted.
    pub fn seen_code(&self) -> bool {
        self.seen_code.load(Ordering::Relaxed)
    }

    /// Whether a non-externs file was extracted.
    pub fn seen_files(&self) -> bool {
        self.seen_files.load(Ordering::Relaxed)
    }

    /// Extracts `files` on the pool (or on this thread if there is none) and waits for them, in
    /// submission order as far as the threads allow.
    ///
    /// Port of `AutoBuild#extractFiles` with `extract(..., concurrent = true)`.
    pub fn extract_concurrently(
        &self,
        files: &[PlannedFile],
        externs: bool,
        extractor: &dyn FileExtractor,
    ) {
        match &self.pool {
            Some(pool) => pool.in_place_scope_fifo(|scope| {
                for file in files {
                    scope.spawn_fifo(move |_| self.extract(file, externs, extractor));
                }
            }),
            None => self.extract_serially(files, externs, extractor),
        }
    }

    /// Extracts `files` one by one on this thread. Port of `extract(..., concurrent = false)`.
    pub fn extract_serially(
        &self,
        files: &[PlannedFile],
        externs: bool,
        extractor: &dyn FileExtractor,
    ) {
        for file in files {
            self.extract(file, externs, extractor);
        }
    }

    /// Extracts one file, logging and reporting its syntax errors. If extraction fails, the
    /// process exits as Java's does.
    ///
    /// Port of `AutoBuild#doExtract`.
    fn extract(&self, file: &PlannedFile, externs: bool, extractor: &dyn FileExtractor) {
        let path = &file.path;
        if !path.exists() {
            self.out.err(&format!(
                "Skipping {}, which does not exist.",
                path.display()
            ));
            return;
        }
        self.out.out(&format!("Extracting {}", path.display()));
        let start = Instant::now();
        let job = FileJob {
            file: path,
            file_type: file.file_type,
            forced_type: file.forced_type,
            externs,
        };
        let result = panic::catch_unwind(AssertUnwindSafe(|| extractor.extract(&job)))
            .unwrap_or_else(|payload| Err(FileError::Exception(panic_message(payload.as_ref()))))
            .and_then(|outcome| self.record(path, externs, &outcome));
        if let Err(error) = result {
            std::process::exit(self.fail(path, &error));
        }
        self.out.out(&format!(
            "Done extracting {} ({} ms)",
            path.display(),
            start.elapsed().as_millis()
        ));
    }

    /// Notes what was seen and reports the syntax errors of an extracted file.
    fn record(&self, path: &Path, externs: bool, outcome: &FileOutcome) -> Result<(), FileError> {
        if !externs {
            if outcome.lines_of_code != Some(0) {
                self.seen_code.store(true, Ordering::Relaxed);
            }
            self.seen_files.store(true, Ordering::Relaxed);
        }
        for error in &outcome.parse_errors {
            let (message, location) = self.parse_error_diagnostic(path, error);
            self.diagnostics
                .write(
                    self.out,
                    &message,
                    DiagnosticKind::ParseError,
                    location.as_ref(),
                )
                .map_err(|e| FileError::Exception(format!("java.io.IOException: {e}")))?;
        }
        Ok(())
    }

    /// The message and location of the diagnostic for a syntax error.
    fn parse_error_diagnostic(
        &self,
        path: &Path,
        error: &ParseError,
    ) -> (Vec<u16>, Option<DiagnosticLocation>) {
        let mut message: Vec<u16> = "A parse error occurred: ".encode_utf16().collect();
        message.extend(java::quote_with_backticks(trim_units(&error.message)));
        message.push(u16::from(b'.'));
        let location = path.strip_prefix(self.src).ok().and_then(|relative| {
            DiagnosticLocation {
                file: relative.to_string_lossy().into_owned(),
                start_line: Some(error.line),
                start_column: Some(error.column + 1),
                end_line: Some(error.line),
                end_column: Some(error.column + 1),
            }
            .validate()
            .ok()
        });
        let mut push = |s: &str| message.extend(s.encode_utf16());
        if location.is_some() {
            push(
                " Check the syntax of the file. If the file is invalid, correct the error or \
                 [exclude](https://docs.github.com/en/code-security/code-scanning/\
                 automatically-scanning-your-code-for-vulnerabilities-and-errors/\
                 customizing-code-scanning) the file from analysis.",
            );
        } else {
            push(" The affected file is not located within the code being analyzed.");
            if self.github_actions {
                push(" Please see the workflow run logs for more information.");
            }
        }
        (message, location)
    }

    /// Reports a failure to extract `path` and returns the exit status (Java exits with it
    /// immediately).
    pub fn fail(&self, path: &Path, error: &FileError) -> i32 {
        match error {
            FileError::OutOfMemory => {
                self.out.err("Out of memory while extracting a file.");
                137
            }
            FileError::Exception(exception) | FileError::User(exception) => {
                self.out
                    .err(&format!("Exception while extracting {}.", path.display()));
                self.out.err(exception);
                let message: Vec<u16> = format!("Internal error: {exception}")
                    .encode_utf16()
                    .collect();
                let _ =
                    self.diagnostics
                        .write(self.out, &message, DiagnosticKind::InternalError, None);
                1
            }
        }
    }
}

/// The message of a panic.
pub(crate) fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic".to_owned())
}

/// Runs `f` on a new thread with a [`WORKER_STACK_SIZE`] stack (Java runs the main thread with
/// `-Xss16m` as well) and returns its result; a panic in `f` is resumed on this thread.
pub fn on_large_stack<T: Send>(f: impl FnOnce() -> T + Send) -> Result<T, StackError> {
    thread::scope(|scope| {
        let handle = thread::Builder::new()
            .name("main".to_owned())
            .stack_size(WORKER_STACK_SIZE)
            .spawn_scoped(scope, f)
            .map_err(StackError)?;
        Ok(handle.join().unwrap_or_else(|p| panic::resume_unwind(p)))
    })
}

/// The files of a planned phase, for tests.
#[cfg(test)]
pub(crate) fn planned(files: &[&str]) -> Vec<PlannedFile> {
    files
        .iter()
        .map(|f| PlannedFile {
            path: PathBuf::from(f),
            file_type: Some(FileType::Js),
            forced_type: false,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::output::CapturedOutput;

    struct Fake;

    impl FileExtractor for Fake {
        fn extract(&self, job: &FileJob<'_>) -> Result<FileOutcome, FileError> {
            let name = job.file.file_name().unwrap().to_string_lossy();
            Ok(FileOutcome {
                lines_of_code: Some(u32::from(!name.contains("empty"))),
                parse_errors: if name.contains("bad") {
                    vec![ParseError {
                        message: " Unexpected `token` ".encode_utf16().collect(),
                        line: 3,
                        column: 4,
                    }]
                } else {
                    vec![]
                },
            })
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir: std::path::PathBuf =
            std::env::temp_dir().join(format!("codeql-js-runner-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn extracts_and_reports_parse_errors() {
        let dir = temp_dir("parse");
        let src = dir.join("src");
        let diag = dir.join("diag");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&diag).unwrap();
        for f in ["a.js", "empty.js", "bad.js"] {
            std::fs::write(src.join(f), "").unwrap();
        }
        let out = CapturedOutput::default();
        let diagnostics = Diagnostics::new(Some(diag.to_string_lossy().into_owned()));
        let runner = Runner::new(1, &out, &diagnostics, &src, false).unwrap();
        let s = src.to_string_lossy();
        let files = planned(&[&format!("{s}/empty.js"), &format!("{s}/missing.js")]);
        runner.extract_concurrently(&files, false, &Fake);
        assert!(runner.seen_files() && !runner.seen_code());
        runner.extract_concurrently(&planned(&[&format!("{s}/bad.js")]), false, &Fake);
        assert!(runner.seen_code());
        let lines = out.lines();
        assert_eq!(lines[0], "Single-threaded extraction.");
        assert_eq!(lines[1], format!("Extracting {s}/empty.js"));
        assert!(lines[2].starts_with(&format!("Done extracting {s}/empty.js (")));
        assert_eq!(
            lines[3],
            format!("err: Skipping {s}/missing.js, which does not exist.")
        );
        let jsonl = std::fs::read_to_string(diag.join("autobuilder-1.jsonl")).unwrap();
        assert!(
            jsonl.contains(r#""markdownMessage":"A parse error occurred: `` Unexpected `token` ``. Check the syntax"#),
            "{jsonl}"
        );
        assert!(
            jsonl.contains(
                r#""file":"bad.js","startLine":3,"startColumn":5,"endLine":3,"endColumn":5"#
            ),
            "{jsonl}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn parallel_extraction_uses_the_pool() {
        let out = CapturedOutput::default();
        let diagnostics = Diagnostics::new(None);
        let src = Path::new("/nonexistent-src");
        let runner = Runner::new(4, &out, &diagnostics, src, true).unwrap();
        let file = std::env::current_exe().unwrap();
        let file = file.to_string_lossy();
        runner.extract_concurrently(&planned(&[&file, &file, &file]), true, &Fake);
        let lines = out.lines();
        assert_eq!(lines[0], "Parallel extraction with 4 threads.");
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.starts_with("Done extracting"))
                .count(),
            3
        );
        // Externs do not count as seen code.
        assert!(!runner.seen_code() && !runner.seen_files());
    }

    #[test]
    fn failures_are_reported_like_java() {
        let dir = temp_dir("fail");
        let out = CapturedOutput::default();
        let diagnostics = Diagnostics::new(Some(dir.to_string_lossy().into_owned()));
        let runner = Runner::new(1, &out, &diagnostics, &dir, false).unwrap();
        let status = runner.fail(
            Path::new("/x/a.js"),
            &FileError::Exception("boom".to_owned()),
        );
        assert_eq!(status, 1);
        assert_eq!(
            out.lines()[1..],
            ["err: Exception while extracting /x/a.js.", "err: boom"]
        );
        let jsonl = std::fs::read_to_string(dir.join("autobuilder-1.jsonl")).unwrap();
        assert!(jsonl.contains(r#""source":{"id":"js/internal-error","name":"Internal error","extractorName":"javascript"}"#), "{jsonl}");
        assert!(
            jsonl.contains(r#""markdownMessage":"Internal error: boom""#),
            "{jsonl}"
        );
        assert_eq!(
            runner.fail(Path::new("/x/a.js"), &FileError::OutOfMemory),
            137
        );
        assert_eq!(
            out.lines().last().unwrap(),
            "err: Out of memory while extracting a file."
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    struct Panicking;

    impl FileExtractor for Panicking {
        fn extract(&self, job: &FileJob<'_>) -> Result<FileOutcome, FileError> {
            panic!("boom in {}", job.file.display());
        }
    }

    /// A panic while extracting a file ends the process like Java's failure policy (this needs
    /// panics to unwind, so it guards against `panic = "abort"`). The test runs itself in a
    /// child process, which does the extraction.
    #[test]
    fn panicking_extraction_exits_like_java() {
        const CHILD: &str = "CODEQL_JS_RUNNER_PANIC_TEST";
        if let Ok(spec) = std::env::var(CHILD) {
            let (threads, dir) = spec.split_once(':').unwrap();
            let out = crate::driver::output::StdOutput;
            let diagnostics = Diagnostics::new(Some(dir.to_owned()));
            let runner = Runner::new(
                threads.parse().unwrap(),
                &out,
                &diagnostics,
                Path::new(dir),
                false,
            )
            .unwrap();
            let file = format!("{dir}/a.js");
            runner.extract_concurrently(&planned(&[&file, &file]), false, &Panicking);
            std::process::exit(99);
        }
        for threads in [1, 4] {
            let dir = temp_dir(&format!("panic{threads}"));
            std::fs::write(dir.join("a.js"), "").unwrap();
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "driver::runner::tests::panicking_extraction_exits_like_java",
                ])
                .args(["--nocapture", "--test-threads=1"])
                .env(CHILD, format!("{threads}:{}", dir.display()))
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status.code(), Some(1), "{stderr}");
            let file = dir.join("a.js");
            assert!(
                stderr.contains(&format!(
                    "Exception while extracting {}.\nboom in {}\n",
                    file.display(),
                    file.display()
                )),
                "{stderr}"
            );
            let jsonl = std::fs::read_to_string(dir.join("autobuilder-1.jsonl")).unwrap();
            assert!(jsonl.contains(r#""source":{"id":"js/internal-error","name":"Internal error","extractorName":"javascript"}"#), "{jsonl}");
            assert!(
                jsonl.contains(&format!(
                    r#""markdownMessage":"Internal error: boom in {}""#,
                    file.display()
                )),
                "{jsonl}"
            );
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// A `JSDoc` type nested as deeply as Java handles parses on the extraction threads, both on
    /// the pool and on the main thread (see the stack budget in `CONTRACTS.md`).
    #[test]
    fn worker_stacks_fit_the_deepest_jsdoc_type() {
        use codeql_js_parser::jsdoc;

        // Java's `JSDocParser` handles about 148,800 nested `(…)` with `-Xss16m`.
        const JAVA_MAX_PARENS: usize = 148_800;

        struct DeepJsdoc;

        impl FileExtractor for DeepJsdoc {
            fn extract(&self, _: &FileJob<'_>) -> Result<FileOutcome, FileError> {
                let text = format!(
                    "* @type {{{}x{}}}",
                    "(".repeat(JAVA_MAX_PARENS),
                    ")".repeat(JAVA_MAX_PARENS)
                );
                jsdoc::parse(&text, codeql_js_ast::jsdoc::Position::new(1, 0))
                    .map(|_| FileOutcome::default())
                    .map_err(|e| FileError::Exception(e.to_string()))
            }
        }

        let file = std::env::current_exe().unwrap();
        let file = file.to_string_lossy();
        let files = planned(&[&file]);
        let out = CapturedOutput::default();
        let diagnostics = Diagnostics::new(None);
        let src = Path::new("/nonexistent-src");
        Runner::new(2, &out, &diagnostics, src, false)
            .unwrap()
            .extract_concurrently(&files, false, &DeepJsdoc);
        on_large_stack(|| {
            Runner::new(1, &out, &diagnostics, src, false)
                .unwrap()
                .extract_serially(&files, false, &DeepJsdoc);
        })
        .unwrap();
        assert_eq!(
            out.lines()
                .iter()
                .filter(|l| l.starts_with("Done extracting"))
                .count(),
            2
        );
    }

    #[test]
    fn panics_become_exceptions() {
        let payload = panic::catch_unwind(|| panic!("boom {}", 1)).unwrap_err();
        assert_eq!(panic_message(payload.as_ref()), "boom 1");
    }

    #[test]
    fn diagnostics_without_a_directory_are_printed() {
        let out = CapturedOutput::default();
        let diagnostics = Diagnostics::new(Some("/nonexistent-dir".to_owned()));
        diagnostics
            .write(&out, &[0x6D, 0x31], DiagnosticKind::ParseError, None)
            .unwrap();
        diagnostics
            .write(&out, &[0x6D, 0x32], DiagnosticKind::ParseError, None)
            .unwrap();
        assert_eq!(
            out.lines(),
            [
                "err: Diagnostics directory /nonexistent-dir does not exist",
                "err: No diagnostics directory, so not writing diagnostic: m1",
                "err: No diagnostics directory, so not writing diagnostic: m2",
            ]
        );
    }
}
