//! Loads a parse result from its JSON dump (`../DUMP_SCHEMA.md`): the inverse of [`crate::dump`].
//!
//! Test support: it lets tests of the extractor stages run on ASTs that the Java extractor built,
//! as dumped by the JDUMP oracle (see [`from_jdump_line`]). Not used by the extractor itself.
//!
//! The loaded result dumps back to the same document byte for byte. Nodes rendered once with an `$id`
//! and referenced with `$ref` become one [`NodeId`]; every node gets its own [`crate::LocId`] (the
//! schema does not express shared locations). Strings that equal the source text at the location of
//! their node become [`Text::in_source`] slices, other strings are stored in the arena. Loading is
//! iterative, so deeply nested documents do not overflow the stack.

use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use crate::dump::{Fields, Value};
use crate::literal::{LiteralKind, LiteralValue};
use crate::location::{Position, SourceLocation};
use crate::nodes::{AClass, AFunction, NodeKind};
use crate::parse::{ParseError, ParseResult};
use crate::token::{Comment, CommentKind, Token, TokenKind};
use crate::{Ast, JavaString, JsStr, NodeId, Text};

/// An error in a dump: malformed JSON, or JSON that does not follow the schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadError(String);

impl LoadError {
    pub(crate) fn new(msg: impl Into<String>) -> Self {
        LoadError(msg.into())
    }

