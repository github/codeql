//! Extraction of JavaScript and TypeScript files and snippets.
//!
//! Port of `com.semmle.js.extractor.ScriptExtractor`, `TypeScriptExtractor` and `JSExtractor`
//! (with `ES2015Detector`), and of `FileExtractor#extractContents` for these two file types
//! ([`write_trap`]).
//!
//! A file goes through the extractors in Java's order, which fixes the TRAP labels: the scope
//! manager (global scope), the top-level label, comments, lines, tokens, `JSDoc`, the AST, the
//! CFG, parse errors and the `is_externs`/`is_nodejs` flags. Parsers are supplied by the caller
//! ([`JsParser`], [`TsParser`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use codeql_js_ast::{ParseError, ParseResult};
use codeql_js_java::exception::{OUT_OF_MEMORY, STACK_OVERFLOW};
use codeql_js_parser::jcorn;
use codeql_js_trap::{Label, LocationManager, TrapWriter, Value};

use crate::data::json;
use crate::driver::{gson, java};
use crate::extract::ast::{
    AstExtractor, AstHooks, AstOutput, ExtractError, NodeLabels, Platform, SourceType,
    TopLevelKind, add_default_constructors, looks_like_es2015, resolve_platform,
};
use crate::extract::cfg::CfgExtractor;
use crate::extract::jsdoc;
use crate::extract::lexical::{LexicalExtractor, ParseResultInfo};
use crate::extract::metrics::{ExtractionMetrics, ExtractionPhase};
use crate::extract::scope::{FileKind, ScopeManager};
use crate::extract::textual::{TextualExtractor, utf16_len};
use codeql_js_java::chars::is_non_spacing_mark;

/// The settings of `com.semmle.js.extractor.ExtractorConfig` that JavaScript and TypeScript
/// extraction reads (the parser settings belong to the [`JsParser`]).
#[derive(Clone, Debug)]
pub struct JsConfig {
    /// The configured source type; `Auto` lets the extractor decide per file.
    pub source_type: SourceType,
    pub platform: Platform,
    /// The `ExtractorConfig.ECMAVersion` year or edition, e.g. 2024.
    pub ecma_version: u32,
    pub externs: bool,
    pub tolerate_parse_errors: bool,
    pub allow_minified: bool,
    /// Whether to emit `lines` tuples.
    pub extract_lines: bool,
}

impl JsConfig {
    /// The defaults of Java's `new ExtractorConfig(experimental)`, as used by `AutoBuild`
    /// (`experimental = true`) and `Main` without `--experimental`.
    pub fn new(experimental: bool) -> Self {
        JsConfig {
            source_type: SourceType::Auto,
            platform: Platform::Auto,
            ecma_version: if experimental { 2024 } else { 2019 },
            externs: false,
            tolerate_parse_errors: true,
            allow_minified: false,
            extract_lines: false,
        }
    }
}

/// The JavaScript parser, configured with the extractor's parser settings.
///
/// Java: `JSParser#parse(config, sourceType, extension, source, metrics)`, i.e. jcorn through
/// `JcornWrapper`. A syntax error is a result without an AST; an error is an exception that fails
/// the file.
pub trait JsParser {
    fn parse(
        &self,
        source: &str,
        source_type: SourceType,
        extension: &str,
    ) -> Result<ParseResult, FileError>;
}

impl<F: Fn(&str, SourceType, &str) -> Result<ParseResult, FileError>> JsParser for F {
    fn parse(
        &self,
        source: &str,
        source_type: SourceType,
        extension: &str,
    ) -> Result<ParseResult, FileError> {
        self(source, source_type, extension)
    }
}

/// The jcorn parser (Java's `JcornWrapper`) as a [`JsParser`].
///
/// It must run on a thread with at least [`jcorn::STACK_SIZE`] bytes of stack.
pub struct Jcorn(pub jcorn::Config);

impl JsParser for Jcorn {
    fn parse(
        &self,
        source: &str,
        source_type: SourceType,
        extension: &str,
    ) -> Result<ParseResult, FileError> {
        let source_type = match source_type {
            SourceType::Script => jcorn::SourceType::Script,
            SourceType::Module => jcorn::SourceType::Module,
            SourceType::ClosureModule => jcorn::SourceType::ClosureModule,
            SourceType::CommonJsModule => jcorn::SourceType::CommonjsModule,
            SourceType::AngularStyleTemplate => jcorn::SourceType::AngularStyleTemplate,
            SourceType::Auto => jcorn::SourceType::Auto,
        };
        jcorn::parse(&self.0, source_type, extension, source.into())
            .map_err(|crash| FileError::Fatal(crash.to_string()))
    }
}

