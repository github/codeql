//! The standalone extractor, which `codeql test run` runs on the files of a test directory.
//!
//! Port of `com.semmle.js.extractor.Main`: command-line options instead of `AutoBuild`'s
//! environment, explicitly named files and directories instead of a source root, the output
//! directories of `TRAP_FOLDER`/`SOURCE_ARCHIVE` (or the `CODEQL_EXTRACTOR_JAVASCRIPT_*`
//! variables), and no diagnostics: a failure ends the process. Files are extracted one by one with
//! the driver's per-file pipeline.

use std::collections::HashSet;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Component, Path, PathBuf};
use std::time::Instant;

use codeql_js_java::exception::OUT_OF_MEMORY;
use codeql_js_java::string::trim;
use codeql_js_trap::paths::lexically_normalise;

use super::args::{ArgsError, ArgsParser};
use super::autobuild::path_ordering;
use super::config::{self, ConfigError, Env};
use super::filetype::FileType;
use super::java;
use super::output::Output;
use super::path_matcher::PathMatcher;
use super::pipeline::{Pipeline, Settings};
use super::runner::{self, FileError, FileExtractor, FileJob};
use super::trapcache::TrapCache;
use crate::extract::ast::{Platform, SourceType};
use crate::extract::js_file::JsConfig;
use crate::markup::html::{HtmlHandling, VirtualSourceRoot};
use crate::text::Charset;

const P_ABORT_ON_PARSE_ERRORS: &str = "--abort-on-parse-errors";
const P_DEBUG_EXCLUSIONS: &str = "--debug-exclusions";
const P_DEFAULT_ENCODING: &str = "--default-encoding";
const P_EXCLUDE: &str = "--exclude";
const P_EXPERIMENTAL: &str = "--experimental";
const P_EXTERNS: &str = "--externs";
const P_EXTRACT_PROGRAM_TEXT: &str = "--extract-program-text";
const P_FILE_TYPE: &str = "--file-type";
const P_HTML: &str = "--html";
const P_INCLUDE: &str = "--include";
const P_PLATFORM: &str = "--platform";
const P_QUIET: &str = "--quiet";
const P_SOURCE_TYPE: &str = "--source-type";
const P_TYPESCRIPT: &str = "--typescript";
const P_TYPESCRIPT_FULL: &str = "--typescript-full";
const P_TYPESCRIPT_RAM: &str = "--typescript-ram";
const P_EXCLUDE_PATH: &str = "--exclude-path";
const P_TOLERATE_PARSE_ERRORS: &str = "--tolerate-parse-errors";
const P_NODEJS: &str = "--nodejs";
const P_MOZ_EXTENSIONS: &str = "--mozExtensions";
const P_JSCRIPT: &str = "--jscript";
const P_HELP: &str = "--help";
const P_ECMA_VERSION: &str = "--ecmaVersion";
const P_FILES: &str = "files";

/// What ends the standalone extractor early. Port of the exceptions `Main#main` sees.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Failure {
    /// A `UserError`: its message is printed, and the exit status is 1 (0 for `--help`).
    User { message: String, info: bool },
    /// Another exception, which the JVM reports as uncaught (exit status 1); the text is its
    /// `toString`.
    Uncaught(String),
}

impl From<ArgsError> for Failure {
    fn from(e: ArgsError) -> Self {
        Failure::User {
            message: e.message,
            info: e.info,
        }
    }
}

impl From<ConfigError> for Failure {
    fn from(e: ConfigError) -> Self {
        match e {
            ConfigError::User(message) => user(message),
            ConfigError::Uncaught(text) => Failure::Uncaught(text),
        }
    }
}

fn user(message: String) -> Failure {
    Failure::User {
        message,
        info: false,
    }
}

/// Runs the standalone extractor with the command-line arguments `args` and returns the exit
/// status. Port of `Main#main`.
pub fn main(args: Vec<String>, env: &Env, out: &dyn Output) -> i32 {
    match runner::on_large_stack(|| run(args, env, out)) {
        Err(e) => {
            out.err(&e.to_string());
            1
        }
        Ok(Ok(())) => 0,
        Ok(Err(Failure::User { message, info })) => {
            out.err(&message);
            i32::from(!info)
        }
        Ok(Err(Failure::Uncaught(text))) => {
            out.err(&format!("Exception in thread \"main\" {text}"));
            1
        }
    }
}

