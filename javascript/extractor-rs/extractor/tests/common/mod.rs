//! Helpers shared by the integration tests.

// Each test crate uses only some of the helpers.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use codeql_js_trap::layout::ProjectLayout;
use codeql_js_trap::output::read_trap;
use codeql_js_trap::paths::{normalise_path, real_path};

/// A temporary directory, by its canonical path, with `files` written under its `src`.
pub fn source_tree<C: AsRef<[u8]>>(files: &[(&str, C)]) -> (tempfile::TempDir, PathBuf) {
    // Not tempfile's default `.tmp` prefix: AutoBuild's default filter `-**/*.*` also matches a
    // dotted directory, which would exclude the extensionless files below it.
    let dir = tempfile::Builder::new().prefix("tree").tempdir().unwrap();
    let root = real_path(dir.path()).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    for (path, contents) in files {
        let path = root.join("src").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    (dir, root)
}

/// Marks `path` hidden for `File#isHidden`, which on Windows reads the hidden attribute (on Unix,
/// a name starting with a dot is hidden).
pub fn hide(path: &Path) {
    if cfg!(windows) {
        let status = Command::new("attrib").arg("+h").arg(path).status().unwrap();
        assert!(status.success(), "attrib +h {}", path.display());
    }
}

pub fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

pub fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The directory of the Java extractor's golden tests, `javascript/extractor/tests`.
pub fn golden_tests_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extractor/tests")
}

/// The project layout of the goldens, which maps `<tests>/<group>/input/<path>` to `/<path>`.
pub fn golden_layout() -> ProjectLayout {
    ProjectLayout::parse(&golden_layout_text(), None).expect("layout")
}

/// The text of [`golden_layout`], for a `CODEQL_PATH_TRANSFORMER` file.
pub fn golden_layout_text() -> String {
    let dir = real_path(&golden_tests_dir()).expect("golden tests directory");
    format!("{}/*/input//\n", normalise_path(&dir.to_string_lossy()))
}

/// Runs `codeql-extractor-javascript extract` with `args` and the environment `env` only, writing
/// the TRAP to `<out>/trap` and the source archive to `<out>/src`. Returns the TRAP files by
/// their path in `<out>/trap` with `/` separators, without the compression suffix:
/// `<extracted file>.trap`, relative.
pub fn extract(args: &[&str], env: &[(&str, &Path)], out: &Path) -> BTreeMap<String, String> {
    let output = Command::new(env!("CARGO_BIN_EXE_codeql-extractor-javascript"))
        .arg("extract")
        .args(args)
        .env_clear()
        .env("TRAP_FOLDER", out.join("trap"))
        .env("SOURCE_ARCHIVE", out.join("src"))
        .envs(env.iter().copied())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut traps = BTreeMap::new();
    let mut dirs = vec![out.join("trap")];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                let name = normalise_path(
                    &path
                        .strip_prefix(out.join("trap"))
                        .unwrap()
                        .to_string_lossy(),
                );
                let name = name.strip_suffix(".zst").unwrap_or(&name).to_owned();
                let trap = String::from_utf8(read_trap(&path).unwrap()).unwrap();
                traps.insert(name, trap);
            }
        }
    }
    traps
}