    fn context(self, what: impl fmt::Display) -> Self {
        LoadError(format!("{what}: {}", self.0))
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for LoadError {}

/// Loads a parse result from a dump document.
pub fn load(json: &str) -> Result<ParseResult, LoadError> {
    let (doc, root) = parse_json(json)?;
    load_document(&doc, root)
}

/// One line of JDUMP output (`harness/jdump/README.md`).
#[derive(Debug)]
pub struct JdumpLine {
    pub file: String,
    pub outcome: JdumpOutcome,
}

#[derive(Debug)]
pub enum JdumpOutcome {
    Parsed {
        /// `"jcorn"` or `"typescript"`.
        parser: String,
        /// The source type passed to the parser, e.g. `"MODULE"`.
        source_type: String,
        /// 2 if a shebang line was removed before parsing (positions are then relative to line 2).
        start_line: i32,
        result: Box<ParseResult>,
    },
    /// The file was not parsed, for example because it looks minified.
    Skipped(String),
    /// Parsing failed with this Java stack trace.
    Exception(String),
}

/// Loads one line of JDUMP output.
pub fn from_jdump_line(line: &str) -> Result<JdumpLine, LoadError> {
    let (doc, root) = parse_json(line)?;
    let cx = Reader { doc: &doc };
    let string = |key: &str| -> Result<String, LoadError> {
        let v = cx.get(root, key)?.ok_or_else(|| missing(key))?;
        cx.string(v).map_err(|e| e.context(key))
    };
    let file = string("file")?;
    let outcome = if cx.get(root, "dump")?.is_some() {
        let start_line = cx
            .get(root, "startLine")?
            .ok_or_else(|| missing("startLine"))?;
        JdumpOutcome::Parsed {
            parser: string("parser")?,
            source_type: string("sourceType")?,
            start_line: cx.int(start_line)?,
            result: Box::new(
                load_document(&doc, cx.get(root, "dump")?.ok_or_else(|| missing("dump"))?)
                    .map_err(|e| e.context(&file))?,
            ),
        }
    } else if cx.get(root, "skipped")?.is_some() {
        JdumpOutcome::Skipped(string("skipped")?)
    } else {
        JdumpOutcome::Exception(string("exception")?)
    };
    Ok(JdumpLine { file, outcome })
}

/// The dump document of a JDUMP line, as written by JDUMP: the text after the first `,"dump":`
/// without the line's final `}`.
pub fn jdump_document(line: &str) -> Option<&str> {
    let start = line.find(",\"dump\":")? + ",\"dump\":".len();
    line.strip_suffix('}')?.get(start..)
}

fn missing(key: &str) -> LoadError {
    LoadError(format!("missing key {key:?}"))
}

// ---------------------------------------------------------------------------------------------------
// JSON

/// A value of a parsed JSON document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JsonId(u32);

enum Json {
    Null,
    Bool(bool),
    Int(i64),
    /// UTF-16 code units in [`Doc::units`], so that lone surrogates survive.
    Str(Range<u32>),
    Arr(Vec<JsonId>),
    Obj(Vec<(Box<str>, JsonId)>),
}

struct Doc {
    values: Vec<Json>,
    units: Vec<u16>,
}

impl Doc {
    fn push(&mut self, v: Json) -> JsonId {
        self.values.push(v);
        JsonId(self.values.len() as u32 - 1)
    }
}

/// Parses a JSON document with integral numbers, iteratively.
fn parse_json(text: &str) -> Result<(Doc, JsonId), LoadError> {
    enum Frame {
        Arr(Vec<JsonId>),
        Obj(Vec<(Box<str>, JsonId)>, Box<str>),
    }
    let mut p = JsonParser {
        text,
        pos: 0,
        doc: Doc {
            values: Vec::new(),
            units: Vec::new(),
        },
    };
    let mut stack = Vec::new();
    loop {
        p.ws();
        let mut value = match p.peek() {
            Some(b'{') => {
                p.pos += 1;
                p.ws();
                if p.eat(b'}') {
                    p.doc.push(Json::Obj(Vec::new()))
                } else {
                    let key = p.key()?;
                    stack.push(Frame::Obj(Vec::new(), key));
                    continue;
                }
            }
            Some(b'[') => {
                p.pos += 1;
                p.ws();
                if p.eat(b']') {
                    p.doc.push(Json::Arr(Vec::new()))
                } else {
                    stack.push(Frame::Arr(Vec::new()));
                    continue;
                }
            }
            _ => p.scalar()?,
        };
        // Add the value to its container, closing every container that ends after it.
        loop {
            p.ws();
            match stack.last_mut() {
                None => {
                    if p.pos != text.len() {
                        return Err(p.error("trailing characters"));
                    }
                    return Ok((p.doc, value));
                }
                Some(Frame::Arr(items)) => {
                    items.push(value);
                    if p.eat(b',') {
                        break;
                    }
                    p.expect(b']')?;
                }
                Some(Frame::Obj(entries, key)) => {
                    entries.push((std::mem::take(key), value));
                    if p.eat(b',') {
                        *key = p.key()?;
                        break;
                    }
                    p.expect(b'}')?;
                }
            }
            value = match stack.pop() {
                Some(Frame::Arr(items)) => p.doc.push(Json::Arr(items)),
                Some(Frame::Obj(entries, _)) => p.doc.push(Json::Obj(entries)),
                None => unreachable!("the stack was not empty"),
            };
        }
    }
}

struct JsonParser<'a> {
    text: &'a str,
    pos: usize,
    doc: Doc,
}

impl JsonParser<'_> {
    fn error(&self, msg: &str) -> LoadError {
        LoadError(format!("invalid JSON at byte {}: {msg}", self.pos))
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.pos).copied()
    }

    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn eat(&mut self, b: u8) -> bool {
        let found = self.peek() == Some(b);
        if found {
            self.pos += 1;
        }
        found
    }

    fn expect(&mut self, b: u8) -> Result<(), LoadError> {
        if self.eat(b) {
            Ok(())
        } else {
            Err(self.error(&format!("expected '{}'", char::from(b))))
        }
    }

    /// An object key and its colon.
    fn key(&mut self) -> Result<Box<str>, LoadError> {
        self.ws();
        let units = self.string()?;
        let key = String::from_utf16(&units).map_err(|_| self.error("invalid key"))?;
        self.ws();
        self.expect(b':')?;
        Ok(key.into())
    }

    fn scalar(&mut self) -> Result<JsonId, LoadError> {
        let rest = &self.text[self.pos..];
        for (word, value) in [
            ("null", Json::Null),
            ("true", Json::Bool(true)),
            ("false", Json::Bool(false)),
        ] {
            if rest.starts_with(word) {
                self.pos += word.len();
                return Ok(self.doc.push(value));
            }
        }
        match self.peek() {
            Some(b'"') => {
                let units = self.string()?;
                let start = self.doc.units.len() as u32;
                self.doc.units.extend(units);
                let end = self.doc.units.len() as u32;
                Ok(self.doc.push(Json::Str(start..end)))
            }
            Some(b'-' | b'0'..=b'9') => {
                let len = rest
                    .bytes()
                    .enumerate()
                    .take_while(|&(i, b)| b.is_ascii_digit() || (i == 0 && b == b'-'))
                    .count();
                let n = rest[..len]
                    .parse()
                    .map_err(|_| self.error("invalid integer"))?;
                self.pos += len;
                if matches!(self.peek(), Some(b'.' | b'e' | b'E')) {
                    return Err(self.error("non-integral number"));
                }
                Ok(self.doc.push(Json::Int(n)))
            }
            _ => Err(self.error("expected a value")),
        }
    }

    /// A string literal, as UTF-16 code units.
    fn string(&mut self) -> Result<Vec<u16>, LoadError> {
        self.expect(b'"')?;
        let mut units = Vec::new();
        loop {
            let rest = &self.text[self.pos..];
            let run = rest
                .find(['"', '\\'])
                .ok_or_else(|| self.error("unterminated string"))?;
            units.extend(rest[..run].encode_utf16());
            self.pos += run + 1;
            if rest.as_bytes()[run] == b'"' {
                return Ok(units);
            }
            let unit = match self.peek() {
                Some(b'"') => u16::from(b'"'),
                Some(b'\\') => u16::from(b'\\'),
                Some(b'/') => u16::from(b'/'),
                Some(b'b') => 0x08,
                Some(b'f') => 0x0c,
                Some(b'n') => u16::from(b'\n'),
                Some(b'r') => u16::from(b'\r'),
                Some(b't') => u16::from(b'\t'),
                Some(b'u') => {
                    let hex = self
                        .text
                        .get(self.pos + 1..self.pos + 5)
                        .filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))
                        .ok_or_else(|| self.error("invalid \\u escape"))?;
                    self.pos += 4;
                    u16::from_str_radix(hex, 16).map_err(|_| self.error("invalid \\u escape"))?
                }
                _ => return Err(self.error("invalid escape")),
            };
            self.pos += 1;
            units.push(unit);
        }
    }
}

