//! Extractor configuration read from the environment. (The configuration of the extraction of a
//! file, Java's `ExtractorConfig`, is [`crate::extract::config`].)
//!
//! Port of the configuration half of `com.semmle.js.extractor.AutoBuild` (its constructor and the
//! settings read by `run`), the parts of `EnvironmentVariables` it uses, and the mapping of
//! `CODEQL_THREADS` to `LGTM_THREADS` that the Java extractor's `tools/autobuild.sh` made.
//! `CODEQL_RAM`, which that script split between the JVM heap and the Node.js TypeScript parser,
//! is not read: the Rust extractor does not bound its memory (deviation D8).

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use codeql_js_java::number::parse_int;
use codeql_js_java::string::trim;
use codeql_js_parser::jcorn::SourceType;
use codeql_js_trap::layout::ProjectLayout;
use codeql_js_trap::output::OutputError;
use codeql_js_trap::paths::java_file_path;
use codeql_js_trap::{ExtractorOutputConfig, PathTransformer};

use super::filetype::FileType;
use super::java;
use super::output::Output;
use super::trapcache::TrapCache;
use crate::text::Charset;

type Lookup = dyn Fn(&str) -> Option<String> + Send + Sync;

/// Reads environment variables; [`Env::system`] in production, a map in tests.
pub struct Env(Box<Lookup>);

impl Env {
    /// The process environment.
    pub fn system() -> Self {
        Env(Box::new(|name| {
            std::env::var_os(name).map(|v| v.to_string_lossy().into_owned())
        }))
    }

    /// A fixed set of variables.
    pub fn from_map(vars: HashMap<String, String>) -> Self {
        Env(Box::new(move |name| vars.get(name).cloned()))
    }

    /// Java `Env#get`.
    pub fn get(&self, name: &str) -> Option<String> {
        (self.0)(name)
    }

    /// Java `Env#getNonEmpty`.
    pub fn get_non_empty(&self, name: &str) -> Option<String> {
        self.get(name).filter(|v| !v.is_empty())
    }
}

/// An error that stops the extractor before extraction starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// A `UserError`, `CatastrophicError` or `IOException`, which `AutoBuild#main` prints before
    /// exiting with status 1.
    User(String),
    /// Another exception (e.g. a `ResourceError`), which the JVM reports as uncaught; also exit
    /// status 1.
    Uncaught(String),
}

