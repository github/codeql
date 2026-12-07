//! Writing TRAP: labels, keys, string escaping and tuples.
//!
//! Port of `com.semmle.util.trap.TrapWriter`.

use std::collections::HashMap;
use std::fmt::{self, Write as _};
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;

use crate::paths::{PathTransformer, java_file_parent, java_file_path, normalise_path};
use codeql_js_java::fmt as java_fmt;
use hashlink::{DefaultHashBuilder, LruCache};

/// Maximum length of a TRAP string value in UTF-8 bytes; longer strings are truncated
/// (Java `TrapWriter.MAX_STRLEN`).
pub const MAX_STRLEN: usize = 1 << 20;

/// Capacity of the global-key and file/folder label caches (Java `LRUCache(20000)`, an
/// access-ordered `LinkedHashMap` that drops its eldest entry once it grows past the capacity).
/// Evictions are visible in the TRAP output (an evicted key gets a fresh label when it is used
/// again), so the order of `get` and `insert` calls must mirror the Java code exactly.
const LABEL_CACHE_SIZE: usize = 20_000;

/// First label number (Java `TrapWriter.idcount`).
const FIRST_LABEL: u32 = 10_000;

/// Flush the internal buffer to the sink once it is this large.
const BUFFER_SIZE: usize = 1 << 16;

/// A TRAP label, `#<n>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Label(u32);

impl Label {
    /// The label's number, `n` in `#n`.
    pub fn id(self) -> u32 {
        self.0
    }
}

impl fmt::Display for Label {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// The identity of an extractor object that gets a file-local label (Java: `localID(Object)` and
/// `localID(Object, String)` key on object identity plus an optional kind).
///
/// `space` separates kinds of objects (e.g. AST nodes and regular-expression terms, numbered
/// independently), `id` identifies the object within its space and `kind` distinguishes several
/// labels for the same object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LocalKey {
    pub space: u32,
    pub id: u64,
    pub kind: Option<&'static str>,
}

impl LocalKey {
    pub fn new(space: u32, id: u64) -> Self {
        LocalKey {
            space,
            id,
            kind: None,
        }
    }

    #[must_use]
    pub fn with_kind(self, kind: &'static str) -> Self {
        LocalKey {
            kind: Some(kind),
            ..self
        }
    }
}

/// A value in a TRAP tuple. Floating-point and integer values are written like Java's
/// `Number#toString` of the corresponding boxed type.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value<'a> {
    Label(Label),
    /// A string, truncated to [`MAX_STRLEN`] bytes and quoted. Java writes lone UTF-16
    /// surrogates as U+FFFD; callers converting UTF-16 must do the same (e.g. with
    /// `String::from_utf16_lossy`).
    Str(&'a str),
    /// Java `Integer`/`Long`.
    Int(i64),
    /// Java `Float` (e.g. `extraction_time`).
    Float(f32),
    /// Java `Double`.
    Double(f64),
    Bool(bool),
}

impl From<Label> for Value<'_> {
    fn from(l: Label) -> Self {
        Value::Label(l)
    }
}

impl<'a> From<&'a str> for Value<'a> {
    fn from(s: &'a str) -> Self {
        Value::Str(s)
    }
}

impl<'a> From<&'a String> for Value<'a> {
    fn from(s: &'a String) -> Self {
        Value::Str(s)
    }
}

impl From<i32> for Value<'_> {
    fn from(i: i32) -> Self {
        Value::Int(i.into())
    }
}

impl From<u32> for Value<'_> {
    fn from(i: u32) -> Self {
        Value::Int(i.into())
    }
}

impl From<i64> for Value<'_> {
    fn from(i: i64) -> Self {
        Value::Int(i)
    }
}

impl From<usize> for Value<'_> {
    fn from(i: usize) -> Self {
        Value::Int(i as i64)
    }
}

impl From<bool> for Value<'_> {
    fn from(b: bool) -> Self {
        Value::Bool(b)
    }
}