/// Typed access to a parsed JSON document.
struct Reader<'d> {
    doc: &'d Doc,
}

impl<'d> Reader<'d> {
    fn value(&self, v: JsonId) -> &'d Json {
        &self.doc.values[v.0 as usize]
    }

    fn obj(&self, v: JsonId) -> Result<&'d [(Box<str>, JsonId)], LoadError> {
        match self.value(v) {
            Json::Obj(entries) => Ok(entries),
            _ => Err(LoadError("expected an object".into())),
        }
    }

    fn arr(&self, v: JsonId) -> Result<&'d [JsonId], LoadError> {
        match self.value(v) {
            Json::Arr(items) => Ok(items),
            _ => Err(LoadError("expected an array".into())),
        }
    }

    fn get(&self, obj: JsonId, key: &str) -> Result<Option<JsonId>, LoadError> {
        Ok(self
            .obj(obj)?
            .iter()
            .find(|(k, _)| &**k == key)
            .map(|(_, v)| *v))
    }

    /// The UTF-16 code units of a string, or `None` for `null`.
    fn opt_units(&self, v: JsonId) -> Result<Option<&'d [u16]>, LoadError> {
        match self.value(v) {
            Json::Null => Ok(None),
            Json::Str(r) => Ok(Some(&self.doc.units[r.start as usize..r.end as usize])),
            _ => Err(LoadError("expected a string".into())),
        }
    }

    fn units(&self, v: JsonId) -> Result<&'d [u16], LoadError> {
        self.opt_units(v)?
            .ok_or_else(|| LoadError("expected a string, found null".into()))
    }

    fn string(&self, v: JsonId) -> Result<String, LoadError> {
        String::from_utf16(self.units(v)?)
            .map_err(|_| LoadError("unpaired surrogate in a string".into()))
    }

    fn int(&self, v: JsonId) -> Result<i32, LoadError> {
        match self.value(v) {
            Json::Int(i) => i32::try_from(*i).map_err(|_| LoadError(format!("int overflow: {i}"))),
            _ => Err(LoadError("expected an integer".into())),
        }
    }

    /// The `$ref` of a reference object.
    fn reference(&self, v: JsonId) -> Result<Option<i32>, LoadError> {
        match self.obj(v)? {
            [(k, n)] if &**k == "$ref" => Ok(Some(self.int(*n)?)),
            _ => Ok(None),
        }
    }

    /// Requires the object to have exactly the given keys.
    fn keys(&self, v: JsonId, keys: &[&str]) -> Result<(), LoadError> {
        let entries = self.obj(v)?;
        if entries.len() == keys.len() && entries.iter().zip(keys).all(|((k, _), w)| &**k == *w) {
            Ok(())
        } else {
            let found: Vec<_> = entries.iter().map(|(k, _)| &**k).collect();
            Err(LoadError(format!(
                "expected keys {keys:?}, found {found:?}"
            )))
        }
    }
}

// ---------------------------------------------------------------------------------------------------
// Parse results