impl ConfigError {
    /// Prints the error as the JVM does (without a stack trace).
    pub fn report(&self, out: &dyn Output) {
        match self {
            ConfigError::User(message) => out.err(message),
            ConfigError::Uncaught(message) => {
                out.err(&format!("Exception in thread \"main\" {message}"));
            }
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::User(message) | ConfigError::Uncaught(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ConfigError {}

/// What a [`Config`] is set up for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setup {
    /// Only planning: no output is set up and nothing is written.
    Discover,
    /// Extraction.
    Extract,
}

/// The configuration of a database extraction (Java: the fields of `AutoBuild` set by its
/// constructor, plus the environment settings that `AutoBuild#run` reads).
#[derive(Debug)]
pub struct Config {
    /// The TRAP and source archive output ([`Setup::Extract`] only).
    pub output: Option<ExtractorOutputConfig>,
    /// The configured TRAP cache, if any ([`Setup::Extract`] only).
    pub trap_cache: Option<TrapCache>,
    /// `LGTM_SRC`, as a real path.
    pub src: PathBuf,
    /// The extractor pack root: `CODEQL_EXTRACTOR_JAVASCRIPT_ROOT` or `SEMMLE_DIST`.
    pub dist: PathBuf,
    /// `CODEQL_EXTRACTOR_JAVASCRIPT_SCRATCH_DIR` or `LGTM_WORKSPACE`, as a real path.
    pub scratch_dir: PathBuf,
    /// `LGTM_INDEX_DEFAULT_ENCODING`, unvalidated (Java checks it in `run`; see
    /// [`Config::default_encoding`]).
    pub default_encoding_name: Option<String>,
    /// `LGTM_INDEX_SOURCE_TYPE`, unvalidated (see [`Config::source_type`]).
    pub source_type_name: Option<String>,
    /// The size limit in megabytes (`MAX_FILE_SIZE` with the `CODEQL_EXTRACTOR_JAVASCRIPT_`,
    /// `LGTM_` or `SEMMLE_` prefix; default 10).
    pub max_file_size_mb: i32,
    /// `LGTM_INDEX_FILETYPES` other than XML: extension (with the dot, case-sensitive) to type,
    /// in first-definition order.
    pub file_types: Vec<(String, FileType)>,
    /// Extensions (without the dot) extracted as XML (`LGTM_INDEX_FILETYPES`,
    /// `LGTM_INDEX_XML_MODE`).
    pub xml_extensions: Vec<String>,
    /// The roots of the walk, as real paths.
    pub includes: Vec<PathBuf>,
    /// Paths (real) whose subtrees are not walked.
    pub excludes: HashSet<PathBuf>,
    /// The built-in filters followed by `LGTM_INDEX_FILTERS`.
    pub filters: ProjectLayout,
    /// `CODEQL_EXTRACTOR_JAVASCRIPT_ALLOW_MINIFIED_FILES`.
    pub allow_minified: bool,
    /// `LGTM_THREADS` (overridden by `CODEQL_THREADS`, as Java's `autobuild.sh` did), unparsed.
    pub threads: Option<String>,
    /// `CODEQL_EXTRACTOR_JAVASCRIPT_OVERLAY_CHANGES`: the overlay change list (overlay change
    /// run).
    pub overlay_changes: Option<String>,
    /// `CODEQL_EXTRACTOR_JAVASCRIPT_OVERLAY_BASE_METADATA_OUT`.
    pub overlay_base_metadata_out: Option<String>,
    /// `CODEQL_EXTRACTOR_JAVASCRIPT_WIP_DATABASE`.
    pub wip_database: Option<String>,
    /// `CODEQL_DIST`: with a CLI, XML files are extracted in-process as its XML extractor would;
    /// without one, by the legacy `odasa` ([`super::xml`]).
    pub codeql_dist: Option<String>,
    /// `CODEQL_EXTRACTOR_JAVASCRIPT_DIAGNOSTIC_DIR` (possibly empty).
    pub diagnostic_dir: Option<String>,
    /// Whether this is the Actions extractor (`CODEQL_EXTRACTOR_ACTIONS_WIP_DATABASE` is set),
    /// which counts any extracted file as relevant.
    pub actions_extractor: bool,
    /// `GITHUB_ACTIONS`, which changes the wording of diagnostics.
    pub github_actions: bool,
}

impl Config {
    /// Reads and validates the configuration in the order of the `AutoBuild` constructor,
    /// printing its warnings to `out`.
    ///
    /// Sets up neither the output nor the TRAP cache, which discovery does not need.
    pub fn from_env(env: &Env, out: &dyn Output) -> Result<Config, ConfigError> {
        Config::from_env_for(env, out, Setup::Discover)
    }

    /// Like [`Config::from_env`]; for [`Setup::Extract`], also sets up the TRAP and source
    /// archive output and the TRAP cache, at the same points as Java.
    pub fn from_env_for(env: &Env, out: &dyn Output, setup: Setup) -> Result<Config, ConfigError> {
        let get = |name: &str| env.get_non_empty(name);

        let src =
            get("LGTM_SRC").ok_or_else(|| ConfigError::User("LGTM_SRC must be set.".to_owned()))?;
        let src = real_path(Path::new(&java_file_path(&src)))?;
        // Port of `EnvironmentVariables#getExtractorRoot`.
        let dist = get("CODEQL_EXTRACTOR_JAVASCRIPT_ROOT")
            .or_else(|| get("SEMMLE_DIST"))
            .ok_or_else(|| {
                ConfigError::User(
                    "SEMMLE_DIST or CODEQL_EXTRACTOR_JAVASCRIPT_ROOT must be set".to_owned(),
                )
            })?;
        let (output, trap_cache) = match setup {
            Setup::Discover => (None, None),
            Setup::Extract => (Some(output_config()?), TrapCache::from_options(env)?),
        };
        let default_encoding_name = get("LGTM_INDEX_DEFAULT_ENCODING");
        // `LGTM_INDEX_TYPESCRIPT_INSTALL_DEPS` is accepted and ignored (deviation D4).
        // Port of `EnvironmentVariables#getScratchDir`.
        let scratch_dir = get("CODEQL_EXTRACTOR_JAVASCRIPT_SCRATCH_DIR")
            .or_else(|| get("LGTM_WORKSPACE"))
            .ok_or_else(|| {
                ConfigError::User(
                    "CODEQL_EXTRACTOR_JAVASCRIPT_SCRATCH_DIR or LGTM_WORKSPACE must be set"
                        .to_owned(),
                )
            })?;
        let scratch_dir = real_path(Path::new(&java_file_path(&scratch_dir)))?;
        let max_file_size_mb = megabytes_from_prefixed_env(env, "MAX_FILE_SIZE", 10)?;

        let (file_types, mut xml_extensions) = file_types(get("LGTM_INDEX_FILETYPES").as_deref())?;
        // Port of `AutoBuild#setupXmlMode`.
        let xml_mode = get("LGTM_INDEX_XML_MODE").unwrap_or_else(|| "DISABLED".to_owned());
        let xml_mode = trim(&xml_mode).to_uppercase();
        if xml_mode == "ALL" {
            add_unique(&mut xml_extensions, "xml".to_owned());
        } else if xml_mode != "DISABLED" {
            return Err(ConfigError::User(format!(
                "Invalid XML mode '{xml_mode}' (should be either ALL or DISABLED)."
            )));
        }

        let (includes, excludes) = includes_and_excludes(env, &src, out)?;
        let allow_minified = get("CODEQL_EXTRACTOR_JAVASCRIPT_ALLOW_MINIFIED_FILES")
            .is_some_and(|v| java::parse_boolean(&v));
        let filters = filters(
            &src,
            &file_types,
            allow_minified,
            get("LGTM_INDEX_FILTERS").as_deref(),
        )?;

        Ok(Config {
            output,
            trap_cache,
            src,
            dist: PathBuf::from(java_file_path(&dist)),
            scratch_dir,
            default_encoding_name,
            source_type_name: get("LGTM_INDEX_SOURCE_TYPE"),
            max_file_size_mb,
            file_types,
            xml_extensions,
            includes,
            excludes,
            filters,
            allow_minified,
            // Java's `autobuild.sh` exported a non-empty `CODEQL_THREADS` as `LGTM_THREADS`.
            threads: get("CODEQL_THREADS").or_else(|| env.get("LGTM_THREADS")),
            overlay_changes: get("CODEQL_EXTRACTOR_JAVASCRIPT_OVERLAY_CHANGES"),
            overlay_base_metadata_out: get("CODEQL_EXTRACTOR_JAVASCRIPT_OVERLAY_BASE_METADATA_OUT"),
            wip_database: get("CODEQL_EXTRACTOR_JAVASCRIPT_WIP_DATABASE"),
            codeql_dist: get("CODEQL_DIST"),
            diagnostic_dir: env.get("CODEQL_EXTRACTOR_JAVASCRIPT_DIAGNOSTIC_DIR"),
            actions_extractor: get("CODEQL_EXTRACTOR_ACTIONS_WIP_DATABASE").is_some(),
            github_actions: env
                .get("GITHUB_ACTIONS")
                .is_some_and(|v| java::parse_boolean(&v)),
        })
    }

    /// The number of extraction threads; 1 or less means extraction on the main thread.
    ///
    /// Port of `Env#getInt("LGTM_THREADS", 1)` in `AutoBuild#startThreadPool`: an unparsable
    /// value means the default.
    pub fn threads(&self) -> i32 {
        self.threads
            .as_deref()
            .and_then(|s| parse_int(&s.encode_utf16().collect::<Vec<_>>(), 10))
            .unwrap_or(1)
    }

    /// Whether this is an overlay change run. Port of `AutoBuild#isOverlayChangeMode`.
    pub fn is_overlay_change_mode(&self) -> bool {
        self.overlay_changes.is_some()
    }

    /// The source type for JavaScript files. Port of `AutoBuild#getSourceType`; the error is the
    /// message of a `UserError` thrown while extraction runs.
    pub fn source_type(&self) -> Result<SourceType, String> {
        match &self.source_type_name {
            None => Ok(SourceType::Auto),
            Some(name) => SourceType::from_name(name)
                .ok_or_else(|| format!("{name} is not a valid source type.")),
        }
    }

    /// The default encoding (UTF-8 unless `LGTM_INDEX_DEFAULT_ENCODING` is set). Port of
    /// `ExtractorConfig#withDefaultEncoding`; the error is the message of the `UserError` it
    /// throws while extraction runs.
    pub fn default_encoding(&self) -> Result<Charset, String> {
        match &self.default_encoding_name {
            None => Ok(Charset::UTF_8),
            Some(name) => charset(name),
        }
    }
}

/// The JVM charset `name` (Java `Charset.forName(name)`), or the message of the `UserError` that
/// `ExtractorConfig#withDefaultEncoding` throws.
pub(crate) fn charset(name: &str) -> Result<Charset, String> {
    // Port of `java.nio.charset.Charset#checkName`, which decides the class of the cause.
    let legal = name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '+' | ':' | '_' | '.'));
    let cause = if legal {
        match Charset::for_name(name) {
            Ok(charset) => return Ok(charset),
            Err(_) => "java.nio.charset.UnsupportedCharsetException",
        }
    } else {
        "java.nio.charset.IllegalCharsetNameException"
    };
    Err(java::nested_message(
        &format!("Unsupported encoding {name}."),
        cause,
        Some(name),
    ))
}

/// The TRAP and source archive output configured by the environment. Port of
/// `new ExtractorOutputConfig(LegacyLanguage.JAVASCRIPT)` (the TRAP is zstd-compressed, deviation
/// D2), with the path transformer, which Java loads on first use.
pub(crate) fn output_config() -> Result<ExtractorOutputConfig, ConfigError> {
    let paths = PathTransformer::from_env().map_err(|e| ConfigError::User(e.to_string()))?;
    ExtractorOutputConfig::from_env("javascript", Arc::new(paths)).map_err(|e| match e {
        OutputError::User(message) => ConfigError::User(message),
        OutputError::Io { message, source } => ConfigError::Uncaught(java::nested_message(
            &message,
            "java.io.IOException",
            Some(&java::os_error_text(&source)),
        )),
    })
}

/// Port of `AutoBuild#toRealPath`, failing with its `ResourceError`.
fn real_path(path: &Path) -> Result<PathBuf, ConfigError> {
    to_real_path(path).map_err(|e| {
        let (class, message) = java::io_exception_parts(path, &e);
        ConfigError::Uncaught(java::nested_message(
            &format!("Could not compute real path for {}.", path.display()),
            class,
            Some(&message),
        ))
    })
}

/// `Path#toRealPath`: the canonical path (without Windows' `\\?\` prefix).
pub fn to_real_path(path: &Path) -> io::Result<PathBuf> {
    let real = fs::canonicalize(path)?;
    if cfg!(windows) {
        let s = real.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return Ok(PathBuf::from(format!(r"\\{rest}")));
        }
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            return Ok(PathBuf::from(rest));
        }
    }
    Ok(real)
}