/// Port of `Main#run`, preceded by the set-up of the output in `Main#main`.
fn run(args: Vec<String>, env: &Env, out: &dyn Output) -> Result<(), Failure> {
    let output = config::output_config()?;
    let mut ap = ArgsParser::new(args)?;
    add_args(&mut ap);
    let parsed = ap.parse();
    // SLF4J logs the deprecation warnings while the arguments are parsed.
    for warning in ap.warnings() {
        out.out(&format!(
            "{} [main] WARN com.semmle.util.process.ArgsParser -- {warning}",
            codeql_js_trap::diagnostics::log_time()
        ));
    }
    parsed?;

    let (settings, forced_type, root) = parse_js_options(&ap, env)?;
    let trap_cache = TrapCache::from_options(env)?;
    let utf8 = settings.encoding() == Charset::UTF_8;
    let pipeline = Pipeline::with_settings(out, &output, trap_cache.as_ref(), settings, root);
    let main = Main {
        out,
        pipeline: &pipeline,
        forced_type,
        utf8,
        quiet: ap.has(P_QUIET),
    };
    let (include, exclude) = main.matchers(&ap)?;
    let mut files = Files::default();
    for root in ap.get_one_or_more_files(P_FILES)? {
        main.collect_files(&root, true, &include, &exclude, &mut files);
    }
    let mut files = files.files;
    if files.is_empty() {
        if !main.quiet {
            out.out("Nothing to extract.");
        }
        return Ok(());
    }
    files.sort_by(|a, b| path_ordering(a, b));

    let mut extracted = HashSet::new();
    // HTML files first, as they may contain TypeScript.
    for file in &files {
        if FileType::for_file(file, utf8) == Some(FileType::Html) {
            main.ensure_extracted(file, &mut extracted)?;
        }
    }
    let mut typescript: Vec<PathBuf> = (files.iter())
        .filter(|f| {
            !extracted.contains(*f) && FileType::for_file_extension(f) == Some(FileType::TypeScript)
        })
        .cloned()
        .collect();
    for snippet in pipeline.typescript_snippets() {
        if !extracted.contains(&snippet)
            && FileType::for_file_extension(&snippet) == Some(FileType::TypeScript)
        {
            typescript.push(snippet);
        }
    }
    for file in &typescript {
        main.ensure_extracted(file, &mut extracted)?;
    }
    // The remaining files, except JavaScript compiled from TypeScript.
    for file in &files {
        if !is_derived_from_typescript(file) {
            main.ensure_extracted(file, &mut extracted)?;
        }
    }
    Ok(())
}

