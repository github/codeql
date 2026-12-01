//! Tag-soup HTML parser.
//!
//! Clean-room reimplementation of the parse structure that the Java extractor's HTML parser hands
//! to `HtmlPopulator` and `HTMLExtractor`, derived only from black-box observations (task M0:
//! `html-char/SPEC.md` section 3 and its executable model `model.py`). Positions are UTF-16 code
//! unit offsets into the decoded file text, as in Java.
//!
//! Nothing here recurses per nesting level: the element and hierarchy computations are iterative,
//! so arbitrarily deep markup only costs heap memory.

use std::cell::RefCell;
use std::collections::HashMap;

use super::chars;
use super::entities::decode_attribute_value;

/// More attribute-name errors than this reject a start tag (`HTMLExtractor` sets the parser's
/// default maximum error count to 100).
const MAX_ERRORS: usize = 100;

/// End tag forbidden: always a single tag.
const END_FORBIDDEN: &[&str] = &[
    "area", "base", "basefont", "br", "col", "frame", "hr", "img", "input", "isindex", "link",
    "meta", "param",
];

/// End tag optional: terminated by other tags (see [`term_start`], [`term_end`]).
const OPTIONAL: &[&str] = &[
    "body", "colgroup", "dd", "dt", "head", "html", "li", "option", "p", "rp", "rt", "tbody", "td",
    "tfoot", "th", "thead", "tr",
];

/// End tag required (known HTML elements other than the optional and forbidden ones).
const REQUIRED: &[&str] = &[
    "a",
    "abbr",
    "acronym",
    "address",
    "applet",
    "article",
    "aside",
    "audio",
    "b",
    "bdi",
    "bdo",
    "big",
    "blockquote",
    "button",
    "canvas",
    "caption",
    "center",
    "cite",
    "code",
    "command",
    "datalist",
    "del",
    "details",
    "dfn",
    "dir",
    "div",
    "dl",
    "em",
    "embed",
    "fieldset",
    "figcaption",
    "figure",
    "font",
    "footer",
    "form",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "i",
    "iframe",
    "ins",
    "kbd",
    "keygen",
    "label",
    "legend",
    "map",
    "mark",
    "menu",
    "meter",
    "nav",
    "noframes",
    "noscript",
    "object",
    "ol",
    "optgroup",
    "output",
    "pre",
    "progress",
    "q",
    "ruby",
    "s",
    "samp",
    "script",
    "section",
    "select",
    "small",
    "source",
    "span",
    "strike",
    "strong",
    "style",
    "sub",
    "summary",
    "sup",
    "table",
    "textarea",
    "time",
    "title",
    "tt",
    "u",
    "ul",
    "var",
    "video",
    "wbr",
];

/// Elements that cannot contain an element of the same name.
const NESTING_FORBIDDEN: &[&str] = &[
    "a", "address", "applet", "button", "caption", "datalist", "form", "hgroup", "iframe", "label",
    "legend", "optgroup", "script", "select", "style", "textarea", "title",
];

const P_TERM_START: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "center",
    "dd",
    "details",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "hr",
    "isindex",
    "li",
    "menu",
    "nav",
    "noframes",
    "noscript",
    "ol",
    "p",
    "pre",
    "section",
    "table",
    "td",
    "th",
    "ul",
];

const P_TERM_END: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "body",
    "caption",
    "center",
    "dd",
    "details",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "hr",
    "html",
    "isindex",
    "legend",
    "menu",
    "nav",
    "noframes",
    "noscript",
    "ol",
    "pre",
    "section",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "ul",
];

/// Whether `name` is in `names` (sorted).
fn is_one_of(names: &[&str], name: &str) -> bool {
    names.binary_search(&name).is_ok()
}

/// Start tags that implicitly end an element with an optional end tag.
fn term_start(name: &str) -> &'static [&'static str] {
    match name {
        "head" => &["body", "frameset"],
        "colgroup" => &["colgroup", "tbody", "tfoot", "thead", "tr"],
        "dd" | "dt" => &["dd", "dt"],
        "li" => &["li"],
        "option" => &["optgroup", "option"],
        "p" => P_TERM_START,
        "rp" | "rt" => &["rp", "rt"],
        "tbody" | "tfoot" | "thead" => &["tbody", "tfoot", "thead"],
        "td" | "th" => &["tbody", "td", "tfoot", "th", "thead", "tr"],
        "tr" => &["tbody", "tfoot", "thead", "tr"],
        _ => &[],
    }
}

/// End tags (other than its own) that implicitly end an element with an optional end tag.
fn term_end(name: &str) -> &'static [&'static str] {
    match name {
        "body" | "head" => &["html"],
        "colgroup" | "tbody" | "tfoot" | "thead" => &["table"],
        "dd" | "dt" => &["dl"],
        "li" => &["ol", "ul"],
        "option" => &["select"],
        "p" => P_TERM_END,
        "rp" | "rt" => &["ruby"],
        "td" | "th" => &["table", "tbody", "tfoot", "thead", "tr"],
        "tr" => &["table", "tbody", "tfoot", "thead"],
        _ => &[],
    }
}

/// Start tags whose whole element is skipped while looking for the end of an element with an
/// optional end tag.
fn non_terminating(name: &str) -> &'static [&'static str] {
    match name {
        "html" | "body" => &["html"],
        "colgroup" | "tbody" | "tfoot" | "thead" | "td" | "th" | "tr" => &["table"],
        "dd" | "dt" => &["dl"],
        "li" => &["ol", "ul"],
        _ => &[],
    }
}

