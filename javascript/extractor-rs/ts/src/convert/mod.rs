//! Conversion of tsrs syntax trees into the extractor's AST.
//!
//! Port of `com.semmle.ts.extractor.TypeScriptASTConverter`, which converted the JSON that the
//! former Node.js parser wrapper (`javascript/extractor/lib/typescript`) produced for a TypeScript
//! 5.9 tree. This port reads the tsrs (TypeScript 7) tree directly and reproduces what the Java
//! converter computed from that JSON: positions are UTF-16 offsets with leading trivia skipped, the
//! token list is rescanned like the wrapper's, and the TypeScript 7 node shapes that differ from 5.9
//! are read as their 5.9 counterparts (see `heritage_element`, `nested_namespace` and the binding
//! element handling in `nodes.rs`).
//!
//! tsrs trees are only valid inside [`crate::parse::with_source_file`]; everything returned from
//! here is owned and refers to no tsrs data.

mod nodes;

use std::cell::Cell;
use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

use codeql_js_ast::{
    Ast, Comment, ExportDefaultDeclaration, ExportNamedDeclaration, JavaString, JsStr, LocId,
    NodeId, NodeKind, ParseError, ParseResult, Position, SourceLocation, Text, Token, TokenKind,
};
use tsrs_ast::{Kind, Node, SourceFile};
use tsrs_core::P;

use crate::parse::{MAX_DEPTH, NestingTooDeep, with_source_file};
use crate::source::{
    Rescan, Utf16Map, kind_name, line_starts, offset, parse_diagnostics, scan_tokens,
    source_offset, token_start,
};
use crate::tree::collect_rescans;

/// Parses `text` as the TypeScript file `file_name` and converts it into an AST of `source`, the
/// file's text as the extractor read it (usually equal to `text`; see [`convert`]).
///
/// Must run on a thread with at least [`crate::parse::PARSER_STACK_SIZE`] bytes of stack. Fails if
/// the file is nested too deeply, where Java failed with a `StackOverflowError` (deviation D5).
// Port of com.semmle.ts.extractor.TypeScriptParser#parse
pub fn parse(
    file_name: &str,
    text: String,
    source: Arc<str>,
) -> Result<ParseResult, NestingTooDeep> {
    with_source_file(file_name, text, |file| convert(file, source))?
}

/// Converts `file` into an AST of `source`.
///
/// As in Java, positions come from the parsed text and are applied to `source`, the file's text as
/// the extractor read it; the two only differ if the extractor's encoding settings decode the file
/// differently from the TypeScript parser. A file with parse diagnostics gets no AST, tokens or
/// comments, only its diagnostics as errors; TypeScript 7's error for import assertions
/// (`import ... assert {...}`), which TypeScript 5.9 accepted with the same tree, does not count.
///
/// Fails if the tree is nested more deeply than [`MAX_DEPTH`].
// Port of com.semmle.ts.extractor.TypeScriptASTConverter#convertAST
pub fn convert(file: &SourceFile, source: Arc<str>) -> Result<ParseResult, NestingTooDeep> {
    let text = file.text();
    let mut cx = Converter::new(text, source);
    let diagnostics = parse_diagnostics(file);
    if !diagnostics.is_empty() {
        let errors = diagnostics
            .iter()
            .map(|d| {
                let pos = cx.position(cx.utf16.get(d.pos().unwrap_or(0)));
                ParseError::new(java_string(&d.localize()), pos)
            })
            .collect();
        return Ok(cx.finish(None, Vec::new(), Vec::new(), errors));
    }
    let statements = file.statements().nodes();
    let rescans = collect_rescans(text, statements)?;
    let (tokens, comments) = cx.tokens_and_comments(&rescans);
    let mut errors = Vec::new();
    let root = match cx.source_file(file.as_node(), statements) {
        Ok(root) => Some(root),
        Err(Fail::Parse(e)) => {
            errors.push(*e);
            None
        }
        Err(Fail::TooDeep) => return Err(NestingTooDeep::tree()),
    };
    Ok(cx.finish(root, tokens, comments, errors))
}