/// Port of `EnvironmentVariables#getMegabyteCountFromPrefixedEnv`.
fn megabytes_from_prefixed_env(env: &Env, suffix: &str, default: i32) -> Result<i32, ConfigError> {
    let Some((name, value)) = ["CODEQL_EXTRACTOR_JAVASCRIPT_", "LGTM_", "SEMMLE_"]
        .iter()
        .map(|prefix| format!("{prefix}{suffix}"))
        .find_map(|name| env.get_non_empty(&name).map(|value| (name, value)))
    else {
        return Ok(default);
    };
    java::parse_megabytes(&value)
        .ok_or_else(|| ConfigError::User(format!("Invalid value for {name}: '{value}'")))
}

/// Port of `AutoBuild#setupFileTypes`: the `.extension:filetype` lines of
/// `LGTM_INDEX_FILETYPES`, split into extractor file types and XML extensions.
#[allow(clippy::type_complexity)]
fn file_types(spec: Option<&str>) -> Result<(Vec<(String, FileType)>, Vec<String>), ConfigError> {
    let mut file_types: Vec<(String, FileType)> = Vec::new();
    let mut xml_extensions = Vec::new();
    for spec in java::split(spec.unwrap_or(""), '\n') {
        let spec = trim(spec);
        if spec.is_empty() {
            continue;
        }
        let fields = java::split(spec, ':');
        let [extension, file_type] = fields[..] else {
            continue;
        };
        let extension = trim(extension);
        let file_type = trim(file_type).to_uppercase();
        if file_type == "XML" {
            if extension.encode_utf16().count() < 2 {
                return Err(ConfigError::User(format!(
                    "Invalid extension '{extension}'."
                )));
            }
            let mut chars = extension.chars();
            chars.next();
            add_unique(&mut xml_extensions, chars.as_str().to_owned());
        } else {
            let file_type = FileType::from_name(&file_type)
                .ok_or_else(|| ConfigError::User(format!("Invalid file type '{file_type}'.")))?;
            // Java `LinkedHashMap#put`: a repeated extension keeps its position.
            match file_types.iter_mut().find(|(e, _)| e == extension) {
                Some(entry) => entry.1 = file_type,
                None => file_types.push((extension.to_owned(), file_type)),
            }
        }
    }
    Ok((file_types, xml_extensions))
}

