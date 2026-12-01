//! File types and the classification of files by name and header.
//!
//! Port of `com.semmle.js.extractor.FileExtractor.FileType` and the header sniffing in
//! `FileExtractor`.

use std::fmt;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use super::java;

/// The type a file is extracted as. Port of `FileExtractor.FileType`; the variants are in Java's
/// declaration order, which is the order `for_file` tries them in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileType {
    Html,
    Js,
    Json,
    TypeScript,
    Yaml,
}

/// Number of bytes read from the start of a file to sniff its type (Java `fileHeaderSize`).
const FILE_HEADER_SIZE: usize = 128;

impl FileType {
    pub const ALL: [FileType; 5] = [
        FileType::Html,
        FileType::Js,
        FileType::Json,
        FileType::TypeScript,
        FileType::Yaml,
    ];

    /// The lower-case extensions (with the leading dot) of this type, in Java's order.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            FileType::Html => &[
                ".htm", ".html", ".xhtm", ".xhtml", ".vue", ".hbs", ".ejs", ".njk", ".erb", ".jsp",
                ".dot",
            ],
            FileType::Js => &[
                ".js", ".jsx", ".mjs", ".cjs", ".es6", ".es", ".xsjs", ".xsjslib",
            ],
            FileType::Json => &[".json"],
            FileType::TypeScript => &[".ts", ".tsx", ".mts", ".cts"],
            FileType::Yaml => &[".lock", ".raml", ".yaml", ".yml"],
        }
    }

    /// The enum constant name (Java `FileType#name`), as used in `LGTM_INDEX_FILETYPES`.
    pub fn name(self) -> &'static str {
        match self {
            FileType::Html => "HTML",
            FileType::Js => "JS",
            FileType::Json => "JSON",
            FileType::TypeScript => "TYPESCRIPT",
            FileType::Yaml => "YAML",
        }
    }

    /// Java `FileType#valueOf`.
    pub fn from_name(name: &str) -> Option<FileType> {
        FileType::ALL.into_iter().find(|t| t.name() == name)
    }

    /// Whether TRAP output of this type may be cached. Port of `FileType#isTrapCachingAllowed`.
    pub fn is_trap_caching_allowed(self) -> bool {
        self != FileType::TypeScript
    }

    /// The type of `file` judged by its name and header, or `None` if it is not supported.
    /// `utf8_default` says whether the default encoding is UTF-8, which enables the check for
    /// binary files.
    ///
    /// Port of `FileType#forFile`.
    pub fn for_file(file: &Path, utf8_default: bool) -> Option<FileType> {
        let name = java::file_name(file);
        let lc_ext = java::extension(&name).to_lowercase();
        // The header is read lazily and at most once (Java reads it again for each check).
        let mut cached = None;
        let mut header = || cached.get_or_insert_with(|| read_header(file)).clone();
        FileType::ALL
            .into_iter()
            .find(|t| t.contains(file, &name, &lc_ext, utf8_default, &mut header))
    }

    /// The type of `file` judged by its extension only. Port of `FileType#forFileExtension`.
    pub fn for_file_extension(file: &Path) -> Option<FileType> {
        let lc_ext = java::extension(&java::file_name(file)).to_lowercase();
        FileType::ALL
            .into_iter()
            .find(|t| t.extensions().contains(&lc_ext.as_str()))
    }

    /// Port of `FileType#contains` and its overrides.
    fn contains(
        self,
        file: &Path,
        name: &str,
        lc_ext: &str,
        utf8_default: bool,
        header: &mut dyn FnMut() -> Option<Vec<u8>>,
    ) -> bool {
        let has_extension = self.extensions().contains(&lc_ext);
        let is_binary = |header: &mut dyn FnMut() -> Option<Vec<u8>>| {
            utf8_default && header().is_some_and(|h| has_unprintable_utf8(&h))
        };
        match self {
            FileType::Html => {
                if is_binary(header) {
                    return false;
                }
                // Only `.html.erb` and `.html.dot` files are of interest.
                let lc_name = name.to_lowercase();
                if lc_ext == ".erb" && !lc_name.ends_with(".html.erb")
                    || lc_ext == ".dot" && !lc_name.ends_with(".html.dot")
                {
                    return false;
                }
                has_extension
            }
            FileType::Js => {
                if is_binary(header) {
                    return false;
                }
                // Node.js scripts without an extension are recognised by their shebang line.
                has_extension
                    || lc_ext.is_empty()
                        && file.is_file()
                        && first_line(file)
                            .is_some_and(|line| line.starts_with(b"#!") && has_js_invocation(&line))
            }
            FileType::Json => {
                // JSON configuration files named `.*rc` (e.g. `.babelrc`) or `.xsaccess`.
                has_extension
                    || is_rc_or_xsaccess(name) && file.is_file() && looks_like_json_object(file)
            }
            FileType::TypeScript => {
                !header().is_some_and(|h| has_bad_typescript_header(&h, utf8_default))
                    && has_extension
            }
            FileType::Yaml => has_extension,
        }
    }
}

