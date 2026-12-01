//! Diagnostic messages in JSON Lines format.
//!
//! Port of `com.semmle.util.diagnostic.DiagnosticWriter` and the parts of `DiagnosticMessage`
//! (`makeMarkdown`) and `DiagnosticLocation` the JavaScript extractor uses. The output matches
//! Jackson's serialisation of those classes: the same field order, empty fields omitted.

use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Port of `DiagnosticLevel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticLevel {
    Error,
    Warning,
    Info,
    Debug,
}

/// A location in a diagnostic message: a file relative to the source root and an optional range.
///
/// Port of `DiagnosticLocation`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DiagnosticLocation {
    pub file: String,
    pub start_line: Option<i32>,
    pub start_column: Option<i32>,
    pub end_line: Option<i32>,
    pub end_column: Option<i32>,
}

impl DiagnosticLocation {
    /// Checks the location like `DiagnosticLocation.Builder#build`, returning the error messages
    /// if it is invalid.
    pub fn validate(self) -> Result<Self, Vec<String>> {
        let mut errors = Vec::new();
        let range = [
            self.start_line,
            self.end_line,
            self.start_column,
            self.end_column,
        ];
        if range.iter().any(Option::is_some) {
            if self.file.is_empty() {
                errors.push(
                    "Diagnostic locations with a start line, start column, end line, or end \
                     column must also have a file."
                        .to_owned(),
                );
            }
            if range.iter().any(Option::is_none) {
                errors.push(
                    "Diagnostic locations must contain all or none of the following: start \
                     line, start column, end line, end column."
                        .to_owned(),
                );
            }
            if let (Some(start), Some(end)) = (self.start_line, self.end_line)
                && start > end
            {
                errors
                    .push("The start line must be less than or equal to the end line.".to_owned());
            }
        }
        for (value, what) in [
            (self.start_line, "start line"),
            (self.end_line, "end line"),
            (self.start_column, "start column"),
            (self.end_column, "end column"),
        ] {
            if value.is_some_and(|v| v < 0) {
                errors.push(format!(
                    "The {what} of a diagnostic location must be absent or non-negative."
                ));
            }
        }
        if errors.is_empty() {
            Ok(self)
        } else {
            Err(errors)
        }
    }
}

/// Writes diagnostic messages to a `.jsonl` file, one JSON object per line, flushing after each.
pub struct DiagnosticWriter {
    out: BufWriter<File>,
}

impl DiagnosticWriter {
    /// Creates (or truncates) `path`. Port of `DiagnosticWriter(File)`.
    pub fn create(path: &Path) -> io::Result<Self> {
        Ok(DiagnosticWriter {
            out: BufWriter::new(File::create(path)?),
        })
    }

    /// Writes a Markdown diagnostic with the current time as its timestamp.
    ///
    /// Port of `DiagnosticWriter#writeMarkdown` / `DiagnosticMessage#makeMarkdown`.
    pub fn write_markdown(
        &mut self,
        level: DiagnosticLevel,
        extractor_name: &str,
        source_id: &str,
        source_name: &str,
        markdown: &str,
        location: Option<&DiagnosticLocation>,
    ) -> io::Result<()> {
        let line = markdown_message(
            SystemTime::now(),
            level,
            extractor_name,
            source_id,
            source_name,
            markdown,
            location,
        );
        self.out.write_all(line.as_bytes())?;
        self.out.flush()
    }
}

/// The JSON line (including the line separator) for a Markdown diagnostic.
fn markdown_message(
    timestamp: SystemTime,
    level: DiagnosticLevel,
    extractor_name: &str,
    source_id: &str,
    source_name: &str,
    markdown: &str,
    location: Option<&DiagnosticLocation>,
) -> String {
    let (status_page, severity) = match level {
        DiagnosticLevel::Error => (true, "error"),
        DiagnosticLevel::Warning => (true, "warning"),
        DiagnosticLevel::Info => (true, "note"),
        DiagnosticLevel::Debug => (false, "unknown"),
    };
    let mut json = String::with_capacity(512);
    json.push_str("{\"timestamp\":");
    push_json_string(&mut json, &iso_timestamp(timestamp));
    json.push_str(",\"source\":{");
    // Jackson's NON_EMPTY inclusion omits empty strings, absent values and empty collections.
    let mut first = true;
    push_field(&mut json, &mut first, "id", source_id);
    push_field(&mut json, &mut first, "name", source_name);
    push_field(&mut json, &mut first, "extractorName", extractor_name);
    json.push('}');
    if !markdown.is_empty() {
        json.push_str(",\"markdownMessage\":");
        push_json_string(&mut json, markdown);
    }
    let _ = write!(
        json,
        ",\"severity\":\"{severity}\",\"visibility\":{{\"cliSummaryTable\":true,\
         \"statusPage\":{status_page},\"telemetry\":true}}"
    );
    if let Some(location) = location {
        let mut fields = String::new();
        let mut first = true;
        push_field(&mut fields, &mut first, "file", &location.file);
        for (name, value) in [
            ("startLine", location.start_line),
            ("startColumn", location.start_column),
            ("endLine", location.end_line),
            ("endColumn", location.end_column),
        ] {
            if let Some(value) = value {
                let _ = write!(fields, "{}\"{name}\":{value}", if first { "" } else { "," });
                first = false;
            }
        }
        if !fields.is_empty() {
            let _ = write!(json, ",\"location\":{{{fields}}}");
        }
    }
    json.push('}');
    // Java: `System.lineSeparator()`.
    json.push_str(if cfg!(windows) { "\r\n" } else { "\n" });
    json
}