/// The TypeScript parser. Java: `TypeScriptParser#parse(file, source, metrics)`.
pub trait TsParser {
    fn parse(&self, file: &Path, source: &str) -> Result<ParseResult, FileError>;
}

impl<F: Fn(&Path, &str) -> Result<ParseResult, FileError>> TsParser for F {
    fn parse(&self, file: &Path, source: &str) -> Result<ParseResult, FileError> {
        self(file, source)
    }
}

/// Where a TypeScript file extracted from an HTML or Vue file comes from.
///
/// Port of `com.semmle.js.extractor.FileSnippet`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileSnippet {
    pub original_file: PathBuf,
    /// The 1-based position of the snippet in the original file.
    pub line: i32,
    pub column: i32,
    pub toplevel_kind: TopLevelKind,
    pub source_type: SourceType,
}

/// The `type` of the nearest `package.json` of each folder, shared by all files of an extraction.
///
/// Port of `ExtractorState#getPackageTypeCache` and `ScriptExtractor#getPackageType`.
#[derive(Debug, Default)]
pub struct PackageTypes {
    cache: Mutex<HashMap<PathBuf, Option<String>>>,
}

impl PackageTypes {
    /// The `type` of the `package.json` in `folder`, or in its nearest ancestor that has one.
    ///
    /// Like Java, unreadable or malformed `package.json` files count as having no type, and only
    /// Gson's unchecked exceptions fail.
    pub fn get(&self, folder: Option<&Path>) -> Result<Option<String>, FileError> {
        let Some(folder) = folder.filter(|f| f.is_dir()) else {
            return Ok(None);
        };
        if let Some(cached) = self.lock().get(folder) {
            return Ok(cached.clone());
        }
        let file = folder.join("package.json");
        if file.is_dir() {
            return Ok(None);
        }
        if !file.exists() {
            let result = self.get(folder.parent())?;
            self.lock().insert(folder.to_owned(), result.clone());
            return Ok(result);
        }
        // Java reads with a `FileReader`, which decodes UTF-8 leniently.
        let Ok(bytes) = std::fs::read(&file) else {
            return Ok(None);
        };
        match gson::package_json(&String::from_utf8_lossy(&bytes)) {
            Ok(None) => Ok(None),
            Ok(Some(gson::PackageJson { r#type: result })) => {
                self.lock().insert(folder.to_owned(), result.clone());
                Ok(result)
            }
            Err(e) if e.is_syntax_exception() => Ok(None),
            Err(e) => Err(FileError::Fatal(e.to_string())),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, Option<String>>> {
        self.cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// An exception that escapes the extraction of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileError {
    /// A Java exception other than a `UserError`, as its `Throwable#toString`: the extraction ends
    /// with an internal error (`AutoBuild` exits with status 1).
    Fatal(String),
    /// A parse error that is not tolerated (`ParseError#asUserError`), with its message.
    User(String),
    /// Java's `OutOfMemoryError` from a heap-bound guard (deviation D6): `AutoBuild` ends the run
    /// with status 137.
    OutOfMemory,
}

impl From<ExtractError> for FileError {
    fn from(e: ExtractError) -> Self {
        match e {
            // A syntax error in an embedded HTML template's script.
            ExtractError::User(message) => FileError::User(message),
            ExtractError::OutOfMemory => FileError::OutOfMemory,
            e => FileError::Fatal(e.to_string()),
        }
    }
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileError::Fatal(message) | FileError::User(message) => f.write_str(message),
            FileError::OutOfMemory => f.write_str(OUT_OF_MEMORY),
        }
    }
}

/// What JavaScript and TypeScript extraction needs besides the file.
pub struct JsContext<'c> {
    pub config: &'c JsConfig,
    pub package_types: &'c PackageTypes,
    pub js_parser: &'c dyn JsParser,
    pub ts_parser: &'c dyn TsParser,
    /// Extracts inline HTML templates (Angular components).
    pub hooks: &'c mut dyn AstHooks,
    /// The AST depth at which the extracted text is embedded (see [`AstOutput::depth`]): 0, except
    /// for the scripts of HTML in a JavaScript string.
    pub depth: u32,
}

/// The two file types extracted here. Port of `FileExtractor.FileType.JS` and `TYPESCRIPT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsFileType {
    JavaScript,
    TypeScript,
}

impl JsFileType {
    /// Port of `FileType#toString`, the value of the `filetype` relation.
    pub fn name(self) -> &'static str {
        match self {
            JsFileType::JavaScript => "javascript",
            JsFileType::TypeScript => "typescript",
        }
    }
}

