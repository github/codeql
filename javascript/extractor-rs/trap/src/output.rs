//! Where extractor output goes: TRAP files and the source archive.
//!
//! Port of `com.semmle.util.extraction.ExtractorOutputConfig`,
//! `com.semmle.util.trap.{DefaultTrapWriterFactory,FileBackedTrapWriterFactory}` and
//! `com.semmle.util.srcarchive.{DefaultSourceArchive,FileBackedSourceArchive}`.

use std::env;
use std::fmt;
use std::fs;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::paths::{PathTransformer, append_absolute_path};
use crate::writer::{Compression, TrapWriter};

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
    pub fn from_env(
        language: &str,
        compression: Compression,
        paths: Arc<PathTransformer>,
    ) -> Result<Self, OutputError> {
        let trap_var = extractor_env_var_name(language, "TRAP_DIR");
        let Some(trap_dir) = first_non_empty(&[&trap_var, "TRAP_FOLDER"]) else {
            return Err(OutputError::User(format!(
                "Neither TRAP_FOLDER nor {trap_var} was set."
            )));
        };
        let trap_writers =
            TrapWriterFactory::new(trap_dir.into(), compression, Arc::clone(&paths))?;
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
    fs::create_dir_all(dir).map_err(|source| OutputError::Io {
        message: if dir.exists() && !dir.is_dir() {
            format!("Can't create {} -- already exists as a file", dir.display())
        } else {
            format!("Can't create {}", dir.display())
        },
        source,
    })
}

/// Creates one TRAP file per source file under a TRAP directory, named after the file's
/// database path.
#[derive(Debug, Clone)]
pub struct TrapWriterFactory {
    trap_dir: PathBuf,
    compression: Compression,
    paths: Arc<PathTransformer>,
}

impl TrapWriterFactory {
    /// Port of `DefaultTrapWriterFactory(String)`; creates `trap_dir`.
    pub fn new(
        trap_dir: PathBuf,
        compression: Compression,
        paths: Arc<PathTransformer>,
    ) -> Result<Self, OutputError> {
        mkdirs(&trap_dir)?;
        Ok(TrapWriterFactory {
            trap_dir,
            compression,
            paths,
        })
    }

    pub fn compression(&self) -> Compression {
        self.compression
    }

    pub fn paths(&self) -> &Arc<PathTransformer> {
        &self.paths
    }

    /// The TRAP file for `file`: `<trap dir>/<database path>.trap<ext>`, creating its parent
    /// directory. Port of `FileBackedTrapWriterFactory#getTrapFileFor`.
    pub fn trap_file_for(&self, file: &Path) -> Result<PathBuf, OutputError> {
        let database_path = self.paths.file_as_database_string(file);
        let trap_file = append_absolute_path(
            &self.trap_dir,
            &format!("{database_path}.trap{}", self.compression.extension()),
        );
        if let Some(parent) = trap_file.parent() {
            mkdirs(parent)?;
        }
        Ok(trap_file)
    }

    /// A writer for the TRAP file of `file`, truncating any existing one.
    /// Port of `FileBackedTrapWriterFactory#mkTrapWriter`.
    pub fn trap_writer(&self, file: &Path) -> Result<TrapWriter, OutputError> {
        let trap_file = self.trap_file_for(file)?;
        TrapWriter::create(&trap_file, self.compression, Arc::clone(&self.paths)).map_err(
            |source| OutputError::Io {
                message: format!(
                    "Failed to created the parent directory for output file {}, or could not \
                     write to this directory",
                    trap_file.display()
                ),
                source,
            },
        )
    }
}

/// Appends the bytes of `from` to `to`, creating it if needed. Concatenated gzip members and
/// zstd frames decompress to the concatenated TRAP, which the trap cache relies on.
///
/// Port of `FileUtil#append(File, File)`.
pub fn append_file(from: &Path, to: &Path) -> io::Result<()> {
    let mut input = fs::File::open(from)?;
    let mut output = fs::OpenOptions::new().create(true).append(true).open(to)?;
    io::copy(&mut input, &mut output)?;
    Ok(())
}

/// The contents of a TRAP file, decompressed according to its extension (`.gz`, `.zst`, or
/// none). Concatenated gzip members and zstd frames (as the TRAP cache appends them) are read
/// as one text.
pub fn read_trap(file: &Path) -> io::Result<Vec<u8>> {
    let bytes = fs::read(file)?;
    let name = file.as_os_str().to_string_lossy();
    if name.ends_with(".gz") {
        let mut text = Vec::new();
        flate2::read::MultiGzDecoder::new(&*bytes).read_to_end(&mut text)?;
        Ok(text)
    } else if name.ends_with(".zst") {
        zstd::decode_all(&*bytes)
    } else {
        Ok(bytes)
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("codeql-js-trap-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::canonicalize(dir).unwrap()
    }

    fn decompress(file: &Path, _: Compression) -> String {
        String::from_utf8(read_trap(file).unwrap()).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn writes_trap_files_and_archive() {
        let dir = temp_dir("output");
        let src = dir.join("src");
        fs::create_dir_all(&src).unwrap();
        let file = src.join("a.js");
        fs::write(&file, "x").unwrap();
        for compression in [Compression::None, Compression::Gzip, Compression::Zstd] {
            let factory =
                TrapWriterFactory::new(dir.join("trap"), compression, Arc::default()).unwrap();
            let mut tw = factory.trap_writer(&file).unwrap();
            let label = tw.populate_file(&file);
            tw.add_tuple("numlines", &[label.into(), 1.into(), 1.into(), 0.into()]);
            tw.finish().unwrap();
            let trap_file = factory.trap_file_for(&file).unwrap();
            assert_eq!(
                trap_file,
                dir.join(format!(
                    "trap{}.trap{}",
                    file.display(),
                    compression.extension()
                ))
            );
            // A second compressed member/frame, as appended from the trap cache.
            let extra = dir.join(format!("extra.trap{}", compression.extension()));
            let mut tw = TrapWriter::create(&extra, compression, Arc::default()).unwrap();
            tw.add_tuple("t", &[1.into()]);
            drop(tw);
            append_file(&extra, &trap_file).unwrap();
            let text = decompress(&trap_file, compression);
            assert!(text.starts_with(&format!("#10000=@\"{};sourcefile\"\n", file.display())));
            assert!(text.ends_with("numlines(#10000,1,1,0)\nt(1)\n"), "{text}");
        }
        let archive = SourceArchive::new(dir.join("src-archive"), Arc::default()).unwrap();
        archive.add(&file, "contents é").unwrap();
        assert_eq!(
            fs::read_to_string(dir.join(format!("src-archive{}", file.display()))).unwrap(),
            "contents é"
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
