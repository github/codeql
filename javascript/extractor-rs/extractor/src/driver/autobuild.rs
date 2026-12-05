//! Database extraction entry point: file discovery, filters and scheduling.
//!
//! Port of `com.semmle.js.extractor.AutoBuild`. Files are found by walking the include paths,
//! classified by name and header, filtered, ordered deepest-first, and extracted in three phases:
//! HTML (whose `<script>` elements may add TypeScript snippets), TypeScript, and everything else,
//! where JavaScript files with a TypeScript file of the same name are skipped. The bundled externs
//! follow if any code was seen.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use codeql_js_trap::paths::lexically_normalise;

use super::config::{Config, ConfigError, Env, Setup};
use super::filetype::FileType;
use super::gson;
use super::java;
use super::output::Output;
use super::overlay;
use super::pipeline::Pipeline;
use super::runner::{self, DiagnosticKind, Diagnostics, FileExtractor, PlannedFile, Runner};
use super::xml;
use crate::text::Charset;

/// The `toString` of the exception that ends an extraction run (Java: a `RuntimeException` or
/// `IOException` caught by `AutoBuild#run`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunError(pub String);

/// The source files to extract, by phase, in extraction order.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub html: Vec<PlannedFile>,
    pub typescript: Vec<PlannedFile>,
    pub rest: Vec<PlannedFile>,
}

impl Plan {
    fn is_empty(&self) -> bool {
        self.html.is_empty() && self.typescript.is_empty() && self.rest.is_empty()
    }
}

/// The database extraction driver.
pub struct AutoBuild<'a> {
    pub config: Config,
    out: &'a dyn Output,
}

impl<'a> AutoBuild<'a> {
    /// Reads the configuration for planning only. Port of the `AutoBuild` constructor.
    pub fn new(env: &Env, out: &'a dyn Output) -> Result<Self, ConfigError> {
        Self::new_for(env, out, Setup::Discover)
    }

    /// Reads the configuration and, for [`Setup::Extract`], sets up the output. Port of the
    /// `AutoBuild` constructor.
    pub fn new_for(env: &Env, out: &'a dyn Output, setup: Setup) -> Result<Self, ConfigError> {
        Ok(AutoBuild {
            config: Config::from_env_for(env, out, setup)?,
            out,
        })
    }

    /// Finds, filters, orders and classifies the source files.
    ///
    /// Port of `AutoBuild#extractSource` up to the extraction of the first file. The TypeScript
    /// dependency installation and its package scan are not ported: TypeScript is only parsed.
    pub fn plan(&self) -> Result<Plan, RunError> {
        let config = &self.config;
        // Port of `AutoBuild#mkExtractorConfig`, which validates these settings.
        config.source_type().map_err(RunError)?;
        let utf8 = config.default_encoding().map_err(RunError)? == Charset::UTF_8;

        let (mut files, tsconfigs) = self.find_files(utf8)?;
        if let Some(changes) = &config.overlay_changes
            && let Some(changes) = overlay::read_changes(changes).map_err(RunError)?
        {
            let cwd =
                std::env::current_dir().map_err(|e| RunError(format!("java.io.IOError: {e}")))?;
            overlay::retain_changed(&mut files, &changes, &cwd, self.out);
        }
        files.retain(|f| !self.is_file_too_large(f));
        files.sort_by(|a, b| path_ordering(a, b));
        // Exclude the output directories of `tsconfig.json` files.
        // Java: `f.startsWith(dir)` for each output directory, which ignores case on Windows.
        let out_dirs: HashSet<PathBuf> = tsconfigs
            .iter()
            .filter_map(|tsconfig| self.out_dir(tsconfig))
            .collect();
        files.retain(|f| !fold_case(f).ancestors().any(|dir| out_dirs.contains(dir)));

        let planned: Vec<PlannedFile> = files
            .into_iter()
            .map(|path| {
                let (file_type, forced_type) = self.file_type(&path, utf8);
                PlannedFile {
                    path,
                    file_type,
                    forced_type,
                }
            })
            .collect();
        // Port of `AutoBuild#hasTypeScriptFiles`: by extension only, as files with a bad header
        // are already left out.
        let has_typescript = planned
            .iter()
            .any(|f| FileType::for_file_extension(&f.path) == Some(FileType::TypeScript));
        let of_type = |t| -> Vec<PlannedFile> {
            planned
                .iter()
                .filter(|f| f.file_type == Some(t))
                .cloned()
                .collect()
        };
        let mut plan = Plan {
            html: of_type(FileType::Html),
            typescript: of_type(FileType::TypeScript),
            rest: Vec::new(),
        };
        let mut extracted: HashSet<&Path> = plan
            .html
            .iter()
            .chain(&plan.typescript)
            .map(|f| f.path.as_path())
            .collect();
        for file in &planned {
            if extracted.contains(file.path.as_path())
                || has_typescript && is_derived_from_typescript(&file.path, &extracted)
            {
                continue;
            }
            extracted.insert(&file.path);
            plan.rest.push(file.clone());
        }
        Ok(plan)
    }