/// Java `LinkedHashSet#add`.
pub(super) fn add_unique<T: PartialEq>(set: &mut Vec<T>, value: T) {
    if !set.contains(&value) {
        set.push(value);
    }
}

/// Port of `AutoBuild#setupIncludesAndExcludes`.
fn includes_and_excludes(
    env: &Env,
    src: &Path,
    out: &dyn Output,
) -> Result<(Vec<PathBuf>, HashSet<PathBuf>), ConfigError> {
    let get = |name: &str| env.get_non_empty(name).unwrap_or_default();
    let mut includes = Vec::new();
    let mut seen_include = false;
    // The includes replace (rather than extend) the source root.
    for pattern in java::split(&get("LGTM_INDEX_INCLUDE"), '\n') {
        seen_include |= add_path_pattern(&mut includes, src, pattern, out);
    }
    if !seen_include {
        includes.push(src.to_owned());
    }
    let mut excludes = Vec::new();
    for pattern in java::split(&get("LGTM_INDEX_EXCLUDE"), '\n') {
        add_path_pattern(&mut excludes, src, pattern, out);
    }
    if let Some(csv) = env.get_non_empty("LGTM_REPOSITORY_FOLDERS_CSV") {
        repository_folders(Path::new(&java_file_path(&csv)), &mut excludes, out)?;
    }
    Ok((includes, excludes.into_iter().collect()))
}