/// Why converting a node failed.
enum Fail {
    /// A syntax error that the TypeScript parser does not report (Java's `ParseError`); the file
    /// gets no AST. Boxed to keep results small: every level of conversion holds several.
    Parse(Box<ParseError>),
    /// The tree is nested more deeply than [`MAX_DEPTH`].
    TooDeep,
}

impl From<ParseError> for Fail {
    fn from(e: ParseError) -> Self {
        Fail::Parse(Box::new(e))
    }
}

type Res<T> = Result<T, Fail>;

/// How Java's converter classified the tokens of the wrapper's token list.
#[derive(Clone, Copy)]
enum TokenClass {
    Token(TokenKind),
    /// `NULL`, `TRUE`, `FALSE` or `KEYWORD`, depending on the text.
    Keyword,
    Comment,
}

/// The class of a token kind; `None` for kinds that Java skipped.
// Port of the classification in
// com.semmle.ts.extractor.TypeScriptASTConverter#extractTokensAndComments, by TS 5.9 kind name.
fn token_class(kind: Kind) -> Option<TokenClass> {
    static TABLE: OnceLock<Vec<Option<TokenClass>>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        (0..Kind::Count as i16)
            .map(|id| {
                let name = kind_name(Kind::from_i16(id));
                Some(match name.as_str() {
                    "EndOfFileToken" => TokenClass::Token(TokenKind::Eof),
                    "SingleLineCommentTrivia" | "MultiLineCommentTrivia" => TokenClass::Comment,
                    "TemplateHead"
                    | "TemplateMiddle"
                    | "TemplateTail"
                    | "NoSubstitutionTemplateLiteral"
                    | "StringLiteral" => TokenClass::Token(TokenKind::String),
                    "Identifier" => TokenClass::Token(TokenKind::Name),
                    "NumericLiteral" => TokenClass::Token(TokenKind::Num),
                    "RegularExpressionLiteral" => TokenClass::Token(TokenKind::Regexp),
                    n if n.ends_with("Token") => TokenClass::Token(TokenKind::Punctuator),
                    n if n.ends_with("Keyword") => TokenClass::Keyword,
                    _ => return None,
                })
            })
            .collect()
    });
    table
        .get(usize::try_from(kind as i16).unwrap_or(usize::MAX))
        .copied()
        .flatten()
}

/// Decodes a tsrs string value, which keeps unpaired surrogates (from escapes like `"\uD800"`) as
/// their 3-byte WTF-8 sequences `ED A0..BF 80..BF`, into a Java string.
fn java_string(s: &str) -> JavaString<'_> {
    let bytes = s.as_bytes();
    if !bytes.windows(2).any(|w| w[0] == 0xed && w[1] >= 0xa0) {
        return JavaString::from(s);
    }
    let mut units = Vec::with_capacity(s.len());
    let mut rest = bytes;
    while !rest.is_empty() {
        let surrogate = rest
            .windows(3)
            .position(|w| w[0] == 0xed && w[1] >= 0xa0)
            .unwrap_or(rest.len());
        units.extend(String::from_utf8_lossy(&rest[..surrogate]).encode_utf16());
        rest = &rest[surrogate..];
        if let [_, b1, b2, tail @ ..] = rest {
            units.push(0xd000 | (u16::from(b1 & 0x3f) << 6) | u16::from(b2 & 0x3f));
            rest = tail;
        }
    }
    JavaString::from_utf16(&units)
}

/// The number of UTF-16 code units of `s`.
fn utf16_len(s: &str) -> usize {
    if s.is_ascii() {
        s.len()
    } else {
        s.encode_utf16().count()
    }
}

