//! Command-line parsing of the standalone extractor.
//!
//! Port of the parts of `com.semmle.util.process.ArgsParser` that `com.semmle.js.extractor.Main`
//! uses: named flags with a fixed number of values, repeatable, tolerated and deprecated flags,
//! trailing file parameters, `--help`, `--`, `@@file` argument files, and Java's messages and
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
    /// `--camelCase` names are also accepted as `--camel-case`.
    external_name: String,
    description: &'static str,
    arity: usize,
    repeatable: bool,
    tolerated: bool,
    /// The details of the deprecation warning, for deprecated flags.
    deprecated: Option<&'static str>,
}

/// A command-line parser. Port of `ArgsParser`.
pub struct ArgsParser {
    args: Vec<String>,
    flags: Vec<Flag>,
    trailing: Option<(&'static str, &'static str)>,
    values: HashMap<&'static str, Vec<String>>,
    seen_dash_dash: bool,
    warnings: Vec<String>,
}

impl ArgsParser {
    /// Port of `new ArgsParser(args)`, which expands `@@file` arguments.
    pub fn new(args: Vec<String>) -> Result<Self, ArgsError> {
        Ok(ArgsParser {
            args: expand(args)?,
            flags: Vec::new(),
            trailing: None,
            values: HashMap::new(),
            seen_dash_dash: false,
            warnings: Vec::new(),
        })
    }

    pub fn add_flag(&mut self, name: &'static str, arity: usize, description: &'static str) {
        self.flags.push(Flag {
            name,
            external_name: external_name(name),
            description,
            arity,
            repeatable: false,
            tolerated: false,
            deprecated: None,
        });
    }

    pub fn add_repeatable_flag(
        &mut self,
        name: &'static str,
        arity: usize,
        description: &'static str,
    ) {
        self.add_flag(name, arity, description);
        self.last().repeatable = true;
    }

    /// A flag that is accepted but not documented.
    pub fn add_tolerated_flag(&mut self, name: &'static str, arity: usize, repeatable: bool) {
        self.add_flag(name, arity, "");
        let flag = self.last();
        flag.tolerated = true;
        flag.repeatable = repeatable;
    }

    /// A tolerated flag that logs a warning when it is used.
    pub fn add_deprecated_flag(&mut self, name: &'static str, arity: usize, details: &'static str) {
        self.add_tolerated_flag(name, arity, false);
        self.last().deprecated = Some(details);
    }

    pub fn add_trailing_param(&mut self, name: &'static str, description: &'static str) {
        self.trailing = Some((name, description));
    }

    fn last(&mut self) -> &mut Flag {
        let last = self.flags.len() - 1;
        &mut self.flags[last]
    }

    /// The deprecation warnings of the parsed flags (Java logs them).
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Port of `ArgsParser#parse`.
    pub fn parse(&mut self) -> Result<(), ArgsError> {
        let mut pos = self.parse_flags(0)?;
        pos = self.parse_unnamed(pos);
        if !self.seen_dash_dash {
            pos = self.parse_flags(pos)?;
        }
        if pos != self.args.len() {
            return Err(self.error(&format!(
                "Unknown parameter supplied. The value was: {}",
                self.args[pos]
            )));
        }
        Ok(())
    }

    fn parse_flags(&mut self, mut pos: usize) -> Result<usize, ArgsError> {
        while pos < self.args.len() {
            let arg = &self.args[pos];
            if !arg.starts_with("--") {
                break;
            }
            if arg == "--" {
                self.seen_dash_dash = true;
                return Ok(pos + 1);
            }
            if arg == "--help" {
                return Err(ArgsError {
                    message: self.usage(),
                    info: true,
                });
            }
            // The last matching flag wins, as in Java.
            let Some(i) =
                (self.flags.iter()).rposition(|f| f.name == arg || f.external_name == *arg)
            else {
                return Err(self.error(&format!("Unknown argument: {arg}.")));
            };
            let flag = &self.flags[i];
            let name = flag.name;
            pos += 1;
            // Nullary flags are implicitly repeatable.
            let repeatable = flag.repeatable || flag.arity == 0;
            let mut values = match self.values.remove(name) {
                Some(values) if repeatable => values,
                Some(_) => {
                    return Err(ArgsError {
                        message: format!("Argument {name} is not repeatable."),
                        info: false,
                    });
                }
                None => Vec::new(),
            };
            let mut consumed = 0;
            while pos < self.args.len() && consumed < flag.arity {
                let value = &self.args[pos];
                if value.starts_with("--") {
                    break;
                }
                values.push(value.clone());
                consumed += 1;
                pos += 1;
            }
            if values.len() < flag.arity {
                let message = format!(
                    "Argument {name} expects {} value{}, but {} were provided.",
                    flag.arity,
                    if flag.arity != 1 { "s" } else { "" },
                    values.len()
                );
                return Err(self.error(&message));
            }
            if let Some(details) = flag.deprecated {
                let mut warning = format!("The flag '{name}' is deprecated");
                if !details.is_empty() {
                    warning.push_str(": ");
                    warning.push_str(details);
                }
                self.warnings.push(warning);
            }
            self.values.insert(name, values);
        }
        Ok(pos)
    }