/// The kind of a recognised tag; every kind but [`TagKind::End`] starts an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagKind {
    /// A normal start tag `<name ...>`.
    Normal,
    /// An end tag `</name>` (never an element of its own).
    End,
    /// `<!-- ... -->`.
    Comment,
    /// `<![CDATA[ ... ]]>`.
    CData,
    /// `<!DOCTYPE ...>`.
    Doctype,
    /// `<!ELEMENT ...>`, `<!ATTLIST ...>`, `<!ENTITY ...>`, `<!NOTATION ...>`.
    MarkupDeclaration,
    /// `<?xml ...?>`.
    XmlDeclaration,
    /// `<?name ...?>`.
    ProcessingInstruction,
    /// `<% ... %>`.
    Server,
    /// `<%-- ... --%>`.
    ServerComment,
}

impl TagKind {
    /// The description used in parse dumps.
    pub fn description(self) -> &'static str {
        match self {
            TagKind::Normal => "normal",
            TagKind::End => "end",
            TagKind::Comment => "comment",
            TagKind::CData => "CDATA section",
            TagKind::Doctype => "document type declaration",
            TagKind::MarkupDeclaration => "markup declaration",
            TagKind::XmlDeclaration => "XML declaration",
            TagKind::ProcessingInstruction => "XML processing instruction",
            TagKind::Server => "common server tag",
            TagKind::ServerComment => "common server comment tag",
        }
    }

    fn is_server(self) -> bool {
        matches!(self, TagKind::Server | TagKind::ServerComment)
    }
}

/// How an attribute value is quoted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quote {
    None,
    Single,
    Double,
}

/// An attribute of a start tag or XML declaration.
#[derive(Debug, Clone)]
pub struct Attribute {
    /// Start of the attribute (its name).
    pub begin: usize,
    /// End of the attribute: after the closing quote or value, or after the name if there is no
    /// value.
    pub end: usize,
    /// Range of the name (case preserved).
    pub name: (usize, usize),
    /// The value; `None` without `=`.
    pub value: Option<AttributeValue>,
    pub quote: Quote,
}

/// The value of an [`Attribute`].
#[derive(Debug, Clone)]
pub struct AttributeValue {
    /// The value with character references decoded.
    pub decoded: Vec<u16>,
    /// Range of the raw value (inside the quotes).
    pub segment: (usize, usize),
}

/// An element: a normal element (start tag, content, optional end tag) or a single special tag.
#[derive(Debug, Clone)]
pub struct Element {
    pub kind: TagKind,
    pub begin: usize,
    pub end: usize,
    /// End of the start tag (for special tags: of the whole tag).
    pub start_tag_end: usize,
    /// The explicit end tag, if any.
    pub end_tag: Option<(usize, usize)>,
    /// The element name (lowercase for normal elements), or the special tag's name such as `!--`.
    pub name: String,
    /// Range of the tag content: between the name and the closing `>` for start tags, inside the
    /// delimiters for special tags.
    pub tag_content: (usize, usize),
    /// Attributes; `None` for special tags other than XML declarations.
    pub attributes: Option<Vec<Attribute>>,
    /// Child elements (indices into [`Document::elements`]), in document order.
    pub children: Vec<usize>,
}

impl Element {
    /// The content range: between start and end tag (or element end).
    pub fn content(&self) -> (usize, usize) {
        match (self.kind, self.end_tag) {
            (TagKind::Normal, Some((b, _))) => (self.start_tag_end, b),
            (TagKind::Normal, None) => (self.start_tag_end, self.end),
            _ => (self.end, self.end),
        }
    }
}

/// The parse of a document.
#[derive(Debug)]
pub struct Document {
    /// All elements (including special tags and elements outside the tree) in document order.
    pub elements: Vec<Element>,
    /// The top-level elements.
    pub roots: Vec<usize>,
}

/// A recognised tag (start, end or special).
#[derive(Debug)]
struct Tag {
    kind: TagKind,
    begin: usize,
    end: usize,
    name: String,
    content: (usize, usize),
    attributes: Option<Vec<Attribute>>,
    /// Ends in `/>` (normal start tags only).
    empty_syntax: bool,
}

const fn u(c: u8) -> u16 {
    c as u16
}

fn is_ws(c: u16) -> bool {
    matches!(c, 0x20 | 0x09 | 0x0A | 0x0D | 0x0C | 0x200B)
}

fn is_name_start(c: u16) -> bool {
    chars::is_letter(c) || c == u(b'_') || c == u(b':')
}

fn is_name_char(c: u16) -> bool {
    chars::is_letter(c) || chars::is_digit(c) || matches!(c, 0x5F | 0x3A | 0x2E | 0x2D)
}

fn starts_with(t: &[u16], i: usize, s: &[u8]) -> bool {
    t.len() >= i + s.len() && t[i..i + s.len()].iter().zip(s).all(|(&a, &b)| a == u(b))
}

/// ASCII case-insensitive `starts_with`; `s` must be lowercase.
fn starts_with_ci(t: &[u16], i: usize, s: &[u8]) -> bool {
    t.len() >= i + s.len()
        && t[i..i + s.len()]
            .iter()
            .zip(s)
            .all(|(&a, &b)| a < 0x80 && (a as u8).to_ascii_lowercase() == b)
}