/// A value that can be loaded from its rendering in a dump.
pub(crate) trait FromJson: Sized {
    fn from_json(cx: &mut Loader<'_>, v: JsonId) -> Result<Self, LoadError>;
}

/// Node data or a non-node object (`AFunction`, `AClass`) loaded from the fields of a dumped object;
/// implemented by `node_struct!`.
pub(crate) trait FromFields: Sized {
    fn from_fields(cx: &mut Loader<'_>, obj: JsonId) -> Result<Self, LoadError>;
}

impl<T: FromFields> FromFields for Box<T> {
    fn from_fields(cx: &mut Loader<'_>, obj: JsonId) -> Result<Self, LoadError> {
        T::from_fields(cx, obj).map(Box::new)
    }
}

/// Builds the arena of one dump document.
pub(crate) struct Loader<'d> {
    r: Reader<'d>,
    ast: Ast,
    /// The byte offset of each UTF-16 offset of the source; `u32::MAX` inside a surrogate pair.
    byte_offsets: Vec<u32>,
    /// The node loaded from each JSON object.
    nodes: Vec<Option<NodeId>>,
    /// The node of each `$id`, and whether a `$ref` refers to it.
    ids: Vec<(Option<NodeId>, bool)>,
    /// The source range of the location loaded last: strings equal to its text become slices of it.
    hint: Option<Range<usize>>,
}

const TOKEN_KINDS: [TokenKind; 10] = [
    TokenKind::Eof,
    TokenKind::Null,
    TokenKind::True,
    TokenKind::False,
    TokenKind::Num,
    TokenKind::String,
    TokenKind::Regexp,
    TokenKind::Name,
    TokenKind::Keyword,
    TokenKind::Punctuator,
];

const COMMENT_KINDS: [CommentKind; 4] = [
    CommentKind::Line,
    CommentKind::Block,
    CommentKind::HtmlStart,
    CommentKind::HtmlEnd,
];

const LITERAL_KINDS: [LiteralKind; 8] = [
    LiteralKind::Num,
    LiteralKind::Bigint,
    LiteralKind::Regexp,
    LiteralKind::String,
    LiteralKind::Null,
    LiteralKind::True,
    LiteralKind::False,
    LiteralKind::JsxText,
];

fn load_document(doc: &Doc, root: JsonId) -> Result<ParseResult, LoadError> {
    let r = Reader { doc };
    r.keys(root, &["source", "ast", "tokens", "comments", "errors"])?;
    let fields: Vec<JsonId> = r.obj(root)?.iter().map(|(_, v)| *v).collect();
    let source: Arc<str> = r.string(fields[0]).map_err(|e| e.context("source"))?.into();
    let mut byte_offsets = Vec::with_capacity(source.len() + 1);
    for (i, c) in source.char_indices() {
        byte_offsets.push(i as u32);
        if c.len_utf16() == 2 {
            byte_offsets.push(u32::MAX);
        }
    }
    byte_offsets.push(source.len() as u32);
    let mut cx = Loader {
        r,
        ast: Ast::new(source),
        byte_offsets,
        nodes: vec![None; doc.values.len()],
        ids: Vec::new(),
        hint: None,
    };
    let root = cx.tree(fields[1]).map_err(|e| e.context("ast"))?;
    let tokens = cx.list(fields[2], Loader::token, "tokens")?;
    let comments = cx.list(fields[3], Loader::comment, "comments")?;
    let errors = cx.list(fields[4], Loader::error_entry, "errors")?;
    Ok(ParseResult {
        ast: cx.ast,
        root,
        tokens,
        comments,
        errors,
    })
}

impl Loader<'_> {
    /// Loads the field `name` of `obj`.
    pub(crate) fn field<T: FromJson>(&mut self, obj: JsonId, name: &str) -> Result<T, LoadError> {
        let v = self.r.get(obj, name)?.ok_or_else(|| missing(name))?;
        T::from_json(self, v).map_err(|e| e.context(name))
    }

    /// A Java enum constant name or token type label.
    pub(crate) fn label(&self, v: JsonId) -> Result<String, LoadError> {
        self.r.string(v)
    }

    fn list<T>(
        &mut self,
        v: JsonId,
        load: fn(&mut Self, JsonId) -> Result<T, LoadError>,
        what: &str,
    ) -> Result<Vec<T>, LoadError> {
        let items = self.r.arr(v).map_err(|e| e.context(what))?;
        items
            .iter()
            .enumerate()
            .map(|(i, item)| load(self, *item).map_err(|e| e.context(format_args!("{what}[{i}]"))))
            .collect()
    }

    /// Loads the node tree rooted at `v`, children before parents.
    fn tree(&mut self, v: JsonId) -> Result<Option<NodeId>, LoadError> {
        if matches!(self.r.value(v), Json::Null) {
            return Ok(None);
        }
        let mut stack = vec![(v, false)];
        let mut children = Vec::new();
        while let Some((v, expanded)) = stack.pop() {
            if expanded {
                self.node(v)?;
            } else if let Some(n) = self.r.reference(v)? {
                // Visited in document order, so this rejects `$ref`s before their `$id`.
                let target = usize::try_from(n).ok().and_then(|n| self.ids.get_mut(n));
                target
                    .ok_or_else(|| LoadError::new(format!("$ref {n} before its $id")))?
                    .1 = true;
            } else {
                if let Some(n) = self.r.get(v, "$id")? {
                    if usize::try_from(self.r.int(n)?) != Ok(self.ids.len()) {
                        return Err(LoadError::new("$ids not numbered in document order"));
                    }
                    self.ids.push((None, false));
                }
                stack.push((v, true));
                self.child_nodes(v, &mut children)?;
                stack.extend(children.drain(..).rev().map(|c| (c, false)));
            }
        }
        if self.ids.iter().any(|(_, referenced)| !referenced) {
            return Err(LoadError::new("$id without $ref"));
        }
        Option::<NodeId>::from_json(self, v)
    }

