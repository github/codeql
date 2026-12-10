//! Java library behaviour that the driver's observable output depends on: string splitting,
//! number parsing and formatting, and the `toString` of the exceptions whose text ends up in
//! messages and diagnostics.

use std::borrow::Cow;
use std::io;
use std::path::{Path, PathBuf};

use codeql_js_java::chars::to_upper_case;
use codeql_js_java::string::is_regex_space;
use codeql_js_trap::output::OutputError;

/// `String#split(sep)` for a single literal separator: like `str::split`, but trailing empty
/// strings are removed (so `""` gives `[""]` and `":"` gives `[]`).
pub fn split(s: &str, sep: char) -> Vec<&str> {
    if !s.contains(sep) {
        return vec![s];
    }
    let mut fields: Vec<&str> = s.split(sep).collect();
    while fields.last().is_some_and(|f| f.is_empty()) {
        fields.pop();
    }
    fields
}

/// Port of `com.semmle.util.data.UnitParser#parseOpt(s, UnitParser.MEGABYTES)`: a number with an
/// optional unit (`b`, `kb`, `mb`, `gb`, `tb`, optionally without the `b`), in megabytes rounded
/// to an `int`.
pub fn parse_megabytes(s: &str) -> Option<i32> {
    // Java: `\s*\+?([0-9\.]+)\s*([a-zA-Z]*)\s*`.
    let s = s.trim_start_matches(is_regex_space);
    let s = s.strip_prefix('+').unwrap_or(s);
    let number_len = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    let (number, rest) = s.split_at(number_len);
    let rest = rest.trim_start_matches(is_regex_space);
    let unit_len = rest
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    let (unit, rest) = rest.split_at(unit_len);
    if number.is_empty() || !rest.trim_start_matches(is_regex_space).is_empty() {
        return None;
    }
    // `Double#parseDouble` on `[0-9.]+` accepts the same strings as Rust (e.g. `1.`, `.5`).
    let value: f64 = number.parse().ok()?;
    let multiplier = match unit.to_ascii_lowercase().as_str() {
        "" | "mb" | "m" => 1.0,
        "tb" | "t" => 1024.0 * 1024.0,
        "gb" | "g" => 1024.0,
        "kb" | "k" => 1.0 / 1024.0,
        "b" => 1.0 / 1024.0 / 1024.0,
        _ => return None,
    };
    // `Math#round` (half up), then the check that the `long` fits in an `int`.
    let rounded = (value * multiplier + 0.5).floor();
    (rounded <= f64::from(i32::MAX)).then_some(rounded as i32)
}

/// `StringUtil#printFloat(bytes / 1_000_000.0)`: `DecimalFormat("#.######")`, which prints at
/// most six decimals and no trailing zeros. A whole number of bytes has at most six decimals in
/// megabytes, so this is exact.
pub fn format_megabytes(bytes: u64) -> String {
    let (whole, fraction) = (bytes / 1_000_000, bytes % 1_000_000);
    if fraction == 0 {
        return whole.to_string();
    }
    let fraction = format!("{fraction:06}");
    format!("{whole}.{}", fraction.trim_end_matches('0'))
}