/// The sorted positions of a needle in the text, for "find the next occurrence" queries.
struct Occurrences(Vec<usize>);

impl Occurrences {
    fn new(t: &[u16], needle: &[u8], case_insensitive: bool) -> Self {
        let first = u(needle[0]);
        let other_case = if case_insensitive {
            u(needle[0].to_ascii_uppercase())
        } else {
            first
        };
        let matches = if case_insensitive {
            starts_with_ci
        } else {
            starts_with
        };
        Occurrences(
            (t.iter().enumerate())
                .filter(|&(i, &c)| (c == first || c == other_case) && matches(t, i, needle))
                .map(|(i, _)| i)
                .collect(),
        )
    }

    /// The first occurrence at or after `from`.
    fn find(&self, from: usize) -> Option<usize> {
        let i = self.0.partition_point(|&p| p < from);
        self.0.get(i).copied()
    }
}

struct Scanner<'a> {
    t: &'a [u16],
    n: usize,
    /// Server tags, sorted by (unique) begin.
    server: Vec<Tag>,
    /// The ranges of the server comment tags (which do not overlap), sorted.
    server_comments: Vec<(usize, usize)>,
    comment_end: Occurrences,
    cdata_end: Occurrences,
    pi_end: Occurrences,
    script_end: Occurrences,
    double_quotes: Occurrences,
    single_quotes: Occurrences,
    /// Memoised [`Scanner::declaration_end`] results by position, whether `[...]` sections are
    /// recognised, and whether one is open.
    declaration_ends: RefCell<HashMap<(usize, bool, bool), Option<usize>>>,
}

impl<'a> Scanner<'a> {
    fn new(t: &'a [u16]) -> Self {
        let mut scanner = Scanner {
            t,
            n: t.len(),
            server: Vec::new(),
            server_comments: Vec::new(),
            comment_end: Occurrences::new(t, b"-->", false),
            cdata_end: Occurrences::new(t, b"]]>", false),
            pi_end: Occurrences::new(t, b"?>", false),
            script_end: Occurrences::new(t, b"</script", true),
            double_quotes: Occurrences::new(t, b"\"", false),
            single_quotes: Occurrences::new(t, b"'", false),
            declaration_ends: RefCell::default(),
        };
        scanner.server = scanner.server_tags();
        scanner.server_comments = (scanner.server.iter())
            .filter(|s| s.kind == TagKind::ServerComment)
            .map(|s| (s.begin, s.end))
            .collect();
        scanner
    }

    /// Server tags are found by an independent pass over the whole text: at every `<%`, a server
    /// comment `<%-- ... --%>` (opaque: the pass continues after it) or a common server tag
    /// `<% ... %>` (which may overlap other server tags).
    fn server_tags(&self) -> Vec<Tag> {
        let t = self.t;
        let starts = Occurrences::new(t, b"<%", false);
        let ends = Occurrences::new(t, b"%>", false);
        let comment_ends = Occurrences::new(t, b"--%>", false);
        let mut res = Vec::new();
        let mut i = 0;
        while let Some(b) = starts.find(i) {
            i = b;
            if starts_with(t, i, b"<%--")
                && let Some(j) = comment_ends.find(i + 4)
            {
                res.push(Tag {
                    kind: TagKind::ServerComment,
                    begin: i,
                    end: j + 4,
                    name: "%--".to_owned(),
                    content: (i + 4, j),
                    attributes: None,
                    empty_syntax: false,
                });
                i = j + 4;
                continue;
            }
            if let Some(j) = ends.find(i + 2) {
                res.push(Tag {
                    kind: TagKind::Server,
                    begin: i,
                    end: j + 2,
                    name: "%".to_owned(),
                    content: (i + 2, j),
                    attributes: None,
                    empty_syntax: false,
                });
            }
            i += 1;
        }
        res
    }

    /// The end of the server tag starting at `i`, if any.
    fn skip_server(&self, i: usize) -> Option<usize> {
        if !starts_with(self.t, i, b"<%") {
            return None;
        }
        self.server_index(i).map(|k| self.server[k].end)
    }

    fn server_index(&self, i: usize) -> Option<usize> {
        self.server.binary_search_by_key(&i, |s| s.begin).ok()
    }

    /// Extends `end` to the end of every server tag that begins strictly between `begin` and
    /// (the growing) `end` and ends after it.
    fn extend_by_overlapping_servers(&self, begin: usize, mut end: usize) -> usize {
        let first = self.server.partition_point(|s| s.begin <= begin);
        for s in &self.server[first..] {
            if s.begin >= end {
                break;
            }
            if s.end > end {
                end = s.end;
            }
        }
        end
    }

