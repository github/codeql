//! Diagnostic messages in JSON Lines format.
//!
//! Port of `com.semmle.util.diagnostic.DiagnosticWriter` and the parts of `DiagnosticMessage`
//! (`makeMarkdown`) and `DiagnosticLocation` the JavaScript extractor uses. The output matches
//! Jackson's serialisation of those classes: the same field order, empty fields omitted.

use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use chrono::{DateTime, FixedOffset, Local};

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

    /// Writes a Markdown diagnostic with the current time as its timestamp. The message is a Java
    /// string (UTF-16 code units), whose unpaired surrogates are written as `\uXXXX` escapes.
    ///
    /// Port of `DiagnosticWriter#writeMarkdown` / `DiagnosticMessage#makeMarkdown`.
    pub fn write_markdown(
        &mut self,
        level: DiagnosticLevel,
        extractor_name: &str,
        source_id: &str,
        source_name: &str,
        markdown: &[u16],
        location: Option<&DiagnosticLocation>,
    ) -> io::Result<()> {
        let line = markdown_message(
            &iso_timestamp(&Local::now().fixed_offset()),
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
    timestamp: &str,
    level: DiagnosticLevel,
    extractor_name: &str,
    source_id: &str,
    source_name: &str,
    markdown: &[u16],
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
    push_json_string(&mut json, timestamp);
    json.push_str(",\"source\":{");
    // Jackson's NON_EMPTY inclusion omits empty strings, absent values and empty collections.
    let mut first = true;
    push_field(&mut json, &mut first, "id", source_id);
    push_field(&mut json, &mut first, "name", source_name);
    push_field(&mut json, &mut first, "extractorName", extractor_name);
    json.push('}');
    if !markdown.is_empty() {
        json.push_str(",\"markdownMessage\":");
        push_json_units(&mut json, markdown);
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
        push_json_char(json, c);
    }
    json.push('"');
}

/// Like [`push_json_string`], for a Java string, whose unpaired surrogates Jackson escapes as
/// `\uXXXX`.
fn push_json_units(json: &mut String, units: &[u16]) {
    json.push('"');
    for c in char::decode_utf16(units.iter().copied()) {
        match c {
            Ok(c) => push_json_char(json, c),
            Err(e) => {
                let _ = write!(json, "\\u{:04X}", e.unpaired_surrogate());
            }
        }
    }
    json.push('"');
}

fn push_json_char(json: &mut String, c: char) {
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

/// The local time of day as Logback's default console pattern writes it (`HH:mm:ss.SSS`), for
/// log lines the Java extractor printed through SLF4J.
pub fn log_time() -> String {
    Local::now().format("%H:%M:%S%.3f").to_string()
}

/// The local time as the CLI's console log prefixes write it, e.g. `2026-12-01 13:50:44`.
pub fn log_timestamp() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// `OffsetDateTime` as Jackson writes it (`DateTimeFormatter.ISO_OFFSET_DATE_TIME`), e.g.
/// `2026-12-01T13:50:44.63139+01:00`: trailing zeros of the fraction (and a zero fraction) are
/// omitted, and a zero offset is written as `Z`. Java's `OffsetDateTime.now()` uses the local
/// time zone's offset, as `Local::now()` does.
fn iso_timestamp(time: &DateTime<FixedOffset>) -> String {
    let mut s = time.format("%Y-%m-%dT%H:%M:%S").to_string();
    let nanos = time.timestamp_subsec_nanos();
    if nanos != 0 {
        let fraction = format!("{nanos:09}");
        s.push('.');
        s.push_str(fraction.trim_end_matches('0'));
    }
    // `DateTimeFormatter.appendOffsetId()`: `+HH:MM:ss`, with `Z` for zero.
    let offset = time.offset().local_minus_utc();
    if offset == 0 {
        s.push('Z');
    } else {
        let abs = offset.unsigned_abs();
        let sign = if offset < 0 { '-' } else { '+' };
        let _ = write!(s, "{sign}{:02}:{:02}", abs / 3600, abs / 60 % 60);
        if !abs.is_multiple_of(60) {
            let _ = write!(s, ":{:02}", abs % 60);
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn formats_like_jackson() {
        // A line written by the Java extractor.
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
            "2026-12-01T12:50:44.631390193Z",
            DiagnosticLevel::Warning,
            "javascript",
            "js/parse-error",
            "Could not process some files due to syntax errors",
            &utf16("A parse error occurred: `Unexpected token`."),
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
            "2000-02-29T00:00:00.5Z",
            DiagnosticLevel::Debug,
            "javascript",
            "js/internal-error",
            "Internal error",
            &utf16("Internal error: \"x\"\\\n\u{1}é"),
            None,
        );
        assert_eq!(
            line.trim_end(),
            "{\"timestamp\":\"2000-02-29T00:00:00.5Z\",\"source\":{\"id\":\"js/internal-error\",\
             \"name\":\"Internal error\",\"extractorName\":\"javascript\"},\"markdownMessage\":\
             \"Internal error: \\\"x\\\"\\\\\\n\\u0001é\",\"severity\":\"unknown\",\"visibility\":\
             {\"cliSummaryTable\":true,\"statusPage\":false,\"telemetry\":true}}"
        );
        // Jackson escapes unpaired surrogates (here from a parse error about a non-BMP
        // character); other characters outside the BMP are written verbatim.
        let mut markdown = utf16("'");
        markdown.extend([0xDF80, 0xDC0A]);
        markdown.extend(utf16("' 😀"));
        let line = markdown_message(
            "2000-02-29T00:00:00.5Z",
            DiagnosticLevel::Debug,
            "javascript",
            "js/internal-error",
            "Internal error",
            &markdown,
            None,
        );
        assert!(
            line.contains("\"markdownMessage\":\"'\\uDF80\\uDC0A' 😀\""),
            "{line}"
        );
    }

    #[test]
    fn formats_timestamps_like_jackson() {
        // Timestamps the Java extractor wrote with these offsets.
        let time = Utc.timestamp_opt(1_796_129_444, 631_390_193).unwrap();
        let at =
            |offset| iso_timestamp(&time.with_timezone(&FixedOffset::east_opt(offset).unwrap()));
        assert_eq!(at(0), "2026-12-01T12:50:44.631390193Z");
        assert_eq!(at(3600), "2026-12-01T13:50:44.631390193+01:00");
        assert_eq!(at(-12_600), "2026-12-01T09:20:44.631390193-03:30");
        assert_eq!(at(-3_000 - 20), "2026-12-01T12:00:24.631390193-00:50:20");
        let time = Utc.timestamp_opt(951_782_400, 500_000_000).unwrap();
        assert_eq!(
            iso_timestamp(&time.fixed_offset()),
            "2000-02-29T00:00:00.5Z"
        );
        assert_eq!(
            iso_timestamp(&Utc.timestamp_opt(951_782_400, 0).unwrap().fixed_offset()),
            "2000-02-29T00:00:00Z"
        );
    }

    /// On Unix the local time zone comes from `TZ` (or `/etc/localtime`), like the JVM's. Setting
    /// `TZ` in-process is unsafe, so this re-runs itself with `TZ` set. (On Windows, chrono and the
    /// JVM both ignore `TZ`.)
    #[cfg(unix)]
    #[test]
    fn timestamps_use_the_local_offset() {
        let time = Utc.timestamp_opt(1_796_129_444, 631_390_193).unwrap();
        if std::env::var_os("CODEQL_JS_TRAP_TZ_CHILD").is_some() {
            println!(
                "timestamp={}",
                iso_timestamp(&time.with_timezone(&Local).fixed_offset())
            );
            return;
        }
        for (tz, expected) in [
            ("UTC", "2026-12-01T12:50:44.631390193Z"),
            ("Europe/Copenhagen", "2026-12-01T13:50:44.631390193+01:00"),
            ("America/St_Johns", "2026-12-01T09:20:44.631390193-03:30"),
        ] {
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "diagnostics::tests::timestamps_use_the_local_offset",
                    "--nocapture",
                ])
                .env("TZ", tz)
                .env("CODEQL_JS_TRAP_TZ_CHILD", "1")
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&out.stdout);
            assert!(
                stdout.contains(&format!("timestamp={expected}\n")),
                "{tz}: {stdout}"
            );
        }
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