    /// The node objects and `$ref`s that are field values of the node object `v`, directly, in lists
    /// or in `AFunction`/`AClass` objects, in document order.
    fn child_nodes(&self, v: JsonId, out: &mut Vec<JsonId>) -> Result<(), LoadError> {
        let mut stack: Vec<JsonId> = self.r.obj(v)?.iter().rev().map(|(_, v)| *v).collect();
        while let Some(v) = stack.pop() {
            match self.r.value(v) {
                Json::Arr(items) => stack.extend(items.iter().rev()),
                Json::Obj(entries) => match entries.first() {
                    Some((k, class)) if &**k == "$class" => {
                        let class = self.r.units(*class)?;
                        if class == utf16("AFunction") || class == utf16("AClass") {
                            stack.extend(entries.iter().rev().map(|(_, v)| *v));
                        } else {
                            out.push(v);
                        }
                    }
                    Some((k, _)) if &**k == "$ref" => out.push(v),
                    // `loc`, tagged values
                    _ => {}
                },
                _ => {}
            }
        }
        Ok(())
    }

    /// Loads the node object `v`, whose child nodes have been loaded.
    fn node(&mut self, v: JsonId) -> Result<(), LoadError> {
        let entries = self.r.obj(v)?;
        let key = |i: usize| entries.get(i).map(|(k, _)| &**k);
        let has_id = key(2) == Some("$id");
        let meta = if has_id { 4 } else { 3 };
        if key(0) != Some("$class") || key(1) != Some("$type") || key(meta - 1) != Some("loc") {
            return Err(LoadError::new("expected a node object"));
        }
        let class = self.label(entries[0].1)?;
        let result = (|| {
            let loc = self
                .loc(entries[meta - 1].1)
                .map_err(|e| e.context("loc"))?;
            let kind = NodeKind::load(&class, self, v)?
                .ok_or_else(|| LoadError::new("unknown node class"))?;
            check_field_names(&entries[meta..], kind.fields())?;
            let ty = self.label(entries[1].1)?;
            if ty != kind.node_type().java_type() {
                return Err(LoadError::new(format!("unexpected $type {ty:?}")));
            }
            Ok(self.ast.alloc_at(loc, kind))
        })();
        let id = result.map_err(|e| e.context(&class))?;
        self.nodes[v.0 as usize] = Some(id);
        if has_id {
            // Numbered by `tree`.
            let n = usize::try_from(self.r.int(entries[2].1)?).unwrap_or(usize::MAX);
            if let Some(slot) = self.ids.get_mut(n) {
                slot.0 = Some(id);
            }
        }
        Ok(())
    }

    fn position(&self, v: JsonId) -> Result<Position, LoadError> {
        match self.r.arr(v)? {
            [line, column, offset] => Ok(Position::new(
                self.r.int(*line)?,
                self.r.int(*column)?,
                self.r.int(*offset)?,
            )),
            _ => Err(LoadError::new("expected [line,column,offset]")),
        }
    }

    /// Loads a location and makes its range the hint for the strings loaded next.
    fn loc(&mut self, v: JsonId) -> Result<SourceLocation, LoadError> {
        self.r.keys(v, &["start", "end", "source"])?;
        let entries = self.r.obj(v)?;
        let start = self.position(entries[0].1)?;
        let end = match self.r.value(entries[1].1) {
            Json::Null => None,
            _ => Some(self.position(entries[1].1)?),
        };
        let byte = |offset: i32| {
            let b = *self.byte_offsets.get(usize::try_from(offset).ok()?)?;
            (b != u32::MAX).then_some(b as usize)
        };
        self.hint = end.and_then(|end| Some(byte(start.offset)?..byte(end.offset)?));
        let source = match self.r.opt_units(entries[2].1)? {
            Some(units) => Some(self.text(units)?),
            None => None,
        };
        Ok(SourceLocation { source, start, end })
    }

    fn text(&mut self, units: &[u16]) -> Result<Text, LoadError> {
        // For example a jcorn token or location ending inside a surrogate pair; `Text` is UTF-8.
        let s = String::from_utf16(units).map_err(|_| {
            LoadError::new("unpaired surrogate in a string that the model stores as Text")
        })?;
        if let Some(hint) = self.hint.clone()
            && self.ast.source().get(hint.clone()) == Some(s.as_str())
        {
            return Ok(Text::in_source(hint.start, hint.end));
        }
        Ok(self.ast.alloc_text(&s))
    }

