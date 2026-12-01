//! XML extraction (`LGTM_INDEX_XML_MODE=ALL`, or XML file types in `LGTM_INDEX_FILETYPES`).
//!
//! It is done in-process (deviation D3) instead of `AutoBuild#extractXml`'s `codeql database
//! index-files --language xml --size-limit 10m --include-extension <ext>... -- <db>` child
//! process, and reproduces what that command and the XML extractor it runs write: one TRAP file
//! per XML file and a byte copy of the file in the source archive.
//!
//! - [`resolve_files`] ports `ResolveFilesCommand` for the options `index-files` passes;
//! - [`extract_files`] ports `SimpleExtractor#extract` with `XmlExtractor`;
//! - [`populator`] ports `StAXXmlPopulator`, on top of [`wstx`], a port of the Woodstox 3.2.4
//!   parser it uses.

pub mod populator;
pub mod wstx;

use std::collections::HashSet;
use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use codeql_js_trap::output::extractor_env_var_name;
use codeql_js_trap::paths::{
    append_absolute_path, java_file_parent, java_file_path, try_make_canonical,
};
use codeql_js_trap::{Compression, PathTransformer, TrapWriter};

use crate::data::yaml::{EventKind, Parser};
use populator::{PopulateError, Populator};
use wstx::events::{END_DOCUMENT, START_ELEMENT};
use wstx::{Exc, Recycler, StreamReader};

/// `--size-limit 10m`.
pub const SIZE_LIMIT: u64 = 10 * 1024 * 1024;

/// A log message of the XML extraction, as the XML extractor (and `index-files`) print them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum XmlLog {
    /// `[WARN]` (e.g. `Parsing error in file ...`).
    Warn(String),
    /// `[XMLExtractor] [ERROR]` (the marker, then the level), e.g. `Failed to process file ...`.
    Error(String),
    /// The `[XMLExtractor] Processed N files in T ms; ...` statistics line.
    Stats(String),
    /// An error of `index-files` itself (stderr), which `AutoBuild` ignores.
    Fatal(String),
}

impl XmlLog {
    /// The message as the semmle log appender prints it after `prefix` (`[<time>] `):
    /// continuation lines are indented to the message start.
    pub fn format(&self, prefix: &str) -> String {
        let (tag, msg) = match self {
            XmlLog::Warn(m) => ("[WARN] ", m),
            XmlLog::Error(m) => ("[XMLExtractor] [ERROR] ", m),
            XmlLog::Stats(m) => ("[XMLExtractor] ", m),
            XmlLog::Fatal(m) => return m.clone(),
        };
        let head = format!("{prefix}{tag}");
        let indent = " ".repeat(head.chars().count());
        let mut out = head;
        // Line breaks are `\r\n`, `\r` or `\n`.
        for (i, line) in msg.replace("\r\n", "\n").split(['\n', '\r']).enumerate() {
            if i > 0 {
                out.push('\n');
                out.push_str(&indent);
            }
            out.push_str(line);
        }
        out
    }
}

/// Where the XML facts go: the JavaScript extractor's TRAP directory and source archive, which
/// `index-files` hands to the XML extractor.
pub struct XmlOutput {
    pub trap_dir: PathBuf,
    pub source_archive_dir: PathBuf,
    pub compression: Compression,
    pub paths: Arc<PathTransformer>,
}

/// What [`index_files`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct XmlStats {
    pub files_found: usize,
    pub files_extracted: usize,
    pub files_failed: usize,
}

/// Port of `IndexFilesCommand#computeCommandlines` plus running the XML extractor's
/// `index-files.sh` on the result: finds the XML files under `working_dir` (the database's
/// source root) and extracts them.
pub fn index_files(
    working_dir: &Path,
    extensions: &[String],
    out: &XmlOutput,
    log: &mut dyn FnMut(XmlLog),
) -> XmlStats {
    let working_dir = simplify(working_dir);
    if !working_dir.is_dir() {
        log(XmlLog::Fatal(format!(
            "A fatal error occurred: Invalid working directory: {}.",
            working_dir.display()
        )));
        return XmlStats::default();
    }
    let files = resolve_files(&working_dir, extensions, SIZE_LIMIT);
    if files.is_empty() {
        return XmlStats::default();
    }
    let primary_tags = std::env::var("CODEQL_EXTRACTOR_XML_PRIMARY_TAGS").ok();
    extract_files(&files, out, primary_tags.as_deref(), log)
}