impl From<f32> for Value<'_> {
    fn from(f: f32) -> Self {
        Value::Float(f)
    }
}

impl From<f64> for Value<'_> {
    fn from(d: f64) -> Self {
        Value::Double(d)
    }
}

/// zstd level for TRAP. On a sample of 1.1 GB of vscode TRAP, level 1 was about 14 times faster
/// than gzip (level 6, as in Java) and 10% smaller; level 3 was slower and not smaller.
const ZSTD_LEVEL: i32 = 1;

/// Writes one TRAP file.
///
/// The writer is used by a single thread; extract different files on different threads with
/// one writer each. Write errors are sticky: the first one is kept, later output is dropped, and
/// [`TrapWriter::finish`] reports it. (Java throws a `ResourceError` from the failing call.)
/// Dropping a writer without calling `finish` still completes the file, like Java's `close()` in
/// a `finally` block.
pub struct TrapWriter {
    buf: Vec<u8>,
    /// `None` for in-memory writers, which keep the TRAP text in `buf`, and once closed.
    encoder: Option<zstd::Encoder<'static, File>>,
    error: Option<io::Error>,
    next_id: u32,
    global_labels: LruCache<Arc<str>, Label>,
    /// Keyed by `java.io.File` path strings.
    file_and_folder_labels: LruCache<Arc<str>, Label>,
    local_labels: HashMap<LocalKey, Label, DefaultHashBuilder>,
    paths: Arc<PathTransformer>,
    scratch: String,
}

impl TrapWriter {
    fn new(encoder: Option<zstd::Encoder<'static, File>>, paths: Arc<PathTransformer>) -> Self {
        TrapWriter {
            buf: Vec::with_capacity(BUFFER_SIZE),
            encoder,
            error: None,
            next_id: FIRST_LABEL,
            global_labels: LruCache::new(LABEL_CACHE_SIZE),
            file_and_folder_labels: LruCache::new(LABEL_CACHE_SIZE),
            local_labels: HashMap::default(),
            paths,
            scratch: String::new(),
        }
    }

    /// A writer that keeps the TRAP text in memory; [`TrapWriter::finish`] returns it.
    /// (Java: `TrapWriter(Writer, PathTransformer)`.)
    pub fn in_memory(paths: Arc<PathTransformer>) -> Self {
        Self::new(None, paths)
    }

    /// Creates (or truncates) `trap_file` and writes zstd-compressed TRAP to it, which the CLI's
    /// TRAP importer reads (Java wrote gzip). The file name must end in
    /// `.trap.zst`.
    ///
    /// Port of `TrapWriter(File, Compression, boolean, Logger, Marker)` without concurrent
    /// creation.
    pub fn create(trap_file: &Path, paths: Arc<PathTransformer>) -> io::Result<Self> {
        let encoder = zstd::Encoder::new(File::create(trap_file)?, ZSTD_LEVEL)?;
        Ok(Self::new(Some(encoder), paths))
    }

    /// Completes the TRAP output. Returns the TRAP text for in-memory writers and an empty
    /// vector otherwise, or the first write error.
    pub fn finish(mut self) -> io::Result<Vec<u8>> {
        if self.encoder.is_none() {
            return Ok(std::mem::take(&mut self.buf));
        }
        self.close().map(|()| Vec::new())
    }

    fn close(&mut self) -> io::Result<()> {
        let Some(mut encoder) = self.encoder.take() else {
            return Ok(());
        };
        if let Some(e) = self.error.take() {
            return Err(e);
        }
        encoder.write_all(&self.buf)?;
        self.buf.clear();
        encoder.finish()?.flush()
    }

    #[inline]
    fn maybe_flush(&mut self) {
        if self.buf.len() >= BUFFER_SIZE
            && let Some(encoder) = &mut self.encoder
        {
            if self.error.is_none() {
                self.error = encoder.write_all(&self.buf).err();
            }
            self.buf.clear();
        }
    }

