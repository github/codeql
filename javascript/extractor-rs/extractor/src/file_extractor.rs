//! Extraction of a single file into its own TRAP file and source archive entry.
//!
//! Port of the parts of `com.semmle.js.extractor.FileExtractor` needed for file types that are
//! extracted file by file without shared state (JSON and YAML), without TRAP caching.

use crate::data::{json, yaml};
use codeql_js_parser::json::Crash;
use codeql_js_trap::{ExtractorOutputConfig, LocationManager, TrapWriter};
use std::fmt::{self, Write};
use std::io::Read;
use std::path::Path;
use std::time::Instant;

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

/// The result of [`extract`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Extracted(ParseResultInfo),
    /// The file's encoding cannot be decoded here yet; nothing was written.
    Unsupported,
}

/// An exception that ends the whole extraction, as Java's text (`Throwable#toString`).
///
/// `AutoBuild` reports "Exception while extracting" and an "Internal error" diagnostic for it and
/// exits with status 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fatal(pub String);

impl fmt::Display for Fatal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<Crash> for Fatal {
    fn from(crash: Crash) -> Self {
        Fatal(crash.to_string())
    }
}

/// Extracts `file`, read with the default encoding `default_encoding` (a canonical Java charset
/// name), into its TRAP file and the source archive.
///
/// Port of `FileExtractor#extract(File, ExtractorState)` for files that are not snippets.
pub fn extract(
    out: &ExtractorOutputConfig,
    file: &Path,
    file_type: FileType,
    default_encoding: &str,
) -> Result<Outcome, Fatal> {
    let bytes = read(file)?;
    let Some(source) = decode(&bytes, default_encoding) else {
        return Ok(Outcome::Unsupported);
    };
    // Java throws a `ResourceError`, whose string form is its message.
    let output_error = |e: &dyn fmt::Display| Fatal(e.to_string());
    out.source_archive
        .add(file, &source)
        .map_err(|e| output_error(&e))?;
    let mut tw = out
        .trap_writers
        .trap_writer(file)
        .map_err(|e| output_error(&e))?;
    // As in Java, the TRAP file is completed even if extraction crashes.
    let result = write_trap(&mut tw, file, &source, file_type);
    let finished = tw.finish();
    let info = result?;
    finished.map_err(|e| output_error(&e))?;
    Ok(Outcome::Extracted(info))
}

/// Reads `file`, failing like `com.semmle.util.io.WholeIO#strictread(File)`.
fn read(file: &Path) -> Result<Vec<u8>, Fatal> {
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

/// Port of `com.semmle.util.io.WholeIO#readString` (byte order mark detection, then decoding)
/// for UTF-8 only; other charsets give `None`.
// TODO(CS1): decode all charsets like the JVM.
fn decode(bytes: &[u8], default_encoding: &str) -> Option<String> {
    let (charset, bytes) = if let Some(rest) = bytes.strip_prefix(b"\xEF\xBB\xBF") {
        ("UTF-8", rest)
    } else if bytes.starts_with(b"\xFE\xFF") || bytes.starts_with(b"\xFF\xFE") {
        return None;
    } else {
        (default_encoding, bytes)
    };
    if charset != "UTF-8" {
        return None;
    }
    // Invalid input would need the JVM's replacement rules.
    String::from_utf8(bytes.to_vec()).ok()
}

/// The number of `ExtractionMetrics.ExtractionPhase`s.
const PHASES: i32 = 9;
/// `ExtractionPhase.FileExtractor_extractContents`.
const FILE_EXTRACTOR_EXTRACT_CONTENTS: i32 = 2;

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

    let start = Instant::now();
    let src: Vec<u16> = source.encode_utf16().collect();
    tw.bump_id_count(20_000);
    // Port of com.semmle.js.extractor.ExtractionMetrics#writeDataToTrap: no cache file.
    tw.add_tuple(
        "extraction_data",
        &[file_label.into(), "".into(), false.into(), src.len().into()],
    );
    match file_type {
        FileType::Json => json::extract(&src, tw, &mut lm)?,
        // Java's `FileExtractor` only hands YAML files to the Rust extractor when parse errors are
        // tolerated, as they always are in `AutoBuild`.
        FileType::Yaml => {
            yaml::extract(source, tw, file, true).map_err(|e| Fatal(e.to_string()))?;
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
            num_lines(&src).into(),
            info.lines_of_code.into(),
            info.lines_of_comments.into(),
        ],
    );
    tw.add_tuple("filetype", &[file_label.into(), file_type.name().into()]);
    // Port of com.semmle.js.extractor.ExtractionMetrics#writeTimingsToTrap. All time is spent in
    // the `FileExtractor_extractContents` phase; the wall-clock time also stands in for the CPU
    // time, which the standard library cannot measure per thread.
    // Java converts the `long` nanoseconds to `float`.
    #[allow(clippy::cast_precision_loss)]
    let nanos = start.elapsed().as_nanos() as f32;
    for phase in 0..PHASES {
        let time = if phase == FILE_EXTRACTOR_EXTRACT_CONTENTS {
            nanos
        } else {
            0.0
        };
        for kind in 0..2 {
            tw.add_tuple(
                "extraction_time",
                &[file_label.into(), phase.into(), kind.into(), time.into()],
            );
        }
    }
    Ok(info)
}

