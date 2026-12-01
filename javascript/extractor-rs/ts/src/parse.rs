//! Adapter for the tsrs TypeScript parser (oxc-project/tsrs, a Rust port of typescript-go).
//!
//! tsrs allocates a file's syntax tree in an arena [`Region`]. Its handles (`P<Node>`, `&'static str`)
//! look `'static` but are only valid until that region is dropped, so a tree is only reachable inside
//! the callback of [`with_source_file`]; nothing derived from it may escape the callback.
//!
//! tsrs parses recursively and aborts the whole process (stack overflow) on pathologically nested
//! input. Callers therefore run [`with_source_file`] on a thread with [`PARSER_STACK_SIZE`] bytes of
//! stack, and files whose estimated nesting exceeds [`MAX_NESTING`] are rejected before parsing.

use std::path::Path;

use tsrs_core::arena::Region;
use tsrs_core::tspath;

pub use tsrs_ast::SourceFile;

/// Stack size for threads that call [`with_source_file`]. Only the touched part is committed.
pub const PARSER_STACK_SIZE: usize = 1 << 30;

/// Stack used per unit of [`nesting_estimate`] by parsing and walking the tree, with a safety
/// margin: the worst constructs measured (nested array, parenthesized and template literal types)
/// need about 700 bytes per unit in release builds.
const STACK_BYTES_PER_LEVEL: usize = 8 << 10;

/// Largest nesting estimate that [`with_source_file`] accepts. Node.js, which ran the TypeScript
/// parser before, ran out of stack below a fifth of this on every construct measured.
pub const MAX_NESTING: usize = PARSER_STACK_SIZE / STACK_BYTES_PER_LEVEL;

/// The depth of syntax trees beyond which walking them fails like Java's `StackOverflowError`
/// instead of recursing further (deviation D5).
pub const MAX_DEPTH: usize = 60_000;

/// A file is nested too deeply to parse or walk without risking a stack overflow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NestingTooDeep {
    /// The nesting depth or estimate of the file; larger than `limit`.
    pub depth: usize,
    /// [`MAX_NESTING`] for the estimate before parsing, [`MAX_DEPTH`] for the tree.
    pub limit: usize,
}

impl NestingTooDeep {
    /// The syntax tree is deeper than [`MAX_DEPTH`].
    pub(crate) fn tree() -> Self {
        NestingTooDeep {
            depth: MAX_DEPTH + 1,
            limit: MAX_DEPTH,
        }
    }
}

impl std::fmt::Display for NestingTooDeep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Maximum call stack size exceeded: nesting depth {} exceeds {}",
            self.depth, self.limit
        )
    }
}

impl std::error::Error for NestingTooDeep {}

/// Reads a source file like TypeScript's `ts.sys.readFile`.
///
/// A UTF-16 (LE or BE) or UTF-8 byte order mark selects and is stripped from the decoding,
/// otherwise the file is UTF-8. Invalid sequences become U+FFFD.
// Port of `ts.sys.readFile` (TypeScript 5.9 `sys.ts#readFileWorker`), as used by
// javascript/extractor/lib/typescript/src/main.ts#parseSingleFile.
pub fn read_source(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(decode_source(&bytes))
}

fn decode_source(bytes: &[u8]) -> String {
    let utf16 = |rest: &[u8], from: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|&c| from(c)).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// Parses `text` as the file `file_name` (whose extension selects TS, TSX, JS or JSX like
/// `ts.createSourceFile`) and passes the tree to `f`. The tree is freed when `f` returns.
///
/// Must run on a thread with at least [`PARSER_STACK_SIZE`] bytes of stack.
pub fn with_source_file<R>(
    file_name: &str,
    text: String,
    f: impl FnOnce(&SourceFile) -> R,
) -> Result<R, NestingTooDeep> {
    // A file cannot nest deeper than it has bytes.
    if text.len() > MAX_NESTING {
        let estimate = nesting_estimate(text.as_bytes());
        if estimate > MAX_NESTING {
            return Err(NestingTooDeep {
                depth: estimate,
                limit: MAX_NESTING,
            });
        }
    }
    // tsrs requires an absolute, normalised file name.
    let cwd = std::env::current_dir()
        .map_or_else(|_| String::new(), |d| d.to_string_lossy().into_owned());
    let file_name = tspath::get_normalized_absolute_path(file_name, &cwd);
    let script_kind = tsrs_core::ensure_script_kind_from_file_name(&file_name);
    let opts = tsrs_ast::SourceFileParseOptions {
        path: tspath::Path::from(file_name.as_str()),
        file_name,
        ..Default::default()
    };
    let region = Region::new(1 << 20);
    let result = {
        let _scope = region.enter();
        let file = tsrs_parser::parse_source_file_owned(opts, text, script_kind);
        f(file.get())
    };
    drop(region);
    Ok(result)
}

