//! Mapping source files to their database paths.
//!
//! Port of `com.semmle.util.trap.pathtransformers.{PathTransformer,ProjectLayoutTransformer}` and
//! the `com.semmle.util.files.FileUtil` helpers they use. Java models paths as `java.io.File`
//! strings; we do the same with `String`s and convert at the edges.

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::layout::{LayoutError, ProjectLayout};

/// Converts source files to the canonical, normalised, possibly rewritten path strings stored in
/// the database (and used to name TRAP and source-archive files).
#[derive(Debug, Clone, Default)]
pub struct PathTransformer {
    layout: Option<ProjectLayout>,
    preserve_symlinks: bool,
}

/// An error loading the path transformer named by `CODEQL_PATH_TRANSFORMER`.
#[derive(Debug)]
pub enum PathTransformerError {
    Io { path: PathBuf, source: io::Error },
    Layout(LayoutError),
}

impl std::fmt::Display for PathTransformerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PathTransformerError::Io { path, source } => {
                write!(f, "Failed to read {}: {source}", path.display())
            }
            PathTransformerError::Layout(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for PathTransformerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PathTransformerError::Io { source, .. } => Some(source),
            PathTransformerError::Layout(e) => Some(e),
        }
    }
}

impl PathTransformer {
    pub fn new(layout: Option<ProjectLayout>, preserve_symlinks: bool) -> Self {
        PathTransformer {
            layout,
            preserve_symlinks,
        }
    }

    /// The transformer configured by the environment: the project layout named by
    /// `CODEQL_PATH_TRANSFORMER` (or `SEMMLE_PATH_TRANSFORMER`), and `SEMMLE_PRESERVE_SYMLINKS`.
    ///
    /// Port of `PathTransformer#std` plus the environment lookup in `#fileAsDatabaseString`.
    /// Java resolves both lazily on every call; the extractor's environment does not change
    /// during extraction, so we read it once.
    pub fn from_env() -> Result<Self, PathTransformerError> {
        let layout = env::var_os("CODEQL_PATH_TRANSFORMER")
            .or_else(|| env::var_os("SEMMLE_PATH_TRANSFORMER"))
            .map(|file| load_layout(Path::new(&file)))
            .transpose()?;
        // Java: `Boolean.valueOf(...)`.
        let preserve_symlinks = env::var("SEMMLE_PRESERVE_SYMLINKS")
            .is_ok_and(|value| value.eq_ignore_ascii_case("true"));
        Ok(PathTransformer::new(layout, preserve_symlinks))
    }

    /// Converts a file to its path in the database: canonical, absolute, with `/` separators,
    /// then rewritten by the project layout.
    ///
    /// Port of `PathTransformer#fileAsDatabaseString`.
    pub fn file_as_database_string(&self, file: &Path) -> String {
        let path = java_file_path(&file.to_string_lossy());
        // `/modules/...` paths are kept as they are (Java avoids turning them into `C:/modules/...`
        // on Windows): `^[/\\]modules[/\\].*`.
        if let Some(rest) = path.strip_prefix(['/', '\\'])
            && let Some(rest) = rest.strip_prefix("modules")
            && rest.starts_with(['/', '\\'])
            && !rest.contains(['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}'])
        {
            return path.replace('\\', "/");
        }
        let path = if self.preserve_symlinks {
            simplify_path(file)
        } else {
            try_make_canonical(file)
        };
        self.transform(normalise_path(&path.to_string_lossy()))
    }

    /// Applies the project layout to a normalised path; paths it excludes are left unchanged.
    ///
    /// Port of `ProjectLayoutTransformer#transform`.
    pub fn transform(&self, input: String) -> String {
        let Some(layout) = &self.layout else {
            return input;
        };
        if is_windows_path(&input, 0) {
            match layout.artificial_path(&format!("/{input}")) {
                None => input,
                Some(result) if is_windows_path(&result, 1) && result.starts_with('/') => {
                    result[1..].to_owned()
                }
                Some(result) => result,
            }
        } else {
            layout.artificial_path(&input).unwrap_or(input)
        }
    }
}

/// Reads a project-layout file (Java: `new ProjectLayout(File)`).
pub fn load_layout(file: &Path) -> Result<ProjectLayout, PathTransformerError> {
    let bytes = fs::read(file).map_err(|source| PathTransformerError::Io {
        path: file.to_owned(),
        source,
    })?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    ProjectLayout::parse(text, Some(&java_file_path(&file.to_string_lossy())))
        .map_err(PathTransformerError::Layout)
}