    fn scan(&self) -> Vec<Tag> {
        let t = self.t;
        let n = self.n;
        let mut tags = Vec::new();
        let mut pos = 0;
        while pos < n {
            let Some(i) = t[pos..].iter().position(|&c| c == u(b'<')).map(|k| pos + k) else {
                break;
            };
            if let Some(k) = self.server_index(i) {
                pos = self.extend_by_overlapping_servers(i, self.server[k].end);
                continue;
            }
            let Some(tag) = self.tag_at(i) else {
                pos = i + 1;
                continue;
            };
            if tag.kind == TagKind::Doctype {
                pos = i + 9;
                tags.push(tag);
            } else if tag.kind == TagKind::Normal && tag.name == "script" {
                // Raw content: jump to the next "</script" (ASCII case-insensitive). The search
                // starts right after "<script", so it can hit a "</script" inside the start tag's
                // own attributes; occurrences inside server comments are skipped.
                let mut k = self.script_end.find(tag.begin + 7);
                tags.push(tag);
                while let Some(found) = k {
                    let i = self.server_comments.partition_point(|&(b, _)| b < found);
                    match i.checked_sub(1).map(|i| self.server_comments[i]) {
                        Some((_, end)) if found < end => k = self.script_end.find(end),
                        _ => break,
                    }
                }
                let Some(k) = k else { break };
                match self.end_tag_at(k) {
                    Some(end) => {
                        pos = end.end;
                        tags.push(end);
                    }
                    None => pos = k + 1,
                }
            } else {
                pos = self.extend_by_overlapping_servers(tag.begin, tag.end);
                tags.push(tag);
            }
        }
        tags
    }

    fn tag_at(&self, begin: usize) -> Option<Tag> {
        let t = self.t;
        let special = |kind, end, name: &str, content| {
            Some(Tag {
                kind,
                begin,
                end,
                name: name.to_owned(),
                content,
                attributes: None,
                empty_syntax: false,
            })
        };
        // Whether `keyword` (lowercase) follows, case-insensitively and not followed by a name
        // character.
        let keyword = |keyword: &[u8]| {
            let after = begin + keyword.len();
            starts_with_ci(t, begin, keyword) && (after >= self.n || !is_name_char(t[after]))
        };
        if starts_with(t, begin, b"<!--") {
            let close = self.comment_end.find(begin + 4)?;
            return special(TagKind::Comment, close + 3, "!--", (begin + 4, close));
        }
        if starts_with_ci(t, begin, b"<![cdata[") {
            let close = self.cdata_end.find(begin + 9)?;
            return special(TagKind::CData, close + 3, "![cdata[", (begin + 9, close));
        }
        if keyword(b"<!doctype") {
            let close = self.declaration_end(begin + 9, true)?;
            return special(TagKind::Doctype, close + 1, "!doctype", (begin + 9, close));
        }
        for (kw, name) in [
            (&b"<!element"[..], "!element"),
            (b"<!attlist", "!attlist"),
            (b"<!entity", "!entity"),
            (b"<!notation", "!notation"),
        ] {
            if keyword(kw) {
                let content = begin + kw.len();
                let close = self.declaration_end(content, false)?;
                return special(
                    TagKind::MarkupDeclaration,
                    close + 1,
                    name,
                    (content, close),
                );
            }
        }
        if starts_with(t, begin, b"<?") {
            let name_end = self.name_end(begin + 2)?;
            let name = String::from_utf16_lossy(&t[begin + 2..name_end]);
            let close = self.pi_end.find(name_end)?;
            if name.eq_ignore_ascii_case("xml") {
                let (attributes, ok, _) = self.attributes(name_end, Some(close), false);
                return Some(Tag {
                    kind: TagKind::XmlDeclaration,
                    begin,
                    end: close + 2,
                    name: "?xml".to_owned(),
                    content: (name_end, close),
                    attributes: Some(if ok { attributes } else { Vec::new() }),
                    empty_syntax: false,
                });
            }
            return special(
                TagKind::ProcessingInstruction,
                close + 2,
                &format!("?{name}"),
                (name_end, close),
            );
        }
        if starts_with(t, begin, b"</") {
            return self.end_tag_at(begin);
        }
        self.start_tag_at(begin)
    }

    /// The `>` ending a declaration, skipping `"..."` strings and, in doctypes, `[...]` sections
    /// (not nested).
    ///
    /// The answer only depends on the position and whether a `[...]` section is open, so it is
    /// remembered for checkpoints among the states passed: many unterminated declarations then
    /// cost linear time overall.
    fn declaration_end(&self, start: usize, brackets: bool) -> Option<usize> {
        let t = self.t;
        let mut memo = self.declaration_ends.borrow_mut();
        let mut visited = Vec::new();
        let mut pos = start;
        let mut in_brackets = false;
        let mut steps: usize = 0;
        let mut after_quote = false;
        let result = loop {
            if pos >= self.n {
                break None;
            }
            let state = (pos, brackets, in_brackets);
            if let Some(&end) = memo.get(&state) {
                break end;
            }
            // Checkpoints: every 64 steps and after each string, which a later scan reaches
            // within a few steps if it passes this way.
            if steps.is_multiple_of(64) || after_quote {
                visited.push(state);
            }
            steps += 1;
            after_quote = false;
            let c = t[pos];
            if c == u(b'"') {
                match self.double_quotes.find(pos + 1) {
                    Some(close) => pos = close + 1,
                    None => break None,
                }
                after_quote = true;
                continue;
            }
            if brackets && c == u(b'[') {
                in_brackets = true;
            } else if brackets && c == u(b']') {
                in_brackets = false;
            } else if c == u(b'>') && !in_brackets {
                break Some(pos);
            }
            pos += 1;
        };
        memo.extend(visited.into_iter().map(|state| (state, result)));
        result
    }

    /// The end of a name starting at `pos`, if there is one.
    fn name_end(&self, pos: usize) -> Option<usize> {
        let t = self.t;
        (pos < self.n && is_name_start(t[pos])).then(|| {
            pos + 1
                + t[pos + 1..]
                    .iter()
                    .take_while(|&&c| is_name_char(c))
                    .count()
        })
    }