/// Port of `Main#addArgs`.
fn add_args(ap: &mut ArgsParser) {
    ap.add_deprecated_flag(
        P_ECMA_VERSION,
        1,
        "Files are now always extracted as ECMAScript 2017.",
    );
    ap.add_repeatable_flag(
        P_EXCLUDE,
        1,
        "Do not extract files matching the given filename pattern.",
    );
    ap.add_tolerated_flag(P_EXCLUDE_PATH, 1, true);
    ap.add_flag(
        P_EXPERIMENTAL,
        0,
        "Enable experimental support for pending ECMAScript proposals (public class fields, \
         function.sent, decorators, export extensions, function bind, parameter-less catch, dynamic \
         import, numeric separators, bigints, top-level await), as well as other language \
         extensions (E4X, JScript, Mozilla and v8-specific extensions) and full HTML extraction.",
    );
    ap.add_flag(
        P_EXTERNS,
        0,
        "Extract the given JavaScript files as Closure-style externs.",
    );
    ap.add_flag(
        P_EXTRACT_PROGRAM_TEXT,
        0,
        "Extract a representation of the textual content of the program (in addition to its \
         syntactic structure).",
    );
    ap.add_flag(
        P_FILE_TYPE,
        1,
        "Assume all files to be of the given type, regardless of extension; the type must be one \
         of HTML, JS, JSON, TYPESCRIPT, YAML.",
    );
    ap.add_flag(P_HELP, 0, "Display this help.");
    ap.add_flag(
        P_HTML,
        1,
        "Control extraction of HTML files: 'scripts' extracts JavaScript code embedded inside \
         HTML, but not the HTML itself; 'elements' additionally extracts HTML elements and their \
         attributes, as well as HTML comments, but not textual content (default); 'all' extracts \
         elements, embedded scripts, comments and text.",
    );
    ap.add_repeatable_flag(
        P_INCLUDE,
        1,
        "Extract files matching the given filename pattern (in addition to HTML and JavaScript \
         files).",
    );
    ap.add_deprecated_flag(P_JSCRIPT, 0, "Use '--experimental' instead.");
    ap.add_deprecated_flag(P_MOZ_EXTENSIONS, 0, "Use '--experimental' instead.");
    ap.add_deprecated_flag(P_NODEJS, 0, "Use '--platform node' instead.");
    ap.add_flag(
        P_PLATFORM,
        1,
        "Extract the given JavaScript files as code for the given platform: 'node' extracts them \
         as Node.js modules; 'web' as plain JavaScript files; 'auto' uses heuristics to \
         automatically detect Node.js modules and extracts everything else as plain JavaScript \
         files. The default is 'auto'.",
    );
    ap.add_flag(P_QUIET, 0, "Produce less output.");
    ap.add_flag(
        P_SOURCE_TYPE,
        1,
        "The source type to use; must be one of 'script', 'module' or 'auto'. The default is \
         'auto'.",
    );
    ap.add_tolerated_flag(P_TOLERATE_PARSE_ERRORS, 0, false);
    ap.add_flag(
        P_ABORT_ON_PARSE_ERRORS,
        0,
        "Abort extraction if a parse error is encountered.",
    );
    ap.add_flag(
        P_DEFAULT_ENCODING,
        1,
        "The encoding to use; default is UTF-8.",
    );
    ap.add_flag(P_TYPESCRIPT, 0, "Enable basic TypesScript support.");
    ap.add_flag(
        P_TYPESCRIPT_FULL,
        0,
        "Enable full TypeScript support with static type information.",
    );
    ap.add_flag(
        P_TYPESCRIPT_RAM,
        1,
        "Ignored; formerly the memory limit of the Node.js process running the TypeScript parser.",
    );
    ap.add_tolerated_flag(P_DEBUG_EXCLUSIONS, 0, false);
    ap.add_trailing_param(P_FILES, "Files and directories to extract.");
}

/// The extractor configuration, the type forced on all files (`--file-type`), and the virtual
/// source root for the TypeScript scripts of HTML files. Port of `Main#parseJSOptions`.
fn parse_js_options(
    ap: &ArgsParser,
    env: &Env,
) -> Result<(Settings, Option<FileType>, VirtualSourceRoot), Failure> {
    let experimental = ap.has(P_EXPERIMENTAL) || ap.has(P_JSCRIPT) || ap.has(P_MOZ_EXTENSIONS);
    let mut js = JsConfig::new(experimental);
    js.externs = ap.has(P_EXTERNS);
    js.platform = platform(ap)?;
    js.tolerate_parse_errors = ap.has(P_TOLERATE_PARSE_ERRORS) || !ap.has(P_ABORT_ON_PARSE_ERRORS);
    let default_handling = if ap.has(P_EXPERIMENTAL) {
        HtmlHandling::All
    } else {
        HtmlHandling::Elements
    };
    let handling = ap.get_enum(P_HTML, default_handling, |name| match name {
        "NONE" => Some(HtmlHandling::None),
        "ELEMENTS" => Some(HtmlHandling::Elements),
        "ALL" => Some(HtmlHandling::All),
        _ => None,
    })?;
    let forced_type = if ap.has(P_FILE_TYPE) {
        let name = ap.get_string(P_FILE_TYPE)?;
        let file_type = FileType::from_name(&name.to_uppercase())
            .ok_or_else(|| ap.error(&format!("Invalid file type {name}")))?;
        Some(file_type)
    } else {
        None
    };
    js.source_type = ap.get_enum(P_SOURCE_TYPE, SourceType::Auto, SourceType::from_name)?;
    js.extract_lines = ap.has(P_EXTRACT_PROGRAM_TEXT);
    let encoding = if ap.has(P_DEFAULT_ENCODING) {
        config::charset(ap.get_string(P_DEFAULT_ENCODING)?).map_err(user)?
    } else {
        Charset::UTF_8
    };
    // The legacy extractor has no source root or scratch directory; the source root is inferred
    // from the files to extract and the scratch directory is in the database.
    let root = match env.get_non_empty("ODASA_DB") {
        None => VirtualSourceRoot::default(),
        Some(db) => VirtualSourceRoot::new(
            Some(infer_source_root(ap)?),
            Some(PathBuf::from(codeql_js_trap::paths::java_file_path(&db)).join("working")),
        ),
    };
    let settings = Settings::new(js, handling, experimental, encoding);
    Ok((settings, forced_type, root))
}

