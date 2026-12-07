//! Command-line parsing of the standalone extractor.
//!
//! Port of the parts of `com.semmle.util.process.ArgsParser` that `com.semmle.js.extractor.Main`
//! uses: named flags with at most one value, repeatable, tolerated and deprecated flags, the
//! trailing `files` parameter, `--help`, `--`, `@@file` argument files, and Java's messages and
//! usage text.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Java's `UserError` thrown by the parser: printed, then the process exits with status 1, or 0
/// for an informational message (`--help`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgsError {
    pub message: String,
    /// `UserError#reportAsInfoMessage`.
    pub info: bool,
}

struct Flag {
    name: &'static str,
    /// The `--camel-case` form of a `--camelCase` name, which is accepted as well (Java:
    /// `ArgsParser.Flag#makeExternalName`).
    alias: Option<&'static str>,
    description: &'static str,
    takes_value: bool,
    repeatable: bool,
    tolerated: bool,
    /// The details of the deprecation warning, for deprecated flags.
    deprecated: Option<&'static str>,
}

/// A command-line parser whose arguments after the flags are the `files`. Port of `ArgsParser`.
#[derive(Default)]
pub struct ArgsParser {
    args: Vec<String>,
    flags: Vec<Flag>,
    values: HashMap<&'static str, Vec<String>>,
    files: Vec<String>,
    warnings: Vec<String>,
}

impl ArgsParser {
    /// Port of `new ArgsParser(args)`, which expands `@@file` arguments.
    pub fn new(args: Vec<String>) -> Result<Self, ArgsError> {
        Ok(ArgsParser {
            args: expand(args)?,
            ..ArgsParser::default()
        })
    }

    pub fn add_flag(&mut self, name: &'static str, takes_value: bool, description: &'static str) {
        self.flags.push(Flag {
            name,
            alias: None,
            description,
            takes_value,
            repeatable: false,
            tolerated: false,
            deprecated: None,
        });
    }

    pub fn add_repeatable_flag(&mut self, name: &'static str, description: &'static str) {
        self.add_flag(name, true, description);
        self.last().repeatable = true;
    }

    /// A flag that is accepted but not documented.
    pub fn add_tolerated_flag(&mut self, name: &'static str, takes_value: bool, repeatable: bool) {
        self.add_flag(name, takes_value, "");
        let flag = self.last();
        flag.tolerated = true;
        flag.repeatable = repeatable;
    }

    /// A tolerated flag that logs a warning when it is used.
    pub fn add_deprecated_flag(
        &mut self,
        name: &'static str,
        alias: Option<&'static str>,
        takes_value: bool,
        details: &'static str,
    ) {
        self.add_tolerated_flag(name, takes_value, false);
        let flag = self.last();
        flag.alias = alias;
        flag.deprecated = Some(details);
    }

    fn last(&mut self) -> &mut Flag {
        let last = self.flags.len() - 1;
        &mut self.flags[last]
    }

    /// The deprecation warnings of the parsed flags (Java logs them).
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Port of `ArgsParser#parse`: flags up to `--` or the first argument that is not one, then
    /// the files.
    pub fn parse(&mut self) -> Result<(), ArgsError> {
        let mut pos = 0;
        while let Some(arg) = self.args.get(pos).filter(|a| a.starts_with("--")) {
            pos += 1;
            if arg == "--" {
                break;
            }
            if arg == "--help" {
                return Err(ArgsError {
                    message: self.usage(),
                    info: true,
                });
            }
            let Some(flag) = (self.flags.iter()).find(|f| f.name == arg || f.alias == Some(arg))
            else {
                return Err(self.error(&format!("Unknown argument: {arg}.")));
            };
            let name = flag.name;
            // Nullary flags are implicitly repeatable.
            let mut values = match self.values.remove(name) {
                Some(values) if flag.repeatable || !flag.takes_value => values,
                Some(_) => {
                    return Err(ArgsError {
                        message: format!("Argument {name} is not repeatable."),
                        info: false,
                    });
                }
                None => Vec::new(),
            };
            if flag.takes_value {
                if let Some(value) = self.args.get(pos).filter(|v| !v.starts_with("--")) {
                    values.push(value.clone());
                    pos += 1;
                }
                // As in Java, the values of earlier occurrences count.
                if values.is_empty() {
                    let message = format!("Argument {name} expects 1 value, but 0 were provided.");
                    return Err(self.error(&message));
                }
            }
            if let Some(details) = flag.deprecated {
                (self.warnings).push(format!("The flag '{name}' is deprecated: {details}"));
            }
            self.values.insert(name, values);
        }
        self.files = self.args[pos..].to_vec();
        Ok(())
    }

