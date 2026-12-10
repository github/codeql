//! The standalone extractor, which `codeql test run` runs on the files of a test directory.
//!
//! Port of `com.semmle.js.extractor.Main`: command-line options instead of `AutoBuild`'s
//! environment, explicitly named files and directories instead of a source root, the output
//! directories of `TRAP_FOLDER`/`SOURCE_ARCHIVE` (or the `CODEQL_EXTRACTOR_JAVASCRIPT_*`
//! variables), and no diagnostics: a failure ends the process. Files are extracted one by one with
//! the driver's per-file pipeline.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::time::Instant;

use codeql_js_java::string::trim;
use codeql_js_parser::jcorn::SourceType;
use codeql_js_trap::paths::{absolute, lexically_normalise};

use super::args::{ArgsError, ArgsParser, Flag};
use super::autobuild::path_ordering;
use super::config::{self, ConfigError, Env, add_unique};
use super::filetype::FileType;
use super::java;
use super::output::Output;
use super::path_matcher::PathMatcher;
use super::pipeline::Pipeline;
use super::runner::{self, FileExtractor};
use super::trapcache::TrapCache;
use crate::extract::FileError;
use crate::extract::ast::Platform;
use crate::extract::config::ExtractorConfig;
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
            out.err(&e);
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
    let mut ap = ArgsParser::new(args, FLAGS)?;
    let parsed = ap.parse();
    // SLF4J logs the deprecation warnings while the arguments are parsed.
    for warning in ap.warnings() {
        out.out(&format!(
            "{} [main] WARN com.semmle.util.process.ArgsParser -- {warning}",
            codeql_js_trap::diagnostics::log_time()
        ));
    }
    parsed?;

    let (config, forced_type) = parse_js_options(&ap, env)?;
    let trap_cache = TrapCache::from_options(env)?;
    let utf8 = config.default_encoding == Charset::UTF_8;
    let pipeline = Pipeline::with_config(out, &output, trap_cache.as_ref(), config);
    let main = Main {
        out,
        pipeline: &pipeline,
        forced_type,
        utf8,
        quiet: ap.has(P_QUIET),
    };
    let (include, exclude) = main.matchers(&ap)?;
    let mut files = Files::default();
    for root in ap.get_one_or_more_files()? {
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
const FLAGS: &[Flag] = &[
    Flag::deprecated(
        P_ECMA_VERSION,
        Some("--ecma-version"),
        true,
        "Files are now always extracted as ECMAScript 2017.",
    ),
    Flag::repeatable(
        P_EXCLUDE,
        "Do not extract files matching the given filename pattern.",
    ),
    Flag::repeatable(P_EXCLUDE_PATH, ""),
    Flag::new(
        P_EXPERIMENTAL,
        false,
        "Enable experimental support for pending ECMAScript proposals (public class fields, \
         function.sent, decorators, export extensions, function bind, parameter-less catch, dynamic \
         import, numeric separators, bigints, top-level await), as well as other language \
         extensions (E4X, JScript, Mozilla and v8-specific extensions) and full HTML extraction.",
    ),
    Flag::new(
        P_EXTERNS,
        false,
        "Extract the given JavaScript files as Closure-style externs.",
    ),
    Flag::new(
        P_EXTRACT_PROGRAM_TEXT,
        false,
        "Extract a representation of the textual content of the program (in addition to its \
         syntactic structure).",
    ),
    Flag::new(
        P_FILE_TYPE,
        true,
        "Assume all files to be of the given type, regardless of extension; the type must be one \
         of HTML, JS, JSON, TYPESCRIPT, YAML.",
    ),
    Flag::new(P_HELP, false, "Display this help."),
    Flag::new(
        P_HTML,
        true,
        "Control extraction of HTML files: 'scripts' extracts JavaScript code embedded inside \
         HTML, but not the HTML itself; 'elements' additionally extracts HTML elements and their \
         attributes, as well as HTML comments, but not textual content (default); 'all' extracts \
         elements, embedded scripts, comments and text.",
    ),
    Flag::repeatable(
        P_INCLUDE,
        "Extract files matching the given filename pattern (in addition to HTML and JavaScript \
         files).",
    ),
    Flag::deprecated(P_JSCRIPT, None, false, "Use '--experimental' instead."),
    Flag::deprecated(
        P_MOZ_EXTENSIONS,
        Some("--moz-extensions"),
        false,
        "Use '--experimental' instead.",
    ),
    Flag::deprecated(P_NODEJS, None, false, "Use '--platform node' instead."),
    Flag::new(
        P_PLATFORM,
        true,
        "Extract the given JavaScript files as code for the given platform: 'node' extracts them \
         as Node.js modules; 'web' as plain JavaScript files; 'auto' uses heuristics to \
         automatically detect Node.js modules and extracts everything else as plain JavaScript \
         files. The default is 'auto'.",
    ),
    Flag::new(P_QUIET, false, "Produce less output."),
    Flag::new(
        P_SOURCE_TYPE,
        true,
        "The source type to use; must be one of 'script', 'module' or 'auto'. The default is \
         'auto'.",
    ),
    Flag::new(P_TOLERATE_PARSE_ERRORS, false, ""),
    Flag::new(
        P_ABORT_ON_PARSE_ERRORS,
        false,
        "Abort extraction if a parse error is encountered.",
    ),
    Flag::new(
        P_DEFAULT_ENCODING,
        true,
        "The encoding to use; default is UTF-8.",
    ),
    Flag::new(P_TYPESCRIPT, false, "Enable basic TypesScript support."),
    Flag::new(
        P_TYPESCRIPT_FULL,
        false,
        "Enable full TypeScript support with static type information.",
    ),
    Flag::new(
        P_TYPESCRIPT_RAM,
        true,
        "Ignored; formerly the memory limit of the Node.js process running the TypeScript parser.",
    ),
    Flag::new(P_DEBUG_EXCLUSIONS, false, ""),
];

/// The extractor configuration, the type forced on all files (`--file-type`), and the virtual
/// source root for the TypeScript scripts of HTML files. Port of `Main#parseJSOptions`.
fn parse_js_options(
    ap: &ArgsParser,
    env: &Env,
) -> Result<(ExtractorConfig, Option<FileType>), Failure> {
    let experimental = ap.has(P_EXPERIMENTAL) || ap.has(P_JSCRIPT) || ap.has(P_MOZ_EXTENSIONS);
    let mut config = ExtractorConfig::new(experimental);
    config.externs = ap.has(P_EXTERNS);
    config.platform = platform(ap)?;
    config.parser.tolerate_parse_errors =
        ap.has(P_TOLERATE_PARSE_ERRORS) || !ap.has(P_ABORT_ON_PARSE_ERRORS);
    let default_handling = if ap.has(P_EXPERIMENTAL) {
        HtmlHandling::All
    } else {
        HtmlHandling::Elements
    };
    config.html_handling = ap.get_enum(P_HTML, default_handling, |name| match name {
        "NONE" => Some(HtmlHandling::None),
        "ELEMENTS" => Some(HtmlHandling::Elements),
        "ALL" => Some(HtmlHandling::All),
        _ => None,
    })?;
    let forced_type = (ap.get(P_FILE_TYPE))
        .map(|name| {
            FileType::from_name(&name.to_uppercase())
                .ok_or_else(|| ap.error(&format!("Invalid file type {name}")))
        })
        .transpose()?;
    config.source_type = ap.get_enum(P_SOURCE_TYPE, SourceType::Auto, SourceType::from_name)?;
    config.extract_lines = ap.has(P_EXTRACT_PROGRAM_TEXT);
    if let Some(name) = ap.get(P_DEFAULT_ENCODING) {
        config.default_encoding = config::charset(name).map_err(user)?;
    }
    // The legacy extractor has no source root or scratch directory; the source root is inferred
    // from the files to extract and the scratch directory is in the database.
    config.virtual_source_root = match env.get_non_empty("ODASA_DB") {
        None => VirtualSourceRoot::default(),
        Some(db) => VirtualSourceRoot::new(
            Some(infer_source_root(&ap.get_one_or_more_files()?)?),
            Some(PathBuf::from(codeql_js_trap::paths::java_file_path(&db)).join("working")),
        ),
    };
    Ok((config, forced_type))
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
/// `Main#inferSourceRoot`, which drops the root of the path when it shortens it (`Path#subpath`),
/// and fails if the parents share no first name.
fn infer_source_root(files: &[PathBuf]) -> Result<PathBuf, Failure> {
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
    // Java compares the names with `Path#equals`, which ignores case on Windows.
    let key = |n: &std::ffi::OsString| java::fold_case(Path::new(n)).into_owned();
    let mut root = parent(&files[0]);
    for file in files {
        let (root_names, path_names) = (names(&root), names(&parent(file)));
        if let Some(i) =
            (0..root_names.len()).find(|&i| path_names.get(i).map(key) != Some(key(&root_names[i])))
        {
            if i == 0 {
                return Err(Failure::Uncaught(
                    "java.lang.IllegalArgumentException".to_owned(),
                ));
            }
            root = root_names[..i].iter().collect();
        }
    }
    Ok(root)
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
            let bytes =
                super::pipeline::read(&file).map_err(|e| Failure::Uncaught(e.to_string()))?;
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
        let result =
            runner::catch_panic(|| self.pipeline.extract(file, self.file_type(file), false));
        match result.map_err(FileError::Exception).flatten() {
            Ok(_) => {}
            Err(FileError::User(message)) => return Err(user(message)),
            Err(e) => return Err(Failure::Uncaught(e.to_string())),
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
    fn infers_the_source_root_like_java() {
        let drive = if cfg!(windows) { "C:" } else { "" };
        let root = |files: &[&str]| {
            infer_source_root(
                &files
                    .iter()
                    .map(|f| format!("{drive}{f}").into())
                    .collect::<Vec<_>>(),
            )
        };
        // `Path#subpath` drops the root.
        assert_eq!(root(&["/a/b/x.js", "/a/c/y.js"]), Ok(PathBuf::from("a")));
        // Java's `subpath(0, 0)`.
        let error = Err(Failure::Uncaught(
            "java.lang.IllegalArgumentException".to_owned(),
        ));
        assert_eq!(root(&["/a/x.js", "/b/y.js"]), error);
        assert_eq!(root(&["/a/x.js", "/y.js"]), error);
        // A root without names is never shortened.
        let top = PathBuf::from(format!("{drive}/"));
        assert_eq!(root(&["/y.js", "/a/x.js"]), Ok(top));
    }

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
