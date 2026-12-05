//! Where extractor output goes: TRAP files and the source archive.
//!
//! Port of `com.semmle.util.extraction.ExtractorOutputConfig`,
//! `com.semmle.util.trap.{DefaultTrapWriterFactory,FileBackedTrapWriterFactory}` and
//! `com.semmle.util.srcarchive.{DefaultSourceArchive,FileBackedSourceArchive}`.

use std::env;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use crate::paths::{PathTransformer, append_absolute_path, lexically_normalise};

/// An error setting up or writing extractor output.
#[derive(Debug)]
pub enum OutputError {
    /// A configuration problem the user must fix (Java `UserError`).
    User(String),
    /// A file-system operation failed (Java `ResourceError`).
    Io { message: String, source: io::Error },
}

impl fmt::Display for OutputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OutputError::User(message) => f.write_str(message),
            OutputError::Io { message, source } => write!(f, "{message}: {source}"),
        }
    }
}

impl std::error::Error for OutputError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            OutputError::User(_) => None,
            OutputError::Io { source, .. } => Some(source),
        }
    }
}

/// The TRAP writer factory and source archive configured by the environment.
#[derive(Debug, Clone)]
pub struct ExtractorOutputConfig {
    pub trap_writers: TrapWriterFactory,
    pub source_archive: SourceArchive,
}

impl ExtractorOutputConfig {
    /// Configuration from `CODEQL_EXTRACTOR_<LANG>_TRAP_DIR` (or `TRAP_FOLDER`) and
    /// `CODEQL_EXTRACTOR_<LANG>_SOURCE_ARCHIVE_DIR` (or `SOURCE_ARCHIVE`); creates both
    /// directories.
    ///
    /// Port of `ExtractorOutputConfig(Language)`.
    pub fn from_env(language: &str, paths: Arc<PathTransformer>) -> Result<Self, OutputError> {
        let trap_var = extractor_env_var_name(language, "TRAP_DIR");
        let Some(trap_dir) = first_non_empty(&[&trap_var, "TRAP_FOLDER"]) else {
            return Err(OutputError::User(format!(
                "Neither TRAP_FOLDER nor {trap_var} was set."
            )));
        };
        let trap_writers = TrapWriterFactory::new(trap_dir.into(), Arc::clone(&paths))?;
        let archive_var = extractor_env_var_name(language, "SOURCE_ARCHIVE_DIR");
        let Some(archive_dir) = first_non_empty(&[&archive_var, "SOURCE_ARCHIVE"]) else {
            return Err(OutputError::User(format!(
                "Neither of the environment variables {archive_var} and SOURCE_ARCHIVE are set."
            )));
        };
        let source_archive = SourceArchive::new(archive_dir.into(), paths)?;
        Ok(ExtractorOutputConfig {
            trap_writers,
            source_archive,
        })
    }
}

/// Port of `Env#extractorEnvVarName`.
pub fn extractor_env_var_name(language: &str, name: &str) -> String {
    format!("CODEQL_EXTRACTOR_{}_{name}", language.to_uppercase())
}

/// Port of `Env#getFirstNonEmpty`.
fn first_non_empty(vars: &[&str]) -> Option<String> {
    vars.iter()
        .find_map(|var| env::var(var).ok().filter(|value| !value.is_empty()))
}

/// Port of `FileUtil#mkdirs`.
fn mkdirs(dir: &Path) -> Result<(), OutputError> {
    create_directories(dir).map_err(|source| OutputError::Io {
        message: if source.kind() == io::ErrorKind::AlreadyExists {
            format!("Can't create {} -- already exists as a file", dir.display())
        } else {
            format!("Can't create {}", dir.display())
        },
        source,
    })
}

