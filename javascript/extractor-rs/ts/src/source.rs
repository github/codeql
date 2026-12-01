//! Positions and tokens of a parsed TypeScript source text, as the former Node.js parser wrapper
//! (`javascript/extractor/lib/typescript`) reported them: UTF-16 offsets, line starts, node start
//! positions after leading trivia, and the token list rescanned like `ast_extractor.ts`.

use tsrs_ast::{Diagnostic, Kind, ModifierList, Node, NodeList, SourceFile};
use tsrs_core::{LanguageVariant, P, ScriptTarget, TextPos};
use tsrs_scanner::Scanner;

use crate::children::for_each_child;
use crate::parse::{MAX_DEPTH, NestingTooDeep};

/// Conversions between the UTF-8 offsets of a text, by which tsrs addresses it, and its UTF-16
/// offsets, which Java used.
pub(crate) struct Utf16Map {
    /// The UTF-8 and UTF-16 offsets just after each non-ASCII character, in order; between them,
    /// both kinds of offset advance together.
    after: Vec<(u32, u32)>,
    /// The UTF-16 length of the text.
    len: u32,
}

impl Utf16Map {
    pub(crate) fn new(text: &str) -> Self {
        let bytes = text.as_bytes();
        let mut after = Vec::new();
        // The offsets just after the last non-ASCII character.
        let (mut byte, mut unit) = (0u32, 0u32);
        for (i, &b) in bytes.iter().enumerate() {
            // Leading bytes of non-ASCII characters; continuation bytes are `10xxxxxx`.
            if b >= 0xc0 {
                let (len, units) = match b {
                    0xf0.. => (4, 2),
                    0xe0.. => (3, 1),
                    _ => (2, 1),
                };
                let i = offset(i);
                unit += i - byte + units;
                byte = i + len;
                after.push((byte, unit));
            }
        }
        let len = unit + (offset(bytes.len()) - byte.min(offset(bytes.len())));
        Utf16Map { after, len }
    }

    /// The UTF-16 offset of the UTF-8 offset `pos` (a character boundary).
    pub(crate) fn get(&self, pos: u32) -> u32 {
        let i = self.after.partition_point(|&(byte, _)| byte <= pos);
        match i.checked_sub(1).map(|i| self.after[i]) {
            None => pos,
            Some((byte, unit)) => unit + (pos - byte),
        }
        .min(self.len)
    }

    /// The UTF-8 offset in `text` (this map's text) of the UTF-16 offset `unit`, clamped to the
    /// text; inside a surrogate pair, the start of its character.
    pub(crate) fn byte(&self, text: &str, unit: i32) -> usize {
        let unit = u32::try_from(unit).unwrap_or(0).min(self.len);
        let i = self.after.partition_point(|&(_, u)| u <= unit);
        let mut byte = match i.checked_sub(1).map(|i| self.after[i]) {
            None => unit as usize,
            Some((byte, u)) => (byte + (unit - u)) as usize,
        };
        while !text.is_char_boundary(byte) {
            byte -= 1;
        }
        byte
    }

    /// The UTF-16 length of the text.
    pub(crate) fn len(&self) -> u32 {
        self.len
    }
}

/// `ts.computeLineStarts`, as UTF-8 offsets.
pub(crate) fn line_starts(text: &str) -> Vec<u32> {
    let bytes = text.as_bytes();
    let mut starts = vec![0];
    let mut i = 0;
    while i < bytes.len() {
        i += match bytes[i] {
            b'\r' if bytes.get(i + 1) == Some(&b'\n') => 2,
            b'\r' | b'\n' => 1,
            // U+2028 and U+2029
            0xe2 if bytes.get(i + 1) == Some(&0x80)
                && matches!(bytes.get(i + 2), Some(0xa8 | 0xa9)) =>
            {
                3
            }
            _ => {
                i += 1;
                continue;
            }
        };
        starts.push(offset(i));
    }
    starts
}

pub(crate) fn offset(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

/// The UTF-8 offset of a tsrs position; synthetic positions count as 0.
pub(crate) fn source_offset(pos: TextPos) -> u32 {
    pos.source_offset().unwrap_or(0)
}

/// The UTF-8 offset of the first token at or after `pos`.
// Port of javascript/extractor/lib/typescript/src/ast_extractor.ts#augmentPos (with
// `shouldSkipWhitespace`), which skips `(?:\s|\/\/.*|\/\*[^]*?\*\/)*`.
pub(crate) fn token_start(text: &str, pos: u32) -> usize {
    let mut i = (pos as usize).min(text.len());
    loop {
        let rest = &text[i..];
        match rest.chars().next() {
            Some(c) if is_js_whitespace(c) => i += c.len_utf8(),
            Some('/') if rest.starts_with("//") => {
                i += rest.find(is_line_terminator).unwrap_or(rest.len());
            }
            Some('/') if rest.starts_with("/*") => match rest[2..].find("*/") {
                Some(j) => i += j + 4,
                None => break,
            },
            _ => break,
        }
    }
    i
}

/// `\s` in a JavaScript regular expression.
fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\x0B' | '\x0C' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// A token at which `ast_extractor.ts` rescans, because the plain scanner cannot know its meaning.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Rescan {
    Slash,
    Template,
    GreaterThan,
}

/// The values of child properties (a node, a list or a modifier list, each possibly absent), as
/// [`for_each_child`] visits them.
pub(crate) trait Children {
    /// Calls `f` with each present node, in order.
    fn each(self, f: &mut dyn FnMut(P<Node>));
}

impl Children for P<Node> {
    fn each(self, f: &mut dyn FnMut(P<Node>)) {
        f(self);
    }
}

impl Children for Option<P<Node>> {
    fn each(self, f: &mut dyn FnMut(P<Node>)) {
        if let Some(n) = self {
            f(n);
        }
    }
}