    /// Port of `ArgsParser#error`: a `UserError` with the usage text.
    pub fn error(&self, message: &str) -> ArgsError {
        ArgsError {
            message: format!("{message}\n{}", self.usage()),
            info: false,
        }
    }

    /// Port of `ArgsParser#usageString`.
    pub fn usage(&self) -> String {
        let documented = || self.flags.iter().filter(|f| !f.tolerated);
        let mut usage = String::from("Usage: <command>");
        for flag in documented() {
            let param = if flag.takes_value { " <param>" } else { "" };
            let _ = write!(usage, " [{}{param}]", flag.name);
        }
        usage.push_str(" {files}\n");
        for flag in documented() {
            let _ = writeln!(usage, "\t{}: {}", flag.name, flag.description);
        }
        usage + "\tfiles: [Optional] Files and directories to extract.\n"
    }

    /// Port of `ArgsParser#has`.
    pub fn has(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    /// Port of `ArgsParser#getZeroOrMore`.
    pub fn get_zero_or_more(&self, name: &str) -> &[String] {
        self.values.get(name).map_or(&[], Vec::as_slice)
    }

    /// The value of a flag that takes one and is not repeatable. Port of `ArgsParser#getString`
    /// for a flag that was given.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.values.get(name)?.first().map(String::as_str)
    }

    /// Port of `ArgsParser#getEnum(argKey, klass, defaultValue)`: `parse` gets the value in upper
    /// case (Java `Enum.valueOf(klass, StringUtil.uc(name))`).
    pub fn get_enum<T>(
        &self,
        name: &str,
        default: T,
        parse: impl Fn(&str) -> Option<T>,
    ) -> Result<T, ArgsError> {
        let Some(value) = self.get(name) else {
            return Ok(default);
        };
        parse(&value.to_uppercase())
            .ok_or_else(|| self.error(&format!("{value} is not a valid value for {name}.")))
    }

    /// Port of `ArgsParser#getOneOrMoreFiles("files", FileMode.FILE_OR_DIRECTORY_MUST_EXIST)`.
    pub fn get_one_or_more_files(&self) -> Result<Vec<PathBuf>, ArgsError> {
        let mut files = Vec::new();
        for file in &self.files {
            let path = PathBuf::from(file);
            // Java: `Files.exists`, `isRegularFile` or `isDirectory`, and `isReadable`.
            let usable = match path.metadata() {
                Ok(m) if m.is_file() => std::fs::File::open(&path).is_ok(),
                Ok(m) if m.is_dir() => std::fs::read_dir(&path).is_ok(),
                _ => false,
            };
            if !usable {
                return Err(self.error(&format!(
                    "The argument of files (here, {}) must be a valid file or directory.",
                    java_path_string(&path)
                )));
            }
            files.push(path);
        }
        if files.is_empty() {
            return Err(self.error("No value for mandatory argument: files"));
        }
        Ok(files)
    }
}

/// Java's `Path#toString` of a path made with `Paths.get(s)`: redundant separators removed.
fn java_path_string(path: &Path) -> String {
    codeql_js_trap::paths::java_file_path(&path.to_string_lossy())
}