/// The source root of a database (`DatabaseProcessCommandCommonOptions#workingDir`): its
/// `sourceLocationForOverlay`, or else its `sourceLocationPrefix`, from `codeql-database.yml`.
pub fn database_source_root(database: &Path) -> Option<PathBuf> {
    let yml = fs::read_to_string(database.join("codeql-database.yml")).ok()?;
    let values = top_level_scalars(&yml);
    let value = |key: &str| values.iter().find(|(k, _)| k == key).map(|(_, v)| v);
    value("sourceLocationForOverlay")
        .or_else(|| value("sourceLocationPrefix"))
        .map(PathBuf::from)
}

/// The non-null scalar values of a YAML document's top-level mapping, by key. The CLI's YAML
/// writer wraps long values onto several lines, so this uses the YAML parser.
fn top_level_scalars(yml: &str) -> Vec<(String, String)> {
    let code_points: Vec<char> = yml.chars().collect();
    let mut parser = Parser::new(&code_points);
    let mut values = Vec::new();
    let (mut depth, mut key) = (0, None);
    while let Ok(Some(event)) = parser.get_event() {
        match event.kind {
            EventKind::MappingStart { .. } | EventKind::SequenceStart { .. } => {
                if depth == 1 {
                    key = None;
                }
                depth += 1;
            }
            EventKind::MappingEnd | EventKind::SequenceEnd => depth -= 1,
            EventKind::Alias { .. } if depth == 1 => key = None,
            EventKind::Scalar {
                value,
                plain_implicit,
                ..
            } if depth == 1 => match key.take() {
                None => key = Some(value),
                Some(k) => {
                    let null =
                        plain_implicit && matches!(&*value, "" | "~" | "null" | "Null" | "NULL");
                    if !null {
                        values.push((k, value));
                    }
                }
            },
            _ => {}
        }
    }
    values
}