    fn end_tag_at(&self, begin: usize) -> Option<Tag> {
        let t = self.t;
        let name_end = self.name_end(begin + 2)?;
        // End tag names are lowercased in ASCII only.
        let name = String::from_utf16_lossy(&t[begin + 2..name_end]).to_ascii_lowercase();
        let close = name_end + t[name_end..].iter().take_while(|&&c| is_ws(c)).count();
        (close < self.n && t[close] == u(b'>')).then(|| Tag {
            kind: TagKind::End,
            begin,
            end: close + 1,
            name,
            content: (name_end, close),
            attributes: None,
            empty_syntax: false,
        })
    }

    fn start_tag_at(&self, begin: usize) -> Option<Tag> {
        let t = self.t;
        let name_end = self.name_end(begin + 1)?;
        let mut after = name_end;
        // Server tags directly after the name are allowed.
        while let Some(end) = self.skip_server(after) {
            after = end;
        }
        if after < self.n
            && !(is_ws(t[after]) || t[after] == u(b'>') || starts_with(t, after, b"/>"))
        {
            return None;
        }
        let name = String::from_utf16_lossy(&t[begin + 1..name_end]).to_lowercase();
        let slash_ends = is_one_of(END_FORBIDDEN, &name)
            || !(is_one_of(REQUIRED, &name) || is_one_of(OPTIONAL, &name));
        let (attributes, ok, end) = self.attributes(name_end, None, slash_ends);
        if !ok {
            return None;
        }
        let empty_syntax = end >= name_end + 2 && t[end - 2] == u(b'/');
        Some(Tag {
            kind: TagKind::Normal,
            begin,
            end,
            name,
            content: (name_end, end - 1),
            attributes: Some(attributes),
            empty_syntax,
        })
    }

    /// Parses attributes from `pos` up to the closing `>` (or, for XML declarations, up to
    /// `limit`). Returns the attributes, whether the tag is accepted, and the end of the tag
    /// (after the `>`). With `slash_ends`, a `/>` ends the tag even directly after an attribute
    /// name or unquoted value.
    fn attributes(
        &self,
        mut pos: usize,
        limit: Option<usize>,
        slash_ends: bool,
    ) -> (Vec<Attribute>, bool, usize) {
        let t = self.t;
        let n = limit.unwrap_or(self.n);
        let in_tag = limit.is_none();
        let mut attributes = Vec::new();
        let mut errors = 0;
        loop {
            while pos < n && is_ws(t[pos]) {
                pos += 1;
            }
            if pos >= n {
                return (attributes, !in_tag, pos);
            }
            if let Some(end) = self.skip_server(pos) {
                pos = end;
                continue;
            }
            if in_tag && t[pos] == u(b'>') {
                return (attributes, true, pos + 1);
            }
            if in_tag && starts_with(t, pos, b"/>") {
                return (attributes, true, pos + 2);
            }
            if t[pos] == u(b'<') {
                return (attributes, false, pos);
            }
            let name_begin = pos;
            let name_end = self.attribute_name_end(pos, n, in_tag, slash_ends);
            errors += t[name_begin..name_end]
                .iter()
                .enumerate()
                .filter(|&(idx, &ch)| {
                    !(if idx == 0 {
                        is_name_start(ch)
                    } else {
                        is_name_char(ch)
                    })
                })
                .count();
            // Look for '=' after whitespace; server tags after whitespace are skipped too.
            let mut look = name_end;
            let mut server_end = None;
            while look < n {
                if is_ws(t[look]) {
                    look += 1;
                    continue;
                }
                let skipped = if look > name_end {
                    self.skip_server(look)
                } else {
                    None
                };
                let Some(end) = skipped else { break };
                server_end.get_or_insert(end);
                look = end;
            }
            if look < n && t[look] == u(b'=') {
                look += 1;
                while look < n && is_ws(t[look]) {
                    look += 1;
                }
                match self.attribute_value(look, n, slash_ends) {
                    Ok((value_segment, end, quote)) => {
                        attributes.push(Attribute {
                            begin: name_begin,
                            end,
                            name: (name_begin, name_end),
                            value: Some(AttributeValue {
                                decoded: decode_attribute_value(
                                    &t[value_segment.0..value_segment.1],
                                ),
                                segment: value_segment,
                            }),
                            quote,
                        });
                        pos = end;
                    }
                    Err(end) => return (attributes, false, end),
                }
            } else {
                attributes.push(Attribute {
                    begin: name_begin,
                    end: name_end,
                    name: (name_begin, name_end),
                    value: None,
                    quote: Quote::None,
                });
                pos = name_end;
                // Quirk: after a valueless attribute, whitespace, server tag(s) and optional
                // whitespace, a '>' or "/>" ends the start tag at the '>' of the first server
                // tag's "%>".
                if in_tag
                    && let Some(server_end) = server_end
                    && look < n
                    && (t[look] == u(b'>') || starts_with(t, look, b"/>"))
                {
                    return (attributes, errors <= MAX_ERRORS, server_end);
                }
            }
            if errors > MAX_ERRORS {
                return (attributes, false, pos);
            }
        }
    }