/// Port of `Main#getPlatform`.
fn platform(ap: &ArgsParser) -> Result<Platform, ArgsError> {
    if ap.has(P_NODEJS) {
        return Ok(Platform::Node);
    }
    ap.get_enum(P_PLATFORM, Platform::Auto, |name| match name {
        "WEB" => Some(Platform::Web),
        "NODE" => Some(Platform::Node),
        "AUTO" => Some(Platform::Auto),
        _ => None,
    })
}

/// The deepest directory containing the parents of all files to extract. Port of
/// `Main#inferSourceRoot`, which drops the root of the path when it shortens it (`Path#subpath`).
fn infer_source_root(ap: &ArgsParser) -> Result<PathBuf, ArgsError> {
    let files = ap.get_one_or_more_files(P_FILES)?;
    let parent = |file: &Path| -> PathBuf {
        let absolute = absolute(file);
        match absolute.parent() {
            Some(parent) => parent.to_path_buf(),
            None => absolute,
        }
    };
    let names = |p: &Path| -> Vec<std::ffi::OsString> {
        (p.components())
            .filter_map(|c| match c {
                Component::Normal(n) => Some(n.to_owned()),
                _ => None,
            })
            .collect()
    };
    let mut root = parent(&files[0]);
    for file in &files {
        let (root_names, path_names) = (names(&root), names(&parent(file)));
        if let Some(i) = (0..root_names.len()).find(|&i| path_names.get(i) != Some(&root_names[i]))
        {
            root = root_names[..i].iter().collect();
        }
    }
    Ok(root)
}

/// Java `File#getAbsoluteFile`: relative to the working directory, not normalised.
fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_owned())
}

/// Port of `Main#isFileDerivedFromTypeScriptFile`: a `.js` file next to a TypeScript file with
/// the same stem.
fn is_derived_from_typescript(path: &Path) -> bool {
    let name = java::file_name(path);
    let Some(stem) = name.strip_suffix(".js") else {
        return false;
    };
    let dir = path.parent().unwrap_or_else(|| Path::new(""));
    FileType::TypeScript
        .extensions()
        .iter()
        .any(|ext| dir.join(format!("{stem}{ext}")).exists())
}

/// The files to extract, in the order found, and the directories visited.
#[derive(Default)]
struct Files {
    files: Vec<PathBuf>,
    seen_files: HashSet<PathBuf>,
    seen_directories: HashSet<PathBuf>,
}

struct Main<'a> {
    out: &'a dyn Output,
    pipeline: &'a Pipeline<'a>,
    forced_type: Option<FileType>,
    utf8: bool,
    quiet: bool,
}