    fn js_str(&mut self, units: &[u16]) -> Result<JsStr, LoadError> {
        if char::decode_utf16(units.iter().copied()).all(|c| c.is_ok()) {
            Ok(JsStr::Text(self.text(units)?))
        } else {
            Ok(self.ast.alloc_utf16(units))
        }
    }

    /// Loads an `AFunction` or `AClass` object.
    fn object<T: FromFields + Fields>(&mut self, v: JsonId, class: &str) -> Result<T, LoadError> {
        let entries = self.r.obj(v)?;
        match entries.first() {
            Some((k, c)) if &**k == "$class" && self.r.units(*c)? == utf16(class) => {}
            _ => return Err(LoadError::new(format!("expected an {class} object"))),
        }
        let data = T::from_fields(self, v)?;
        check_field_names(&entries[1..], data.fields())?;
        Ok(data)
    }

    fn token(&mut self, v: JsonId) -> Result<Token, LoadError> {
        self.r.keys(v, &["loc", "type", "value"])?;
        let entries = self.r.obj(v)?;
        let loc = self.loc(entries[0].1)?;
        let kind = self.label(entries[1].1)?;
        let kind = TOKEN_KINDS
            .into_iter()
            .find(|k| k.java_name() == kind)
            .ok_or_else(|| LoadError::new(format!("unknown token type {kind:?}")))?;
        // The Rust model derives `Token.value` from the location's source text.
        let source = self
            .r
            .get(entries[0].1, "source")?
            .ok_or_else(|| missing("source"))?;
        if self.r.opt_units(entries[2].1)? != self.r.opt_units(source)? {
            return Err(LoadError::new(
                "token value differs from its location's source",
            ));
        }
        Ok(Token { loc, kind })
    }

    fn comment(&mut self, v: JsonId) -> Result<Comment, LoadError> {
        self.r.keys(v, &["loc", "kind", "text"])?;
        let entries = self.r.obj(v)?;
        let loc = self.loc(entries[0].1)?;
        let kind = self.label(entries[1].1)?;
        let kind = COMMENT_KINDS
            .into_iter()
            .find(|k| k.java_name() == kind)
            .ok_or_else(|| LoadError::new(format!("unknown comment kind {kind:?}")))?;
        let text = self.r.units(entries[2].1)?;
        Ok(Comment {
            loc,
            text: self.text(text)?,
            kind,
        })
    }

    fn error_entry(&mut self, v: JsonId) -> Result<ParseError, LoadError> {
        self.r.keys(v, &["message", "position"])?;
        let entries = self.r.obj(v)?;
        Ok(ParseError {
            message: JavaString::from_utf16(self.r.units(entries[0].1)?),
            position: self.position(entries[1].1)?,
        })
    }
}

/// Requires the dumped fields to be exactly the model's fields, sorted as the dump sorts them.
fn check_field_names(
    entries: &[(Box<str>, JsonId)],
    fields: Vec<(&'static str, Value<'_>)>,
) -> Result<(), LoadError> {
    let mut expected: Vec<_> = fields.into_iter().map(|(name, _)| name).collect();
    expected.sort_unstable();
    if entries
        .iter()
        .map(|(k, _)| &**k)
        .eq(expected.iter().copied())
    {
        Ok(())
    } else {
        let unexpected: Vec<_> = entries
            .iter()
            .map(|(k, _)| &**k)
            .filter(|k| !expected.contains(k))
            .collect();
        Err(LoadError::new(format!(
            "unexpected fields {unexpected:?} or field order"
        )))
    }
}

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

impl FromJson for Option<NodeId> {
    fn from_json(cx: &mut Loader<'_>, v: JsonId) -> Result<Self, LoadError> {
        if matches!(cx.r.value(v), Json::Null) {
            return Ok(None);
        }
        if let Some(n) = cx.r.reference(v)? {
            let id = usize::try_from(n).ok().and_then(|n| cx.ids.get(n)?.0);
            return id
                .map(Some)
                .ok_or_else(|| LoadError::new(format!("$ref {n} before its $id")));
        }
        cx.r.obj(v)?;
        cx.nodes[v.0 as usize]
            .map(Some)
            .ok_or_else(|| LoadError::new("expected a node"))
    }
}

impl FromJson for NodeId {
    fn from_json(cx: &mut Loader<'_>, v: JsonId) -> Result<Self, LoadError> {
        Option::<NodeId>::from_json(cx, v)?.ok_or_else(|| LoadError::new("unexpected null node"))
    }
}

impl<T: FromJson> FromJson for Vec<T> {
    fn from_json(cx: &mut Loader<'_>, v: JsonId) -> Result<Self, LoadError> {
        let items = cx.r.arr(v)?;
        items.iter().map(|item| T::from_json(cx, *item)).collect()
    }
}