/// Port of `Files#createDirectories`.
///
/// Unlike `fs::create_dir_all`, it creates only the directories of the lexically normalised path
/// below the nearest existing ancestor, never a missing directory that a later `..` cancels: for
/// `a/missing/../b` it creates `a/b`, so the path itself still does not resolve and opening a file
/// under it fails, as in Java.
pub fn create_directories(dir: &Path) -> io::Result<()> {
    // Java tries `mkdir` first; an existing directory is the common case and ends the same way.
    if dir.is_dir() {
        return Ok(());
    }
    match create_and_check_is_directory(dir) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => {}
        result => return result,
    }
    let abs_dir = std::path::absolute(dir)?;
    let mut ancestor = abs_dir.parent();
    let existing = loop {
        let Some(parent) = ancestor else {
            return Err(io::Error::other(format!(
                "{}: Unable to determine if root directory exists",
                abs_dir.display()
            )));
        };
        match fs::metadata(parent) {
            Ok(_) => break parent,
            Err(e) if e.kind() == io::ErrorKind::NotFound => ancestor = parent.parent(),
            Err(e) => return Err(e),
        }
    };
    let names = relativize(existing, &abs_dir);
    let mut child = existing.to_path_buf();
    if names.as_os_str().is_empty() {
        return create_and_check_is_directory(&child);
    }
    for name in names.components() {
        child.push(name);
        create_and_check_is_directory(&child)?;
    }
    Ok(())
}

/// Port of `Files#createAndCheckIsDirectory`.
fn create_and_check_is_directory(dir: &Path) -> io::Result<()> {
    match fs::create_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && dir.is_dir() => Ok(()),
        result => result,
    }
}

/// `base.relativize(child)` for absolute paths (Java `UnixPath#relativize`): both are normalised
/// lexically, then a `..` for each name of `base` past their common prefix is followed by the
/// rest of `child`.
fn relativize(base: &Path, child: &Path) -> PathBuf {
    let base = lexically_normalise(base);
    let child = lexically_normalise(child);
    let common = base
        .components()
        .zip(child.components())
        .take_while(|(b, c)| b == c)
        .count();
    let mut result: PathBuf = base
        .components()
        .skip(common)
        .map(|_| Component::ParentDir)
        .collect();
    result.extend(child.components().skip(common));
    result
}

/// Creates one TRAP file per source file under a TRAP directory, named after the file's
/// database path.
#[derive(Debug, Clone)]
pub struct TrapWriterFactory {
    trap_dir: PathBuf,
    paths: Arc<PathTransformer>,
}

impl TrapWriterFactory {
    /// Port of `DefaultTrapWriterFactory(String)`; creates `trap_dir`.
    pub fn new(trap_dir: PathBuf, paths: Arc<PathTransformer>) -> Result<Self, OutputError> {
        mkdirs(&trap_dir)?;
        Ok(TrapWriterFactory { trap_dir, paths })
    }

    pub fn paths(&self) -> &Arc<PathTransformer> {
        &self.paths
    }

    /// The TRAP file for `file`: `<trap dir>/<database path>.trap.zst`, creating its parent
    /// directory. Port of `FileBackedTrapWriterFactory#getTrapFileFor`.
    pub fn trap_file_for(&self, file: &Path) -> Result<PathBuf, OutputError> {
        let database_path = self.paths.file_as_database_string(file);
        let trap_file = append_absolute_path(&self.trap_dir, &format!("{database_path}.trap.zst"));
        if let Some(parent) = trap_file.parent() {
            mkdirs(parent)?;
        }
        Ok(trap_file)
    }
}

/// Appends the bytes of `from` to `to`, creating it if needed. Concatenated zstd frames
/// decompress to the concatenated TRAP, which the trap cache relies on.
///
/// Port of `FileUtil#append(File, File)`.
pub fn append_file(from: &Path, to: &Path) -> io::Result<()> {
    let mut input = fs::File::open(from)?;
    let mut output = fs::OpenOptions::new().create(true).append(true).open(to)?;
    io::copy(&mut input, &mut output)?;
    Ok(())
}

/// The decompressed contents of a TRAP file. Concatenated zstd frames (as the TRAP cache appends
/// them) are read as one text.
pub fn read_trap(file: &Path) -> io::Result<Vec<u8>> {
    zstd::decode_all(&*fs::read(file)?)
}

