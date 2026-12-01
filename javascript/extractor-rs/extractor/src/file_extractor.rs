//! The JSON and YAML part of file extraction: reading files, and the facts of JSON and YAML files.
//!
//! Port of the parts of `com.semmle.js.extractor.FileExtractor` for these file types; the rest is
//! in `driver::pipeline`.

use crate::data::{json, yaml};
use crate::extract::metrics::{ExtractionMetrics, ExtractionPhase};
use crate::extract::textual::{num_lines, utf16_len};
use codeql_js_parser::json::Crash;
use codeql_js_trap::{LocationManager, TrapWriter};
use std::fmt;
use std::io::Read;
use std::path::Path;

/// A file type extracted here. Port of the corresponding constants of
/// `com.semmle.js.extractor.FileExtractor.FileType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileType {
    Json,
    Yaml,
}

impl FileType {
    /// The type with the given `FileType#toString`, e.g. `json`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "json" => Some(Self::Json),
            "yaml" => Some(Self::Yaml),
            _ => None,
        }
    }

    /// Port of `FileType#toString`, the value of the `filetype` relation.
    pub fn name(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Yaml => "yaml",
        }
    }
}

/// Port of `com.semmle.js.extractor.ParseResultInfo` without parse errors, which none of the
/// file types extracted here report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseResultInfo {
    pub lines_of_code: i32,
    pub lines_of_comments: i32,
}

/// An exception that ends the whole extraction, as Java's text (`Throwable#toString`).
///
/// `AutoBuild` reports "Exception while extracting" and an "Internal error" diagnostic for it and
/// exits with status 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fatal(pub String);

/// An exception that escapes the extraction of a JSON or YAML file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataError {
    /// A `UserError`, with its message: a YAML syntax error when parse errors are not tolerated.
    User(String),
    Fatal(Fatal),
}

impl fmt::Display for Fatal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<yaml::JavaException> for Fatal {
    fn from(e: yaml::JavaException) -> Self {
        Fatal(e.to_string())
    }
}

impl From<Crash> for Fatal {
    fn from(crash: Crash) -> Self {
        Fatal(crash.to_string())
    }
}

/// Reads `file`, failing like `com.semmle.util.io.WholeIO#strictread(File)`.
pub fn read(file: &Path) -> Result<Vec<u8>, Fatal> {
    let mut contents = Vec::new();
    // Java's `FileInputStream` reports a failure to open with a `FileNotFoundException`.
    let cause = match std::fs::File::open(file) {
        Err(e) => (
            "FileNotFoundException",
            format!("{} ({})", file.display(), strerror(&e)),
        ),
        Ok(mut f) => match f.read_to_end(&mut contents) {
            Ok(_) => return Ok(contents),
            Err(e) => ("IOException", strerror(&e)),
        },
    };
    Err(Fatal(nested_error_message(
        &format!("Failed to read file {}", file.display()),
        cause,
    )))
}

/// The C library's description of an I/O error, as in the messages of Java's I/O exceptions.
fn strerror(e: &std::io::Error) -> String {
    let text = e.to_string();
    match (e.raw_os_error(), text.rfind(" (os error ")) {
        (Some(_), Some(suffix)) => text[..suffix].to_owned(),
        _ => text,
    }
}

/// Port of `com.semmle.util.exception.NestedError#buildMessage`: the message of a `NestedError`
/// with the given root cause (simple class name and message).
fn nested_error_message(message: &str, (class, root_message): (&str, String)) -> String {
    let mut root_message = root_message;
    if let Some(p) = root_message.find('\n') {
        root_message.truncate(p);
        root_message.push_str("...");
    }
    // Java counts UTF-16 code units.
    let units: Vec<u16> = root_message.encode_utf16().collect();
    if units.len() > 100 {
        root_message = String::from_utf16_lossy(&units[..80]) + "...";
    }
    let banner = format!("eventual cause: {class} \"{root_message}\"");
    if message.contains(&banner) {
        message.to_owned()
    } else {
        format!("{message}\n({banner})")
    }
}

/// Writes the TRAP of `file` with contents `source`: the path-dependent prelude, the facts of the
/// file and the per-file metrics.
///
/// Port of `FileExtractor#extract` (after archiving) and `FileExtractor#extractContents` without
/// a TRAP cache.
pub fn write_trap(
    tw: &mut TrapWriter,
    file: &Path,
    source: &str,
    file_type: FileType,
) -> Result<ParseResultInfo, Fatal> {
    let file_label = tw.populate_file(file);
    let mut lm = LocationManager::new(file.to_owned(), file_label);
    lm.emit_file_location(tw, file_label, 0, 0, 0, 0);

    let mut metrics = ExtractionMetrics::new();
    metrics.start_phase(ExtractionPhase::FileExtractorExtractContents);
    metrics.set_length(utf16_len(source));
    metrics.set_file_label(file_label);
    tw.bump_id_count(20_000);
    metrics.write_data_to_trap(tw);
    // As in `AutoBuild`, parse errors are tolerated.
    let info = write_contents(tw, &mut lm, file, source, file_type, true).map_err(|e| match e {
        DataError::Fatal(fatal) => fatal,
        DataError::User(message) => Fatal(message),
    })?;
    metrics.stop_phase(ExtractionPhase::FileExtractorExtractContents);
    metrics.write_timings_to_trap(tw);
    Ok(info)
}

/// Writes the location-independent part of the TRAP of `file`.
///
/// That is the part from label `#20000` on, after the prelude and the `extraction_data` tuple:
/// the facts of the file, its `numlines` and its `filetype`.
///
/// Port of the part of `FileExtractor#extractContents` that runs the file type's extractor.
/// YAML syntax errors are user errors unless `tolerate_parse_errors`; JSON files always tolerate
/// them (`JSONExtractor`).
pub fn write_contents(
    tw: &mut TrapWriter,
    lm: &mut LocationManager,
    file: &Path,
    source: &str,
    file_type: FileType,
    tolerate_parse_errors: bool,
) -> Result<ParseResultInfo, DataError> {
    let file_label = lm.file_label();
    match file_type {
        FileType::Json => {
            let src: Vec<u16> = source.encode_utf16().collect();
            json::extract(&src, tw, lm).map_err(|c| DataError::Fatal(c.into()))?;
        }
        FileType::Yaml => {
            yaml::extract(source, tw, file, tolerate_parse_errors).map_err(|e| {
                if e.class == yaml::USER_ERROR {
                    DataError::User(e.to_string())
                } else {
                    DataError::Fatal(e.into())
                }
            })?;
        }
    }
    // Neither `JSONExtractor` nor `YAMLExtractor` counts lines of code or comments.
    let info = ParseResultInfo {
        lines_of_code: 0,
        lines_of_comments: 0,
    };
    tw.add_tuple(
        "numlines",
        &[
            file_label.into(),
            num_lines(source).into(),
            info.lines_of_code.into(),
            info.lines_of_comments.into(),
        ],
    );
    tw.add_tuple("filetype", &[file_label.into(), file_type.name().into()]);
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_errors_match_java() {
        let missing = Path::new("/nonexistent/a.json");
        assert_eq!(
            read(missing),
            Err(Fatal(
                "Failed to read file /nonexistent/a.json\n(eventual cause: FileNotFoundException \
                 \"/nonexistent/a.json (No such file or directory)\")"
                    .to_owned()
            ))
        );
        let long = format!("{}\nsecond line", "x".repeat(120));
        assert_eq!(
            nested_error_message("m", ("IOException", long)),
            format!("m\n(eventual cause: IOException \"{}...\")", "x".repeat(80))
        );
    }
}