    /// Appends `s` with every `"` doubled (Java `escapeString`).
    fn push_escaped(&mut self, s: &str) {
        let mut parts = s.split('"');
        if let Some(first) = parts.next() {
            self.buf.extend_from_slice(first.as_bytes());
        }
        for part in parts {
            self.buf.extend_from_slice(b"\"\"");
            self.buf.extend_from_slice(part.as_bytes());
        }
    }

    fn next_label(&mut self) -> Label {
        let label = Label(self.next_id);
        self.next_id += 1;
        label
    }

    /// Raises the label counter to `id` (the JavaScript extractor bumps it to 20000 after the
    /// path-dependent prelude). Returns `false`, leaving the counter alone, if it is already
    /// larger.
    ///
    /// Port of `TrapWriter#bumpIdCount`.
    pub fn bump_id_count(&mut self, id: u32) -> bool {
        if self.next_id > id {
            return false;
        }
        self.next_id = id;
        true
    }

    fn push_label(&mut self, label: Label) {
        self.buf.push(b'#');
        push_int(&mut self.buf, label.0.into());
    }

    /// A fresh label, defined as `#n=*`. Port of `TrapWriter#freshLabel`.
    pub fn fresh_label(&mut self) -> Label {
        let label = self.next_label();
        self.push_label(label);
        self.buf.extend_from_slice(b"=*\n");
        self.maybe_flush();
        label
    }

    /// The label for a global key, defined as `#n=@"key"` the first time it is used (or used
    /// again after dropping out of the 20000-entry cache). The key must already be a valid TRAP
    /// key (see [`escape_key`]).
    ///
    /// Port of `TrapWriter#globalID(String)`.
    pub fn global_id(&mut self, key: &str) -> Label {
        if let Some(&label) = self.global_labels.get(key) {
            return label;
        }
        let label = self.next_label();
        self.push_label(label);
        self.buf.extend_from_slice(b"=@\"");
        self.push_escaped(key);
        self.buf.extend_from_slice(b"\"\n");
        self.maybe_flush();
        self.global_labels.insert(Arc::from(key), label);
        label
    }

    /// [`TrapWriter::global_id`] for a key built with `format_args!`, without allocating when
    /// the key is already known.
    pub fn global_id_fmt(&mut self, key: fmt::Arguments<'_>) -> Label {
        let mut scratch = std::mem::take(&mut self.scratch);
        scratch.clear();
        let _ = scratch.write_fmt(key);
        let label = self.global_id(&scratch);
        self.scratch = scratch;
        label
    }

    /// The file-local label for an object, created with [`TrapWriter::fresh_label`] on first use.
    ///
    /// Port of `TrapWriter#localID(Object)` and `#localID(Object, String)`.
    pub fn local_id(&mut self, key: LocalKey) -> Label {
        if let Some(label) = self.local_labels.get(&key) {
            return *label;
        }
        let label = self.fresh_label();
        self.local_labels.insert(key, label);
        label
    }