    /// The bundled externs, `*.js` under `<dist>/tools/data/externs`, in directory order.
    ///
    /// Port of the walk in `AutoBuild#extractExterns`.
    pub fn externs(&self) -> Result<Vec<PlannedFile>, RunError> {
        let root = self.config.dist.join("tools").join("data").join("externs");
        let mut externs = Vec::new();
        walk(&root, &mut |path, file_type| {
            if !file_type.is_dir() && java::extension(&java::file_name(path)) == ".js" {
                externs.push(PlannedFile {
                    path: path.to_owned(),
                    file_type: FileType::for_file(path, true),
                    forced_type: false,
                });
            }
            Ok(true)
        })?;
        Ok(externs)
    }

    /// Extracts the project and returns the exit status. The configuration must have been set up
    /// for [`Setup::Extract`].
    ///
    /// Port of `AutoBuild#run`. A failure to extract a file exits the process (see [`Runner`]).
    pub fn run(&self) -> i32 {
        self.run_on_large_stack(None)
    }

    /// Like [`AutoBuild::run`], with another per-file extractor.
    pub fn run_with(&self, extractor: &dyn FileExtractor) -> i32 {
        self.run_on_large_stack(Some(extractor))
    }

    fn run_on_large_stack(&self, extractor: Option<&dyn FileExtractor>) -> i32 {
        runner::on_large_stack(|| self.run_on_this_thread(extractor)).unwrap_or_else(|e| {
            self.out.err(&e.to_string());
            1
        })
    }

    fn run_on_this_thread(&self, extractor: Option<&dyn FileExtractor>) -> i32 {
        let config = &self.config;
        let diagnostics = Diagnostics::new(config.diagnostic_dir.clone());
        let runner = match Runner::new(
            config.threads(),
            self.out,
            &diagnostics,
            &config.src,
            config.github_actions,
        ) {
            Ok(runner) => runner,
            Err(e) => {
                self.out.err(&e.to_string());
                return 1;
            }
        };
        let result = (|| {
            let plan = self.plan()?;
            let pipeline;
            let extractor = if let Some(extractor) = extractor {
                extractor
            } else {
                pipeline = Pipeline::new(config, self.out).map_err(RunError)?;
                &pipeline as &dyn FileExtractor
            };
            runner.extract_concurrently(&plan.html, false, extractor);
            // Java extracts TypeScript on its main thread, one file at a time, for its single
            // Node.js parser process; the files are independent, so here they run on the pool.
            runner.extract_concurrently(
                &self.typescript_phase(plan.typescript, extractor),
                false,
                extractor,
            );
            runner.extract_concurrently(&plan.rest, false, extractor);
            if runner.seen_code() && !config.is_overlay_change_mode() {
                extractor.prepare_externs().map_err(RunError)?;
                runner.extract_concurrently(&self.externs()?, true, extractor);
            }
            xml::extract_xml(config, self.out)?;
            if let Some(file) = &config.overlay_base_metadata_out {
                overlay::write_metadata(file).map_err(RunError)?;
            }
            Ok(())
        })();
        let status = result.err().map(|error| self.fail(&diagnostics, &error));
        if let Some(status) = self.close(&diagnostics).or(status) {
            return status;
        }

        // Fail extraction if no relevant files were found (all files count for Actions).
        let seen_relevant_files = if config.actions_extractor {
            runner.seen_files()
        } else {
            runner.seen_code()
        };
        if !seen_relevant_files {
            self.out.err(if runner.seen_files() {
                "Only found JavaScript or TypeScript files that were empty or contained syntax errors."
            } else {
                "No JavaScript or TypeScript code found."
            });
            // Deleting the source archive makes finalization detect that no code was seen, so that
            // no overlay-base database without externs is produced.
            let Some(wip) = &config.wip_database else {
                self.out
                    .err("Exception in thread \"main\" java.lang.NullPointerException");
                return 1;
            };
            if let Err(e) = remove_tree(&Path::new(wip).join("src")) {
                self.out
                    .err(&format!("com.semmle.util.exception.MultiIOException: {e}"));
                return 1;
            }
        }
        0
    }