/// Copies extracted source files into the source archive, under their database paths.
#[derive(Debug, Clone)]
pub struct SourceArchive {
    root: PathBuf,
    paths: Arc<PathTransformer>,
}

impl SourceArchive {
    /// Port of `DefaultSourceArchive(String)`; creates `root`.
    pub fn new(root: PathBuf, paths: Arc<PathTransformer>) -> Result<Self, OutputError> {
        mkdirs(&root)?;
        Ok(SourceArchive { root, paths })
    }

    /// Where `file` is archived. Port of `FileBackedSourceArchive#archiveFile` (which also
    /// creates the parent directory; see [`SourceArchive::add`]).
    pub fn archive_file(&self, file: &Path) -> PathBuf {
        append_absolute_path(&self.root, &self.paths.file_as_database_string(file))
    }

    /// Archives `file` with the given (decoded) contents, written as UTF-8. As in Java, failing
    /// to create the parent directory is an error, but a failed write is ignored.
    ///
    /// Port of `FileBackedSourceArchive#add(File, String)`.
    pub fn add(&self, file: &Path, contents: &str) -> Result<(), OutputError> {
        let archive_file = self.archive_file(file);
        if let Some(parent) = archive_file.parent() {
            mkdirs(parent)?;
        }
        let _ = fs::write(&archive_file, contents);
        Ok(())
    }
}

// The expected paths are Unix paths.
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::writer::TrapWriter;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("codeql-js-trap-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        crate::paths::real_path(&dir).unwrap()
    }

    #[test]
    fn creates_only_the_directories_of_the_normalised_path() {
        let dir = temp_dir("mkdirs");
        // Nothing cancels `missing` but its `..`, so it is not created: `a` is, but the path
        // itself does not resolve.
        let through_missing = dir.join("missing/../a");
        create_directories(&through_missing).unwrap();
        assert!(dir.join("a").is_dir());
        assert!(!dir.join("missing").exists());
        assert!(!through_missing.exists());
        // Through an existing directory, it does.
        let through_a = dir.join("a/../b/c");
        create_directories(&through_a).unwrap();
        assert!(through_a.is_dir() && dir.join("b/c").is_dir());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn writes_trap_files_and_archive() {
        let dir = temp_dir("output");
        let src = dir.join("src");
        fs::create_dir_all(&src).unwrap();
        let file = src.join("a.js");
        fs::write(&file, "x").unwrap();
        let factory = TrapWriterFactory::new(dir.join("trap"), Arc::default()).unwrap();
        let trap_file = factory.trap_file_for(&file).unwrap();
        let mut tw = TrapWriter::create(&trap_file, Arc::default()).unwrap();
        let label = tw.populate_file(&file);
        tw.add_tuple("numlines", &[label.into(), 1.into(), 1.into(), 0.into()]);
        tw.finish().unwrap();
        assert_eq!(
            trap_file,
            dir.join(format!("trap{}.trap.zst", file.display()))
        );
        // A second zstd frame, as appended from the trap cache.
        let extra = dir.join("extra.trap.zst");
        let mut tw = TrapWriter::create(&extra, Arc::default()).unwrap();
        tw.add_tuple("t", &[1.into()]);
        drop(tw);
        append_file(&extra, &trap_file).unwrap();
        let text = String::from_utf8(read_trap(&trap_file).unwrap()).unwrap();
        assert!(text.starts_with(&format!("#10000=@\"{};sourcefile\"\n", file.display())));
        assert!(text.ends_with("numlines(#10000,1,1,0)\nt(1)\n"), "{text}");
        let archive = SourceArchive::new(dir.join("src-archive"), Arc::default()).unwrap();
        archive.add(&file, "contents é").unwrap();
        assert_eq!(
            fs::read_to_string(dir.join(format!("src-archive{}", file.display()))).unwrap(),
            "contents é"
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