    /// The end of an attribute name starting at `pos`: its first character always belongs to it
    /// (even '='); server tags are part of it.
    fn attribute_name_end(&self, pos: usize, n: usize, in_tag: bool, slash_ends: bool) -> usize {
        let t = self.t;
        let mut end = pos + 1;
        while end < n && !is_ws(t[end]) && t[end] != u(b'=') && !(in_tag && t[end] == u(b'>')) {
            if let Some(server_end) = self.skip_server(end) {
                end = server_end;
                continue;
            }
            if t[end] == u(b'<') || (slash_ends && starts_with(t, end, b"/>")) {
                break;
            }
            end += 1;
        }
        end
    }

    /// Parses an attribute value at `pos` (after the `=` and whitespace), returning the raw
    /// value's range, the end of the attribute and the quote, or (as an error) where parsing
    /// gave up, rejecting the tag.
    fn attribute_value(
        &self,
        pos: usize,
        n: usize,
        slash_ends: bool,
    ) -> Result<((usize, usize), usize, Quote), usize> {
        let t = self.t;
        if pos >= n {
            return Err(pos);
        }
        let quote = t[pos];
        if quote == u(b'"') || quote == u(b'\'') {
            // The next quote, skipping server tags (quotes inside them do not count).
            let quotes = if quote == u(b'"') {
                &self.double_quotes
            } else {
                &self.single_quotes
            };
            let mut end = pos + 1;
            loop {
                let next_quote = quotes.find(end).unwrap_or(usize::MAX);
                let next_server = self.server.partition_point(|s| s.begin < end);
                match self.server.get(next_server) {
                    Some(server) if server.begin < next_quote.min(n) => end = server.end,
                    _ if next_quote < n => {
                        end = next_quote;
                        break;
                    }
                    _ => return Err(n),
                }
            }
            let quote = if quote == u(b'"') {
                Quote::Double
            } else {
                Quote::Single
            };
            Ok(((pos + 1, end), end + 1, quote))
        } else {
            let mut end = pos;
            while end < n && !is_ws(t[end]) && t[end] != u(b'>') {
                if slash_ends && starts_with(t, end, b"/>") {
                    break;
                }
                if let Some(server_end) = self.skip_server(end) {
                    end = server_end;
                    continue;
                }
                if t[end] == u(b'<') {
                    return Err(end);
                }
                end += 1;
            }
            let end = end.min(self.n);
            Ok(((pos, end), end, Quote::None))
        }
    }
}

/// Positions of the start and end tags with one name, for matching an element's end.
#[derive(Default)]
struct NameTags {
    /// Indices into `seq` of the start and end tags with this name, in document order.
    items: Vec<usize>,
    /// For each position `p` in `items`, the first position `>= p` holding an end tag.
    next_end: Vec<Option<usize>>,
    /// For each position `p` in `items`, the first later position whose nesting depth (before
    /// it) is lower than at `p`.
    next_lower: Vec<Option<usize>>,
}

/// Parses `text` into elements and their hierarchy.
pub fn parse(text: &[u16]) -> Document {
    let scanner = Scanner::new(text);
    let mut tags = scanner.scan();
    let n = text.len();
    let extents = element_extents(&tags, n);

    // Elements: every tag but end tags, plus the server tags, in document order.
    let mut elements = Vec::new();
    for (tag, extent) in tags.iter_mut().zip(extents) {
        if tag.kind != TagKind::End {
            let (end, end_tag) = extent.unwrap_or((tag.end, None));
            elements.push(element(tag, end, end_tag));
        }
    }
    for mut tag in scanner.server {
        let end = tag.end;
        elements.push(element(&mut tag, end, None));
    }
    elements.sort_by_key(|e| e.begin);

    let roots = hierarchy(&mut elements, n);
    Document { elements, roots }
}

/// The end and end tag of the element of each normal start tag in `tags` (`None` for other
/// tags).
fn element_extents(tags: &[Tag], n: usize) -> Vec<Option<Extent>> {
    // Start and end tags in document order (scanning never moves backwards past a tag).
    let seq: Vec<usize> = (0..tags.len())
        .filter(|&k| matches!(tags[k].kind, TagKind::Normal | TagKind::End))
        .collect();
    let seq_begin: Vec<usize> = seq.iter().map(|&k| tags[k].begin).collect();
    let by_name = name_tags(tags, &seq);

    // Computed from the last start tag to the first: an element's extent only depends on
    // elements starting later.
    let mut extent: Vec<Extent> = vec![(0, None); seq.len()];
    for s in (0..seq.len()).rev() {
        let st = &tags[seq[s]];
        if st.kind != TagKind::Normal {
            continue;
        }
        // Tags found inside this start tag never terminate it.
        let k0 = seq_begin.partition_point(|&b| b < st.end).max(s + 1);
        let single = (st.end, None);
        let name = st.name.as_str();
        extent[s] = if is_one_of(END_FORBIDDEN, name) {
            single
        } else if is_one_of(OPTIONAL, name) {
            optional_end(tags, &seq, &seq_begin, &extent, k0, name).unwrap_or((n, None))
        } else if !is_one_of(REQUIRED, name) && st.empty_syntax {
            single
        } else {
            by_name[name]
                .matching_end(name, tags, &seq, k0)
                .unwrap_or(single)
        };
    }
    let mut result = vec![None; tags.len()];
    for (s, &k) in seq.iter().enumerate() {
        if tags[k].kind == TagKind::Normal {
            result[k] = Some(extent[s]);
        }
    }
    result
}

/// An element's end and its explicit end tag.
type Extent = (usize, Option<(usize, usize)>);