    /// The TypeScript files to extract after the HTML files: `files`, then the TypeScript
    /// scripts that HTML extraction set aside as virtual files.
    ///
    /// Port of the file selection in `AutoBuild#extractTypeScript`.
    fn typescript_phase(
        &self,
        mut files: Vec<PlannedFile>,
        extractor: &dyn FileExtractor,
    ) -> Vec<PlannedFile> {
        let utf8 = self.config.default_encoding() == Ok(Charset::UTF_8);
        for path in extractor.typescript_snippets() {
            if FileType::for_file_extension(&path) == Some(FileType::TypeScript) {
                let (file_type, forced_type) = self.file_type(&path, utf8);
                files.push(PlannedFile {
                    path,
                    file_type,
                    forced_type,
                });
            }
        }
        files
    }

    /// Reports an exception that ends the run and returns the exit status. Port of the
    /// `catch (RuntimeException | IOException e)` in `AutoBuild#run`.
    fn fail(&self, diagnostics: &Diagnostics, RunError(exception): &RunError) -> i32 {
        let message: Vec<u16> = format!("Internal error: {exception}")
            .encode_utf16()
            .collect();
        let _ = diagnostics.write(self.out, &message, DiagnosticKind::InternalError, None);
        self.out.err(exception);
        1
    }

    /// The exit status if closing the diagnostics fails. Port of the `finally` block of
    /// `AutoBuild#run`.
    fn close(&self, diagnostics: &Diagnostics) -> Option<i32> {
        diagnostics.has_missing_writer().then(|| {
            self.out
                .err("Exception in thread \"main\" java.lang.NullPointerException");
            1
        })
    }

    /// Walks the include paths for supported files that pass the filters, and `tsconfig.json`
    /// files, in walk order.
    ///
    /// Port of `AutoBuild#findFilesToExtract`.
    fn find_files(&self, utf8: bool) -> Result<(Vec<PathBuf>, Vec<PathBuf>), RunError> {
        let config = &self.config;
        let mut files = Vec::new();
        let mut seen = HashSet::new();
        let mut tsconfigs = Vec::new();
        for root in &config.includes {
            walk(root, &mut |path, file_type| {
                let is_root = path == root.as_path();
                if file_type.is_dir() {
                    // Port of `preVisitDirectory`. An include that is also excluded is walked:
                    // the more specific path wins, and an include wins a tie.
                    if !is_root
                        && (config.excludes.contains(path) || is_skipped_hidden_directory(path))
                    {
                        return Ok(false);
                    }
                    return Ok(!path.join("codeql-database.yml").exists());
                }
                // Port of `visitFile`; symbolic links and special files are skipped.
                if !file_type.is_file() || !is_root && config.excludes.contains(path) {
                    return Ok(false);
                }
                // Java checks the filters last; checking them first saves reading the headers of
                // excluded files and does not change the result.
                if !self.is_file_included(path) {
                    return Ok(false);
                }
                let name = java::file_name(path);
                let supported = FileType::for_file(path, utf8).is_some()
                    || config
                        .file_types
                        .iter()
                        .any(|(extension, _)| extension == java::extension(&name));
                if supported && seen.insert(path.to_owned()) {
                    files.push(path.to_owned());
                }
                if treat_as_tsconfig(&name) && !config.excludes.contains(path) {
                    tsconfigs.push(path.to_owned());
                }
                Ok(false)
            })?;
        }
        Ok((files, tsconfigs))
    }

    /// Port of `isFileIncluded` in `AutoBuild#findFilesToExtract`.
    fn is_file_included(&self, path: &Path) -> bool {
        let mut path = path.to_string_lossy().replace('\\', "/");
        if !path.starts_with('/') {
            path.insert(0, '/');
        }
        self.config.filters.include_file(&path)
    }

    /// The type a file is extracted as, and whether it was set with `LGTM_INDEX_FILETYPES`.
    ///
    /// Port of `AutoBuild.FileExtractors#fileType`.
    fn file_type(&self, path: &Path, utf8: bool) -> (Option<FileType>, bool) {
        let name = java::file_name(path);
        let extension = java::extension(&name);
        match self.config.file_types.iter().find(|(e, _)| e == extension) {
            Some((_, file_type)) => (Some(*file_type), true),
            None => (FileType::for_file(path, utf8), false),
        }
    }