/// Port of `AutoBuild#addPathPattern`: resolves `pattern` against `base` and adds its real path
/// (or warns if there is none). Returns whether the pattern is non-blank.
fn add_path_pattern(
    paths: &mut Vec<PathBuf>,
    base: &Path,
    pattern: &str,
    out: &dyn Output,
) -> bool {
    let pattern = trim(pattern);
    if pattern.is_empty() {
        return false;
    }
    let path = PathBuf::from(java_file_path(&base.join(pattern).to_string_lossy()));
    match to_real_path(&path) {
        Ok(real) => add_unique(paths, real),
        Err(_) => out.err(&format!(
            "Skipping path {}, which does not exist.",
            path.display()
        )),
    }
    true
}

/// Port of the `LGTM_REPOSITORY_FOLDERS_CSV` handling in `AutoBuild#setupIncludesAndExcludes`:
/// folders classified as `external` or `metadata` are excluded.
fn repository_folders(
    csv: &Path,
    excludes: &mut Vec<PathBuf>,
    out: &dyn Output,
) -> Result<(), ConfigError> {
    let resource_error = |class: &str, message: &str| {
        ConfigError::Uncaught(java::nested_message(
            "Unable to process LGTM repository folder CSV.",
            class,
            Some(message),
        ))
    };
    let bytes = fs::read(csv).map_err(|e| {
        let (class, message) = java::io_exception_parts(csv, &e);
        resource_error(class, &message)
    })?;
    // Java decodes strictly, so malformed UTF-8 is an error (Java fails at the line containing
    // it, after processing the lines before it; we fail before processing any).
    let text = String::from_utf8(bytes).map_err(|e| {
        let len = e.utf8_error().error_len().unwrap_or(1);
        resource_error(
            "java.nio.charset.MalformedInputException",
            &format!("Input length = {len}"),
        )
    })?;
    // The first record holds the column titles.
    for fields in csv_records(&text).skip(1) {
        let [class, folder] = &*fields else {
            continue;
        };
        if class != "external" && class != "metadata" {
            continue;
        }
        let path = match folder.strip_prefix("file://") {
            Some(rest) => match file_uri_path(rest) {
                Ok(path) => Some(path),
                Err(UriError::Invalid) => None,
                Err(UriError::Rejected(message)) => {
                    return Err(ConfigError::Uncaught(format!(
                        "java.lang.IllegalArgumentException: {message}"
                    )));
                }
            },
            None => Some(java_file_path(folder)),
        };
        match path.map(|p| to_real_path(Path::new(&p))) {
            Some(Ok(real)) => add_unique(excludes, real),
            _ => out.err(&format!(
                "Ignoring '{class}' classification for {folder}, which is not a valid path."
            )),
        }
    }
    Ok(())
}

