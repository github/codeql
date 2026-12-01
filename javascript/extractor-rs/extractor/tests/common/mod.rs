//! Helpers shared by the golden tests.

use std::path::PathBuf;

use codeql_js_trap::layout::ProjectLayout;

/// The directory of the Java extractor's golden tests, `javascript/extractor/tests`.
pub fn golden_tests_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extractor/tests")
}

/// The project layout of the goldens, which maps `<tests>/<group>/input/<path>` to `/<path>`.
///
/// This is `tests/project-layout` for this checkout: its pattern
/// `**/*ql*/javascript/extractor/tests/*/input//` only matches checkouts with a path component
/// containing `ql`.
pub fn golden_layout() -> ProjectLayout {
    let dir = std::fs::canonicalize(golden_tests_dir()).expect("golden tests directory");
    ProjectLayout::parse(&format!("{}/*/input//\n", dir.display()), None).expect("layout")
}