/// Writes the TRAP of the JavaScript or TypeScript file `file` with contents `source`: the
/// path-dependent prelude, the facts of the file and the per-file metrics.
///
/// For a snippet (a TypeScript file written for a `<script>` of an HTML or Vue file), `file` is
/// the snippet's file, and labels and locations refer to the original file.
///
/// Port of `FileExtractor#extract`/`#extractSnippet` (after archiving) and
/// `FileExtractor#extractContents` without a TRAP cache. A skipped file (see
/// [`ParseResultInfo::skip_reason`]) gets no `numlines` and `filetype`; Java prints `Skipping file
/// <file>: <reason>` to stderr for it, which is left to the caller.
pub fn write_trap(
    tw: &mut TrapWriter,
    file: &Path,
    source: &str,
    file_type: JsFileType,
    snippet: Option<&FileSnippet>,
    cx: &mut JsContext<'_>,
) -> Result<ParseResultInfo, FileError> {
    let extract_lines = cx.config.extract_lines;
    write_file_trap(
        tw,
        file,
        source,
        snippet,
        file_type.name(),
        extract_lines,
        |tx| match file_type {
            JsFileType::JavaScript => extract_script(tx, cx),
            JsFileType::TypeScript => extract_typescript(tx, snippet, cx),
        },
    )
}

