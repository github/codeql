//! Overlay base and change runs. Port of the overlay handling in
//! `com.semmle.js.extractor.AutoBuild`.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use codeql_js_trap::paths::java_file_path;

use super::gson;
use super::java;
use super::output::Output;

/// The files changed since the overlay base.
///
/// They are read from the JSON file named by `CODEQL_EXTRACTOR_JAVASCRIPT_OVERLAY_CHANGES`
/// (`{"changes": [...]}`); `None` if the document is empty or `null`, in which case nothing is
/// filtered.
///
/// Port of `AutoBuild#getOverlayChanges`; the error is the `toString` of the exception Java
/// throws while extracting (it reports Gson's errors without their location).
pub fn read_changes(file: &str) -> Result<Option<Vec<String>>, String> {
    let path = PathBuf::from(java_file_path(file));
    // Java opens the file before calling Gson, which wraps the errors of reading and (strict
    // UTF-8) decoding it in a `JsonSyntaxException`.
    let mut reader = fs::File::open(&path).map_err(|e| java::io_exception(&path, &e))?;
    let gson_error = |cause: String| format!("com.google.gson.JsonSyntaxException: {cause}");
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|e| gson_error(format!("java.io.IOException: {}", java::os_error_text(&e))))?;
    let text = crate::text::charset::utf::java_decode_utf8(&bytes)
        .map_err(|m| gson_error(format!("java.nio.charset.MalformedInputException: {m}")))?;
    let Some(changes) = gson::overlay_changes(text).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    match changes {
        None => Err("java.lang.NullPointerException: Cannot invoke \
                           \"java.util.List.stream()\" because \"overlay.changes\" is null"
            .to_owned()),
        Some(changes) => changes
            .into_iter()
            .map(|c| c.ok_or_else(|| "java.lang.NullPointerException".to_owned()))
            .collect::<Result<_, _>>()
            .map(Some),
    }
}

/// Keeps only the files that are listed in `changes` (relative to `cwd` unless absolute,
/// compared as path strings like Java's `Path#equals`, which ignores case on Windows), and
/// reports how many were removed.
///
/// Port of the overlay filter in `AutoBuild#extractSource`.
pub fn retain_changed(files: &mut Vec<PathBuf>, changes: &[String], cwd: &Path, out: &dyn Output) {
    let changed: std::collections::HashSet<String> = changes
        .iter()
        .map(|c| {
            let c = if Path::new(c).is_absolute() {
                java_file_path(c)
            } else {
                java_file_path(&format!("{}/{c}", cwd.display()))
            };
            java::fold_case(Path::new(&c))
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    let before = files.len();
    files.retain(|f| changed.contains(java::fold_case(f).to_string_lossy().as_ref()));
    out.out(&format!(
        "Overlay filter removed {} out of {before} files from extraction.",
        before - files.len()
    ));
}

/// Writes the (empty) overlay base metadata file named by
/// `CODEQL_EXTRACTOR_JAVASCRIPT_OVERLAY_BASE_METADATA_OUT`, which marks the database as an
/// overlay base.
///
/// Port of `AutoBuild#writeOverlayMetadata`; the error is the message of its `ResourceError`.
pub fn write_metadata(file: &str) -> Result<(), String> {
    let path = PathBuf::from(java_file_path(file));
    fs::write(&path, "").map_err(|e| {
        let (class, message) = java::io_exception_parts(&path, &e);
        java::nested_message(
            &format!("Could not write overlay metadata to {file}"),
            class,
            Some(&message),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::output::CapturedOutput;

    #[test]
    fn retains_changed_files() {
        let src = java_file_path(if cfg!(windows) { "C:/src" } else { "/src" });
        let file = |name: &str| PathBuf::from(java_file_path(&format!("{src}/{name}")));
        let mut files = vec![file("a.js"), file("b.js"), file("c/d.ts")];
        let out = CapturedOutput::default();
        let changes = [
            format!("{src}/a.js"),
            "c//d.ts/".to_owned(),
            format!("{src}/./b.js"),
        ];
        retain_changed(&mut files, &changes, Path::new(&src), &out);
        assert_eq!(files, [file("a.js"), file("c/d.ts")]);
        assert_eq!(
            out.lines(),
            ["Overlay filter removed 1 out of 3 files from extraction."]
        );
    }
}