impl Main<'_> {
    /// The include and exclude patterns. Port of `Main#setupMatchers`.
    fn matchers(&self, ap: &ArgsParser) -> Result<(Matcher, PathMatcher), Failure> {
        let cwd = std::env::current_dir()
            .map(|d| d.to_string_lossy().into_owned())
            .ok();
        let mut includes = Vec::new();
        // HTML and JavaScript by default.
        let add_extensions = |includes: &mut Vec<String>, file_type: FileType| {
            for ext in file_type.extensions() {
                add_unique(includes, format!("**/*{ext}"));
            }
        };
        add_extensions(&mut includes, FileType::Html);
        add_extensions(&mut includes, FileType::Js);
        add_unique(&mut includes, "**/.babelrc*.json".to_owned());
        add_extensions(&mut includes, FileType::TypeScript);
        add_unique(&mut includes, "**/*tsconfig*.json".to_owned());
        for pattern in ap.get_zero_or_more(P_INCLUDE) {
            add_path_pattern(&mut includes, cwd.as_deref(), pattern);
        }
        // For (potential) Node.js code, also `package.json` and files without extension.
        let node = (platform(ap)? != Platform::Web).then(|| PathMatcher::single("**/package.json"));
        let include = Matcher {
            patterns: PathMatcher::new(includes.iter().map(String::as_str)),
            node,
        };

        let mut excludes = Vec::new();
        for pattern in ap.get_zero_or_more(P_EXCLUDE) {
            add_path_pattern(&mut excludes, cwd.as_deref(), pattern);
        }
        for file in ap.get_zero_or_more(P_EXCLUDE_PATH) {
            let file = absolute(Path::new(file));
            let base = file.parent().map(|p| p.to_string_lossy().into_owned());
            let bytes = crate::file_extractor::read(&file).map_err(|e| Failure::Uncaught(e.0))?;
            for pattern in String::from_utf8_lossy(&bytes).split('\n') {
                add_path_pattern(&mut excludes, base.as_deref(), pattern);
            }
        }
        let exclude = PathMatcher::new(excludes.iter().map(String::as_str));
        if ap.has(P_DEBUG_EXCLUSIONS) {
            // Java prints the outer matcher, which is the `package.json` one for Node.js code.
            let shown = include.node.as_ref().unwrap_or(&include.patterns);
            self.out.out(&format!("Inclusion patterns: {shown}"));
            self.out.out(&format!("Exclusion patterns: {exclude}"));
        }
        Ok((include, exclude))
    }

    /// Collects the files to extract under `root`, a file or directory that was named on the
    /// command line (`explicit`) or found under one. Port of `Main#collectFiles(File, boolean)`.
    fn collect_files(
        &self,
        root: &Path,
        explicit: bool,
        include: &Matcher,
        exclude: &PathMatcher,
        files: &mut Files,
    ) {
        if !root.exists() {
            self.out.err(&format!(
                "Skipping {}, which does not exist.",
                root.display()
            ));
            return;
        }
        let path = absolute(root);
        let path_str = path.to_string_lossy();
        if root.is_dir() {
            // Directories seen before (through links) are skipped.
            let canonical = std::fs::canonicalize(root).unwrap_or_else(|_| path.clone());
            if !files.seen_directories.insert(canonical) || exclude.matches(&path_str) {
                return;
            }
            match std::fs::read_dir(root) {
                Err(_) => self.out.err(&format!(
                    "Skipping {}, which cannot be listed.",
                    root.display()
                )),
                Ok(entries) => {
                    for entry in entries.filter_map(Result::ok) {
                        let child = root.join(entry.file_name());
                        self.collect_files(&child, false, include, exclude, files);
                    }
                }
            }
            return;
        }
        let included = explicit || include.matches(&path_str) && !exclude.matches(&path_str);
        if included && self.file_type(root).is_some() {
            let file = lexically_normalise(&path);
            if files.seen_files.insert(file.clone()) {
                files.files.push(file);
            }
        }
    }

    /// The type `file` is extracted as. Port of `FileExtractor#getFileType`; a file is supported
    /// (`FileExtractor#supports`) if it has one.
    fn file_type(&self, file: &Path) -> Option<FileType> {
        self.forced_type
            .or_else(|| FileType::for_file(file, self.utf8))
    }

    /// Extracts `file` unless it has been extracted already. Port of
    /// `Main#ensureFileIsExtracted`.
    fn ensure_extracted(
        &self,
        file: &Path,
        extracted: &mut HashSet<PathBuf>,
    ) -> Result<(), Failure> {
        if !extracted.insert(file.to_owned()) {
            return Ok(());
        }
        if !self.quiet {
            self.out
                .out_partial(&format!("Extracting {}...", file.display()));
        }
        let start = Instant::now();
        let job = FileJob {
            file,
            file_type: self.file_type(file),
            forced_type: self.forced_type.is_some(),
            externs: false,
        };
        let result = panic::catch_unwind(AssertUnwindSafe(|| self.pipeline.extract(&job)))
            .unwrap_or_else(|payload| {
                Err(FileError::Exception(runner::panic_message(
                    payload.as_ref(),
                )))
            });
        match result {
            Ok(_) => {}
            Err(FileError::User(message)) => return Err(user(message)),
            Err(FileError::Exception(text)) => return Err(Failure::Uncaught(text)),
            Err(FileError::OutOfMemory) => return Err(Failure::Uncaught(OUT_OF_MEMORY.to_owned())),
        }
        if !self.quiet {
            self.out
                .out(&format!(" done ({} seconds).", start.elapsed().as_secs()));
        }
        Ok(())
    }
}