/// Port of `StringUtil#quoteWithBackticks`: wraps `s` in one more backtick than its longest run
/// of backticks, with padding spaces if it contains any.
pub fn quote_with_backticks(s: &[u16]) -> Vec<u16> {
    const BACKTICK: u16 = 0x60;
    let mut longest = 0;
    let mut run = 0;
    for &c in s {
        run = if c == BACKTICK { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = vec![BACKTICK; longest + 1];
    let pad: &[u16] = if longest != 0 { &[0x20] } else { &[] };
    [&fence, pad, s, pad, &fence].concat()
}

/// The `toString` of the `java.nio.file` exception that the JDK throws for `error` on `path`
/// (Java `UnixException#translateToIOException`).
pub fn io_exception(path: &Path, error: &io::Error) -> String {
    let (class, message) = io_exception_parts(path, error);
    format!("{class}: {message}")
}

/// The fully qualified class and message of the exception described by [`io_exception`].
pub fn io_exception_parts(path: &Path, error: &io::Error) -> (&'static str, String) {
    let file = path.display();
    match error.kind() {
        io::ErrorKind::NotFound => ("java.nio.file.NoSuchFileException", file.to_string()),
        // On Unix, `EACCES` only (Rust's kind includes `EPERM`).
        io::ErrorKind::PermissionDenied if cfg!(windows) || error.raw_os_error() == Some(13) => {
            ("java.nio.file.AccessDeniedException", file.to_string())
        }
        io::ErrorKind::AlreadyExists => {
            ("java.nio.file.FileAlreadyExistsException", file.to_string())
        }
        _ => (
            "java.nio.file.FileSystemException",
            format!("{file}: {}", os_error_text(error)),
        ),
    }
}

/// The message of the `ResourceError` that `FileUtil#mkdirs` throws for an output error (or of
/// the `UserError` of a configuration problem), with a cut-off half of a surrogate pair as `?`,
/// as Java prints it on stderr (Java's JSON diagnostic has the escaped half instead).
pub fn output_error(error: &OutputError) -> String {
    match error {
        OutputError::User(message) => message.clone(),
        OutputError::Io {
            message,
            path,
            source,
        } => {
            let (class, cause) = io_exception_parts(path, source);
            nested_message_with(message, class, Some(&cause), Some('?'))
        }
    }
}

/// The OS's text for an OS error, without Rust's ` (os error N)` suffix. On Windows the JDK
/// also drops the message's final `.` (`getLastErrorString`).
pub fn os_error_text(error: &io::Error) -> String {
    let text = error.to_string();
    match text.rfind(" (os error ") {
        Some(i) if cfg!(windows) => text[..i].strip_suffix('.').unwrap_or(&text[..i]).to_owned(),
        Some(i) => text[..i].to_owned(),
        None => text,
    }
}

/// The message of a `com.semmle.util.exception.NestedError` (e.g. `UserError`, `ResourceError`)
/// constructed with a cause: the message, then a banner naming the root cause's class (simple
/// name) and the first line of its message. A cut through a surrogate pair drops the half (see
/// [`nested_message_with`]).
pub fn nested_message(message: &str, cause_class: &str, cause_message: Option<&str>) -> String {
    nested_message_with(message, cause_class, cause_message, None)
}

/// [`nested_message`], where a root message longer than 100 UTF-16 code units is cut to 80. Java
/// cuts with `String#substring`, which may leave a lone high surrogate: it is written as
/// `lone_surrogate`, as Java's output of the message renders it, or dropped if `None`.
///
/// Port of `NestedError#buildMessage`.
pub fn nested_message_with(
    message: &str,
    cause_class: &str,
    cause_message: Option<&str>,
    lone_surrogate: Option<char>,
) -> String {
    let simple_name = cause_class.rsplit('.').next().unwrap_or(cause_class);
    let mut banner = format!("eventual cause: {simple_name}");
    if let Some(root) = cause_message {
        let mut root = match root.find('\n') {
            Some(p) => format!("{}...", &root[..p]),
            None => root.to_owned(),
        };
        if root.encode_utf16().count() > 100 {
            root = char::decode_utf16(root.encode_utf16().take(80))
                .filter_map(|c| c.ok().or(lone_surrogate))
                .chain("...".chars())
                .collect();
        }
        banner = format!("{banner} \"{root}\"");
    }
    if message.contains(&banner) {
        message.to_owned()
    } else {
        format!("{message}\n({banner})")
    }
}

/// `path` with its case folded where Java's `Path#equals` ignores case (Windows, where
/// `WindowsPath` compares each UTF-16 unit by `Character#toUpperCase`), else `path` itself.
pub fn fold_case(path: &Path) -> Cow<'_, Path> {
    fold_units(path, to_upper_case)
}

/// Like [`fold_case`], for `Path#startsWith` and `relativize`, which compare names with
/// `String#equalsIgnoreCase`: each unit is uppercased, then lowercased (so `K` matches `k`).
pub fn fold_name_case(path: &Path) -> Cow<'_, Path> {
    fold_units(path, |c| {
        let upper = char::from_u32(to_upper_case(c).into());
        upper.map_or(c, |u| u.to_lowercase().next().unwrap_or(u) as u16)
    })
}

fn fold_units(path: &Path, fold: impl Fn(u16) -> u16) -> Cow<'_, Path> {
    if cfg!(windows) {
        let units: Vec<u16> = path.to_string_lossy().encode_utf16().map(fold).collect();
        Cow::Owned(String::from_utf16_lossy(&units).into())
    } else {
        Cow::Borrowed(path)
    }
}

/// The rest of `path` (in its own spelling) if it starts with `prefix` as Java's `Path#startsWith`
/// decides, comparing [`fold_name_case`] keys.
pub fn strip_prefix(path: &Path, prefix: &Path) -> Option<PathBuf> {
    (fold_name_case(path).starts_with(fold_name_case(prefix)))
        .then(|| path.iter().skip(prefix.iter().count()).collect())
}

/// `Path#getNameCount` for an absolute, normalised path.
pub fn name_count(path: &Path) -> usize {
    path.components()
        .filter(|c| matches!(c, std::path::Component::Normal(_)))
        .count()
}

/// Port of `com.semmle.util.files.FileUtil#extension`: the text from the last `.` of the file
/// name (`""` if there is none), with `.gz`, `.br` and `.zst` combined with the extension before
/// them and `.xml.zip` kept whole.
pub fn extension(name: &str) -> &str {
    let Some(i) = name.rfind('.') else {
        return "";
    };
    let ext = &name[i..];
    if matches!(ext, ".gz" | ".br" | ".zst") {
        return name[..i].rfind('.').map_or(ext, |before| &name[before..]);
    }
    if ext == ".zip" && name.ends_with(".xml.zip") {
        return ".xml.zip";
    }
    ext
}

