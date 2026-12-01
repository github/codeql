//! Helpers shared by the golden tests.

// Each test crate uses only some of the helpers.
#![allow(dead_code)]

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
    ProjectLayout::parse(&golden_layout_text(), None).expect("layout")
}

/// The text of [`golden_layout`], for a `CODEQL_PATH_TRANSFORMER` file.
pub fn golden_layout_text() -> String {
    let dir = std::fs::canonicalize(golden_tests_dir()).expect("golden tests directory");
    format!("{}/*/input//\n", dir.display())
}