    /// Port of `AutoBuild#isFileTooLarge`.
    fn is_file_too_large(&self, path: &Path) -> bool {
        let size = fs::metadata(path).map_or(0, |m| m.len());
        let limit = self.config.max_file_size_mb;
        if size > 1_000_000 * u64::try_from(limit).unwrap_or(0) {
            self.out.err(&format!(
                "Skipping {} because it is too large ({} MB). The limit is {limit} MB.",
                path.display(),
                java::format_megabytes(size)
            ));
            return true;
        }
        false
    }

    /// The case-folded `compilerOptions.outDir` of a `tsconfig.json` file, if it is a proper
    /// subdirectory of the source root. Malformed files are ignored.
    ///
    /// Port of the `outDir` collection in `AutoBuild#extractSource`.
    fn out_dir(&self, tsconfig: &Path) -> Option<PathBuf> {
        let text = decode_with_bom(&fs::read(tsconfig).ok()?);
        let out_dir = gson::tsconfig_out_dir(&text)?;
        if out_dir.contains('\0') {
            return None; // Java: `InvalidPathException`
        }
        let dir = lexically_normalise(&tsconfig.parent()?.join(java_path(&out_dir)));
        let dir = fold_case(&dir).into_owned();
        let src = fold_case(&self.config.src);
        // Only proper subdirectories of the source root: an `outDir` at or above it would
        // exclude all code.
        (dir.starts_with(&src) && dir != src).then_some(dir)
    }
}

/// Extracts the source root into the database named by the environment and returns the exit
/// status. Port of `AutoBuild#main`.
pub fn autobuild(env: &Env, out: &dyn Output) -> i32 {
    match AutoBuild::new_for(env, out, Setup::Extract) {
        Ok(autobuild) => autobuild.run(),
        Err(e) => {
            e.report(out);
            1
        }
    }
}

/// Plans the extraction and prints the plan instead of extracting.
///
/// Prints one `phase<TAB>type<TAB>path` line per file, in extraction order (with a single
/// thread), and the messages and errors Java prints around it. The plan is static: it lacks the
/// TypeScript scripts of HTML files, which only extraction finds, and lists the externs if any
/// source file is planned, whereas extraction extracts them only if it saw code. Nothing is
/// written to the database.
///
/// Returns the exit status.
pub fn discover_only(env: &Env, out: &dyn Output) -> i32 {
    let autobuild = match AutoBuild::new(env, out) {
        Ok(autobuild) => autobuild,
        Err(e) => {
            e.report(out);
            return 1;
        }
    };
    let config = &autobuild.config;
    let diagnostics = Diagnostics::new(config.diagnostic_dir.clone());
    let threads = config.threads();
    out.out(&if threads > 1 {
        format!("Parallel extraction with {threads} threads.")
    } else {
        "Single-threaded extraction.".to_owned()
    });
    let print = |phase: &str, files: &[PlannedFile]| {
        for f in files {
            let file_type = f
                .file_type
                .map_or_else(|| "null".to_owned(), |t| t.to_string());
            out.out(&format!("{phase}\t{file_type}\t{}", f.path.display()));
        }
    };
    let plan = match autobuild.plan() {
        Ok(plan) => plan,
        Err(e) => {
            let status = autobuild.fail(&diagnostics, &e);
            return autobuild.close(&diagnostics).unwrap_or(status);
        }
    };
    print("html", &plan.html);
    print("typescript", &plan.typescript);
    print("rest", &plan.rest);
    if plan.is_empty() {
        out.err("No JavaScript or TypeScript code found.");
        if config.wip_database.is_none() {
            out.err("Exception in thread \"main\" java.lang.NullPointerException");
            return 1;
        }
    } else if !config.is_overlay_change_mode() {
        match autobuild.externs() {
            Ok(externs) => print("externs", &externs),
            Err(e) => {
                let status = autobuild.fail(&diagnostics, &e);
                return autobuild.close(&diagnostics).unwrap_or(status);
            }
        }
    }
    0
}