#[derive(Debug)]
enum UriError {
    /// A `URISyntaxException` (the classification is ignored with a warning).
    Invalid,
    /// An `IllegalArgumentException` from `Paths.get(URI)`, which Java does not catch.
    Rejected(&'static str),
}

/// The path of a `file://` URI (`rest` follows the `file://`), as `Paths.get(new URI(...))`.
///
/// This covers the URIs the CSV is expected to contain (`file:///path`, percent-encoded); it does
/// not reproduce all of `java.net.URI`'s syntax checks.
fn file_uri_path(rest: &str) -> Result<String, UriError> {
    if rest.is_empty() {
        return Err(UriError::Invalid);
    }
    if !rest.starts_with('/') {
        return Err(UriError::Rejected("URI has an authority component"));
    }
    if rest.contains(|c: char| {
        c.is_ascii_control()
            || matches!(
                c,
                ' ' | '"' | '<' | '>' | '\\' | '^' | '`' | '{' | '|' | '}'
            )
    }) {
        return Err(UriError::Invalid);
    }
    let path = match rest.find(['?', '#']) {
        Some(i) if rest[i..].starts_with('?') => {
            return Err(UriError::Rejected("URI has a query component"));
        }
        Some(_) => return Err(UriError::Rejected("URI has a fragment component")),
        None => rest,
    };
    let mut bytes = Vec::with_capacity(path.len());
    let mut iter = path.bytes();
    while let Some(b) = iter.next() {
        if b == b'%' {
            let digit = |c: Option<u8>| c.and_then(|c| char::from(c).to_digit(16));
            let (Some(h), Some(l)) = (digit(iter.next()), digit(iter.next())) else {
                return Err(UriError::Invalid);
            };
            bytes.push((h * 16 + l) as u8);
        } else {
            bytes.push(b);
        }
    }
    Ok(java_file_path(&String::from_utf8_lossy(&bytes)))
}

/// The records of a CSV text. Port of `com.semmle.util.io.csv.CSVReader#readNext` and
/// `CSVParser#parseLineMulti` with the default settings (separator `,`, quote and escape `"`):
/// a quoted field may span lines.
fn csv_records(text: &str) -> impl Iterator<Item = Vec<String>> + '_ {
    let mut lines = java_lines(text);
    let mut pending = String::new();
    std::iter::from_fn(move || {
        let mut record: Option<Vec<String>> = None;
        loop {
            // At the end, an unterminated quoted field is dropped (but not the rest of its record).
            let Some(line) = lines.next() else {
                pending.clear();
                return record;
            };
            let fields = parse_csv_line(line, &mut pending);
            if !fields.is_empty() {
                record.get_or_insert_with(Vec::new).extend(fields);
            }
            if pending.is_empty() {
                return record;
            }
        }
    })
}