impl FromJson for bool {
    fn from_json(cx: &mut Loader<'_>, v: JsonId) -> Result<Self, LoadError> {
        match cx.r.value(v) {
            Json::Bool(b) => Ok(*b),
            _ => Err(LoadError::new("expected a boolean")),
        }
    }
}

impl FromJson for i32 {
    fn from_json(cx: &mut Loader<'_>, v: JsonId) -> Result<Self, LoadError> {
        cx.r.int(v)
    }
}

impl FromJson for Text {
    fn from_json(cx: &mut Loader<'_>, v: JsonId) -> Result<Self, LoadError> {
        let units = cx.r.units(v)?;
        cx.text(units)
    }
}

impl FromJson for Option<Text> {
    fn from_json(cx: &mut Loader<'_>, v: JsonId) -> Result<Self, LoadError> {
        match cx.r.opt_units(v)? {
            Some(units) => cx.text(units).map(Some),
            None => Ok(None),
        }
    }
}

impl FromJson for JsStr {
    fn from_json(cx: &mut Loader<'_>, v: JsonId) -> Result<Self, LoadError> {
        let units = cx.r.units(v)?;
        cx.js_str(units)
    }
}

/// A string-or-null field of static type `Object` (`TemplateElement.cooked`), as a tagged value.
impl FromJson for Option<JsStr> {
    fn from_json(cx: &mut Loader<'_>, v: JsonId) -> Result<Self, LoadError> {
        match LiteralValue::from_json(cx, v)? {
            LiteralValue::Null => Ok(None),
            LiteralValue::String(s) => Ok(Some(s)),
            _ => Err(LoadError::new("expected a tagged String")),
        }
    }
}

impl FromJson for LiteralValue {
    fn from_json(cx: &mut Loader<'_>, v: JsonId) -> Result<Self, LoadError> {
        if matches!(cx.r.value(v), Json::Null) {
            return Ok(LiteralValue::Null);
        }
        let [(tag, value)] = cx.r.obj(v)? else {
            return Err(LoadError::new("expected a tagged value"));
        };
        let value = *value;
        match &**tag {
            "Boolean" => bool::from_json(cx, value).map(LiteralValue::Boolean),
            "Long" => {
                let s = cx.r.string(value)?;
                match s.parse::<i64>() {
                    Ok(l) if l.to_string() == s => Ok(LiteralValue::Long(l)),
                    _ => Err(LoadError::new(format!("invalid Long {s:?}"))),
                }
            }
            "Double" => {
                let s = cx.r.string(value)?;
                match u64::from_str_radix(&s, 16).map(f64::from_bits) {
                    // Java's doubleToLongBits has a single NaN, which the dumper writes for every NaN.
                    Ok(d)
                        if format!("{:016x}", d.to_bits()) == s
                            && (!d.is_nan() || d.to_bits() == 0x7ff8_0000_0000_0000) =>
                    {
                        Ok(LiteralValue::Double(d))
                    }
                    _ => Err(LoadError::new(format!("invalid Double {s:?}"))),
                }
            }
            "String" => {
                let units = cx.r.units(value)?;
                cx.js_str(units).map(LiteralValue::String)
            }
            tag => Err(LoadError::new(format!("unsupported tagged value {tag:?}"))),
        }
    }
}

impl FromJson for LiteralKind {
    fn from_json(cx: &mut Loader<'_>, v: JsonId) -> Result<Self, LoadError> {
        let label = cx.label(v)?;
        LITERAL_KINDS
            .into_iter()
            .find(|k| k.label() == label)
            .ok_or_else(|| LoadError::new(format!("unknown literal token type {label:?}")))
    }
}

impl FromJson for AFunction {
    fn from_json(cx: &mut Loader<'_>, v: JsonId) -> Result<Self, LoadError> {
        cx.object(v, "AFunction")
    }
}