/// The include matcher; for code that may be for Node.js (`node`), it also accepts
/// `package.json` and files without an extension.
struct Matcher {
    patterns: PathMatcher,
    node: Option<PathMatcher>,
}

impl Matcher {
    fn matches(&self, path: &str) -> bool {
        if let Some(package_json) = &self.node {
            let basename = path
                .rsplit(std::path::MAIN_SEPARATOR)
                .next()
                .unwrap_or(path);
            if java::extension(basename).is_empty() || package_json.matches(path) {
                return true;
            }
        }
        self.patterns.matches(path)
    }
}

/// Java `LinkedHashSet#add`.
fn add_unique(patterns: &mut Vec<String>, pattern: String) {
    if !patterns.contains(&pattern) {
        patterns.push(pattern);
    }
}

/// Port of `Main#addPathPattern`: relative patterns are relative to `base`.
fn add_path_pattern(patterns: &mut Vec<String>, base: Option<&str>, pattern: &str) {
    let pattern = trim(pattern);
    if pattern.is_empty() {
        return;
    }
    let mut pattern = match base {
        Some(base) if !is_absolute(pattern) => format!("{base}/{pattern}"),
        _ => pattern.to_owned(),
    };
    if pattern.ends_with('/') {
        pattern.pop();
    }
    add_unique(patterns, pattern);
}

/// Port of `FileUtil#isAbsolute`: a leading `/` or `\`, or a drive letter on Windows.
fn is_absolute(path: &str) -> bool {
    path.starts_with(['/', '\\']) || cfg!(windows) && path.get(1..2) == Some(":")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn javascript_next_to_typescript_is_derived() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.ts"), "").unwrap();
        assert!(is_derived_from_typescript(&dir.path().join("a.js")));
        assert!(!is_derived_from_typescript(&dir.path().join("a.jsx")));
        assert!(!is_derived_from_typescript(&dir.path().join("b.js")));
    }

    #[test]
    fn path_patterns_are_relative_to_the_base() {
        let mut patterns = Vec::new();
        add_path_pattern(&mut patterns, Some("/w"), " a/b/ ");
        add_path_pattern(&mut patterns, Some("/w"), "/abs");
        add_path_pattern(&mut patterns, Some("/w"), "  ");
        add_path_pattern(&mut patterns, None, "rel");
        // Java's `String#trim`: control characters go, Unicode spaces stay.
        add_path_pattern(&mut patterns, None, "\u{1}\u{A0}x\u{3000}\u{1F}");
        assert_eq!(patterns, ["/w/a/b", "/abs", "rel", "\u{A0}x\u{3000}"]);
    }

    #[test]
    fn node_code_includes_package_json_and_files_without_extension() {
        let node = Matcher {
            patterns: PathMatcher::new(["**/*.js"]),
            node: Some(PathMatcher::single("**/package.json")),
        };
        assert!(node.matches("/a/package.json") && node.matches("/a/bin/run"));
        assert!(node.matches("/a/x.js") && !node.matches("/a/x.json"));
        let web = Matcher { node: None, ..node };
        assert!(!web.matches("/a/package.json") && !web.matches("/a/bin/run"));
    }
}