/// Port of `CSVParser#parseLine(nextLine, true)`; `buf` is the parser's pending field.
fn parse_csv_line(line: &str, buf: &mut String) -> Vec<String> {
    const QUOTE: char = '"';
    const SEPARATOR: char = ',';
    let chars: Vec<char> = line.chars().collect();
    let mut tokens = Vec::new();
    let mut in_quotes = !buf.is_empty();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == QUOTE && in_quotes && next == Some(QUOTE) {
            // An escaped quote (the escape character is also the quote character).
            buf.push(QUOTE);
            i += 1;
        } else if c == QUOTE {
            in_quotes = !in_quotes;
            // An embedded quote in the middle of a field, as in `a,bc"d"ef,g`.
            if i > 2 && chars[i - 1] != SEPARATOR && next.is_some_and(|n| n != SEPARATOR) {
                buf.push(c);
            }
        } else if c == SEPARATOR && !in_quotes {
            tokens.push(std::mem::take(buf));
        } else {
            buf.push(c);
        }
        i += 1;
    }
    if in_quotes {
        buf.push('\n');
    } else {
        tokens.push(std::mem::take(buf));
    }
    tokens
}

/// The lines of `text` as `BufferedReader#readLine` returns them (terminated by `\n`, `\r` or
/// `\r\n`; no empty last line).
fn java_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        match rest.find(['\n', '\r']) {
            Some(i) => {
                let line = &rest[..i];
                let skip = if rest[i..].starts_with("\r\n") { 2 } else { 1 };
                rest = &rest[i + skip..];
                Some(line)
            }
            None => Some(std::mem::take(&mut rest)),
        }
    })
}