/// A cheap upper bound on how deeply the parser recurses on `text`, for any input not crafted to
/// defeat it.
///
/// Brackets open a level each. Within a bracket level, every construct that the parser handles by
/// recursion counts as a level until the chain ends: prefix operators (`!`, `~`, and `+`, `-`,
/// `++`, `--` before an operand), assignments and arrows (`=`, `op=`, `=>`), conditionals (`?`,
/// `:`), `**`, `<` (type arguments, type assertions and JSX elements), and keywords that take a
/// nested expression, type or statement (see [`RECURSIVE_KEYWORDS`]). Operands, member accesses,
/// calls and binary operators, which the parser handles in loops, do not count, so that long
/// chains like `"a" + "b" + ...`, `a || b || ...`, `a.m().m()...` and `"a" | "b" | ...` are
/// accepted however long they are (walks of the resulting deep trees have their own guard,
/// [`MAX_DEPTH`]).
///
/// Chains end at `,`, `;`, a closed `}` (other than before `else`), a JSX closing tag (`/>` or
/// `</a>`), and a statement-ending line break: one between a word other than a keyword taking an
/// operand, a literal or a closing bracket, and a word, literal, decorator or private name.
/// Strings, templates and comments are skipped; regular expressions are not recognised.
#[allow(clippy::too_many_lines)]
pub fn nesting_estimate(text: &[u8]) -> usize {
    let at = |i: usize| text.get(i).copied().unwrap_or(0);
    // Skips template text from `i` to just after the closing backquote (`true`) or a `${`.
    let skip_template = |mut i: usize| -> (usize, bool) {
        while i < text.len() {
            match text[i] {
                b'\\' => i += 2,
                b'`' => return (i + 1, true),
                b'$' if at(i + 1) == b'{' => return (i + 2, false),
                _ => i += 1,
            }
        }
        (i, true)
    };
    let mut n = Nesting::default();
    // Whether the last token is an operand (a word other than a keyword taking an operand, a
    // literal or a closing bracket), so that a line break after it may end a statement and a
    // following `+`, `-` or `!` is not a prefix operator.
    let mut operand = false;
    // Whether a line break followed an operand.
    let mut line_break = false;
    // Whether a JSX closing tag `</a>` is open.
    let mut closing_tag = false;
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        let comment = c == b'/' && matches!(at(i + 1), b'/' | b'*');
        if line_break && !c.is_ascii_whitespace() && !comment {
            // A word, literal, decorator or private name cannot continue the previous line's
            // expression.
            line_break = false;
            if is_word_byte(c) || matches!(c, b'\'' | b'"' | b'`' | b'@' | b'#') {
                n.reset();
            }
        }
        match c {
            _ if comment => i = skip_comment(text, i),
            b'\'' | b'"' => {
                i = skip_string(text, i);
                operand = true;
            }
            b'`' => {
                let (next, closed) = skip_template(i + 1);
                i = next;
                operand = closed;
                if !closed {
                    n.push(true);
                }
            }
            b'(' | b'[' | b'{' => {
                n.push(false);
                i += 1;
                operand = false;
            }
            b')' | b']' | b'}' => {
                i += 1;
                operand = true;
                if n.pop().is_some_and(|in_template| in_template) {
                    let (next, closed) = skip_template(i);
                    i = next;
                    operand = closed;
                    if !closed {
                        n.push(true);
                    }
                } else if c == b'}' && !next_word_is_else(&text[i..]) {
                    n.reset();
                }
            }
            b',' | b';' => {
                n.reset();
                i += 1;
                operand = false;
            }
            b'\n' | b'\r' => {
                line_break |= operand;
                i += 1;
            }
            c if c.is_ascii_whitespace() => i += 1,
            c if is_word_byte(c) => {
                let start = i;
                while i < text.len() && is_word_byte(text[i]) {
                    i += 1;
                }
                let word = &text[start..i];
                operand = !OPERAND_KEYWORDS.contains(&word);
                if RECURSIVE_KEYWORDS.contains(&word) {
                    n.add();
                }
            }
            // The end of a JSX closing tag returns to the loop over the enclosing element's children.
            b'/' if at(i + 1) == b'>' => {
                closing_tag = false;
                n.reset();
                i += 2;
                operand = true;
            }
            b'>' if closing_tag => {
                closing_tag = false;
                n.reset();
                i += 1;
                operand = true;
            }
            _ => {
                let len = operator_len(&text[i..]);
                let op = &text[i..i + len];
                i += len;
                closing_tag |= op == b"<" && at(i) == b'/';
                let postfix = operand && matches!(op, b"!" | b"++" | b"--");
                if !postfix && is_recursive_operator(op, operand) {
                    n.add();
                }
                operand = postfix;
            }
        }
    }
    n.max
}