/// The end of an element with an optional end tag whose content starts at `seq[k0]`: an explicit
/// end tag, or the begin of a terminating tag. Start tags of non-terminating elements are skipped
/// with their whole element.
fn optional_end(
    tags: &[Tag],
    seq: &[usize],
    seq_begin: &[usize],
    extent: &[Extent],
    k0: usize,
    name: &str,
) -> Option<Extent> {
    let mut k = k0;
    while k < seq.len() {
        let tg = &tags[seq[k]];
        if tg.kind == TagKind::Normal {
            if non_terminating(name).contains(&tg.name.as_str()) {
                let sub_end = extent[k].0;
                k += 1 + seq_begin[k + 1..].partition_point(|&b| b < sub_end);
                continue;
            }
            if term_start(name).contains(&tg.name.as_str()) {
                return Some((tg.begin, None));
            }
            if tg.name == name {
                // The rest of the search is that of this later element (`body`, `head`).
                return Some(extent[k]);
            }
        } else {
            if tg.name == name {
                return Some((tg.end, Some((tg.begin, tg.end))));
            }
            if term_end(name).contains(&tg.name.as_str()) {
                return Some((tg.begin, None));
            }
        }
        k += 1;
    }
    None
}

fn name_tags<'t>(tags: &'t [Tag], seq: &[usize]) -> HashMap<&'t str, NameTags> {
    let mut by_name: HashMap<&str, NameTags> = HashMap::new();
    for (s, &k) in seq.iter().enumerate() {
        by_name.entry(&tags[k].name).or_default().items.push(s);
    }
    for (name, nt) in &mut by_name {
        let html = is_one_of(REQUIRED, name) || is_one_of(OPTIONAL, name);
        let mut next = None;
        nt.next_end = vec![None; nt.items.len()];
        for p in (0..nt.items.len()).rev() {
            if tags[seq[nt.items[p]]].kind == TagKind::End {
                next = Some(p);
            }
            nt.next_end[p] = next;
        }
        // The nesting depth before each position (and after the last).
        let mut depths = vec![0i64];
        for &s in &nt.items {
            let tag = &tags[seq[s]];
            let step = if tag.kind == TagKind::End {
                -1
            } else {
                i64::from(html || !tag.empty_syntax)
            };
            depths.push(depths[depths.len() - 1] + step);
        }
        // "Next smaller element", with a stack of positions of increasing depth.
        nt.next_lower = vec![None; nt.items.len()];
        let mut stack: Vec<usize> = Vec::new();
        for p in (0..depths.len()).rev() {
            while stack.last().is_some_and(|&q| depths[q] >= depths[p]) {
                stack.pop();
            }
            if p < nt.items.len() {
                nt.next_lower[p] = stack.last().copied();
            }
            stack.push(p);
        }
    }
    by_name
}

impl NameTags {
    /// The explicit or implied end of an element with this name whose content starts at `seq[k0]`
    /// (`None`: a single tag).
    fn matching_end(&self, name: &str, tags: &[Tag], seq: &[usize], k0: usize) -> Option<Extent> {
        // First position in `items` at or after k0.
        let p0 = self.items.partition_point(|&x| x < k0);
        let tag = |p: usize| &tags[seq[self.items[p]]];
        let end_tag = |p: usize| (tag(p).end, Some((tag(p).begin, tag(p).end)));
        if is_one_of(NESTING_FORBIDDEN, name) {
            // The first later end tag, unless another start tag comes first: then the element
            // ends there.
            let e = self.next_end.get(p0).copied().flatten()?;
            return Some(if e > p0 {
                (tag(p0).begin, None)
            } else {
                end_tag(e)
            });
        }
        // Nesting-aware match: the first later end tag that brings the depth below the depth
        // before this element (depths change by at most one per tag).
        let p = (*self.next_lower.get(p0)?)?;
        Some(end_tag(p - 1))
    }
}

fn element(tag: &mut Tag, end: usize, end_tag: Option<(usize, usize)>) -> Element {
    Element {
        kind: tag.kind,
        begin: tag.begin,
        end,
        start_tag_end: tag.end,
        end_tag,
        name: std::mem::take(&mut tag.name),
        tag_content: tag.content,
        attributes: tag.attributes.take(),
        children: Vec::new(),
    }
}