impl fmt::Display for FileType {
    /// Java `FileType#toString`, the value of the `filetype` relation.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            FileType::Html => "html",
            FileType::Js => "javascript",
            FileType::Json => "json",
            FileType::TypeScript => "typescript",
            FileType::Yaml => "yaml",
        })
    }
}

/// The first (up to) 128 bytes of `file`, read with a single `read` call as Java's
/// `FileInputStream#read(byte[])` does; `None` if the file cannot be read or is empty.
fn read_header(file: &Path) -> Option<Vec<u8>> {
    let mut buf = vec![0; FILE_HEADER_SIZE];
    let n = File::open(file).and_then(|mut f| f.read(&mut buf)).ok()?;
    buf.truncate(n);
    (n > 0).then_some(buf)
}

/// Port of `FileExtractor#hasUnprintableUtf8`: whether the bytes contain malformed UTF-8 or ASCII
/// control characters other than whitespace.
fn has_unprintable_utf8(bytes: &[u8]) -> bool {
    let mut i = skip_bom(bytes);
    while i < bytes.len() {
        let b = bytes[i];
        if b & 0x80 == 0 {
            if b <= 8 || (14..=31).contains(&b) || b == 127 {
                return true;
            }
        } else {
            let trailing = if b & 0xE0 == 0xC0 {
                1
            } else if b & 0xF0 == 0xE0 {
                2
            } else if b & 0xF8 == 0xF0 {
                3
            } else {
                return true;
            };
            for _ in 0..trailing {
                i += 1;
                match bytes.get(i) {
                    // A sequence cut off by the end of the header is accepted.
                    None => return false,
                    Some(b) if b & 0xC0 != 0x80 => return true,
                    Some(_) => {}
                }
            }
        }
        i += 1;
    }
    false
}

/// Port of `FileExtractor#skipBOM`: the length of a leading UTF-16 byte order mark.
fn skip_bom(bytes: &[u8]) -> usize {
    match bytes {
        [0xFE, 0xFF, ..] | [0xFF, 0xFE, ..] => 2,
        _ => 0,
    }
}

/// Port of `FileType.TYPESCRIPT#hasBadFileHeader`: binary (for UTF-8), XML, a shebang for
/// something other than Node.js, or a Touchstone file.
fn has_bad_typescript_header(bytes: &[u8], utf8_default: bool) -> bool {
    let start = skip_bom(bytes);
    let is_xml = bytes.get(start) == Some(&b'<')
        || bytes.get(start) == Some(&0) && bytes.get(start + 1) == Some(&b'<');
    let has_unrecognized_shebang = || {
        if start + 2 >= bytes.len() || !bytes[start..].starts_with(b"#!") {
            return false;
        }
        // A shebang line that does not end within the header is treated as unrecognised.
        bytes[start..]
            .iter()
            .position(|&b| b == b'\r' || b == b'\n')
            .is_none_or(|eol| !has_js_invocation(&bytes[start + 2..start + eol]))
    };
    let is_touchstone =
        bytes.starts_with(b"! TOUCHSTONE file ") || bytes.starts_with(b"[Version] 2.0");
    utf8_default && has_unprintable_utf8(bytes)
        || is_xml
        || has_unrecognized_shebang()
        || is_touchstone
}