/// Whether the parser handles the operator `op` by recursion; `operand` tells whether an operand
/// precedes it.
fn is_recursive_operator(op: &[u8], operand: bool) -> bool {
    match op {
        b"!" | b"~" | b"+" | b"-" | b"++" | b"--" => !operand,
        // Conditionals, labels, type annotations, exponentiation, type arguments, type assertions
        // and JSX elements.
        b"?" | b":" | b"**" | b"<" => true,
        // Comparisons; all other operators ending in `=`, and arrows, are assignments.
        b"==" | b"===" | b"!=" | b"!==" | b"<=" | b">=" => false,
        [.., b'='] | b"=>" => true,
        _ => false,
    }
}

/// The length of the operator at the start of `text`, like the scanner's longest match; 1 for any
/// other character.
fn operator_len(text: &[u8]) -> usize {
    const OPERATORS: [&[u8]; 33] = [
        b">>>=", b"===", b"!==", b"**=", b"...", b"<<=", b">>=", b">>>", b"&&=", b"||=", b"??=",
        b"=>", b"==", b"!=", b"<=", b">=", b"&&", b"||", b"??", b"?.", b"++", b"--", b"+=", b"-=",
        b"*=", b"/=", b"%=", b"&=", b"|=", b"^=", b"<<", b">>", b"**",
    ];
    OPERATORS
        .iter()
        .find(|op| text.starts_with(op))
        .map_or(1, |op| op.len())
}

/// Skips the `//` or `/*` comment at `i`, up to its line break or after its `*/`.
fn skip_comment(text: &[u8], mut i: usize) -> usize {
    if text.get(i + 1) == Some(&b'/') {
        while i < text.len() && !matches!(text[i], b'\n' | b'\r') {
            i += 1;
        }
        return i;
    }
    i += 2;
    while i < text.len() && !text[i..].starts_with(b"*/") {
        i += 1;
    }
    i + 2
}

/// Skips the string literal at `i`, up to after its closing quote or before its line break.
fn skip_string(text: &[u8], mut i: usize) -> usize {
    let quote = text[i];
    i += 1;
    while i < text.len() && !matches!(text[i], b'\n' | b'\r') && text[i] != quote {
        i += if text[i] == b'\\' { 2 } else { 1 };
    }
    i + 1
}

/// Bracket levels of [`nesting_estimate`], outermost first: whether each is a template
/// substitution, and its run.
struct Nesting {
    levels: Vec<(bool, usize)>,
    /// The number of open levels plus their runs.
    depth: usize,
    max: usize,
}

impl Default for Nesting {
    fn default() -> Self {
        Nesting {
            levels: vec![(false, 0)],
            depth: 1,
            max: 1,
        }
    }
}

impl Nesting {
    fn push(&mut self, in_template: bool) {
        self.levels.push((in_template, 0));
        self.add_depth();
    }

    /// Closes the innermost level, if it is not the outermost one, and returns whether it was a
    /// template substitution.
    fn pop(&mut self) -> Option<bool> {
        if self.levels.len() == 1 {
            return None;
        }
        let (in_template, run) = self.levels.pop()?;
        self.depth -= 1 + run;
        Some(in_template)
    }

    fn add(&mut self) {
        if let Some((_, run)) = self.levels.last_mut() {
            *run += 1;
        }
        self.add_depth();
    }

    fn reset(&mut self) {
        if let Some((_, run)) = self.levels.last_mut() {
            self.depth -= std::mem::take(run);
        }
    }