/// `Path#toAbsolutePath().normalize()`.
fn simplify(p: &Path) -> PathBuf {
    let abs = std::path::absolute(p).unwrap_or_else(|_| p.to_owned());
    let mut out = PathBuf::new();
    for c in abs.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() && !out.has_root() {
                    out.push(c);
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// Whether a file name matches the `*<ext>` component of the glob `**/*<ext>` that
/// `--include-extension <ext>` adds (`*` and `?` do not match `/`; dot files are matched).
fn matches_extension(name: &[u16], ext: &[u16]) -> bool {
    fn glob(p: &[u16], s: &[u16]) -> bool {
        match p.split_first() {
            None => s.is_empty(),
            Some((&c, rest)) if c == u16::from(b'*') => (0..=s.len()).any(|i| glob(rest, &s[i..])),
            Some((&c, rest)) if c == u16::from(b'?') => !s.is_empty() && glob(rest, &s[1..]),
            Some((&c, rest)) => s.first() == Some(&c) && glob(rest, &s[1..]),
        }
    }
    let mut pattern = vec![u16::from(b'*')];
    pattern.extend_from_slice(ext);
    glob(&pattern, name)
}

/// Port of `ResolveFilesCommand#executeJSON` for `--include-extension <ext>... --size-limit`.
///
/// Finds the regular files under `dir` whose names end in one of `extensions`, at most
/// `size_limit` bytes, without following symbolic links (a symbolic link as `dir` itself yields
/// nothing) and skipping unreadable directories, sorted by their path bytes like
/// `UnixPath#compareTo`.
pub fn resolve_files(dir: &Path, extensions: &[String], size_limit: u64) -> Vec<PathBuf> {
    let root = simplify(dir);
    let exts: Vec<Vec<u16>> = extensions
        .iter()
        .map(|e| e.encode_utf16().collect())
        .collect();
    let mut result = Vec::new();
    match fs::symlink_metadata(&root) {
        Ok(m) if m.is_dir() => {}
        _ => return result,
    }
    let mut dirs = vec![root];
    while let Some(dir) = dirs.pop() {
        // Unreadable directories and entries are skipped (`DiskFileSystem#directChildren`
        // logs them).
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if meta.is_dir() {
                dirs.push(entry.path());
            } else if meta.is_file() {
                let name: Vec<u16> = entry.file_name().to_string_lossy().encode_utf16().collect();
                if exts.iter().any(|e| matches_extension(&name, e)) && meta.len() <= size_limit {
                    result.push(entry.path());
                }
            }
        }
    }
    result.sort_by(|a, b| {
        a.as_os_str()
            .as_encoded_bytes()
            .cmp(b.as_os_str().as_encoded_bytes())
    });
    result
}

/// `ResourceError("Error opening file " + file, FileNotFoundException)`'s message.
fn open_error(file: &Path, e: &std::io::Error) -> String {
    let path = file.display();
    let reason = match e.kind() {
        std::io::ErrorKind::NotFound => "No such file or directory".to_owned(),
        std::io::ErrorKind::PermissionDenied => "Permission denied".to_owned(),
        std::io::ErrorKind::IsADirectory => "Is a directory".to_owned(),
        _ => e.to_string(),
    };
    format!(
        "Error opening file {path}\n(eventual cause: FileNotFoundException \"{path} ({reason})\")"
    )
}

/// Port of `XmlExtractor#shouldExtract`: whether the first element's local or prefixed name is
/// one of `CODEQL_EXTRACTOR_XML_PRIMARY_TAGS` (split at white space). An error aborts the
/// whole extraction, as Java's uncaught `ResourceError` does.
fn should_extract(
    file: &Path,
    tags: &HashSet<String>,
    recycler: &mut Recycler,
) -> Result<bool, String> {
    if tags.is_empty() {
        return Ok(true);
    }
    let bytes: Rc<[u8]> = match fs::read(file) {
        Ok(b) => Rc::from(b),
        Err(e) => return Err(open_error(file, &e)),
    };
    let reading = |e: &Exc| {
        let message = format!("Error reading file {}", simplify(file).display());
        populator::nested_error_message(&message, e)
    };
    let mut parser = match StreamReader::new(bytes, std::mem::take(recycler)) {
        Ok(p) => p,
        Err((e, r)) => {
            *recycler = r;
            return Err(reading(&e));
        }
    };
    let result = loop {
        // `hasNext()`.
        if parser.event_type() == END_DOCUMENT {
            break Ok(false);
        }
        match parser.next() {
            Ok(START_ELEMENT) => {
                let local = match parser.local_name() {
                    Ok(l) => l,
                    Err(e) => break Err(reading(&e)),
                };
                let prefix = match parser.prefix() {
                    Ok(p) => p,
                    Err(e) => break Err(reading(&e)),
                };
                let prefixed = match prefix.as_deref() {
                    None | Some("") => local.to_string(),
                    Some(p) => format!("{p}:{local}"),
                };
                break Ok(tags.contains(&*local) || tags.contains(&prefixed));
            }
            Ok(_) => {}
            Err(e @ (Exc::Stream(_) | Exc::Io(_))) => break Err(reading(&e)),
            Err(e) => break Err(e.message()),
        }
    };
    *recycler = parser.into_recycler();
    result
}

/// Port of `SimpleExtractor#extract` (with `--fileList`, `--outputDir` and
/// `--sourceArchiveDir`) for the XML extractor: extracts the files in order, logging and
/// skipping those that fail.
pub fn extract_files(
    files: &[PathBuf],
    out: &XmlOutput,
    primary_tags: Option<&str>,
    log: &mut dyn FnMut(XmlLog),
) -> XmlStats {
    let start = Instant::now();
    let tags: HashSet<String> = primary_tags.map_or_default(|v| {
        v.split(|c: char| c.is_ascii_whitespace() || ('\x1c'..='\x1f').contains(&c))
            .map(str::to_owned)
            .collect()
    });
    let mut stats = XmlStats {
        files_found: files.len(),
        ..XmlStats::default()
    };
    let mut recycler = Recycler::default();
    let mut total_trap_written: u64 = 0;
    for f in files {
        match should_extract(f, &tags, &mut recycler) {
            Ok(true) => {}
            Ok(false) => continue,
            Err(msg) => {
                // `run()` prints the message and exits: no more files are extracted.
                log(XmlLog::Fatal(msg));
                return stats;
            }
        }
        // A panic (an internal error) ends the XML extraction like a `java.lang.Error`: the
        // separate `index-files` process of the Java extractor died, and its exit status was
        // ignored, so the rest of the database extraction carries on.
        let extracted = panic::catch_unwind(AssertUnwindSafe(|| {
            extract_file(f, out, &mut recycler, log)
        }));
        let extracted = match extracted {
            Ok(extracted) => extracted,
            Err(payload) => {
                if let Some(trap_file) = trap_file_for(f, out) {
                    let _ = fs::remove_file(trap_file);
                }
                log(XmlLog::Fatal(format!(
                    "Exception in thread \"main\" {}",
                    crate::driver::runner::panic_message(payload.as_ref())
                )));
                stats.files_failed += 1;
                return stats;
            }
        };
        let trap_file = match extracted {
            Ok(trap_file) => trap_file,
            Err(Failure::Fatal(e, trap_file)) => {
                // A `java.lang.Error` ends the XML extractor (its exit status is ignored); the
                // remaining files are not extracted. Java leaves the TRAP file unfinished.
                let _ = fs::remove_file(trap_file);
                log(XmlLog::Fatal(format!(
                    "Exception in thread \"main\" {}",
                    e.class_name()
                )));
                stats.files_failed += 1;
                return stats;
            }
            Err(Failure::Failed(e, trap_file)) => {
                log(XmlLog::Error(format!(
                    "Failed to process file {}: {e}",
                    f.display()
                )));
                if let Some(t) = trap_file {
                    let _ = fs::remove_file(t);
                }
                stats.files_failed += 1;
                continue;
            }
        };
        stats.files_extracted += 1;
        total_trap_written += fs::metadata(&trap_file).map_or(0, |m| m.len());
    }
    log(XmlLog::Stats(format!(
        "Processed {} files in {} ms; produced {total_trap_written} bytes of compressed TRAP",
        files.len(),
        start.elapsed().as_millis()
    )));
    stats
}

/// The output location of `transformed` under `root`: `FileUtil#appendAbsolutePath` of its
/// parent, then its name (which keeps any `:`).
fn output_file(root: &Path, transformed: &str) -> Option<PathBuf> {
    let path = java_file_path(transformed);
    let parent = java_file_parent(&path)?;
    let name = Path::new(&path).file_name()?;
    Some(append_absolute_path(root, parent).join(name))
}

/// How extracting a file failed.
enum Failure {
    /// An exception `SimpleExtractor` logs (`e.getClass() + ": " + e.getMessage()`), and the
    /// TRAP file to delete.
    Failed(String, Option<PathBuf>),
    /// A `java.lang.Error`, which ends the extraction.
    Fatal(Exc, PathBuf),
}

impl From<(String, Option<PathBuf>)> for Failure {
    fn from((msg, trap): (String, Option<PathBuf>)) -> Self {
        Failure::Failed(msg, trap)
    }
}

/// The body of `SimpleExtractor#extract`'s loop for one file: the TRAP file written, or how it
/// failed.
/// The TRAP file of the XML file `f`.
fn trap_file_for(f: &Path, out: &XmlOutput) -> Option<PathBuf> {
    let transformed = out.paths.file_as_database_string(f);
    output_file(
        &out.trap_dir,
        &format!("{transformed}.trap{}", out.compression.extension()),
    )
}

#[cfg(test)]
thread_local! {
    /// A file whose extraction panics once its TRAP file has been started, for tests.
    static PANIC_ON: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

fn extract_file(
    f: &Path,
    out: &XmlOutput,
    recycler: &mut Recycler,
    log: &mut dyn FnMut(XmlLog),
) -> Result<PathBuf, Failure> {
    let input_path = try_make_canonical(f);
    let transformed = out.paths.file_as_database_string(f);
    let Some(trap_file) = trap_file_for(f, out) else {
        return Err(Failure::Failed(
            format!(
                "class com.semmle.util.exception.CatastrophicError: Failed to resolve parent folder of file {}",
                f.display()
            ),
            None,
        ));
    };
    if let Some(parent) = trap_file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut tw =
        TrapWriter::create(&trap_file, out.compression, Arc::clone(&out.paths)).map_err(|e| {
            (
                format!("class com.semmle.util.exception.ResourceError: {e}"),
                Some(trap_file.clone()),
            )
        })?;
    #[cfg(test)]
    if PANIC_ON.with_borrow(|p| p.as_deref() == Some(f)) {
        tw.write_comment("partial");
        drop(tw);
        panic!("java.lang.IllegalStateException: injected");
    }
    let bytes: Rc<[u8]> = match fs::read(&input_path) {
        Ok(b) => Rc::from(b),
        Err(e) => {
            return Err(Failure::Failed(
                format!(
                    "class com.semmle.util.exception.ResourceError: {}",
                    open_error(&input_path, &e)
                ),
                Some(trap_file),
            ));
        }
    };
    let mut warn = |msg: String| log(XmlLog::Warn(msg));
    let (result, r) = Populator::new(&input_path, &mut tw, &mut warn)
        .doit(Rc::clone(&bytes), std::mem::take(recycler));
    *recycler = r;
    match result {
        Ok(()) => {}
        Err(PopulateError::Runtime(e)) if e.is_fatal() => {
            drop(tw);
            return Err(Failure::Fatal(e, trap_file));
        }
        Err(e) => {
            drop(tw);
            return Err(Failure::Failed(e.describe(), Some(trap_file)));
        }
    }
    if let Some(archived) = output_file(&out.source_archive_dir, &transformed) {
        if let Some(parent) = archived.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Err(e) = fs::write(&archived, &bytes) {
            drop(tw);
            return Err(Failure::Failed(
                format!("class com.semmle.util.exception.ResourceError: {e}"),
                Some(trap_file),
            ));
        }
    }
    tw.finish().map_err(|e| {
        Failure::Failed(
            format!("class com.semmle.util.exception.ResourceError: {e}"),
            Some(trap_file.clone()),
        )
    })?;
    Ok(trap_file)
}

/// The XML output directories: the JavaScript extractor's TRAP directory and source archive.
///
/// These are `CODEQL_EXTRACTOR_JAVASCRIPT_TRAP_DIR` and `..._SOURCE_ARCHIVE_DIR`, which
/// `index-files` passes to the XML extractor for the same database.
pub fn env_output_dirs() -> Option<(PathBuf, PathBuf)> {
    let get = |name: &str| {
        std::env::var_os(extractor_env_var_name("javascript", name)).map(PathBuf::from)
    };
    Some((get("TRAP_DIR")?, get("SOURCE_ARCHIVE_DIR")?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn a_panic_ends_the_xml_extraction_without_a_partial_trap_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        let files = [root.join("a.xml"), root.join("b.xml")];
        for f in &files {
            fs::write(f, "<a/>").unwrap();
        }
        let out = XmlOutput {
            trap_dir: root.join("trap"),
            source_archive_dir: root.join("src"),
            compression: Compression::Zstd,
            paths: Arc::new(PathTransformer::default()),
        };
        PANIC_ON.with_borrow_mut(|p| *p = Some(files[0].clone()));
        let mut logged = Vec::new();
        let stats = extract_files(&files, &out, None, &mut |line| logged.push(line));
        PANIC_ON.with_borrow_mut(|p| *p = None);
        assert_eq!(
            logged,
            [XmlLog::Fatal(
                "Exception in thread \"main\" java.lang.IllegalStateException: injected".to_owned()
            )]
        );
        assert_eq!((stats.files_extracted, stats.files_failed), (0, 1));
        // The partial TRAP file is removed, and the remaining files are not extracted.
        for f in &files {
            assert!(!trap_file_for(f, &out).unwrap().exists(), "{}", f.display());
        }
    }

    #[test]
    fn extension_globs() {
        assert!(matches_extension(&units("a.xml"), &units("xml")));
        assert!(matches_extension(&units("fooxml"), &units("xml")));
        assert!(matches_extension(&units(".xml"), &units("xml")));
        assert!(!matches_extension(&units("a.XML"), &units("xml")));
        assert!(matches_extension(&units("a.b"), &units("?b")));
    }

    #[test]
    fn database_yml_values() {
        let yml = "---\nsourceLocationPrefix: /a/some\n  folder/b\nunicodeNewlines: false\n\
                   columnKind: \"utf16\"\nprimaryLanguage: \"javascript\"\n\
                   creationMetadata:\n  sha: x\nq: \"/a\\u00e9\"\nn: null\n";
        assert_eq!(
            top_level_scalars(yml),
            [
                ("sourceLocationPrefix", "/a/some folder/b"),
                ("unicodeNewlines", "false"),
                ("columnKind", "utf16"),
                ("primaryLanguage", "javascript"),
                ("q", "/a\u{e9}"),
            ]
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
        );
    }

    #[test]
    fn log_format() {
        assert_eq!(
            XmlLog::Warn("a\n b".into()).format("[t] "),
            "[t] [WARN] a\n            b"
        );
    }
}