/// Whether `text` contains `node`, `nodejs`, `bun` or `tsx` as a whole word.
///
/// Port of `FileExtractor.JS_INVOCATION` (`\b(node(js)?|bun|tsx)\b`, where `\b` is an ASCII word
/// boundary). Matching bytes is equivalent to matching the decoded text, since only ASCII
/// characters are word characters.
fn has_js_invocation(text: &[u8]) -> bool {
    let is_word = |i: usize| {
        text.get(i)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
    };
    (0..text.len()).any(|i| {
        (i == 0 || !is_word(i - 1))
            && ["nodejs", "node", "bun", "tsx"]
                .iter()
                .any(|w| text[i..].starts_with(w.as_bytes()) && !is_word(i + w.len()))
    })
}

/// Java `name.matches("\\..*rc|\\.xsaccess")` (`.` does not match line terminators).
fn is_rc_or_xsaccess(name: &str) -> bool {
    name == ".xsaccess"
        || name.len() >= 3
            && name.starts_with('.')
            && name.ends_with("rc")
            && !name[1..name.len() - 2].contains(['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}'])
}

/// The first line of `file` (up to `\n` or `\r`), as Java's `BufferedReader#readLine`; `None`
/// for an empty or unreadable file.
fn first_line(file: &Path) -> Option<Vec<u8>> {
    let mut lines = Lines(BufReader::new(File::open(file).ok()?));
    lines.next_line()
}

/// Port of the JSON sniffing in `FileType.JSON#contains`: whether the first two non-blank lines
/// (trimmed and concatenated) look like the start of a JSON object, `{ "...":`.
fn looks_like_json_object(file: &Path) -> bool {
    let Ok(f) = File::open(file) else {
        return false;
    };
    let mut lines = Lines(BufReader::new(f));
    let mut text = Vec::new();
    let mut found = 0;
    while found < 2 {
        let Some(line) = lines.next_line() else {
            break;
        };
        let line = trim_bytes(&line);
        if !line.is_empty() {
            text.extend_from_slice(line);
            found += 1;
        }
    }
    json_object_start(&text)
}

/// Java's `String#trim` on bytes.
fn trim_bytes(b: &[u8]) -> &[u8] {
    let start = b.iter().position(|&c| c > b' ').unwrap_or(b.len());
    let end = b.iter().rposition(|&c| c > b' ').map_or(start, |e| e + 1);
    &b[start..end]
}