/// Writes the TRAP of the file `file` with contents `source`, as [`write_trap`] does.
///
/// `file_type` is the value of the `filetype` relation, and `extract` (Java: the `IExtractor` of
/// the file type) extracts the facts of the file, emitting `lines` if `extract_lines`.
///
/// Port of `FileExtractor#extract`/`#extractSnippet` (after archiving) and
/// `FileExtractor#extractContents` without a TRAP cache.
pub fn write_file_trap(
    tw: &mut TrapWriter,
    file: &Path,
    source: &str,
    snippet: Option<&FileSnippet>,
    file_type: &str,
    extract_lines: bool,
    extract: impl FnOnce(&mut TextualExtractor<'_>) -> Result<ParseResultInfo, FileError>,
) -> Result<ParseResultInfo, FileError> {
    let location_file = snippet.map_or(file, |s| &s.original_file);
    let file_label = tw.populate_file(location_file);
    let mut lm = LocationManager::new(location_file.to_owned(), file_label);
    match snippet {
        Some(s) => lm.set_start(s.line, s.column),
        None => lm.emit_file_location(tw, file_label, 0, 0, 0, 0),
    }

    let mut metrics = ExtractionMetrics::new();
    metrics.start_phase(ExtractionPhase::FileExtractorExtractContents);
    metrics.set_length(utf16_len(source));
    metrics.set_file_label(file_label);
    tw.bump_id_count(20_000);
    metrics.write_data_to_trap(tw);
    let info = write_file_contents(
        tw,
        &mut lm,
        &mut metrics,
        file,
        source,
        file_type,
        extract_lines,
        extract,
    )?;
    metrics.stop_phase(ExtractionPhase::FileExtractorExtractContents);
    metrics.write_timings_to_trap(tw);
    Ok(info)
}

/// Writes the location-independent part of the TRAP of `file`, which is what the TRAP cache holds.
///
/// That is the part from label `#20000` on, after the prelude and the `extraction_data` tuple:
/// the facts of the file and, unless it is skipped, its `numlines` and `filetype`. `lm` locates
/// the file (or snippet).
///
/// Port of the part of `FileExtractor#extractContents` that runs the file type's extractor.
#[allow(clippy::too_many_arguments)]
pub fn write_file_contents(
    tw: &mut TrapWriter,
    lm: &mut LocationManager,
    metrics: &mut ExtractionMetrics,
    file: &Path,
    source: &str,
    file_type: &str,
    extract_lines: bool,
    extract: impl FnOnce(&mut TextualExtractor<'_>) -> Result<ParseResultInfo, FileError>,
) -> Result<ParseResultInfo, FileError> {
    let file_label = lm.file_label();
    let mut tx = TextualExtractor::new(tw, lm, source, extract_lines, metrics, file);
    let info = extract(&mut tx)?;
    if info.skip_reason.is_none() {
        let num_lines = if tx.is_snippet() { 0 } else { tx.num_lines() };
        tw.add_tuple(
            "numlines",
            &[
                file_label.into(),
                num_lines.into(),
                info.lines_of_code.into(),
                info.lines_of_comments.into(),
            ],
        );
        tw.add_tuple("filetype", &[file_label.into(), file_type.into()]);
    }
    Ok(info)
}

/// Extracts a stand-alone JavaScript file.
///
/// Port of `com.semmle.js.extractor.ScriptExtractor#extract`.
pub fn extract_script(
    tx: &mut TextualExtractor<'_>,
    cx: &mut JsContext<'_>,
) -> Result<ParseResultInfo, FileError> {
    let mut config = cx.config.clone();
    let mut source = tx.source();
    if !config.allow_minified && is_minified(source) {
        return Ok(ParseResultInfo::skipped("File appears to be minified."));
    }

    let mut shebang = None;
    if source.starts_with("#!") {
        // It is safe to assume this is Node.js code (unless told otherwise).
        if config.platform != Platform::Web {
            config.platform = Platform::Node;
        }
        // The shebang line is skipped, but extracted as part of the `lines` relation below.
        shebang = Some(match source.find('\n') {
            Some(eol) if eol > 0 => {
                let line = &source[..eol];
                source = &source[eol + 1..];
                (line, "\n")
            }
            _ => {
                let line = source;
                source = "";
                (line, "")
            }
        });
        tx.lm.set_start(2, 1);
    }

    let source_file = tx.lm.source_file().to_owned();
    let package_type = cx.package_types.get(source_file.parent())?;
    let extension = java::extension(&java::file_name(&source_file)).to_owned();

    // Some files are always modules.
    if config.source_type == SourceType::Auto {
        if is_always_module(&extension, package_type.as_deref()) {
            config.source_type = SourceType::Module;
        }
        if is_always_commonjs_module(&extension, package_type.as_deref()) {
            config.source_type = SourceType::CommonJsModule;
            config.platform = Platform::Node;
        }
    }

    let mut scopes = ScopeManager::new(tx.tw, config.ecma_version, FileKind::Plain);
    let cx = &mut JsContext {
        config: &config,
        package_types: cx.package_types,
        js_parser: cx.js_parser,
        ts_parser: cx.ts_parser,
        hooks: &mut *cx.hooks,
        depth: cx.depth,
    };
    let (toplevel, info) = match extract_js(tx, source, TopLevelKind::Script, &mut scopes, cx, 0) {
        Err(Thrown::Parse(e)) => return Err(user_error(tx.lm, &e)),
        Err(Thrown::Fatal(e)) => return Err(e),
        Ok(res) => res,
    };

    // A text with a shebang line is never extracted as JSON, so it has a top-level.
    if let (Some((line, term)), Some(toplevel)) = (shebang, toplevel) {
        tx.extract_line(line, term, 0, toplevel);
    }
    Ok(info)
}

/// Extracts a TypeScript file.
///
/// Port of `com.semmle.ts.extractor.TypeScriptExtractor#extract`.
pub fn extract_typescript(
    tx: &mut TextualExtractor<'_>,
    snippet: Option<&FileSnippet>,
    cx: &mut JsContext<'_>,
) -> Result<ParseResultInfo, FileError> {
    let source = tx.source();
    let file = tx.extracted_file();
    let result = cx.ts_parser.parse(file, source)?;
    let file_kind = if java::file_name(file).ends_with(".d.ts") {
        FileKind::TypeScriptDeclaration
    } else {
        FileKind::Plain
    };
    let mut scopes = ScopeManager::new(tx.tw, 2017, file_kind);
    let (source_type, toplevel_kind) = match snippet {
        Some(s) => (s.source_type, s.toplevel_kind),
        None => (
            establish_source_type(cx.config, source, false),
            TopLevelKind::Script,
        ),
    };
    let res = extract_parsed(
        tx,
        source,
        toplevel_kind,
        &mut scopes,
        source_type,
        result,
        cx,
        0,
    );
    match res {
        Ok((_, info)) => Ok(info),
        Err(Thrown::Parse(e)) => Err(user_error(tx.lm, &e)),
        Err(Thrown::Fatal(e)) => Err(e),
    }
}

/// An exception thrown by [`extract_js`] or [`extract_parsed`].
#[derive(Debug)]
pub enum Thrown {
    /// A parse error that is not tolerated; Java's callers turn it into a `UserError` after
    /// translating its position.
    Parse(ParseError),
    Fatal(FileError),
}

impl From<FileError> for Thrown {
    fn from(e: FileError) -> Self {
        Thrown::Fatal(e)
    }
}

/// Port of `ParseError#asUserError` after `e.setPosition(locationManager.translatePosition(...))`.
pub(crate) fn user_error(lm: &LocationManager, e: &ParseError) -> FileError {
    let (line, column) = lm.translate_position(e.position.line, e.position.column);
    let mut e = e.clone();
    e.position.line = line;
    e.position.column = column;
    FileError::User(e.user_error_message().to_string_lossy().into_owned())
}

/// Extracts the JavaScript text `source` (the text of `tx` without a shebang line) as a top-level
/// of kind `toplevel_kind`, returning its label (`None` if the text was extracted as JSON).
///
/// `parse` numbers the parses extracted into one TRAP file (see [`NodeLabels`]).
///
/// Port of `JSExtractor#extract(TextualExtractor, String, TopLevelKind, ScopeManager)`.
pub fn extract_js(
    tx: &mut TextualExtractor<'_>,
    source: &str,
    toplevel_kind: TopLevelKind,
    scopes: &mut ScopeManager,
    cx: &mut JsContext<'_>,
    parse: u32,
) -> Result<(Option<Label>, ParseResultInfo), Thrown> {
    // A text starting with `{ "<string>":` will not parse as JavaScript, so it is extracted as
    // JSON. Java tries to fall back to JavaScript if that fails, but the JSON extractor tolerates
    // all errors.
    if looks_like_json_object(tx.source())? {
        let src: Vec<u16> = tx.source().encode_utf16().collect();
        json::extract(&src, tx.tw, tx.lm).map_err(|c| FileError::Fatal(c.to_string()))?;
        return Ok((None, ParseResultInfo::new(0, 0, Vec::new())));
    }

    let mut source_type = establish_source_type(cx.config, source, true);
    let extension = java::extension(&java::file_name(tx.lm.source_file())).to_owned();
    let mut result = parse_js(tx, cx, source, source_type, &extension)?;

    // The guess of `establish_source_type` may be wrong, e.g. for a block comment line starting
    // with `  import`: a module must have an import or export declaration.
    if cx.config.source_type == SourceType::Auto && source_type == SourceType::Module {
        let es2015 = result
            .root
            .is_some_and(|r| looks_like_es2015(&result.ast, r));
        if !es2015 {
            source_type = SourceType::Script;
            result = parse_js(tx, cx, source, source_type, &extension)?;
        }
    }

    let (toplevel, info) = extract_parsed(
        tx,
        source,
        toplevel_kind,
        scopes,
        source_type,
        result,
        cx,
        parse,
    )?;
    Ok((Some(toplevel), info))
}

// Port of JSParser#parse
fn parse_js(
    tx: &mut TextualExtractor<'_>,
    cx: &JsContext<'_>,
    source: &str,
    source_type: SourceType,
    extension: &str,
) -> Result<ParseResult, FileError> {
    tx.metrics.start_phase(ExtractionPhase::JsParserParse);
    let result = cx.js_parser.parse(source, source_type, extension);
    tx.metrics.stop_phase(ExtractionPhase::JsParserParse);
    result
}

/// Extracts the parse result of the JavaScript or TypeScript text `source` as a top-level of kind
/// `toplevel_kind`, returning its label.
///
/// Port of `JSExtractor#extract(TextualExtractor, String, TopLevelKind, ScopeManager, SourceType,
/// JSParser.Result)`.
#[allow(clippy::too_many_arguments)]
pub fn extract_parsed(
    tx: &mut TextualExtractor<'_>,
    source: &str,
    toplevel_kind: TopLevelKind,
    scopes: &mut ScopeManager,
    mut source_type: SourceType,
    mut result: ParseResult,
    cx: &mut JsContext<'_>,
    parse: u32,
) -> Result<(Label, ParseResultInfo), Thrown> {
    tx.metrics.start_phase(ExtractionPhase::JsExtractorExtract);
    let mut platform = cx.config.platform;
    let ast_extractor = AstExtractor::new(tx.tw, tx.lm, NodeLabels { parse });
    let toplevel = ast_extractor.toplevel_label();
    let mut errors = std::mem::take(&mut result.errors);
    let (tokens, comments) = match result.root {
        Some(root) => {
            (platform, source_type) = resolve_platform(&result.ast, root, platform, source_type);
            add_default_constructors(&mut result.ast);
            (
                std::mem::take(&mut result.tokens),
                std::mem::take(&mut result.comments),
            )
        }
        None => (Vec::new(), Vec::new()),
    };
    let ast = &result.ast;
    let mut lex = LexicalExtractor::new(tx, ast, &tokens, &comments);
    let mut info;
    if let Some(root) = result.root {
        lex.extract_comments(toplevel);
        info = lex.extract_lines(ast.source(), toplevel);
        lex.extract_tokens(toplevel);
        jsdoc::extract(&mut lex).map_err(|e| match e {
            codeql_js_parser::jsdoc::Error::OutOfMemory => FileError::OutOfMemory,
            e => FileError::Fatal(e.to_string()),
        })?;
        lex.purge();
        let mut out = AstOutput {
            tx: lex.textual(),
            scopes,
            hooks: &mut *cx.hooks,
            config_source_type: cx.config.source_type,
            depth: cx.depth,
        };
        let additional = ast_extractor
            .extract(&mut out, ast, root, platform, source_type, toplevel_kind)
            .map_err(FileError::from)?;
        errors.extend(additional);
        CfgExtractor::new(lex.textual(), toplevel, parse).extract(ast, root);
    } else {
        let tx = lex.textual();
        tx.tw.add_tuple(
            "toplevels",
            &[toplevel.into(), Value::Int(toplevel_kind as i64)],
        );
        tx.lm.emit_snippet_location(tx.tw, toplevel, 1, 1, 1, 1);
        info = ParseResultInfo::new(0, 0, Vec::new());
    }

    info.parse_errors.extend(errors.iter().cloned());
    for error in errors {
        if !cx.config.tolerate_parse_errors {
            return Err(Thrown::Parse(error));
        }
        let tx = lex.textual();
        let key = tx.tw.fresh_label();
        let error_line = tx.line(error.position.line);
        let message = format!("Error: {}", error.message.to_string_lossy());
        tx.tw.add_tuple(
            "js_parse_errors",
            &[
                key.into(),
                toplevel.into(),
                message.as_str().into(),
                error_line.into(),
            ],
        );
        let num_lines = tx.num_lines();
        tx.lm.emit_error_location(
            tx.tw,
            key,
            error.position.line,
            error.position.column,
            num_lines,
        );
        lex.extract_lines(source, toplevel);
    }

    let tx = lex.textual();
    if cx.config.externs {
        tx.tw.add_tuple("is_externs", &[toplevel.into()]);
    }
    if platform == Platform::Node && source_type == SourceType::CommonJsModule {
        tx.tw.add_tuple("is_nodejs", &[toplevel.into()]);
    }
    tx.metrics.stop_phase(ExtractionPhase::JsExtractorExtract);
    Ok((toplevel, info))
}

/// Whether files with the given extension and `package.json` type are always ES2015 modules.
///
/// Port of `ScriptExtractor#isAlwaysModule`.
fn is_always_module(extension: &str, package_type: Option<&str>) -> bool {
    matches!(extension, ".mjs" | ".es6" | ".es")
        || package_type == Some("module") && extension == ".js"
}

/// Whether files with the given extension and `package.json` type are always `CommonJS` modules.
///
/// Port of `ScriptExtractor#isAlwaysCommonJSModule`.
fn is_always_commonjs_module(extension: &str, package_type: Option<&str>) -> bool {
    extension == ".cjs" || extension == ".js" && package_type == Some("commonjs")
}

/// Whether the average line length is over 200 UTF-16 code units (`\r\n` is one line break).
///
/// Port of `ScriptExtractor#isMinified`.
pub fn is_minified(source: &str) -> bool {
    let bytes = source.as_bytes();
    let mut line_breaks = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => line_breaks += 1,
            b'\r' => {
                line_breaks += 1;
                if bytes.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    let length = utf16_len(source);
    let average = if line_breaks == 0 {
        length
    } else {
        length / line_breaks
    };
    average > 200
}

/// The source type of `source`.
///
/// This is the configured one, unless that is `Auto`; then, from ECMAScript 2015 on, a module or
/// Closure module if a line starts with `import`, `export` or `goog.module` (after spaces and tabs
/// only if `allow_leading_ws`, which Java checks for the first such line only); otherwise a
/// script.
///
/// Port of `JSExtractor#establishSourceType`.
pub fn establish_source_type(
    config: &JsConfig,
    source: &str,
    allow_leading_ws: bool,
) -> SourceType {
    if config.source_type != SourceType::Auto {
        return config.source_type;
    }
    if config.ecma_version >= 2015
        && let Some((leading_ws, goog)) = module_indicator(source)
        && (allow_leading_ws || !leading_ws)
    {
        return if goog {
            SourceType::ClosureModule
        } else {
            SourceType::Module
        };
    }
    SourceType::Script
}

/// The first match of `(?m)^([ \t]*)(import|export|goog\.module)\b`: whether its indentation is
/// non-empty and whether it is `goog.module`.
///
/// Port of `JSExtractor.containsModuleIndicator`.
fn module_indicator(source: &str) -> Option<(bool, bool)> {
    let bytes = source.as_bytes();
    let mut line_start = Some(0);
    let mut i = 0;
    loop {
        if let Some(start) = line_start.take() {
            let mut p = start;
            while matches!(bytes.get(p), Some(b' ' | b'\t')) {
                p += 1;
            }
            for keyword in ["import", "export", "goog.module"] {
                let end = p + keyword.len();
                // `\b`: no ASCII word character (Java's `\b` is ASCII-only since JDK 19) and no
                // combining mark (Java's `Pattern.Bound` joins it to the preceding letter) follows.
                if bytes.get(p..end) == Some(keyword.as_bytes())
                    && !source
                        .get(end..)
                        .and_then(|r| r.chars().next())
                        .is_some_and(|c| {
                            c.is_ascii_alphanumeric()
                                || c == '_'
                                || is_non_spacing_mark(u32::from(c))
                        })
                {
                    return Some((p > start, keyword == "goog.module"));
                }
            }
        }
        // Java's line terminators: `\n`, `\r\n`, `\r`, U+0085, U+2028, U+2029.
        let rest = source.get(i..)?;
        let c = rest.chars().next()?;
        i += c.len_utf8();
        match c {
            '\r' if bytes.get(i) == Some(&b'\n') => {}
            '\n' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}' => line_start = Some(i),
            _ => {}
        }
    }
}

/// How far into the string of `{ "<string>":` [`looks_like_json_object`] looks.
///
/// Java's regex recurses once per character of the string and overflows its stack after 80,000 to
/// 120,000 characters, depending on the JIT; beyond this limit the file fails like Java's
/// `StackOverflowError` (deviation D5).
pub const JSON_OBJECT_START_MAX_LENGTH: usize = 125_000;

/// Whether `source` starts like a JSON object, `{ "<string>":` (Java's
/// `FileExtractor.JSON_OBJECT_START`, `^(?s)\s*\{\s*"([^"]|\\.)*"\s*:.*`).
///
/// Fails with Java's `StackOverflowError` if the regex would look at more than
/// [`JSON_OBJECT_START_MAX_LENGTH`] UTF-16 code units of the string.
pub fn looks_like_json_object(source: &str) -> Result<bool, FileError> {
    // Java's `\s`.
    let ws = |b: &u8| matches!(b, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r');
    let bytes = source.as_bytes();
    let mut i = bytes.iter().take_while(|b| ws(b)).count();
    if bytes.get(i) != Some(&b'{') {
        return Ok(false);
    }
    i += 1;
    i += bytes[i..].iter().take_while(|b| ws(b)).count();
    if bytes.get(i) != Some(&b'"') {
        return Ok(false);
    }
    let content = i + 1;
    // The string may end at any quote; quotes before it must be escaped, i.e. preceded by a
    // backslash (which `\\.` pairs with the quote).
    let mut units = 0;
    for (j, c) in source[content..].char_indices() {
        units += c.len_utf16();
        if units > JSON_OBJECT_START_MAX_LENGTH {
            return Err(FileError::Fatal(STACK_OVERFLOW.to_owned()));
        }
        if c != '"' {
            continue;
        }
        let j = content + j;
        let after = j + 1 + bytes[j + 1..].iter().take_while(|b| ws(b)).count();
        if bytes.get(after) == Some(&b':') {
            return Ok(true);
        }
        if j == content || bytes[j - 1] != b'\\' {
            return Ok(false);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_object_start_matches_like_java() {
        assert!(looks_like_json_object("{\"a\": 1}").unwrap());
        assert!(looks_like_json_object(" \n{ \"a b\" \t:").unwrap());
        assert!(looks_like_json_object("{\"a\\\"b\": 1}").unwrap());
        // The string may also end at an escaped quote.
        assert!(looks_like_json_object("{\"a\\\": 1}").unwrap());
        assert!(looks_like_json_object("{\"\":").unwrap());
        assert!(!looks_like_json_object("{\"a\"b\": 1}").unwrap());
        assert!(!looks_like_json_object("{a: 1}").unwrap());
        assert!(!looks_like_json_object("{\"a\" + 1}").unwrap());
        assert!(!looks_like_json_object("[{\"a\": 1}]").unwrap());
        assert!(!looks_like_json_object("{\"a").unwrap());
        assert!(looks_like_json_object("{\"a\\\\\"b\": 1}").unwrap());
        assert!(looks_like_json_object("{\"a\\\\\":").unwrap());
        assert!(looks_like_json_object("\u{b}{\"a\":").unwrap());
        // Java's regex overflows its stack on long strings.
        let long = |n: usize, end: &str| format!("{{\"{}{end}", "a".repeat(n));
        assert!(looks_like_json_object(&long(JSON_OBJECT_START_MAX_LENGTH - 1, "\":")).unwrap());
        assert_eq!(
            looks_like_json_object(&long(JSON_OBJECT_START_MAX_LENGTH, "\":")),
            Err(FileError::Fatal("java.lang.StackOverflowError".to_owned()))
        );
    }

    #[test]
    fn module_indicators_like_java() {
        let config = JsConfig::new(true);
        let st = |s| establish_source_type(&config, s, true);
        assert_eq!(st("import x from 'y';"), SourceType::Module);
        assert_eq!(st("a;\r\n  export default 1;"), SourceType::Module);
        assert_eq!(st("a;\u{2028}goog.module('x');"), SourceType::ClosureModule);
        assert_eq!(st("importx;"), SourceType::Script);
        assert_eq!(st("import_x;"), SourceType::Script);
        assert_eq!(st("x = 1; import y from 'z';"), SourceType::Script);
        assert_eq!(st("importé"), SourceType::Module);
        // A combining mark continues the word.
        assert_eq!(st("import\u{301} x\n  export y"), SourceType::Module);
        assert_eq!(
            establish_source_type(&config, "export\u{301} x\n  export y", false),
            SourceType::Script
        );
        assert_eq!(st("import\u{301} x"), SourceType::Script);
        // Only the first match counts for the leading whitespace check.
        assert_eq!(
            establish_source_type(&config, "  import a;\nimport b;", false),
            SourceType::Script
        );
        assert_eq!(
            establish_source_type(&JsConfig::new(false), "import a;", true),
            SourceType::Module
        );
        let es5 = JsConfig {
            ecma_version: 5,
            ..JsConfig::new(false)
        };
        assert_eq!(
            establish_source_type(&es5, "import a;", true),
            SourceType::Script
        );
    }

    #[test]
    fn package_types_like_java() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("m/package.json", "{\"name\": \"x\", 'type': module}");
        write("m/a/b/c.js", "");
        write("bad/package.json", "{\"type\": ");
        write("empty/package.json", "");
        write("bool/package.json", "{\"type\": true}");
        write("none/package.json", "{}");
        std::fs::create_dir_all(root.join("dir/package.json")).unwrap();
        let types = PackageTypes::default();
        let get = |p: &str| types.get(Some(&root.join(p))).unwrap();
        // Lenient Gson reads unquoted and single-quoted strings.
        assert_eq!(get("m/a/b").as_deref(), Some("module"));
        assert_eq!(get("m/a").as_deref(), Some("module"));
        assert_eq!(get("bad"), None);
        assert_eq!(get("empty"), None);
        assert_eq!(get("bool").as_deref(), Some("true"));
        assert_eq!(get("none"), None);
        assert_eq!(get("dir"), None);
        assert_eq!(get("m/a/b/c.js"), None);
        assert_eq!(types.get(None).unwrap(), None);
    }

    #[test]
    fn minified_by_average_line_length() {
        assert!(!is_minified(&"x".repeat(200)));
        assert!(is_minified(&"x".repeat(201)));
        // The length is divided by the number of line breaks; `\r\n` is one.
        assert!(is_minified(&format!("{}\r\n", "x".repeat(398))));
        assert!(!is_minified(&format!("{}\r\n\n", "x".repeat(397))));
    }
}