fn push_field(json: &mut String, first: &mut bool, name: &str, value: &str) {
    if value.is_empty() {
        return;
    }
    if !*first {
        json.push(',');
    }
    *first = false;
    let _ = write!(json, "\"{name}\":");
    push_json_string(json, value);
}

/// A JSON string literal as Jackson writes it: `"` and `\` escaped, control characters as
/// `\b \t \n \f \r` or `\u00XX`, everything else (including non-ASCII) verbatim.
fn push_json_string(json: &mut String, s: &str) {
    json.push('"');
    for c in s.chars() {
        match c {
            '"' => json.push_str("\\\""),
            '\\' => json.push_str("\\\\"),
            '\u{8}' => json.push_str("\\b"),
            '\t' => json.push_str("\\t"),
            '\n' => json.push_str("\\n"),
            '\u{c}' => json.push_str("\\f"),
            '\r' => json.push_str("\\r"),
            c if c < ' ' => {
                let _ = write!(json, "\\u{:04X}", c as u32);
            }
            c => json.push(c),
        }
    }
    json.push('"');
}

/// `OffsetDateTime` as Jackson writes it (`DateTimeFormatter.ISO_OFFSET_DATE_TIME`), in UTC:
/// `2026-12-01T12:50:44.63139Z`, with trailing zeros of the fraction (and a zero fraction)
/// omitted. Java uses the local time zone's offset; this always uses `Z` (same instant).
fn iso_timestamp(time: SystemTime) -> String {
    let since_epoch = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = since_epoch.as_secs();
    let nanos = since_epoch.subsec_nanos();
    let (year, month, day) = civil_from_days((secs / 86_400) as i64);
    let rem = secs % 86_400;
    let mut s = format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}",
        rem / 3600,
        rem / 60 % 60,
        rem % 60
    );
    if nanos != 0 {
        let fraction = format!("{nanos:09}");
        s.push('.');
        s.push_str(fraction.trim_end_matches('0'));
    }
    s.push('Z');
    s
}

/// Days since 1970-01-01 to a proleptic Gregorian (year, month, day) (Howard Hinnant's
/// `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn formats_like_jackson() {
        // A line written by the Java extractor, with this timestamp.
        let time = UNIX_EPOCH + Duration::new(1_796_129_444, 631_390_193);
        let location = DiagnosticLocation {
            file: "packages/a.js".to_owned(),
            start_line: Some(33),
            start_column: Some(16),
            end_line: Some(33),
            end_column: Some(16),
        }
        .validate()
        .unwrap();
        let line = markdown_message(
            time,
            DiagnosticLevel::Warning,
            "javascript",
            "js/parse-error",
            "Could not process some files due to syntax errors",
            "A parse error occurred: `Unexpected token`.",
            Some(&location),
        );
        assert_eq!(
            line.trim_end(),
            "{\"timestamp\":\"2026-12-01T12:50:44.631390193Z\",\"source\":{\"id\":\"js/parse-error\",\
             \"name\":\"Could not process some files due to syntax errors\",\"extractorName\":\
             \"javascript\"},\"markdownMessage\":\"A parse error occurred: `Unexpected token`.\",\
             \"severity\":\"warning\",\"visibility\":{\"cliSummaryTable\":true,\"statusPage\":true,\
             \"telemetry\":true},\"location\":{\"file\":\"packages/a.js\",\"startLine\":33,\
             \"startColumn\":16,\"endLine\":33,\"endColumn\":16}}"
        );
        let line = markdown_message(
            UNIX_EPOCH + Duration::new(951_782_400, 500_000_000),
            DiagnosticLevel::Debug,
            "javascript",
            "js/internal-error",
            "Internal error",
            "Internal error: \"x\"\\\n\u{1}é",
            None,
        );
        assert_eq!(
            line.trim_end(),
            "{\"timestamp\":\"2000-02-29T00:00:00.5Z\",\"source\":{\"id\":\"js/internal-error\",\
             \"name\":\"Internal error\",\"extractorName\":\"javascript\"},\"markdownMessage\":\
             \"Internal error: \\\"x\\\"\\\\\\n\\u0001é\",\"severity\":\"unknown\",\"visibility\":\
             {\"cliSummaryTable\":true,\"statusPage\":false,\"telemetry\":true}}"
        );
    }

    #[test]
    fn validates_locations() {
        let location = DiagnosticLocation {
            file: String::new(),
            start_line: Some(2),
            end_line: Some(1),
            ..DiagnosticLocation::default()
        };
        assert_eq!(location.validate().unwrap_err().len(), 3);
    }
}