/// Port of `ArgsParser#expand`: replaces `@@file` arguments by the trimmed non-empty lines of the
/// file, and `@@@file` arguments by all its lines.
fn expand(args: Vec<String>) -> Result<Vec<String>, ArgsError> {
    let mut expanded = HashSet::new();
    let mut result = Vec::new();
    let mut worklist: std::collections::VecDeque<String> = args.into();
    while let Some(arg) = worklist.pop_front() {
        if !(arg.starts_with("@@") && arg.len() > 2) {
            result.push(arg);
            continue;
        }
        let preserve_whitespace = arg.starts_with("@@@") && arg.len() > 3;
        let path = &arg[if preserve_whitespace { 3 } else { 2 }..];
        if !expanded.insert(path.to_owned()) {
            return Err(ArgsError {
                message: format!("Circular args file definition: {arg}"),
                info: false,
            });
        }
        // Java reads the file with `WholeIO`.
        let content = std::fs::read(path)
            .map(|bytes| crate::text::decode_source(&bytes, crate::text::Charset::UTF_8))
            .map_err(|e| ArgsError {
                message: format!(
                    "Could not read args file {arg}: {}",
                    super::java::io_exception(Path::new(path), &e)
                ),
                info: false,
            })?;
        let lines: Vec<&str> = if preserve_whitespace {
            // Java: `(\n|\r\n)`; `split` drops trailing empty lines if there is a line break.
            let mut lines: Vec<&str> = content.split("\r\n").flat_map(|l| l.split('\n')).collect();
            while !content.is_empty() && lines.last() == Some(&"") {
                lines.pop();
            }
            lines
        } else {
            content
                .split(['\n', '\r'])
                .map(codeql_js_java::string::trim)
                .filter(|l| !l.is_empty())
                .collect()
        };
        for line in lines.into_iter().rev() {
            worklist.push_front(line.to_owned());
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parser(args: &[&str]) -> ArgsParser {
        let mut ap = ArgsParser::new(args.iter().map(|a| (*a).to_owned()).collect()).unwrap();
        ap.add_flag("--quiet", false, "Produce less output.");
        ap.add_flag("--html", true, "Control extraction of HTML files.");
        ap.add_repeatable_flag("--include", "Extract files.");
        ap.add_deprecated_flag(
            "--ecmaVersion",
            Some("--ecma-version"),
            true,
            "Always 2017.",
        );
        ap.add_tolerated_flag("--tolerate-parse-errors", false, false);
        ap
    }

    #[test]
    fn parses_flags_and_files() {
        let mut ap = parser(&[
            "--quiet",
            "--include",
            "a",
            "--ecma-version",
            "5",
            "--include",
            "b",
            "x.js",
            "--quiet",
        ]);
        ap.parse().unwrap();
        assert!(ap.has("--quiet") && !ap.has("--html"));
        assert_eq!(ap.get_zero_or_more("--include"), ["a", "b"]);
        assert_eq!(ap.files, ["x.js", "--quiet"]);
        assert_eq!(
            ap.warnings(),
            ["The flag '--ecmaVersion' is deprecated: Always 2017."]
        );
    }

    #[test]
    fn reports_errors_like_java() {
        let mut ap = parser(&["--html", "all", "--html", "none"]);
        assert_eq!(
            ap.parse().unwrap_err().message,
            "Argument --html is not repeatable."
        );
        let mut ap = parser(&["--bogus"]);
        let e = ap.parse().unwrap_err();
        assert!(e.message.starts_with("Unknown argument: --bogus.\nUsage: <command> [--quiet] [--html <param>] [--include <param>] {files}\n"), "{}", e.message);
        let mut ap = parser(&["--html", "--quiet"]);
        assert!(
            ap.parse()
                .unwrap_err()
                .message
                .starts_with("Argument --html expects 1 value, but 0 were provided.\n")
        );
        let mut ap = parser(&["--help"]);
        let e = ap.parse().unwrap_err();
        assert!(
            e.info
                && e.message
                    .ends_with("\tfiles: [Optional] Files and directories to extract.\n")
        );
    }

    #[test]
    fn expands_argument_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("args");
        let arg = |prefix: &str| format!("{prefix}{}", file.display());
        // Decoded like Java's `WholeIO`: the byte order mark is skipped, and the encoded
        // surrogate is one U+FFFD. Java's `trim` keeps U+00A0, and a final lone CR is a line.
        std::fs::write(&file, b"\xEF\xBB\xBF a\xC2\xA0\r\n\nx\xED\xA0\x80\n\n\r").unwrap();
        assert_eq!(expand(vec![arg("@@")]).unwrap(), ["a\u{A0}", "x\u{FFFD}"]);
        let args = expand(vec![arg("@@@"), "y.js".to_owned()]).unwrap();
        assert_eq!(args, [" a\u{A0}", "", "x\u{FFFD}", "", "\r", "y.js"]);
        std::fs::write(&file, "").unwrap();
        assert_eq!(expand(vec![arg("@@@")]).unwrap(), [""]);
    }
}
