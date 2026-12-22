use std::borrow::Cow;
use std::fmt::{self, Write as _};
use std::io::{BufWriter, Write};
use std::path::Path;

use flate2::write::GzEncoder;

#[derive(Clone, Copy, Eq, PartialEq, PartialOrd, Ord, Hash)]
pub struct Location {
    pub file_label: Label,
    pub start_line: usize,
    pub start_column: usize,
    pub end_line: usize,
    pub end_column: usize,
}

pub struct Writer {
    /// The accumulated TRAP output, already formatted
    trap_output: String,
    /// A counter for generating fresh labels
    counter: u32,
    /// cache of global keys
    global_keys: std::collections::HashMap<String, Label>,
    /// Labels for locations, which don't use global keys
    location_labels: std::collections::HashMap<Location, Label>,
}

impl Default for Writer {
    fn default() -> Self {
        Self::new()
    }
}

impl Writer {
    pub fn into_string(self) -> String {
        self.trap_output
    }

    pub fn new() -> Writer {
        Writer {
            counter: 0,
            trap_output: String::new(),
            global_keys: std::collections::HashMap::new(),
            location_labels: std::collections::HashMap::new(),
        }
    }

    pub fn fresh_id(&mut self) -> Label {
        let label = Label(self.counter);
        self.counter += 1;
        write_label(&mut self.trap_output, label);
        self.trap_output.push_str("=*\n");
        label
    }

    ///  Gets a label that will hold the unique ID of the passed string at import time.
    ///  This can be used for incrementally importable TRAP files -- use globally unique
    ///  strings to compute a unique ID for table tuples.
    ///
    ///  Note: You probably want to make sure that the key strings that you use are disjoint
    ///  for disjoint column types; the standard way of doing this is to prefix (or append)
    ///  the column type name to the ID. Thus, you might identify methods in Java by the
    ///  full ID `methods_com.method.package.DeclaringClass.method(argumentList)`.
    pub fn global_id(&mut self, key: &str) -> (Label, bool) {
        if let Some(label) = self.global_keys.get(key) {
            return (*label, false);
        }
        let label = Label(self.counter);
        self.counter += 1;
        self.global_keys.insert(key.to_owned(), label);
        write_label(&mut self.trap_output, label);
        self.trap_output.push_str("=@");
        write_quoted(&mut self.trap_output, key);
        self.trap_output.push('\n');
        (label, true)
    }

    /// Gets the label for the given location. The first call for a given location will define it as
    /// a fresh (star) ID.
    pub fn location_label(&mut self, loc: Location) -> (Label, bool) {
        if let Some(label) = self.location_labels.get(&loc) {
            return (*label, false);
        }
        let label = self.fresh_id();
        self.location_labels.insert(loc, label);
        (label, true)
    }

    pub fn add_tuple(&mut self, table_name: &str, args: impl IntoIterator<Item = Arg>) {
        let out = &mut self.trap_output;
        out.push_str(table_name);
        out.push('(');
        for (index, arg) in args.into_iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            match arg {
                Arg::Label(label) => write_label(out, label),
                Arg::Int(i) => write!(out, "{i}").unwrap(),
                // TRAP recognizes positive infinity as the identifier `Infinity`.
                Arg::Float(x) if x == f64::INFINITY => out.push_str("Infinity"),
                // TRAP rejects `-Infinity`, but this literal overflows to it.
                Arg::Float(x) if x == f64::NEG_INFINITY => out.push_str("-1e999"),
                Arg::Float(x) => write!(out, "{x:?}").unwrap(),
                Arg::Boolean(b) => write!(out, "{b}").unwrap(),
                Arg::String(x) => write_quoted(out, limit_string(&x, MAX_STRLEN)),
            }
        }
        out.push_str(")\n");
    }

    pub fn comment(&mut self, text: &str) {
        self.trap_output.push_str("// ");
        self.trap_output.push_str(text);
        self.trap_output.push('\n');
    }

    pub fn write_to_file(&self, path: &Path, compression: Compression) -> std::io::Result<()> {
        let trap_file = std::fs::File::create(path)?;
        match compression {
            Compression::None => {
                let mut trap_file = BufWriter::new(trap_file);
                self.write_trap_entries(&mut trap_file)
            }
            Compression::Gzip => {
                let trap_file = GzEncoder::new(trap_file, Compression::GZIP_LEVEL);
                let mut trap_file = BufWriter::new(trap_file);
                self.write_trap_entries(&mut trap_file)
            }
            Compression::Zstd => {
                let trap_file = zstd::stream::Encoder::new(trap_file, Compression::ZSTD_LEVEL)?;
                let mut trap_file = BufWriter::new(trap_file);
                self.write_trap_entries(&mut trap_file)?;
                trap_file.into_inner()?.finish()?;
                Ok(())
            }
        }
    }

    fn write_trap_entries<W: Write>(&self, file: &mut W) -> std::io::Result<()> {
        file.write_all(self.trap_output.as_bytes())
    }
}