    fn parse_unnamed(&mut self, mut pos: usize) -> usize {
        if let Some((name, _)) = self.trailing
            && pos < self.args.len()
        {
            let trailing = self.args[pos..].to_vec();
            pos = self.args.len();
            self.values.insert(name, trailing);
        }
        pos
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
        let interesting = || self.flags.iter().filter(|f| !f.tolerated);
        let mut usage = String::from("Usage: <command>");
        for flag in interesting() {
            usage.push_str(" [");
            usage.push_str(&flag.external_name);
            match flag.arity {
                0 => {}
                1 => usage.push_str(" <param>"),
                n => {
                    for i in 1..=n {
                        let _ = write!(usage, " <param {i}>");
                    }
                }
            }
            usage.push(']');
        }
        if let Some((name, _)) = self.trailing {
            let _ = write!(usage, " {{{name}}}");
        }
        usage.push('\n');
        for flag in interesting() {
            let _ = writeln!(usage, "\t{}: {}", flag.external_name, flag.description);
        }
        if let Some((name, description)) = self.trailing {
            let _ = writeln!(usage, "\t{name}: [Optional] {description}");
        }
        usage
    }

    /// Port of `ArgsParser#has`.
    pub fn has(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    /// Port of `ArgsParser#getZeroOrMore`.
    pub fn get_zero_or_more(&self, name: &str) -> &[String] {
        self.values.get(name).map_or(&[], Vec::as_slice)
    }

    /// Port of `ArgsParser#getString`.
    pub fn get_string(&self, name: &str) -> Result<&str, ArgsError> {
        match self.values.get(name).map(Vec::as_slice) {
            None => Err(self.error(&format!("No value for mandatory argument: {name}"))),
            Some([value]) => Ok(value),
            Some(_) => Err(self.error(&format!(
                "[INTERNAL ERROR] Argument {name} should expect a single value"
            ))),
        }
    }

    /// Port of `ArgsParser#getEnum(argKey, klass, defaultValue)`: `parse` gets the value in upper
    /// case (Java `Enum.valueOf(klass, StringUtil.uc(name))`).
    pub fn get_enum<T>(
        &self,
        name: &str,
        default: T,
        parse: impl Fn(&str) -> Option<T>,
    ) -> Result<T, ArgsError> {
        if !self.has(name) {
            return Ok(default);
        }
        let value = self.get_string(name)?;
        parse(&value.to_uppercase())
            .ok_or_else(|| self.error(&format!("{value} is not a valid value for {name}.")))
    }

    /// Port of `ArgsParser#getOneOrMoreFiles(argKey, FileMode.FILE_OR_DIRECTORY_MUST_EXIST)`.
    pub fn get_one_or_more_files(&self, name: &str) -> Result<Vec<PathBuf>, ArgsError> {
        let mut files = Vec::new();
        for file in self.get_zero_or_more(name) {
            let path = PathBuf::from(file);
            // Java: `Files.exists`, `isRegularFile` or `isDirectory`, and `isReadable`.
            let usable = match path.metadata() {
                Ok(m) if m.is_file() => std::fs::File::open(&path).is_ok(),
                Ok(m) if m.is_dir() => std::fs::read_dir(&path).is_ok(),
                _ => false,
            };
            if !usable {
                return Err(self.error(&format!(
                    "The argument of {name} (here, {}) must be a valid file or directory.",
                    java_path_string(&path)
                )));
            }
            files.push(path);
        }
        if files.is_empty() {
            return Err(self.error(&format!("No value for mandatory argument: {name}")));
        }
        Ok(files)
    }
}

/// Java's `Path#toString` of a path made with `Paths.get(s)`: redundant separators removed.
fn java_path_string(path: &Path) -> String {
    codeql_js_trap::paths::java_file_path(&path.to_string_lossy())
}

/// Port of `ArgsParser.Flag#makeExternalName`: `--camelCase` becomes `--camel-case`, unless the
/// name has two adjacent capitals.
fn external_name(name: &str) -> String {
    let mut result = String::new();
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_uppercase() {
            if chars.peek().is_some_and(char::is_ascii_uppercase) {
                return name.to_owned();
            }
            result.push('-');
            result.push(c.to_ascii_lowercase());
        } else {
            result.push(c);
        }
    }
    result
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
        ap.add_flag("--quiet", 0, "Produce less output.");
        ap.add_flag("--html", 1, "Control extraction of HTML files.");
        ap.add_repeatable_flag("--include", 1, "Extract files.");
        ap.add_deprecated_flag("--ecmaVersion", 1, "Always 2017.");
        ap.add_tolerated_flag("--tolerate-parse-errors", 0, false);
        ap.add_trailing_param("files", "Files and directories to extract.");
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
        assert_eq!(ap.get_zero_or_more("files"), ["x.js", "--quiet"]);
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
    fn makes_external_names() {
        assert_eq!(external_name("--ecmaVersion"), "--ecma-version");
        assert_eq!(external_name("--mozExtensions"), "--moz-extensions");
        assert_eq!(external_name("--fooBAR"), "--fooBAR");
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