/// Walks the tree at `root` depth-first in directory order, like `Files#walkFileTree` (without
/// following symbolic links). `visit` is called for every entry with its type; for a directory,
/// it returns whether to descend. Errors reading an entry or a directory end the walk with the
/// exception Java's `SimpleFileVisitor` rethrows.
fn walk(
    root: &Path,
    visit: &mut dyn FnMut(&Path, fs::FileType) -> Result<bool, RunError>,
) -> Result<(), RunError> {
    let io_error = |path: &Path, e: std::io::Error| RunError(java::io_exception(path, &e));
    let mut open = |path: &Path, file_type: fs::FileType, stack: &mut Vec<fs::ReadDir>| {
        if !file_type.is_dir() {
            return visit(path, file_type).map(drop);
        }
        // Java opens the directory before `preVisitDirectory`, so an unreadable directory fails
        // even if it would be skipped.
        let entries = fs::read_dir(path).map_err(|e| io_error(path, e))?;
        if visit(path, file_type)? {
            stack.push(entries);
        }
        Ok(())
    };
    let mut stack = Vec::new();
    let root_type = fs::symlink_metadata(root)
        .map_err(|e| io_error(root, e))?
        .file_type();
    open(root, root_type, &mut stack)?;
    while let Some(entries) = stack.last_mut() {
        let Some(entry) = entries.next() else {
            stack.pop();
            continue;
        };
        let entry = entry.map_err(|e| io_error(root, e))?;
        let path = entry.path();
        let file_type = entry.file_type().map_err(|e| io_error(&path, e))?;
        open(&path, file_type, &mut stack)?;
    }
    Ok(())
}

/// Whether `dir` is a hidden directory other than `.github` (which may hold relevant YAML).
/// Port of `isSkippedHiddenDirectory` in `AutoBuild#findFilesToExtract`.
fn is_skipped_hidden_directory(dir: &Path) -> bool {
    is_hidden(dir) && java::file_name(dir) != ".github"
}

/// Java `File#isHidden`: on Unix, a name starting with a dot; on Windows, the hidden attribute.
fn is_hidden(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_HIDDEN: u32 = 2;
        fs::metadata(path).is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0)
    }
    #[cfg(not(windows))]
    {
        java::file_name(path).starts_with('.')
    }
}

/// Port of `AutoBuild#treatAsTSConfig`.
#[allow(clippy::case_sensitive_file_extension_comparisons)]
fn treat_as_tsconfig(name: &str) -> bool {
    name.contains("tsconfig.") && name.ends_with(".json")
}

/// The extraction order: deeper paths first, then by path (Java `AutoBuild.PATH_ORDERING`,
/// comparing path bytes as `UnixPath#compareTo` does).
pub(crate) fn path_ordering(a: &Path, b: &Path) -> Ordering {
    java::name_count(b)
        .cmp(&java::name_count(a))
        .then_with(|| a.as_os_str().cmp(b.as_os_str()))
}

/// `path` with its case folded where Java's `Path` comparisons ignore case (Windows), else
/// `path` itself.
fn fold_case(path: &Path) -> Cow<'_, Path> {
    if cfg!(windows) {
        Cow::Owned(path.to_string_lossy().to_lowercase().into())
    } else {
        Cow::Borrowed(path)
    }
}

/// Whether `path` is a JavaScript file whose TypeScript counterpart (same directory and stem)
/// has been extracted. Port of `AutoBuild#isFileDerivedFromTypeScriptFile`.
fn is_derived_from_typescript(path: &Path, extracted: &HashSet<&Path>) -> bool {
    let name = java::file_name(path);
    if ![".js", ".cjs", ".mjs", ".jsx", ".cjsx", ".mjsx"]
        .iter()
        .any(|e| name.ends_with(e))
    {
        return false;
    }
    let stem = name
        .rfind('.')
        .map_or_else(|| name.as_ref(), |dot| &name[..dot]);
    let Some(dir) = path.parent() else {
        return false;
    };
    FileType::TypeScript
        .extensions()
        .iter()
        .any(|ext| extracted.contains(dir.join(format!("{stem}{ext}")).as_path()))
}