/// Port of `ProjectLayoutTransformer#isWindowsPath`.
fn is_windows_path(s: &str, start_at: usize) -> bool {
    let b = s.as_bytes();
    b.len() >= 3 + start_at
        && b[start_at] != b'/'
        && b[start_at + 1] == b':'
        && b[start_at + 2] == b'/'
}

/// Port of `FileUtil#normalisePath`: upper-cases a leading drive letter and turns backslashes
/// into forward slashes.
pub fn normalise_path(path: &str) -> String {
    let mut result = path.replace('\\', "/");
    if let [drive @ b'a'..=b'z', b':', ..] = result.as_bytes() {
        let upper = drive.to_ascii_uppercase() as char;
        result.replace_range(0..1, upper.encode_utf8(&mut [0; 1]));
    }
    result
}

/// Port of `FileUtil#tryMakeCanonical` (`File#getCanonicalFile`, falling back to
/// `FileUtil#simplifyPath`).
///
/// Like the JDK on Unix, this resolves symbolic links in the longest existing prefix of the
/// absolute path and appends the rest, then removes `.` and `..` components lexically.
/// On Windows this also resolves `subst` and mapped drives and junctions, which
/// `File#getCanonicalFile` does not; autobuild walks the real source root, so database paths
/// still match Java's (see the `subst` integration test).
pub fn try_make_canonical(file: &Path) -> PathBuf {
    let absolute = absolute(file);
    if let Ok(canonical) = real_path(&absolute) {
        return canonical;
    }
    let components: Vec<_> = absolute.components().collect();
    for split in (1..components.len()).rev() {
        let existing: PathBuf = components[..split].iter().collect();
        if let Ok(mut canonical) = real_path(&existing) {
            canonical.extend(&components[split..]);
            return lexically_normalise(&canonical);
        }
    }
    lexically_normalise(&absolute)
}

/// Port of `FileUtil#simplifyPath`: `file.toPath().toAbsolutePath().normalize()`.
pub fn simplify_path(file: &Path) -> PathBuf {
    lexically_normalise(&absolute(file))
}

/// Java `File#getAbsoluteFile`: relative to the working directory, not normalised.
pub fn absolute(file: &Path) -> PathBuf {
    std::path::absolute(file).unwrap_or_else(|_| file.to_owned())
}

/// Removes `.` components and resolves `..` against the preceding name, as `Path#normalize` does
/// (`..` at the root is dropped; leading `..` of a relative path are kept).
pub fn lexically_normalise(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(result.components().next_back(), Some(Component::Normal(_))) {
                    result.pop();
                } else if !result.has_root() {
                    result.push(component);
                }
            }
            c => result.push(c),
        }
    }
    result
}

/// `Path#toRealPath`: the canonical path, without the `\\?\` verbatim prefix that
/// `fs::canonicalize` adds on Windows (the JDK does not).
pub fn real_path(path: &Path) -> io::Result<PathBuf> {
    fs::canonicalize(path).map(strip_verbatim)
}