fn write_label(out: &mut String, label: Label) {
    // writing to a `String` cannot fail
    write!(out, "{label}").unwrap();
}

/// Writes `"s"`, doubling any `"` in `s`.
fn write_quoted(out: &mut String, s: &str) {
    out.push('"');
    let mut parts = s.split('"');
    if let Some(first) = parts.next() {
        out.push_str(first);
    }
    for part in parts {
        out.push_str("\"\"");
        out.push_str(part);
    }
    out.push('"');
}

#[derive(Copy, Clone, Hash, Eq, PartialEq, Ord, PartialOrd)]
// Identifiers of the form #0, #1...
pub struct Label(u32);

impl fmt::Debug for Label {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Label({:#x})", self.0)
    }
}

impl fmt::Display for Label {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "#{:x}", self.0)
    }
}

// Some untyped argument to a TrapEntry.
#[derive(Debug, Clone)]
pub enum Arg {
    Label(Label),
    Int(usize),
    Float(f64),
    Boolean(bool),
    String(String),
}

const MAX_STRLEN: usize = 1_048_576;

impl From<String> for Arg {
    fn from(value: String) -> Self {
        Arg::String(value)
    }
}

impl From<&str> for Arg {
    fn from(value: &str) -> Self {
        Arg::String(value.into())
    }
}

impl From<Label> for Arg {
    fn from(value: Label) -> Self {
        Arg::Label(value)
    }
}

impl From<usize> for Arg {
    fn from(value: usize) -> Self {
        Arg::Int(value)
    }
}

pub fn full_id_for_file(normalized_path: &str) -> String {
    format!("{};sourcefile", escape_key(normalized_path))
}

pub fn full_id_for_folder(normalized_path: &str) -> String {
    format!("{};folder", escape_key(normalized_path))
}

/// Escapes a string for use in a TRAP key, by replacing special characters with
/// HTML entities.
fn escape_key<'a, S: Into<Cow<'a, str>>>(key: S) -> Cow<'a, str> {
    fn needs_escaping(c: char) -> bool {
        matches!(c, '&' | '{' | '}' | '"' | '@' | '#')
    }

    let key = key.into();
    if key.contains(needs_escaping) {
        let mut escaped = String::with_capacity(2 * key.len());
        for c in key.chars() {
            match c {
                '&' => escaped.push_str("&amp;"),
                '{' => escaped.push_str("&lbrace;"),
                '}' => escaped.push_str("&rbrace;"),
                '"' => escaped.push_str("&quot;"),
                '@' => escaped.push_str("&commat;"),
                '#' => escaped.push_str("&num;"),
                _ => escaped.push(c),
            }
        }
        Cow::Owned(escaped)
    } else {
        key
    }
}