    /// Writes a tuple `table(v1,v2,...)`.
    ///
    /// Port of `TrapWriter#addTuple(String, Object...)`.
    pub fn add_tuple(&mut self, table: &str, values: &[Value<'_>]) {
        self.buf.extend_from_slice(table.as_bytes());
        self.buf.push(b'(');
        for (i, value) in values.iter().enumerate() {
            if i > 0 {
                self.buf.push(b',');
            }
            match *value {
                Value::Label(l) => self.push_label(l),
                Value::Str(s) => {
                    // The longest prefix of at most `MAX_STRLEN` bytes that ends at a character
                    // boundary. For strings without lone surrogates this agrees with Java's
                    // `UTF8Util#encodablePrefixLength`, which counts UTF-8 bytes per UTF-16 code
                    // unit.
                    self.buf.push(b'"');
                    self.push_escaped(&s[..s.floor_char_boundary(MAX_STRLEN)]);
                    self.buf.push(b'"');
                }
                Value::Int(i) => push_int(&mut self.buf, i),
                Value::Float(f) => self.buf.extend(java_fmt::float_to_string(f).bytes()),
                Value::Double(d) => self.buf.extend(java_fmt::double_to_string(d).bytes()),
                Value::Bool(b) => self.buf.extend(if b { "true" } else { "false" }.bytes()),
            }
        }
        self.buf.extend_from_slice(b")\n");
        self.maybe_flush();
    }

    /// The label of the location `loc,{file},sl,sc,el,ec`. Port of `TrapWriter#location`.
    pub fn location(&mut self, file: Label, sl: i32, sc: i32, el: i32, ec: i32) -> Label {
        self.global_id_fmt(format_args!("loc,{{{file}}},{sl},{sc},{el},{ec}"))
    }

    /// The label of a source file, emitting `files`, `folders` and `containerparent` tuples for
    /// it and its ancestors on first use. Paths are mapped with the writer's
    /// [`PathTransformer`].
    ///
    /// Port of `TrapWriter#populateFile`.
    pub fn populate_file(&mut self, file: &Path) -> Label {
        let key = java_file_path(&file.to_string_lossy());
        if let Some(&label) = self.file_and_folder_labels.get(key.as_str()) {
            return label;
        }
        let database_path = self.paths.file_as_database_string(file);
        let label = self.global_id_fmt(format_args!("{};sourcefile", escape_key(&database_path)));
        self.add_tuple("files", &[label.into(), (&database_path).into()]);
        self.populate_parents(&java_file_path(&database_path), label);
        self.file_and_folder_labels.insert(Arc::from(key), label);
        label
    }

    fn add_folder_tuple(&mut self, database_path: &str) -> Label {
        let label = self.global_id_fmt(format_args!("{};folder", escape_key(database_path)));
        self.add_tuple("folders", &[label.into(), database_path.into()]);
        label
    }

    /// Port of `TrapWriter#populateParents`; `normalised_file` is a `java.io.File` path string.
    fn populate_parents(&mut self, normalised_file: &str, label: Label) {
        let Some(parent) = java_file_parent(normalised_file) else {
            return;
        };
        let parent_label = if let Some(&parent_label) = self.file_and_folder_labels.get(parent) {
            parent_label
        } else {
            let parent_label = self.add_folder_tuple(&normalise_path(parent));
            self.populate_parents(parent, parent_label);
            let key = Arc::from(parent);
            self.file_and_folder_labels.insert(key, parent_label);
            parent_label
        };
        self.add_tuple("containerparent", &[parent_label.into(), label.into()]);
    }
}

impl Drop for TrapWriter {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

/// Escapes a string for use in a TRAP key by replacing `&{}"@#` with HTML entities, so it
/// cannot contain sub-keys.
///
/// Port of `TrapWriter#escapeKey`.
pub fn escape_key(s: &str) -> std::borrow::Cow<'_, str> {
    if !s.contains(['&', '{', '}', '"', '@', '#']) {
        return s.into();
    }
    let mut result = String::with_capacity(s.len() + 16);
    for c in s.chars() {
        match c {
            '&' => result.push_str("&amp;"),
            '{' => result.push_str("&lbrace;"),
            '}' => result.push_str("&rbrace;"),
            '"' => result.push_str("&quot;"),
            '@' => result.push_str("&commat;"),
            '#' => result.push_str("&num;"),
            c => result.push(c),
        }
    }
    result.into()
}

/// Appends `n` in decimal, which is much faster than `write!` on this hot path.
fn push_int(buf: &mut Vec<u8>, n: i64) {
    if n < 0 {
        buf.push(b'-');
    }
    let (mut n, mut digits, mut i) = (n.unsigned_abs(), [0; 20], 20);
    loop {
        i -= 1;
        digits[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    buf.extend_from_slice(&digits[i..]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn writer() -> TrapWriter {
        TrapWriter::in_memory(Arc::default())
    }

    fn text(w: TrapWriter) -> String {
        String::from_utf8(w.finish().unwrap()).unwrap()
    }

    #[test]
    fn labels_and_tuples() {
        let mut tw = writer();
        let fresh = tw.fresh_label();
        let global = tw.global_id("x\"y");
        assert_eq!(tw.global_id("x\"y"), global);
        assert!(tw.bump_id_count(20_000));
        assert!(!tw.bump_id_count(10_005));
        let key = LocalKey::new(0, 7);
        let local = tw.local_id(key);
        assert_eq!(tw.local_id(key), local);
        assert_ne!(tw.local_id(key.with_kind("JSXSpreadAttribute")), local);
        tw.add_tuple(
            "t",
            &[
                fresh.into(),
                "say \"hi\"".into(),
                i64::MIN.into(),
                true.into(),
                1.0e7_f32.into(),
                0.5_f64.into(),
            ],
        );
        assert_eq!(
            text(tw),
            "#10000=*\n#10001=@\"x\"\"y\"\n#20000=*\n#20001=*\n\
             t(#10000,\"say \"\"hi\"\"\",-9223372036854775808,true,1.0E7,0.5)\n"
        );
    }

    #[test]
    fn escapes_keys() {
        assert_eq!(
            escape_key("a&{b}\"@#"),
            "a&amp;&lbrace;b&rbrace;&quot;&commat;&num;"
        );
        assert!(matches!(escape_key("plain"), std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn truncates_long_strings() {
        let s = format!("{}é", "a".repeat(MAX_STRLEN - 1));
        let mut w = writer();
        w.add_tuple("t", &[Value::Str(&s)]);
        assert_eq!(text(w), format!("t(\"{}\")\n", "a".repeat(MAX_STRLEN - 1)));
    }

    #[test]
    fn evicted_global_keys_are_redefined() {
        let mut w = writer();
        let first = w.global_id("k0");
        for i in 1..LABEL_CACHE_SIZE {
            w.global_id(&format!("k{i}"));
        }
        // Using `k0` makes `k1` the least recently used key, which the next new key evicts.
        assert_eq!(w.global_id("k0"), first);
        w.global_id("new");
        assert_eq!(w.global_id("k0"), first);
        let again = w.global_id("k1");
        assert_eq!(again.id(), FIRST_LABEL + LABEL_CACHE_SIZE as u32 + 1);
    }

    #[cfg(unix)]
    #[test]
    fn populates_files_and_folders() {
        let layout =
            crate::layout::ProjectLayout::parse("#/root\n/no-such-codeql-dir//\n", None).unwrap();
        let mut w = TrapWriter::in_memory(Arc::new(PathTransformer::new(Some(layout), false)));
        let f = w.populate_file(Path::new("/no-such-codeql-dir/a{b}/x.js"));
        assert_eq!(
            w.populate_file(Path::new("/no-such-codeql-dir/a{b}/x.js")),
            f
        );
        w.populate_file(Path::new("/no-such-codeql-dir/a{b}/y.js"));
        assert_eq!(
            text(w),
            "#10000=@\"/root/a&lbrace;b&rbrace;/x.js;sourcefile\"\n\
             files(#10000,\"/root/a{b}/x.js\")\n\
             #10001=@\"/root/a&lbrace;b&rbrace;;folder\"\n\
             folders(#10001,\"/root/a{b}\")\n\
             #10002=@\"/root;folder\"\n\
             folders(#10002,\"/root\")\n\
             #10003=@\"/;folder\"\n\
             folders(#10003,\"/\")\n\
             containerparent(#10003,#10002)\n\
             containerparent(#10002,#10001)\n\
             containerparent(#10001,#10000)\n\
             #10004=@\"/root/a&lbrace;b&rbrace;/y.js;sourcefile\"\n\
             files(#10004,\"/root/a{b}/y.js\")\n\
             containerparent(#10001,#10004)\n"
        );
    }
}