// TODO(X3): move to the port of TextualExtractor.
/// Port of `com.semmle.js.extractor.TextualExtractor#sanitiseToString` on UTF-16 code units:
/// abbreviates text longer than 20 units and escapes characters outside printable ASCII.
pub(crate) fn sanitise_to_string(text: &[u16]) -> String {
    let abbreviated: Vec<u16>;
    let text = if text.len() > 20 {
        let ellipsis: Vec<u16> = " ... ".encode_utf16().collect();
        abbreviated = [&text[..7], &ellipsis, &text[text.len() - 7..]].concat();
        &abbreviated
    } else {
        text
    };
    let mut res = String::new();
    for i in 0..text.len() {
        // Java's `codePointAt(i)`; the loop still advances by one unit after a surrogate pair.
        let c = match char::decode_utf16(text[i..].iter().copied()).next() {
            Some(Ok(c)) => u32::from(c),
            _ => u32::from(text[i]),
        };
        match c {
            0x0A => res.push_str("\\n"),
            0x0D => res.push_str("\\r"),
            0x09 => res.push_str("\\t"),
            0x20..=0x7E => res.push(char::from(c as u8)),
            _ => {
                let _ = write!(res, "\\u{c:04x}");
            }
        }
    }
    res
}

// TODO(X3): move to the port of TextualExtractor.
/// Port of `com.semmle.js.extractor.TextualExtractor#getNumLines`: the number of lines, where
/// `\n`, `\r\n`, `\r`, U+2028 and U+2029 end a line.
pub(crate) fn num_lines(src: &[u16]) -> i32 {
    let mut n = 0;
    let mut end = 0;
    let mut i = 0;
    while i < src.len() {
        match src[i] {
            0x0D if src.get(i + 1) == Some(&0x0A) => {
                i += 2;
                n += 1;
                end = i;
            }
            0x0A | 0x0D | 0x2028 | 0x2029 => {
                i += 1;
                n += 1;
                end = i;
            }
            _ => i += 1,
        }
    }
    if end < src.len() {
        n += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn decodes_utf8_only() {
        assert_eq!(
            decode(b"\xEF\xBB\xBF{}", "windows-1252").as_deref(),
            Some("{}")
        );
        assert_eq!(decode("é".as_bytes(), "UTF-8").as_deref(), Some("é"));
        assert_eq!(decode(b"{}", "windows-1252"), None);
        assert_eq!(decode(b"\xFF\xFE{\0}\0", "UTF-8"), None);
        assert_eq!(decode(b"\xE9", "UTF-8"), None);
    }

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

    #[test]
    fn sanitise_to_string_matches_java() {
        assert_eq!(
            sanitise_to_string(&utf16("\"a\"\n\t\u{1}é")),
            "\"a\"\\n\\t\\u0001\\u00e9"
        );
        // A surrogate pair prints as its code point and then its low surrogate.
        assert_eq!(sanitise_to_string(&utf16("😀")), "\\u1f600\\ude00");
        // Abbreviation can split a surrogate pair.
        assert_eq!(
            sanitise_to_string(&utf16("\"abcde😀xxxxxxxxxxxxxxxxx\"")),
            "\"abcde\\ud83d ... xxxxxx\""
        );
    }

    #[test]
    fn num_lines_matches_java() {
        assert_eq!(num_lines(&utf16("")), 0);
        assert_eq!(num_lines(&utf16("a")), 1);
        assert_eq!(num_lines(&utf16("a\r\nb\rc\n")), 3);
        assert_eq!(num_lines(&utf16("a\u{2028}b\u{2029}")), 2);
    }
}