    fn add_depth(&mut self) {
        self.depth += 1;
        self.max = self.max.max(self.depth);
    }
}

/// Keywords after which an operand follows, possibly on the next line.
const OPERAND_KEYWORDS: [&[u8]; 8] = [
    b"await", b"delete", b"do", b"else", b"new", b"typeof", b"void", b"yield",
];

/// Keywords that the parser follows by recursion into a nested expression, type or statement.
const RECURSIVE_KEYWORDS: [&[u8]; 20] = [
    b"await",
    b"case",
    b"delete",
    b"do",
    b"else",
    b"extends",
    b"for",
    b"if",
    b"infer",
    b"keyof",
    b"new",
    b"readonly",
    b"return",
    b"throw",
    b"typeof",
    b"unique",
    b"void",
    b"while",
    b"with",
    b"yield",
];

fn is_word_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$' | b'\\') || c >= 0x80
}

fn next_word_is_else(rest: &[u8]) -> bool {
    let rest = rest.trim_ascii_start();
    rest.starts_with(b"else") && !rest.get(4).copied().is_some_and(is_word_byte)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_like_typescript() {
        assert_eq!(decode_source(b"\xef\xbb\xbfa\xff"), "a\u{fffd}");
        assert_eq!(
            decode_source(b"\xff\xfea\0\x3d\xd8\x00\xde\0"),
            "a\u{1f600}"
        );
        assert_eq!(decode_source(b"\xfe\xff\0a\0"), "a");
        assert_eq!(decode_source(b"\xfeb"), "\u{fffd}b");
    }

    #[test]
    fn nesting_estimate_counts_brackets_and_recursive_constructs() {
        let est = |s: &str| nesting_estimate(s.as_bytes());
        assert_eq!(est(""), 1);
        assert_eq!(est("((((1))))"), 5);
        assert_eq!(est("x = !!!!1;"), 6);
        assert_eq!(est("x = a = b = c ? d : e => f => -~g;"), 10);
        assert_eq!(est("type T<A> = keyof typeof A extends B ? C : D;"), 8);
        // Separators and closed blocks end a chain, except before `else`.
        assert_eq!(est("a = b; c = d; e(f, g, h);"), 2);
        assert_eq!(est("function f() {} function g() {} class C {}"), 2);
        assert_eq!(est("if (a) {} else if (b) {} else if (c) {}"), 7);
        // Operands, binary operators, member accesses and calls are parsed in loops.
        assert_eq!(est("x = a + b || c.d.e(f)(g)!.h ?? i == j !== k;"), 3);
        assert_eq!(est("type T = 'a' | 'b' | 'c' & D[];"), 3);
        // Strings, comments and template text are skipped, template substitutions are levels.
        assert_eq!(
            est("x = '(((\\'' + \"[[\" // {{{\n/* ((( */ + `(${ a }(`;"),
            3
        );
        assert_eq!(est("`${`${`${a}`}`}`"), 4);
        // Line breaks end a chain where they may end a statement.
        assert_eq!(est("a = 1\nb = 'c'\nd()\n"), 2);
        assert_eq!(est("x =\n!\n!\nnew\nX"), 5);
        assert_eq!(est("class C {\n@d() a = 1\n@d() #b\n}"), 3);
        // JSX closing tags end a chain, nested elements still count.
        assert_eq!(est("x = <a><b x='1' /><b>t</b><b /></a>"), 5);
        assert_eq!(est("x = <a><b><c><d /></c></b></a>"), 6);
    }

    #[test]
    fn rejects_too_deeply_nested_files_before_parsing() {
        let text = format!("x = {}1;", "!".repeat(MAX_NESTING));
        let err = with_source_file("/a.ts", text, |_| ()).unwrap_err();
        assert!(err.depth > MAX_NESTING);
        // Large files without semicolons or with many JSX siblings are not nested.
        let flat = "const a = f('x')\n".repeat(MAX_NESTING / 8);
        assert!(with_source_file("/a.ts", flat, |_| ()).is_ok());
        let svg = format!(
            "x = <svg>{}</svg>",
            "<path d='x' fill='y' />\n".repeat(MAX_NESTING / 8)
        );
        assert!(with_source_file("/a.tsx", svg, |_| ()).is_ok());
        assert_eq!(
            with_source_file("/a.ts", "x = !!1;".to_string(), |f| f
                .statements()
                .nodes()
                .len()),
            Ok(1)
        );
    }
}