/// `FileExtractor.JSON_OBJECT_START`, `^(?s)\s*\{\s*"([^"]|\\.)*"\s*:.*`, on UTF-8 bytes. Only
/// ASCII characters are significant, so matching bytes is equivalent to matching the text.
pub(crate) fn json_object_start(text: &[u8]) -> bool {
    let is_space = |b: &u8| matches!(b, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r');
    let skip_space = |mut i: usize| {
        while text.get(i).is_some_and(is_space) {
            i += 1;
        }
        i
    };
    let i = skip_space(0);
    if text.get(i) != Some(&b'{') {
        return false;
    }
    let i = skip_space(i + 1);
    if text.get(i) != Some(&b'"') {
        return false;
    }
    // Positions reachable by `([^"]|\\.)*` after the opening quote; any of them holding a quote
    // followed by `\s*:` completes the match.
    let mut reachable = vec![false; text.len() + 1];
    reachable[i + 1] = true;
    for p in i + 1..text.len() {
        if !reachable[p] {
            continue;
        }
        if text[p] == b'"' {
            if text.get(skip_space(p + 1)) == Some(&b':') {
                return true;
            }
            continue;
        }
        reachable[p + 1] = true;
        if text[p] == b'\\' && p + 2 <= text.len() {
            reachable[p + 2] = true;
        }
    }
    false
}

/// Reads lines like Java's `BufferedReader#readLine`: terminated by `\n`, `\r` or `\r\n`.
struct Lines<R>(R);

impl<R: BufRead> Lines<R> {
    fn next_line(&mut self) -> Option<Vec<u8>> {
        let mut line = Vec::new();
        let mut any = false;
        loop {
            let buf = self.0.fill_buf().ok()?;
            if buf.is_empty() {
                return any.then_some(line);
            }
            any = true;
            if let Some(i) = buf.iter().position(|&b| b == b'\n' || b == b'\r') {
                line.extend_from_slice(&buf[..i]);
                let cr = buf[i] == b'\r';
                self.0.consume(i + 1);
                if cr && self.0.fill_buf().is_ok_and(|b| b.first() == Some(&b'\n')) {
                    self.0.consume(1);
                }
                return Some(line);
            }
            line.extend_from_slice(buf);
            let n = buf.len();
            self.0.consume(n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_unprintable_utf8() {
        assert!(!has_unprintable_utf8(b"plain text\r\n\t\x0b\x0c"));
        assert!(has_unprintable_utf8(b"a\x00b"));
        assert!(has_unprintable_utf8(b"\x7f"));
        assert!(!has_unprintable_utf8("héllo €".as_bytes()));
        assert!(has_unprintable_utf8(b"\x80"));
        assert!(has_unprintable_utf8(b"\xc3x"));
        // Cut off by the end of the header.
        assert!(!has_unprintable_utf8(b"ab\xe2\x82"));
        // A UTF-16 BOM is skipped, but the zero bytes that follow are unprintable.
        assert!(has_unprintable_utf8(b"\xff\xfea\x00"));
    }

    #[test]
    fn js_invocations() {
        assert!(has_js_invocation(b"#!/usr/bin/env node"));
        assert!(has_js_invocation(b"#!/usr/bin/nodejs --harmony"));
        assert!(has_js_invocation(b"#!/usr/bin/env -S bun run"));
        assert!(has_js_invocation(b"#!/usr/bin/env tsx"));
        assert!(!has_js_invocation(b"#!/usr/bin/env nodex"));
        assert!(!has_js_invocation(b"#!/usr/bin/env python"));
        assert!(!has_js_invocation(b"#!/bin/my_node"));
        assert!(has_js_invocation(b"#!/bin/my-node"));
    }

    #[test]
    fn typescript_headers() {
        assert!(!has_bad_typescript_header(b"let x = 1;", true));
        assert!(has_bad_typescript_header(b"<?xml version", true));
        assert!(has_bad_typescript_header(b"\xfe\xff\x00<", false));
        assert!(has_bad_typescript_header(b"#!/usr/bin/python\nx", true));
        assert!(!has_bad_typescript_header(b"#!/usr/bin/env node\nx", true));
        // The shebang does not end within the header.
        assert!(has_bad_typescript_header(b"#!/usr/bin/env node", true));
        assert!(!has_bad_typescript_header(b"#!", true));
        assert!(has_bad_typescript_header(b"! TOUCHSTONE file x", true));
        assert!(has_bad_typescript_header(b"[Version] 2.0", true));
        assert!(has_bad_typescript_header(b"a\x01", true));
        assert!(!has_bad_typescript_header(b"a\x01", false));
    }

    #[test]
    fn json_object_starts() {
        assert!(json_object_start(br#"{"a": 1"#));
        assert!(json_object_start(br#"{  "a\"b" :"#));
        assert!(json_object_start(br#"{"a\\":"#));
        assert!(!json_object_start(b"{a: 1}"));
        assert!(!json_object_start(br#"["a":"#));
        assert!(!json_object_start(br#"{"a" 1"#));
        assert!(!json_object_start(b""));
    }

    #[test]
    fn rc_names() {
        assert!(is_rc_or_xsaccess(".babelrc"));
        assert!(is_rc_or_xsaccess(".rc"));
        assert!(is_rc_or_xsaccess(".xsaccess"));
        assert!(!is_rc_or_xsaccess("babelrc"));
        assert!(!is_rc_or_xsaccess(".rcx"));
    }

    #[test]
    fn reads_lines_like_java() {
        let mut lines = Lines(&b"a\r\nb\rc\n\nd"[..]);
        let all: Vec<_> = std::iter::from_fn(|| lines.next_line()).collect();
        assert_eq!(all, [&b"a"[..], b"b", b"c", b"", b"d"]);
        assert_eq!(Lines(&b""[..]).next_line(), None);
    }
}