/// The byte length of the first `n` UTF-16 code units of `s` (all of `s` if it is shorter).
fn utf16_prefix(s: &str, n: usize) -> usize {
    if s.is_ascii() {
        return n.min(s.len());
    }
    let mut units = 0;
    for (i, c) in s.char_indices() {
        if units >= n {
            return i;
        }
        units += c.len_utf16();
    }
    s.len()
}

fn to_i32(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// The length in bytes of the match of `^(?:\s|//.*|/\*(?:[^*]|\*(?!/))*\*/)*` (Java regex
/// syntax, where `\s` is ASCII whitespace and `.` excludes line terminators) in `s`.
// Port of the WHITESPACE pattern of com.semmle.ts.extractor.TypeScriptASTConverter.
fn java_whitespace(s: &str) -> usize {
    let mut i = 0;
    loop {
        let rest = &s[i..];
        match rest.as_bytes().first() {
            Some(b' ' | b'\t' | b'\n' | b'\x0B' | b'\x0C' | b'\r') => i += 1,
            Some(b'/') if rest.starts_with("//") => {
                i += rest
                    .find(['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}'])
                    .unwrap_or(rest.len());
            }
            Some(b'/') if rest.starts_with("/*") => match rest[2..].find("*/") {
                Some(j) => i += j + 4,
                None => return i,
            },
            _ => return i,
        }
    }
}

/// The first length in bytes, in the order Java's backtracking tries them, of a prefix of `s` that
/// `(?:\s|//.*|/\*(?:[^*]|\*(?!/))*\*/)*` (see [`java_whitespace`]) matches and that `ok` accepts.
/// Java tries the greedy match first, then shorter ones: each `//.*` can end anywhere in its line,
/// and the rest of the whitespace is matched from there.
fn java_whitespace_first(s: &str, ok: impl Fn(usize) -> bool) -> Option<usize> {
    enum Step {
        /// Try the matches that continue after this length, then the length itself.
        Enter(usize),
        Check(usize),
    }
    // A length is only entered once: what follows it does not depend on how it was reached.
    let mut entered = BTreeSet::new();
    let mut steps = vec![Step::Enter(0)];
    while let Some(step) = steps.pop() {
        let i = match step {
            Step::Check(i) if ok(i) => return Some(i),
            Step::Check(_) => continue,
            Step::Enter(i) => i,
        };
        if !entered.insert(i) {
            continue;
        }
        steps.push(Step::Check(i));
        let rest = &s[i..];
        match rest.as_bytes().first() {
            Some(b' ' | b'\t' | b'\n' | b'\x0B' | b'\x0C' | b'\r') => {
                steps.push(Step::Enter(i + 1));
            }
            Some(b'/') if rest.starts_with("//") => {
                let line = rest
                    .find(['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}'])
                    .unwrap_or(rest.len());
                // The longest comment is tried first, so it goes on top.
                steps.extend(
                    (2..=line)
                        .filter(|&j| rest.is_char_boundary(j))
                        .map(|j| Step::Enter(i + j)),
                );
            }
            Some(b'/') if rest.starts_with("/*") => {
                if let Some(j) = rest[2..].find("*/") {
                    steps.push(Step::Enter(i + j + 4));
                }
            }
            _ => {}
        }
    }
    None
}

/// The length in bytes of the match of `^<keyword>WHITESPACE_CHAR+` in `s`, if any.
fn keyword_and_whitespace(s: &str, keyword: &str) -> Option<usize> {
    let rest = s.strip_prefix(keyword)?;
    let ws = java_whitespace(rest);
    (ws > 0).then_some(keyword.len() + ws)
}

/// The length in bytes of the match of `^export(WHITESPACE_CHAR+default)?WHITESPACE_CHAR+` in
/// `s`, if any, and whether it includes `default`.
// Port of the EXPORT_DECL_START pattern of com.semmle.ts.extractor.TypeScriptASTConverter.
fn export_start(s: &str) -> Option<(usize, bool)> {
    let export = keyword_and_whitespace(s, "export")?;
    // Java backtracks into the whitespace after `export` for a `default` (even one in a comment).
    let after = &s["export".len()..];
    let default_ws = |ws: usize| {
        let rest = after[ws..].strip_prefix("default")?;
        keyword_and_whitespace(rest, "")
    };
    let default = java_whitespace_first(after, |ws| ws > 0 && default_ws(ws).is_some())
        .and_then(|ws| Some("export".len() + ws + "default".len() + default_ws(ws)?));
    Some(default.map_or((export, false), |n| (n, true)))
}

/// The converter state for one file.
struct Converter {
    ast: Ast,
    /// The parsed text; valid while the tree is.
    text: &'static str,
    /// UTF-16 offsets of the parsed text.
    utf16: Utf16Map,
    /// UTF-16 offsets of the line starts of the parsed text.
    line_starts: Vec<i32>,
    /// The last node position and its first token (see `source_location`): nested nodes often
    /// start at the same position, after the same leading comments.
    last_start: Cell<(u32, u32)>,
    /// The line of the last position looked up; positions are mostly looked up in order.
    last_line: Cell<usize>,
    /// Whether `ast.source()` is the parsed text.
    same_text: bool,
    /// UTF-16 offsets of `ast.source()`, if it is not the parsed text.
    source_utf16: Option<Utf16Map>,
    /// The number of nodes being converted.
    depth: usize,
    /// Synthetic strings (operators, keywords), allocated once; there are only a few.
    constants: Vec<(&'static str, Text)>,
    /// The next node to convert is the body of a `ModuleDeclaration` (see `nested_namespace`).
    nested_namespace: bool,
}

impl Converter {
    fn new(text: &'static str, source: Arc<str>) -> Self {
        let utf16 = Utf16Map::new(text);
        let line_starts = line_starts(text)
            .into_iter()
            .map(|s| i32::try_from(utf16.get(s)).unwrap_or(i32::MAX))
            .collect();
        let same_text = *source == *text;
        Converter {
            source_utf16: (!same_text).then(|| Utf16Map::new(&source)),
            ast: Ast::new(source),
            text,
            utf16,
            line_starts,
            last_start: Cell::new((u32::MAX, 0)),
            last_line: Cell::new(0),
            same_text,
            depth: 0,
            constants: Vec::new(),
            nested_namespace: false,
        }
    }

    fn finish(
        self,
        root: Option<NodeId>,
        tokens: Vec<Token>,
        comments: Vec<Comment>,
        errors: Vec<ParseError>,
    ) -> ParseResult {
        ParseResult {
            ast: self.ast,
            root,
            tokens,
            comments,
            errors,
        }
    }

    /// A position from a UTF-16 offset of the parsed text.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#getPosition
    fn position(&self, offset: u32) -> Position {
        let offset = i32::try_from(offset).unwrap_or(i32::MAX);
        let starts = &self.line_starts;
        let hint = self.last_line.get();
        let line = if starts[hint] <= offset && starts.get(hint + 1).is_none_or(|&s| s > offset) {
            hint
        } else {
            starts.partition_point(|&s| s <= offset).saturating_sub(1)
        };
        self.last_line.set(line);
        Position::new(to_i32(line + 1), offset - starts[line], offset)
    }

    /// UTF-16 offsets of `ast.source()`.
    fn source_utf16(&self) -> &Utf16Map {
        self.source_utf16.as_ref().unwrap_or(&self.utf16)
    }

    /// The UTF-8 offset in `ast.source()` of the UTF-16 offset `unit`.
    fn source_byte(&self, unit: i32) -> usize {
        self.source_utf16().byte(self.ast.source(), unit)
    }

    /// Java's `source.substring(from, to)`, as a text.
    fn substring(&self, from: i32, to: i32) -> Text {
        let to = self.source_byte(to);
        Text::in_source(self.source_byte(from).min(to), to)
    }

    /// A string stored once.
    fn constant(&mut self, s: &'static str) -> Text {
        if let Some(&(_, t)) = self.constants.iter().find(|(c, _)| *c == s) {
            return t;
        }
        let t = self.ast.alloc_text(s);
        self.constants.push((s, t));
        t
    }

    /// A Java string value: `like` (a source text) if it has the same contents, otherwise stored
    /// in the arena.
    fn js_str(&mut self, value: &str, like: Option<Text>) -> JsStr {
        if let Some(t) = like
            && self.ast.text(t) == value
        {
            return JsStr::Text(t);
        }
        let s = java_string(value);
        self.ast.alloc_java_string(&s)
    }

    /// The text of `t` from byte `from` to byte `to` of it.
    fn sub_text(&mut self, t: Text, from: usize, to: usize) -> Text {
        if let Some(r) = t.source_range() {
            return Text::in_source(r.start + from, r.start + to.max(from));
        }
        let sub = self
            .ast
            .text(t)
            .get(from..to)
            .unwrap_or_default()
            .to_owned();
        self.ast.alloc_text(&sub)
    }

    /// The source location of `node`: from its first token to its end.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#getSourceLocation
    fn loc(&mut self, node: P<Node>) -> LocId {
        let loc = self.source_location(node);
        self.ast.alloc_loc(loc)
    }

    fn source_location(&self, node: P<Node>) -> SourceLocation {
        let pos = source_offset(node.pos());
        let pos = match self.last_start.get() {
            (last, start) if last == pos => start,
            _ => {
                let start = offset(token_start(self.text, pos));
                self.last_start.set((pos, start));
                start
            }
        };
        let start = self.position(self.utf16.get(pos));
        let end = self.position(self.utf16.get(source_offset(node.end())));
        let start_offset = start.offset.min(end.offset);
        let end_offset = end
            .offset
            .min(i32::try_from(self.source_utf16().len()).unwrap_or(i32::MAX));
        SourceLocation::new(self.substring(start_offset, end_offset), start, end)
    }

    /// The location of the source text from `start` to `end`.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#getSourceRange
    fn source_range(&mut self, start: Position, end: Position) -> LocId {
        let text = self.substring(start.offset, end.offset);
        self.ast.alloc_loc(SourceLocation::new(text, start, end))
    }

    /// `pos` advanced over `skipped`.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#advance(Position, String)
    fn advance_pos(pos: Position, skipped: &str) -> Position {
        let len = to_i32(utf16_len(skipped));
        let mut line = pos.line;
        // The UTF-16 end of the last line terminator (`\n|\r\n|\r|\u2028|\u2029`).
        let mut last_end = 0;
        let mut units = 0;
        let mut chars = skipped.chars();
        while let Some(c) = chars.next() {
            units += to_i32(c.len_utf16());
            match c {
                '\r' => {
                    if chars.as_str().starts_with('\n') {
                        chars.next();
                        units += 1;
                    }
                }
                '\n' | '\u{2028}' | '\u{2029}' => {}
                _ => continue,
            }
            line += 1;
            last_end = units;
        }
        let column = if last_end > 0 {
            len - last_end
        } else {
            pos.column + len
        };
        Position::new(line, column, pos.offset + len)
    }

    /// Moves the start of `loc` over the first `skipped` bytes of its source.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#advance(SourceLocation, String)
    fn advance(&mut self, loc: LocId, skipped: usize) {
        let l = *self.ast.loc(loc);
        let source = l.source.unwrap_or_default();
        let s = self.ast.text(source);
        let skipped = skipped.min(s.len());
        let start = Self::advance_pos(l.start, &s[..skipped]);
        let len = s.len();
        let rest = self.sub_text(source, skipped, len);
        let l = self.ast.loc_mut(loc);
        l.start = start;
        l.source = Some(rest);
    }

    /// The text matched by [`java_whitespace`] in Java's `source.substring(from)`.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#matchWhitespace
    fn match_whitespace(&self, from: i32) -> &str {
        let rest = &self.ast.source()[self.source_byte(from)..];
        &rest[..java_whitespace(rest)]
    }

    /// Moves the start of `loc` after `nodes` and the whitespace and comments following them, if
    /// they are within it.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#advanceUntilAfter
    fn advance_until_after(&mut self, loc: LocId, nodes: &[NodeId]) {
        let Some(&last) = nodes.last() else {
            return;
        };
        let last_end = self.ast.node_loc(last).end.unwrap_or_default();
        let l = *self.ast.loc(loc);
        let mut offset = last_end.offset - l.start.offset;
        if offset <= 0 {
            return;
        }
        offset += to_i32(utf16_len(self.match_whitespace(last_end.offset)));
        let offset = usize::try_from(offset).unwrap_or(usize::MAX);
        let source = self.ast.text(l.source.unwrap_or_default());
        if offset >= utf16_len(source) {
            return;
        }
        let skipped = utf16_prefix(source, offset);
        self.advance(loc, skipped);
    }

    /// Wraps `decl` in an export declaration if its source starts with `export` (and `default`),
    /// moving its start after them.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#fixExports
    fn fix_exports(&mut self, loc: LocId, decl: NodeId) -> NodeId {
        let l = *self.ast.loc(loc);
        let Some((skipped, default)) = export_start(self.ast.text(l.source.unwrap_or_default()))
        else {
            return decl;
        };
        let outer = self.ast.alloc_loc(l);
        self.advance(loc, skipped);
        let kind = if default {
            NodeKind::ExportDefaultDeclaration(ExportDefaultDeclaration {
                declaration: Some(decl),
            })
        } else {
            NodeKind::ExportNamedDeclaration(Box::new(ExportNamedDeclaration {
                declaration: Some(decl),
                specifiers: Vec::new(),
                source: None,
                attributes: None,
                has_type_keyword: false,
            }))
        };
        self.ast.alloc(outer, kind)
    }

    /// The tokens and comments of the file.
    // Port of com.semmle.ts.extractor.TypeScriptASTConverter#extractTokensAndComments
    fn tokens_and_comments(&mut self, rescans: &[(u32, Rescan)]) -> (Vec<Token>, Vec<Comment>) {
        let mut tokens = Vec::new();
        let mut comments = Vec::new();
        scan_tokens(self.text, rescans, |kind, start, token_text| {
            let Some(class) = token_class(kind) else {
                return;
            };
            let start_pos = self.position(self.utf16.get(start));
            let end_pos = Self::advance_pos(start_pos, token_text);
            let text = if self.same_text {
                Text::in_source(start as usize, start as usize + token_text.len())
            } else {
                self.ast.alloc_text(token_text)
            };
            let loc = SourceLocation::new(text, start_pos, end_pos);
            let kind = match class {
                TokenClass::Token(kind) => kind,
                TokenClass::Keyword => match token_text {
                    "null" => TokenKind::Null,
                    "true" => TokenKind::True,
                    "false" => TokenKind::False,
                    _ => TokenKind::Keyword,
                },
                TokenClass::Comment => {
                    let len = token_text.len();
                    let cooked = if token_text.starts_with("//") {
                        self.sub_text(text, 2, len)
                    } else {
                        self.sub_text(text, 2, len.saturating_sub(2))
                    };
                    comments.push(Comment::new(&self.ast, loc, cooked));
                    return;
                }
            };
            tokens.push(Token { loc, kind });
        });
        (tokens, comments)
    }

    /// Enters a nested conversion; fails beyond [`MAX_DEPTH`].
    fn enter(&mut self) -> Res<()> {
        if self.depth >= MAX_DEPTH {
            return Err(Fail::TooDeep);
        }
        self.depth += 1;
        Ok(())
    }

    fn leave(&mut self) {
        self.depth -= 1;
    }
}