impl Children for &'static [P<Node>] {
    fn each(self, f: &mut dyn FnMut(P<Node>)) {
        self.iter().copied().for_each(f);
    }
}

impl Children for P<NodeList> {
    fn each(self, f: &mut dyn FnMut(P<Node>)) {
        self.nodes().each(f);
    }
}

impl Children for Option<P<NodeList>> {
    fn each(self, f: &mut dyn FnMut(P<Node>)) {
        if let Some(l) = self {
            l.each(f);
        }
    }
}

impl Children for Option<P<ModifierList>> {
    fn each(self, f: &mut dyn FnMut(P<Node>)) {
        if let Some(m) = self {
            m.nodes().each(f);
        }
    }
}

/// The tokens that `ast_extractor.ts` rescans: their UTF-8 starts in the order its post-order walk
/// over the statements and all their descendants met them.
///
/// Fails if the tree is deeper than [`MAX_DEPTH`].
// Port of the `forEachNode` callback in
// javascript/extractor/lib/typescript/src/ast_extractor.ts#augmentAst
pub(crate) fn collect_rescans(
    text: &str,
    statements: &[P<Node>],
) -> Result<Vec<(u32, Rescan)>, NestingTooDeep> {
    let mut walk = RescanWalk {
        text,
        rescans: Vec::new(),
        depth: 0,
        too_deep: false,
    };
    for &s in statements {
        walk.node(s);
    }
    if walk.too_deep {
        return Err(NestingTooDeep::tree());
    }
    Ok(walk.rescans)
}

struct RescanWalk<'t> {
    text: &'t str,
    rescans: Vec<(u32, Rescan)>,
    depth: usize,
    too_deep: bool,
}

impl RescanWalk<'_> {
    fn node(&mut self, node: P<Node>) {
        if self.depth >= MAX_DEPTH {
            self.too_deep = true;
            return;
        }
        self.depth += 1;
        for_each_child(node, &mut |n| self.node(n));
        self.depth -= 1;
        self.record(node);
    }

    fn record(&mut self, node: P<Node>) {
        let (token, rescan) = match node.kind() {
            Kind::RegularExpressionLiteral => (node, Rescan::Slash),
            Kind::TemplateMiddle | Kind::TemplateTail => (node, Rescan::Template),
            Kind::BinaryExpression => {
                let op = node.as_binary_expression().operator_token();
                if !matches!(
                    op.kind(),
                    Kind::GreaterThanEqualsToken
                        | Kind::GreaterThanGreaterThanEqualsToken
                        | Kind::GreaterThanGreaterThanGreaterThanEqualsToken
                        | Kind::GreaterThanGreaterThanGreaterThanToken
                        | Kind::GreaterThanGreaterThanToken
                ) {
                    return;
                }
                (op, Rescan::GreaterThan)
            }
            _ => return,
        };
        let pos = token_start(self.text, source_offset(token.pos()));
        self.rescans.push((offset(pos), rescan));
    }
}

/// Scans all tokens and trivia of `text` and passes each one's kind, UTF-8 start offset and text
/// to `f`, rescanning at `rescans` (UTF-8 token starts, in the order the tree walk met them) like
/// `ast_extractor.ts` does.
// Port of the token loop in javascript/extractor/lib/typescript/src/ast_extractor.ts#augmentAst
pub(crate) fn scan_tokens(
    text: &'static str,
    rescans: &[(u32, Rescan)],
    mut f: impl FnMut(Kind, u32, &'static str),
) {
    let mut scanner = Scanner::new();
    scanner.set_text(text);
    scanner.set_skip_trivia(false);
    scanner.set_language_variant(LanguageVariant::JSX);
    scanner.set_script_target(ScriptTarget::ES2015);
    let mut rescans = rescans.iter().peekable();
    loop {
        let kind = scanner.scan();
        let start = scanner.token_start();
        // Only the next event is checked: ast_extractor.ts processes them in visit order.
        if let Some(&(_, rescan)) = rescans.next_if(|(pos, _)| *pos == start) {
            // The token keeps its original kind but gets the rescanned text.
            match rescan {
                Rescan::Slash => scanner.re_scan_slash_token(false),
                Rescan::Template => scanner.re_scan_template_token(false),
                Rescan::GreaterThan => scanner.re_scan_greater_than_token(),
            };
        }
        // `source` and `immediate` are keywords in TS 7 only.
        let reported = match kind {
            Kind::SourceKeyword | Kind::ImmediateKeyword => Kind::Identifier,
            _ => kind,
        };
        f(reported, start, scanner.token_text());
        if kind == Kind::EndOfFile {
            break;
        }
    }
}

/// The TypeScript 5.9 name of a kind; tsrs's are the same except `EndOfFile`.
pub(crate) fn kind_name(kind: Kind) -> String {
    match kind {
        Kind::EndOfFile => "EndOfFileToken".to_string(),
        _ => format!("{kind:?}"),
    }
}

/// The code of TypeScript 7's error "Import assertions have been replaced by import attributes. Use
/// 'with' instead of 'assert'." for `import ... assert { ... }`, which TypeScript 5.9 accepted.
const IMPORT_ASSERTIONS_REPLACED: i32 = 2880;

/// The parse diagnostics of `file` that TypeScript 5.9 reported too: all but the error for import
/// assertions, which TypeScript 7 parses into the same tree as 5.9 did (an `ImportAttributes` node
/// whose token is `assert`).
pub(crate) fn parse_diagnostics(file: &SourceFile) -> Vec<P<Diagnostic>> {
    file.diagnostics()
        .iter()
        .copied()
        .filter(|d| d.code() != IMPORT_ASSERTIONS_REPLACED)
        .collect()
}