fn strip_verbatim(path: PathBuf) -> PathBuf {
    if cfg!(windows) {
        let s = path.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path
}

/// The path string of a `java.io.File` created from `path`.
///
/// On Unix, repeated slashes are collapsed and a trailing slash is removed (Java
/// `UnixFileSystem#normalize`); on Windows, slashes become backslashes and are collapsed likewise
/// (keeping a leading UNC `\\`).
pub fn java_file_path(path: &str) -> String {
    let sep = std::path::MAIN_SEPARATOR;
    let mut result = String::with_capacity(path.len());
    let mut chars = path.chars().peekable();
    if cfg!(windows) && path.starts_with(['/', '\\']) && path[1..].starts_with(['/', '\\']) {
        result.push(sep);
        chars.next();
    }
    let mut prev_sep = false;
    for c in chars {
        let c = if cfg!(windows) && c == '/' { '\\' } else { c };
        if c == sep {
            if !prev_sep {
                result.push(c);
            }
            prev_sep = true;
        } else {
            result.push(c);
            prev_sep = false;
        }
    }
    if result.len() > prefix_length(&result).max(1) && result.ends_with(sep) {
        result.pop();
    }
    result
}

/// Length of the root prefix of a normalised `java.io.File` path (Java `FileSystem#prefixLength`).
fn prefix_length(path: &str) -> usize {
    let b = path.as_bytes();
    if cfg!(windows) {
        match b {
            [b'\\', b'\\', ..] => 2,
            [_, b':', b'\\', ..] => 3,
            [_, b':', ..] => 2,
            [b'\\', ..] => 1,
            _ => 0,
        }
    } else {
        usize::from(b.first() == Some(&b'/'))
    }
}

/// The parent of a normalised `java.io.File` path, or `None` (Java `File#getParent`).
pub fn java_file_parent(path: &str) -> Option<&str> {
    let prefix = prefix_length(path);
    match path.rfind(std::path::MAIN_SEPARATOR) {
        Some(i) if i >= prefix => Some(&path[..i]),
        _ if prefix > 0 && path.len() > prefix => Some(&path[..prefix]),
        _ => None,
    }
}

/// Port of `FileUtil#appendAbsolutePath`: the file under `root` for an absolute database path,
/// with `:` replaced by `_` (Windows drive letters).
pub fn append_absolute_path(root: &Path, absolute_path: &str) -> PathBuf {
    let mut result = absolute(root);
    for component in absolute_path.replace(':', "_").split(['/', '\\']) {
        if !component.is_empty() {
            result.push(component);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexically_normalises_like_java() {
        let n = |p: &str| lexically_normalise(Path::new(p));
        assert_eq!(n("/a/./b/../c"), PathBuf::from("/a/c"));
        assert_eq!(n("/../a"), PathBuf::from("/a"));
        assert_eq!(n("../../a/b/.."), PathBuf::from("../../a"));
    }

    #[test]
    fn normalises_drive_letters_and_separators() {
        assert_eq!(normalise_path(r"c:\foo\bar"), "C:/foo/bar");
        assert_eq!(normalise_path("/foo/bar"), "/foo/bar");
    }

    #[cfg(unix)]
    #[test]
    fn java_files() {
        assert_eq!(java_file_path("/a//b/"), "/a/b");
        assert_eq!(java_file_path("/"), "/");
        assert_eq!(java_file_path("//"), "/");
        assert_eq!(java_file_parent("/a/b"), Some("/a"));
        assert_eq!(java_file_parent("/a"), Some("/"));
        assert_eq!(java_file_parent("/"), None);
        assert_eq!(java_file_parent("a/b"), Some("a"));
        assert_eq!(java_file_parent("a"), None);
        assert_eq!(java_file_parent(""), None);
    }

    #[cfg(windows)]
    #[test]
    fn windows_files() {
        assert_eq!(java_file_path("//server/share//x/"), r"\\server\share\x");
        assert_eq!(
            java_file_parent(r"\\server\share\x"),
            Some(r"\\server\share")
        );
        assert_eq!(java_file_parent(r"C:\a"), Some(r"C:\"));
        assert_eq!(java_file_parent(r"C:\"), None);
        assert_eq!(
            strip_verbatim(PathBuf::from(r"\\?\UNC\server\share\x")),
            Path::new(r"\\server\share\x")
        );
        assert_eq!(
            strip_verbatim(PathBuf::from(r"\\?\C:\a")),
            Path::new(r"C:\a")
        );
    }

    #[cfg(unix)]
    #[test]
    fn appends_absolute_paths() {
        assert_eq!(
            append_absolute_path(Path::new("/trap"), "/home/x/a.js.trap.gz"),
            Path::new("/trap/home/x/a.js.trap.gz")
        );
        assert_eq!(
            append_absolute_path(Path::new("/trap/"), "C:/x/a.js"),
            Path::new("/trap/C_/x/a.js")
        );
    }

    #[cfg(unix)]
    #[test]
    fn database_strings() {
        let pt = PathTransformer::default();
        assert_eq!(
            pt.file_as_database_string(Path::new("/modules/x//y")),
            "/modules/x/y"
        );
        assert_eq!(
            simplify_path(Path::new("/../a/./b/../c.js")),
            Path::new("/a/c.js")
        );
        // Missing files: the existing prefix is canonicalised, the rest normalised lexically.
        let root = real_path(&env::temp_dir()).unwrap();
        let missing = root.join("codeql-js-trap-no-such-dir/./a/../b.js");
        assert_eq!(
            pt.file_as_database_string(&missing),
            format!("{}/codeql-js-trap-no-such-dir/b.js", root.display())
        );
        let layout = ProjectLayout::parse(&format!("#/src\n{}//\n", root.display()), None).unwrap();
        let pt = PathTransformer::new(Some(layout), false);
        assert_eq!(
            pt.file_as_database_string(&root.join("x/y.js")),
            "/src/x/y.js"
        );
        assert_eq!(
            pt.file_as_database_string(Path::new("/elsewhere/y.js")),
            "/elsewhere/y.js"
        );
    }
}