/// Port of `AutoBuild#setupFilters`: the include/exclude patterns deciding which walked files are
/// extracted.
fn filters(
    src: &Path,
    file_types: &[(String, FileType)],
    allow_minified: bool,
    user_filters: Option<&str>,
) -> Result<ProjectLayout, ConfigError> {
    let mut patterns = vec!["/".to_owned()];
    // Exclude all files with extensions, ...
    patterns.push("-**/*.*".to_owned());
    // ... but include HTML, JavaScript, YAML and TypeScript, ...
    for file_type in [
        FileType::Html,
        FileType::Js,
        FileType::Yaml,
        FileType::TypeScript,
    ] {
        for extension in file_type.extensions() {
            patterns.push(format!("**/*{extension}"));
        }
    }
    // ... JSON files which are relevant to the analysis, ...
    for pattern in [
        "**/.eslintrc*",
        "**/.xsaccess",
        "**/xs-app.json",
        "**/*.view.json",
        "**/manifest.json",
        "**/package.json",
        "**/*tsconfig*.json",
        "**/codeql-javascript-*.json",
    ] {
        patterns.push(pattern.to_owned());
    }
    // ... but not lock files (unless included by `LGTM_INDEX_FILTERS`), ...
    patterns.push("-**/*.lock".to_owned());
    // ... and files with explicitly specified extensions.
    for (extension, _) in file_types {
        patterns.push(format!("**/*{extension}"));
    }
    // Exclude files whose name strongly suggests they are minified.
    if !allow_minified {
        patterns.push("-**/*.min.js".to_owned());
        patterns.push("-**/*-min.js".to_owned());
    }
    patterns.push("-**/node_modules".to_owned());
    patterns.push("-**/bower_components".to_owned());

    // The user's filters come last, so they take precedence over the built-in ones.
    let base = src.to_string_lossy().replace('\\', "/");
    for pattern in java::split(user_filters.unwrap_or(""), '\n') {
        let pattern = trim(pattern);
        if pattern.is_empty() {
            continue;
        }
        let fields = java::split(pattern, ':');
        let [kind, pattern] = fields[..] else {
            continue;
        };
        let pattern = format!("{base}/{}", trim(pattern));
        patterns.push(if trim(kind) == "exclude" {
            format!("-{pattern}")
        } else {
            pattern
        });
    }
    ProjectLayout::from_lines(patterns.iter().map(String::as_str), None)
        .map_err(|e| ConfigError::User(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_file_types() {
        let spec = " .foo : js \n.bar:Xml\n\nbad\n.baz:typescript\n.foo:yaml\n.x:json:extra";
        let (types, xml) = file_types(Some(spec)).unwrap();
        assert_eq!(
            types,
            [
                (".foo".to_owned(), FileType::Yaml),
                (".baz".to_owned(), FileType::TypeScript)
            ]
        );
        assert_eq!(xml, ["bar"]);
        assert_eq!(
            file_types(Some(".a:html5")).unwrap_err(),
            ConfigError::User("Invalid file type 'HTML5'.".to_owned())
        );
        assert_eq!(
            file_types(Some("x:xml")).unwrap_err(),
            ConfigError::User("Invalid extension 'x'.".to_owned())
        );
    }

    #[test]
    fn parses_csv_like_csv_reader() {
        let records: Vec<_> =
            csv_records("a,b\r\n\"x,y\",\"multi\nline\"\n\"q\"\"q\",z\n\nlast,x,\"open\n")
                .collect();
        assert_eq!(
            records,
            [
                vec!["a", "b"],
                vec!["x,y", "multi\nline"],
                vec!["q\"q", "z"],
                vec![""],
                vec!["last", "x"]
            ]
        );
    }

    #[test]
    fn file_uris() {
        assert_eq!(file_uri_path("/a%20b/c").unwrap(), "/a b/c");
        assert!(matches!(file_uri_path("/a b"), Err(UriError::Invalid)));
        assert!(matches!(
            file_uri_path("host/a"),
            Err(UriError::Rejected(_))
        ));
        assert!(matches!(file_uri_path("/a?q"), Err(UriError::Rejected(_))));
    }

    #[test]
    fn charset_names() {
        assert_eq!(charset("utf8"), Ok(Charset::UTF_8));
        assert_eq!(charset("latin1").map(Charset::name), Ok("ISO-8859-1"));
        assert_eq!(
            charset("bad name").unwrap_err(),
            "Unsupported encoding bad name.\n(eventual cause: IllegalCharsetNameException \"bad name\")"
        );
        assert_eq!(
            charset("no-such").unwrap_err(),
            "Unsupported encoding no-such.\n(eventual cause: UnsupportedCharsetException \"no-such\")"
        );
    }

    #[test]
    fn user_filters() {
        let src = Path::new("/src");
        let user = "exclude: lib\ninclude:lib/keep\n bogus \nexclude:a:b";
        let f = filters(src, &[], false, Some(user)).unwrap();
        assert!(f.include_file("/src/a.js"));
        assert!(!f.include_file("/src/a.min.js"));
        assert!(!f.include_file("/src/lib/a.js"));
        assert!(f.include_file("/src/lib/keep/a.js"));
        assert!(!f.include_file("/src/node_modules/a.js"));
        assert!(!f.include_file("/src/a.txt"));
        assert!(f.include_file("/src/Makefile"));
        assert!(!f.include_file("/src/yarn.lock"));
        assert!(f.include_file("/src/sub/tsconfig.base.json"));
        assert!(!f.include_file("/src/data.json"));
        let f = filters(src, &[(".txt".to_owned(), FileType::Js)], true, None).unwrap();
        assert!(f.include_file("/src/a.txt"));
        assert!(f.include_file("/src/a.min.js"));
        assert_eq!(
            filters(src, &[], false, Some("include:a/**")).unwrap_err(),
            ConfigError::User("Illegal use of '**' in include path".to_owned())
        );
    }
}