/// Text read like `WholeIO#read`: UTF-8, unless a byte order mark says UTF-16. Malformed input
/// becomes U+FFFD.
fn decode_with_bom(bytes: &[u8]) -> String {
    let utf16 = |bytes: &[u8], unit: fn([u8; 2]) -> u16| {
        let (units, rest) = bytes.as_chunks::<2>();
        let mut text =
            String::from_utf16_lossy(&units.iter().map(|&c| unit(c)).collect::<Vec<_>>());
        let odd = !rest.is_empty();
        if odd {
            text.push(char::REPLACEMENT_CHARACTER);
        }
        text
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// A path string as `Paths#get` parses it.
fn java_path(s: &str) -> PathBuf {
    PathBuf::from(codeql_js_trap::paths::java_file_path(s))
}

/// Deletes a file or directory tree; a missing one is fine. Port of
/// `FileUtil8#recursiveDelete` as used by `AutoBuild#run`.
fn remove_tree(path: &Path) -> std::io::Result<()> {
    let result = match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) => Err(e),
    };
    match result {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_typescript_snippets_after_html_files() {
        use std::sync::Mutex;

        use super::super::runner::{FileJob, FileOutcome};
        use crate::extract::FileError;

        /// Records the files it extracts; extracting an HTML file sets aside a snippet.
        struct Recorder {
            snippet: PathBuf,
            extracted: Mutex<Vec<(PathBuf, Option<FileType>)>>,
        }

        impl FileExtractor for Recorder {
            fn extract(&self, job: &FileJob<'_>) -> Result<FileOutcome, FileError> {
                if job.file_type == Some(FileType::Html) {
                    fs::write(&self.snippet, "let x;").unwrap();
                }
                let mut extracted = self.extracted.lock().unwrap();
                extracted.push((job.file.to_owned(), job.file_type));
                Ok(FileOutcome::Cached)
            }

            fn typescript_snippets(&self) -> Vec<PathBuf> {
                vec![self.snippet.clone()]
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let root = codeql_js_trap::paths::real_path(dir.path()).unwrap();
        let (src, scratch) = (root.join("src"), root.join("scratch"));
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&scratch).unwrap();
        fs::create_dir_all(root.join("dist/tools/data/externs")).unwrap();
        fs::write(src.join("a.ts"), "let a;").unwrap();
        fs::write(src.join("b.html"), "<p></p>").unwrap();
        fs::write(src.join("c.js"), "let c;").unwrap();
        let env = Env::from_map(
            [
                ("LGTM_SRC", &src),
                ("SEMMLE_DIST", &root.join("dist")),
                ("CODEQL_EXTRACTOR_JAVASCRIPT_SCRATCH_DIR", &scratch),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_string_lossy().into_owned()))
            .collect(),
        );
        let out = super::super::output::CapturedOutput::default();
        let autobuild = AutoBuild::new(&env, &out).unwrap();
        let recorder = Recorder {
            snippet: scratch.join("b.html.snippet.1.1.ts"),
            extracted: Mutex::default(),
        };
        assert_eq!(autobuild.run_with(&recorder), 0);
        let ts = Some(FileType::TypeScript);
        assert_eq!(
            recorder.extracted.into_inner().unwrap(),
            [
                (src.join("b.html"), Some(FileType::Html)),
                (src.join("a.ts"), ts),
                (recorder.snippet, ts),
                (src.join("c.js"), Some(FileType::Js)),
            ]
        );
    }

    #[test]
    fn orders_deepest_first_then_by_path() {
        let mut paths = vec![
            PathBuf::from("/s/b.js"),
            PathBuf::from("/s/a/z.js"),
            PathBuf::from("/s/a.js"),
            PathBuf::from("/s/a/b/c.js"),
            PathBuf::from("/s/B.js"),
        ];
        paths.sort_by(|a, b| path_ordering(a, b));
        assert_eq!(
            paths,
            ["/s/a/b/c.js", "/s/a/z.js", "/s/B.js", "/s/a.js", "/s/b.js"].map(PathBuf::from)
        );
    }

    #[test]
    fn derived_javascript_files() {
        let ts = PathBuf::from("/s/a.ts");
        let tsx = PathBuf::from("/s/b.tsx");
        let extracted: HashSet<&Path> = [ts.as_path(), tsx.as_path()].into();
        assert!(is_derived_from_typescript(Path::new("/s/a.js"), &extracted));
        assert!(is_derived_from_typescript(
            Path::new("/s/b.mjsx"),
            &extracted
        ));
        assert!(!is_derived_from_typescript(
            Path::new("/s/a.json"),
            &extracted
        ));
        assert!(!is_derived_from_typescript(
            Path::new("/s/c.js"),
            &extracted
        ));
        assert!(!is_derived_from_typescript(
            Path::new("/t/a.js"),
            &extracted
        ));
        assert!(!is_derived_from_typescript(
            Path::new("/s/a.JS"),
            &extracted
        ));
    }

    #[test]
    fn decodes_byte_order_marks() {
        assert_eq!(decode_with_bom(b"\xEF\xBB\xBFa"), "a");
        assert_eq!(decode_with_bom(b"\xFF\xFEa\x00"), "a");
        assert_eq!(decode_with_bom(b"\xFE\xFF\x00a\x00"), "a\u{FFFD}");
        assert_eq!(decode_with_bom(b"a\xFF"), "a\u{FFFD}");
    }
}