/// The file name of `path` as a string, or `""`.
pub fn file_name(path: &Path) -> std::borrow::Cow<'_, str> {
    path.file_name()
        .map_or(std::borrow::Cow::Borrowed(""), |n| n.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use codeql_js_java::string::trim_units;

    use super::*;

    #[test]
    fn split_drops_trailing_empty_strings() {
        assert_eq!(split("", ':'), [""]);
        assert_eq!(split("a", ':'), ["a"]);
        assert_eq!(split("a:b:", ':'), ["a", "b"]);
        assert_eq!(split(":a", ':'), ["", "a"]);
        assert_eq!(split("::", ':'), Vec::<&str>::new());
        assert_eq!(split("a::b", ':'), ["a", "", "b"]);
    }

    #[test]
    fn parses_megabytes_like_unit_parser() {
        assert_eq!(parse_megabytes("10"), Some(10));
        assert_eq!(parse_megabytes(" +2 GB "), Some(2048));
        assert_eq!(parse_megabytes("1.5m"), Some(2));
        assert_eq!(parse_megabytes("512kb"), Some(1));
        assert_eq!(parse_megabytes("1t"), Some(1024 * 1024));
        assert_eq!(parse_megabytes("1.2.3"), None);
        assert_eq!(parse_megabytes("-1"), None);
        assert_eq!(parse_megabytes("5 xb"), None);
        assert_eq!(parse_megabytes("3000000g"), None);
        assert_eq!(parse_megabytes(""), None);
    }

    #[test]
    fn formats_megabytes_like_decimal_format() {
        assert_eq!(format_megabytes(0), "0");
        assert_eq!(format_megabytes(500), "0.0005");
        assert_eq!(format_megabytes(10_000_001), "10.000001");
        assert_eq!(format_megabytes(1_500_000), "1.5");
    }

    #[test]
    fn quotes_with_backticks() {
        let quote = |s: &str| {
            let units: Vec<u16> = s.encode_utf16().collect();
            String::from_utf16(&quote_with_backticks(trim_units(&units))).unwrap()
        };
        assert_eq!(quote("abc"), "`abc`");
        assert_eq!(quote(" a`b``c\n"), "``` a`b``c ```");
        assert_eq!(quote(" \t"), "``");
    }

    #[test]
    fn nested_messages() {
        assert_eq!(
            nested_message("Bad.", "java.io.FooException", Some("x\ny")),
            "Bad.\n(eventual cause: FooException \"x...\")"
        );
        assert_eq!(
            nested_message("Bad.", "E", None),
            "Bad.\n(eventual cause: E)"
        );
        // Longer than 100 UTF-16 code units: cut to 80, here through a surrogate pair.
        let root = format!("{}\u{1F600}{}", "x".repeat(79), "y".repeat(30));
        let cut = |lone_surrogate| {
            nested_message_with("m", "E", Some(&root), lone_surrogate)
                .strip_prefix(&format!("m\n(eventual cause: E \"{}", "x".repeat(79)))
                .unwrap()
                .to_owned()
        };
        assert_eq!(cut(None), "...\")");
        assert_eq!(cut(Some('\u{FFFD}')), "\u{FFFD}...\")");
        assert_eq!(cut(Some('?')), "?...\")");
        // Exactly 100 are kept.
        let root = "x".repeat(100);
        assert!(nested_message("m", "E", Some(&root)).contains(&root));
    }

    #[cfg(windows)]
    #[test]
    fn windows_os_error_texts_drop_the_final_period() {
        // The (localized) message without its final period.
        for code in [2, 5] {
            let error = io::Error::from_raw_os_error(code);
            let message = error
                .to_string()
                .replace(&format!(" (os error {code})"), "");
            assert_eq!(
                os_error_text(&error),
                message.strip_suffix('.').unwrap_or(&message)
            );
        }
        assert_eq!(os_error_text(&io::Error::other("custom.")), "custom.");
    }

    #[cfg(unix)]
    #[test]
    fn eperm_is_not_access_denied() {
        assert_eq!(
            io_exception_parts(Path::new("p"), &io::Error::from_raw_os_error(1)),
            (
                "java.nio.file.FileSystemException",
                "p: Operation not permitted".to_owned()
            )
        );
    }

    #[test]
    fn output_errors_print_a_cut_surrogate_like_java() {
        // The cause is cut to 80 units, between the halves of the pair at units 80 and 81.
        let error = OutputError::Io {
            message: "Can't create d".to_owned(),
            path: format!("{}\u{1F600}{}", "x".repeat(79), "y".repeat(30)).into(),
            source: io::ErrorKind::AlreadyExists.into(),
        };
        assert_eq!(
            output_error(&error),
            format!(
                "Can't create d\n(eventual cause: FileAlreadyExistsException \"{}?...\")",
                "x".repeat(79)
            )
        );
    }

    #[test]
    fn extensions() {
        assert_eq!(extension("a.js"), ".js");
        assert_eq!(extension("Makefile"), "");
        assert_eq!(extension(".eslintrc"), ".eslintrc");
        assert_eq!(extension("a.trap.gz"), ".trap.gz");
        assert_eq!(extension("a.gz"), ".gz");
        assert_eq!(extension("a.xml.zip"), ".xml.zip");
    }
}