/// Limit the length (in bytes) of a string. If the string's length in bytes is
/// less than or equal to the limit then the entire string is returned. Otherwise
/// the string is sliced at the provided limit. If there is a multi-byte character
/// at the limit then the returned slice will be slightly shorter than the limit to
/// avoid splitting that multi-byte character.
fn limit_string(string: &str, max_size: usize) -> &str {
    if string.len() <= max_size {
        return string;
    }
    let p = string.as_bytes();
    let mut index = max_size;
    // We want to clip the string at [max_size]; however, the character at that position
    // may span several bytes. We need to find the first byte of the character. In UTF-8
    // encoded data any byte that matches the bit pattern 10XXXXXX is not a start byte.
    // Therefore we decrement the index as long as there are bytes matching this pattern.
    // This ensures we cut the string at the border between one character and another.
    while index > 0 && (p[index] & 0b1100_0000) == 0b1000_0000 {
        index -= 1;
    }
    &string[0..index]
}

#[derive(Clone, Copy)]
pub enum Compression {
    None,
    Gzip,
    Zstd,
}

impl Compression {
    pub const ZSTD_LEVEL: i32 = 2;
    pub const GZIP_LEVEL: flate2::Compression = flate2::Compression::fast();

    pub fn from_env(var_name: &str, default: Compression) -> Result<Compression, String> {
        match std::env::var(var_name) {
            Ok(method) => match Compression::from_string(&method) {
                Some(c) => Ok(c),
                None => Err(format!("Unknown compression method '{method}'")),
            },
            Err(_) => Ok(default),
        }
    }

    pub fn from_string(s: &str) -> Option<Compression> {
        match s.to_lowercase().as_ref() {
            "none" => Some(Compression::None),
            "gzip" => Some(Compression::Gzip),
            "zstd" => Some(Compression::Zstd),
            _ => None,
        }
    }

    pub fn extension(&self) -> &str {
        match self {
            Compression::None => "trap",
            Compression::Gzip => "trap.gz",
            Compression::Zstd => "trap.zst",
        }
    }
}

#[test]
fn limit_string_test() {
    assert_eq!("hello", limit_string("hello world", 5));
    assert_eq!("hi ☹", limit_string("hi ☹☹", 6));
    assert_eq!("hi ", limit_string("hi ☹☹", 5));
}

#[test]
fn escape_key_test() {
    assert_eq!("foo!", escape_key("foo!"));
    assert_eq!("foo&lbrace;&rbrace;", escape_key("foo{}"));
    assert_eq!("&lbrace;&rbrace;", escape_key("{}"));
    assert_eq!("", escape_key(""));
    assert_eq!("/path/to/foo.rb", escape_key("/path/to/foo.rb"));
    assert_eq!(
        "/path/to/foo&amp;&lbrace;&rbrace;&quot;&commat;&num;.rb",
        escape_key("/path/to/foo&{}\"@#.rb")
    );
}

#[test]
fn trap_output_test() {
    let mut w = Writer::new();
    let a = w.fresh_id();
    let (b, _) = w.global_id("k\"e\"y;x");
    w.add_tuple(
        "t",
        vec![
            Arg::Label(a),
            Arg::Int(1234),
            Arg::String("a\"b\"\"".into()),
            Arg::Label(b),
        ],
    );
    w.add_tuple("empty", vec![]);
    w.comment("c \"x\"");
    for _ in 0..9 {
        w.fresh_id();
    }
    let mut out = Vec::new();
    w.write_trap_entries(&mut out).unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        concat!(
            "#0=*\n",
            "#1=@\"k\"\"e\"\"y;x\"\n",
            "t(#0,1234,\"a\"\"b\"\"\"\"\",#1)\n",
            "empty()\n",
            "// c \"x\"\n",
            "#2=*\n#3=*\n#4=*\n#5=*\n#6=*\n#7=*\n#8=*\n#9=*\n#a=*\n",
        )
    );
}

#[test]
fn trap_output_truncates_long_strings() {
    let mut w = Writer::new();
    w.add_tuple("t", [Arg::String("é".repeat(MAX_STRLEN))]);
    let expected = format!("t(\"{}\")\n", "é".repeat(MAX_STRLEN / 2));
    assert!(w.trap_output == expected, "unexpected TRAP output");
}