/// Assigns children depth-first; every element gets at most one parent. The children of the
/// range `[b, e)` are found by walking the elements beginning in it in document order with a
/// cursor (initially `b`): an element beginning before the cursor or already assigned is
/// skipped, a server tag moves the cursor to its end, any other element becomes a child (and a
/// normal element's own children are computed right away from the end of its start tag to its
/// end), and the cursor moves to the child's end. Elements never reached from the document are
/// not in the tree; they still get children of their own.
fn hierarchy(elements: &mut [Element], n: usize) -> Vec<usize> {
    struct Frame {
        owner: Option<usize>,
        end: usize,
        cursor: usize,
        k: usize,
        children: Vec<usize>,
    }
    let begins: Vec<usize> = elements.iter().map(|e| e.begin).collect();
    let mut assigned = vec![false; elements.len()];
    let mut filled = vec![false; elements.len()];
    let frame = |owner, b: usize, end| Frame {
        owner,
        end,
        cursor: b,
        k: begins.partition_point(|&x| x < b),
        children: Vec::new(),
    };
    let mut roots = Vec::new();
    let mut stack: Vec<Frame> = vec![frame(None, 0, n)];
    let mut next_unfilled = 0;
    loop {
        let Some(top) = stack.last_mut() else {
            // Elements outside the tree still have children of their own.
            while next_unfilled < elements.len()
                && (filled[next_unfilled] || elements[next_unfilled].kind != TagKind::Normal)
            {
                next_unfilled += 1;
            }
            if next_unfilled == elements.len() {
                break;
            }
            let e = &elements[next_unfilled];
            filled[next_unfilled] = true;
            stack.push(frame(Some(next_unfilled), e.start_tag_end, e.end));
            continue;
        };
        if top.k < elements.len() && begins[top.k] < top.end {
            let c = top.k;
            top.k += 1;
            if begins[c] < top.cursor {
                let cursor = top.cursor;
                top.k = top.k.max(begins.partition_point(|&x| x < cursor));
                continue;
            }
            if assigned[c] {
                continue;
            }
            let child = &elements[c];
            if child.kind.is_server() {
                top.cursor = child.end;
                continue;
            }
            top.children.push(c);
            assigned[c] = true;
            top.cursor = child.end;
            if child.kind == TagKind::Normal && !filled[c] {
                filled[c] = true;
                let (b, e) = (child.start_tag_end, child.end);
                stack.push(frame(Some(c), b, e));
            }
            continue;
        }
        let Some(done) = stack.pop() else { break };
        match done.owner {
            Some(owner) => elements[owner].children = done.children,
            None => roots = done.children,
        }
    }
    roots
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;

    use super::{Document, END_FORBIDDEN, NESTING_FORBIDDEN, OPTIONAL, REQUIRED, parse};

    fn parse_str(html: &str) -> (Vec<u16>, Document) {
        let text: Vec<u16> = html.encode_utf16().collect();
        let doc = parse(&text);
        (text, doc)
    }

    /// The element tree as `name[begin,end)` lines, indented by depth.
    fn tree(html: &str) -> String {
        let (_, doc) = parse_str(html);
        let mut out = String::new();
        let mut stack: Vec<_> = doc.roots.iter().rev().map(|&r| (r, 0)).collect();
        while let Some((i, depth)) = stack.pop() {
            let e = &doc.elements[i];
            let _ = writeln!(
                out,
                "{}{}[{},{})",
                "  ".repeat(depth),
                e.name,
                e.begin,
                e.end
            );
            stack.extend(e.children.iter().rev().map(|&c| (c, depth + 1)));
        }
        out
    }

    // Expected trees from the black-box characterisation of the Java extractor's parser.

    #[test]
    fn element_classes_are_sorted() {
        for names in [END_FORBIDDEN, OPTIONAL, REQUIRED, NESTING_FORBIDDEN] {
            assert!(names.is_sorted());
        }
    }

    #[test]
    fn implied_end_tags() {
        assert_eq!(
            tree("<p>one<p>two<div>three</div><p>four</p>"),
            "p[0,6)\np[6,12)\ndiv[12,28)\np[28,39)\n"
        );
        assert_eq!(
            tree("<ul><li>a<ul><li>b</ul><li>c</ul>"),
            "ul[0,33)\n  li[4,23)\n    ul[9,23)\n      li[13,18)\n  li[23,28)\n"
        );
        assert_eq!(
            tree("<table><tr><td>1<td>2<tr><td>3</table>"),
            "table[0,38)\n  tr[7,21)\n    td[11,16)\n    td[16,21)\n  tr[21,30)\n    td[25,30)\n"
        );
    }

    #[test]
    fn misnesting() {
        // Children may extend beyond their parent.
        assert_eq!(
            tree("<b><i>x</b><u>y</u></i>"),
            "b[0,11)\n  i[3,23)\n    u[11,19)\n"
        );
        assert_eq!(tree("<div><div>x</div>"), "div[0,5)\ndiv[5,17)\n");
    }

    #[test]
    fn script_raw_text() {
        // A malformed `</script x>` does not end the script; later tags become its children.
        assert_eq!(
            tree("<script>a</script x>b<p>c</p></script>"),
            "script[0,38)\n  p[21,29)\n"
        );
    }

    #[test]
    fn special_tags() {
        // Server tags are elements but not in the tree; a server tag after a valueless attribute
        // ends the start tag.
        let (_, doc) = parse_str("<% a <% b %> c %><t a <%s%> >x");
        assert_eq!(doc.elements.len(), 4);
        assert_eq!(tree("<% a <% b %> c %><t a <%s%> >x"), "t[17,27)\n");
        // Tags inside a doctype's internal subset are found but not in the tree.
        let html = "<!DOCTYPE x [ <script>f()</script> ]><img a=1/><div a=1/><foo/>";
        let (text, doc) = parse_str(html);
        assert_eq!(doc.elements.len(), 5);
        assert_eq!(
            tree(html),
            "!doctype[0,37)\nimg[37,47)\ndiv[47,57)\nfoo[57,63)\n"
        );
        // `/>` ends void and non-HTML elements, but belongs to the value for other elements.
        let value = |i: usize| {
            let a = &doc.elements[i].attributes.as_ref().unwrap()[0];
            String::from_utf16_lossy(&a.value.as_ref().unwrap().decoded)
        };
        assert_eq!(doc.elements[2].name, "img");
        assert_eq!((value(2), value(3)), ("1".to_owned(), "1/".to_owned()));
        assert_eq!(text.len(), 63);
    }
}