impl FromJson for AClass {
    fn from_json(cx: &mut Loader<'_>, v: JsonId) -> Result<Self, LoadError> {
        cx.object(v, "AClass")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dump::to_json;
    use crate::tests::shorthand_program;
    use crate::{NodeType, Property};

    #[test]
    fn shared_nodes_keep_identity_and_strings_slice_the_source() {
        let json = to_json(&shorthand_program(true));
        let result = load(&json).unwrap();
        let ast = &result.ast;
        let prop = ast
            .node_ids()
            .find(|id| ast.node_type(*id) == NodeType::Property)
            .unwrap();
        let p = ast.get::<Property>(prop).unwrap();
        assert_eq!(p.key, p.raw_value);
        assert_ne!(p.key, p.value);
        let key = ast.get::<crate::Identifier>(p.key.unwrap()).unwrap();
        let JsStr::Text(name) = key.name else {
            panic!("well-formed names are Text")
        };
        assert_eq!(name.source_range(), Some(5..6));
        assert_eq!(
            ast.node_loc(prop).source.unwrap().source_range(),
            Some(5..6)
        );
        let program = ast.get::<crate::Program>(result.root.unwrap()).unwrap();
        assert_eq!(ast.text(program.source_type.unwrap()), "script");
        assert_eq!(program.source_type.unwrap().source_range(), None);
    }

    #[test]
    fn rejects_documents_outside_the_schema() {
        let json = to_json(&shorthand_program(true));
        let token =
            r#"{"loc":{"start":[1,0,0],"end":[1,1,1],"source":"x"},"type":"NAME","value":"y"}"#;
        for (from, to, error) in [
            (
                r#""name":"a"}"#,
                r#""name":"a","extra":1}"#,
                "unexpected fields [\"extra\"]",
            ),
            (
                r#""computed":false,"decorators":[]"#,
                r#""decorators":[],"computed":false"#,
                "field order",
            ),
            (r#""$id":0"#, r#""$id":2147483647"#, "$ids not numbered"),
            (r#"{"$ref":0}"#, "null", "$id without $ref"),
            (
                r#""$class":"Identifier""#,
                r#""$class":"Nope""#,
                "unknown node class",
            ),
            (
                r#""$type":"Identifier""#,
                r#""$type":"Literal""#,
                "unexpected $type",
            ),
            (r#"{"$ref":0}"#, r#"{"$ref":1}"#, "$ref 1 before its $id"),
            (
                r#""kind":"INIT""#,
                r#""kind":"init""#,
                "unknown PropertyKind constant",
            ),
            (
                r#""tokens":[]"#,
                &format!(r#""tokens":[{token}]"#),
                "token value differs",
            ),
            (
                r#""errors":[]}"#,
                r#""errors":[]} x"#,
                "trailing characters",
            ),
            (
                r#""source":"x = {a}""#,
                r#""source":"\ud800""#,
                "unpaired surrogate",
            ),
        ] {
            assert!(json.contains(from), "{from}");
            let err = load(&json.replacen(from, to, 1)).unwrap_err().to_string();
            assert!(err.contains(error), "{err} does not mention {error}");
        }
    }

    #[test]
    fn rejects_non_canonical_numbers() {
        let mut ast = Ast::new("".into());
        let elements = [LiteralValue::Long(1), LiteralValue::Double(1.5)]
            .into_iter()
            .map(|value| {
                let loc = ast.alloc_loc(SourceLocation::at(Position::default()));
                let lit = ast.make_literal(loc, LiteralKind::Num, value);
                Some(ast.alloc(loc, NodeKind::Literal(lit)))
            })
            .collect();
        let root = ast.alloc_at(
            SourceLocation::default(),
            NodeKind::ArrayExpression(crate::ArrayExpression { elements }),
        );
        let json = to_json(&ParseResult {
            ast,
            root: Some(root),
            tokens: Vec::new(),
            comments: Vec::new(),
            errors: Vec::new(),
        });
        assert_eq!(to_json(&load(&json).unwrap()), json);
        for (from, to) in [
            (r#"{"Long":"1"}"#, r#"{"Long":"+1"}"#),
            (r#"{"Long":"1"}"#, r#"{"Long":"01"}"#),
            ("3ff8000000000000", "3FF8000000000000"),
            ("3ff8000000000000", "7ff8000000000001"),
        ] {
            assert!(json.contains(from), "{from}");
            assert!(load(&json.replacen(from, to, 1)).is_err(), "{to}");
        }
    }

    #[test]
    fn reads_jdump_lines() {
        let json = to_json(&shorthand_program(false));
        let line = format!(
            r#"{{"file":"a.js","parser":"jcorn","sourceType":"MODULE","startLine":2,"dump":{json}}}"#
        );
        assert_eq!(jdump_document(&line), Some(json.as_str()));
        let JdumpOutcome::Parsed {
            parser,
            source_type,
            start_line,
            result,
        } = from_jdump_line(&line).unwrap().outcome
        else {
            panic!("parsed")
        };
        assert_eq!(
            (&*parser, &*source_type, start_line),
            ("jcorn", "MODULE", 2)
        );
        assert_eq!(to_json(&result), json);
        let skipped =
            from_jdump_line(r#"{"file":"m.js","skipped":"File appears to be minified."}"#);
        assert!(
            matches!(skipped.unwrap().outcome, JdumpOutcome::Skipped(r) if r.contains("minified"))
        );
        let failed = from_jdump_line(r#"{"file":"e.js","exception":"java.lang.Error\n\tat X"}"#);
        assert!(
            matches!(failed.unwrap().outcome, JdumpOutcome::Exception(e) if e == "java.lang.Error\n\tat X")
        );
    }
}
