//! Native scanner for the lexical grammar in Kotlin v2.5.0's `Kotlin.flex`.

use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Token {
    pub kind: &'static str,
    pub start: usize,
    pub end: usize,
}

impl Token {
    pub fn range(&self) -> Range<usize> {
        self.start..self.end
    }

    pub fn is_trivia(&self) -> bool {
        matches!(
            self.kind,
            "WHITE_SPACE" | "EOL_COMMENT" | "SHEBANG_COMMENT" | "BLOCK_COMMENT" | "KDoc"
        )
    }
}

#[derive(Clone, Copy)]
enum Mode {
    Code,
    String { raw: bool, prefix: usize },
    Interpolation { braces: usize },
}

/// Returns raw lexer tokens, including trivia, in UTF-8 byte coordinates.
/// The Kotlin parser joins certain adjacent tokens (e.g. `?` and `.`) itself.
pub fn lex(source: &str) -> Vec<Token> {
    Scanner {
        source,
        pos: 0,
        stack: vec![Mode::Code],
        tokens: Vec::new(),
    }
    .scan()
}

struct Scanner<'a> {
    source: &'a str,
    pos: usize,
    stack: Vec<Mode>,
    tokens: Vec<Token>,
}

impl<'a> Scanner<'a> {
    fn scan(mut self) -> Vec<Token> {
        while self.pos < self.source.len() {
            match *self.stack.last().unwrap() {
                Mode::String { raw, prefix } => self.string(raw, prefix),
                Mode::Code | Mode::Interpolation { .. } => self.code(),
            }
        }
        self.tokens
    }

    fn tail(&self) -> &'a str {
        &self.source[self.pos..]
    }

    fn emit(&mut self, kind: &'static str, len: usize) {
        self.tokens.push(Token {
            kind,
            start: self.pos,
            end: self.pos + len,
        });
        self.pos += len;
    }

    fn code(&mut self) {
        let s = self.tail();
        let bytes = s.as_bytes();
        let c = s.chars().next().unwrap();
        if s.starts_with("//") || (self.pos == 0 && s.starts_with("#!")) {
            let kind = if bytes[0] == b'#' {
                "SHEBANG_COMMENT"
            } else {
                "EOL_COMMENT"
            };
            self.emit(kind, s.find('\n').unwrap_or(s.len()));
        } else if s.starts_with("/*") {
            self.block_comment();
        } else if whitespace(bytes[0]) {
            self.emit("WHITE_SPACE", prefix_len(bytes, whitespace));
        } else if c == '"' || c == '$' {
            let dollars = prefix_len(bytes, |b| b == b'$');
            if bytes.get(dollars) == Some(&b'"') {
                if dollars != 0 {
                    self.emit("INTERPOLATION_PREFIX", dollars);
                }
                let raw = self.tail().starts_with("\"\"\"");
                self.emit("OPEN_QUOTE", if raw { 3 } else { 1 });
                self.stack.push(Mode::String {
                    raw,
                    prefix: dollars.max(1),
                });
            } else if let Some(len) = identifier_len(&s[1..]) {
                self.emit("FIELD_IDENTIFIER", 1 + len);
            } else {
                // Every dollar but the last is a separate bad character. Consume
                // them in one pass so a long run doesn't entail quadratic work.
                for _ in 0..dollars.saturating_sub(1).max(1) {
                    self.emit("BAD_CHARACTER", 1);
                }
            }
        } else if bytes[0].is_ascii_digit()
            || (c == '.' && bytes.get(1).is_some_and(u8::is_ascii_digit))
        {
            let (kind, len) = number(bytes);
            self.emit(kind, len);
        } else if c == '\'' {
            let mut end = 1;
            while end < s.len() {
                match bytes[end] {
                    b'\'' => {
                        end += 1;
                        break;
                    }
                    b'\n' => break,
                    b'\\' => {
                        if let Some(n) = escape_len(&s[end..]) {
                            end += n;
                        } else {
                            end += 1;
                            break;
                        }
                    }
                    _ => end += s[end..].chars().next().unwrap().len_utf8(),
                }
            }
            self.emit("CHARACTER_LITERAL", end);
        } else if s.starts_with("as?") {
            self.emit("AS_SAFE", 3);
        } else if let Some(len) = identifier_len(s) {
            let kind = keyword(&s[..len]);
            self.emit(kind, len);
        } else if let Mode::Interpolation { braces } = self.stack.last_mut().unwrap()
            && matches!(c, '{' | '}')
        {
            if c == '{' {
                *braces += 1;
                self.emit("LBRACE", 1);
            } else if *braces == 0 {
                self.stack.pop();
                self.emit("LONG_TEMPLATE_ENTRY_END", 1);
            } else {
                *braces -= 1;
                self.emit("RBRACE", 1);
            }
        } else if c == '`' {
            // The upstream unmatched-backtick state has the ordinary code
            // rules, not the extra closing-brace rule for long templates.
            *self.stack.last_mut().unwrap() = Mode::Code;
            self.emit("BAD_CHARACTER", 1);
        } else if (s.starts_with("!in") || s.starts_with("!is"))
            && let Some(next) = s[3..].chars().next().filter(|&c| identifier_part(c))
        {
            // Kotlin.flex matches through `next`, then pushes back exactly
            // three UTF-16 code units, even if `next` is a surrogate pair.
            self.emit("EXCL", next.len_utf16());
        } else if let Some(&(text, kind)) = OPERATORS.iter().find(|(text, _)| s.starts_with(text)) {
            self.emit(kind, text.len());
        } else {
            self.emit("BAD_CHARACTER", c.len_utf8());
        }
    }

    fn block_comment(&mut self) {
        let s = self.tail();
        let doc = s.starts_with("/**") && !s.starts_with("/**/");
        let mut depth = 1;
        let mut i = if doc { 3 } else { 2 };
        let bytes = s.as_bytes();
        while i + 1 < bytes.len() {
            match (bytes[i], bytes[i + 1]) {
                (b'/', b'*') => {
                    depth += 1;
                    i += 2;
                }
                (b'*', b'/') => {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                }
                _ => i += 1,
            }
        }
        self.emit(
            if doc { "KDoc" } else { "BLOCK_COMMENT" },
            if depth == 0 { i } else { s.len() },
        );
    }

    fn string(&mut self, raw: bool, prefix: usize) {
        let s = self.tail();
        match s.as_bytes()[0] {
            b'"' => {
                let quotes = if raw {
                    prefix_len(s.as_bytes(), |b| b == b'"')
                } else {
                    1
                };
                if !raw || quotes == 3 {
                    self.emit("CLOSING_QUOTE", quotes);
                    self.stack.pop();
                } else {
                    self.emit("REGULAR_STRING_PART", quotes.saturating_sub(3).max(1));
                }
            }
            b'\n' if !raw => {
                // The normal code state consumes the line break itself.
                self.emit("DANGLING_NEWLINE", 0);
                self.stack.pop();
            }
            b'\\' if !raw => match escape_len(s) {
                Some(n) => self.emit("ESCAPE_SEQUENCE", n),
                None => self.emit("BAD_CHARACTER", 1),
            },
            b'\\' | b'\n' => self.emit("REGULAR_STRING_PART", 1),
            b'$' => {
                let dollars = prefix_len(s.as_bytes(), |b| b == b'$');
                let following = &s[dollars..];
                let long = following.starts_with('{');
                let short = identifier_len(following);
                if dollars < prefix || (!long && short.is_none()) {
                    self.emit("REGULAR_STRING_PART", dollars);
                } else if dollars > prefix {
                    self.emit("REGULAR_STRING_PART", dollars - prefix);
                } else if long {
                    self.emit("LONG_TEMPLATE_ENTRY_START", dollars + 1);
                    self.stack.push(Mode::Interpolation { braces: 0 });
                } else {
                    let len = short.unwrap();
                    self.emit("SHORT_TEMPLATE_ENTRY_START", dollars);
                    let kind = if &following[..len] == "this" {
                        "this"
                    } else {
                        "IDENTIFIER"
                    };
                    self.emit(kind, len);
                }
            }
            _ => self.emit(
                "REGULAR_STRING_PART",
                s.find(['\\', '"', '\n', '$']).unwrap_or(s.len()),
            ),
        }
    }
}

fn whitespace(b: u8) -> bool {
    matches!(b, b' ' | b'\n' | b'\t' | 0x0c)
}

fn prefix_len(bytes: &[u8], f: impl Fn(u8) -> bool) -> usize {
    bytes.iter().position(|&b| !f(b)).unwrap_or(bytes.len())
}

fn identifier_len(s: &str) -> Option<usize> {
    let c = s.chars().next()?;
    if c == '`' {
        let end = 1 + s[1..].find(['`', '\n'])?;
        (end > 1 && s.as_bytes()[end] == b'`').then_some(end + 1)
    } else if identifier_start(c) {
        let remaining = &s[c.len_utf8()..];
        Some(
            c.len_utf8()
                + remaining
                    .find(|c| !identifier_part(c))
                    .unwrap_or(remaining.len()),
        )
    } else {
        None
    }
}

fn identifier_start(c: char) -> bool {
    c == '_' || c.is_ascii_alphabetic() || (!c.is_ascii() && in_ranges(c, LETTER))
}

fn identifier_part(c: char) -> bool {
    identifier_start(c) || c.is_ascii_digit() || (!c.is_ascii() && in_ranges(c, DIGIT))
}

fn in_ranges(c: char, bounds: &[u32]) -> bool {
    bounds.partition_point(|&b| b <= c as u32) % 2 == 1
}

fn escape_len(s: &str) -> Option<usize> {
    let c = s[1..].chars().next()?;
    if c == '\n' {
        None
    } else if c == 'u'
        && s.as_bytes()
            .get(2..6)
            .is_some_and(|s| s.iter().all(u8::is_ascii_hexdigit))
    {
        Some(6)
    } else {
        Some(1 + c.len_utf8())
    }
}

fn number(s: &[u8]) -> (&'static str, usize) {
    let digits = |b: u8| b.is_ascii_digit() || b == b'_';
    let mut i;
    if s.starts_with(b"0x") || s.starts_with(b"0X") {
        i = 2 + prefix_len(&s[2..], |b| b.is_ascii_hexdigit() || b == b'_');
    } else if s.starts_with(b"0b") || s.starts_with(b"0B") {
        // Even non-binary decimal digits belong to the token; the compiler
        // diagnoses the invalid constant after lexing.
        i = 2 + prefix_len(&s[2..], digits);
    } else {
        i = prefix_len(s, digits);
        let mut float = false;
        if s.get(i) == Some(&b'.') && s.get(i + 1).is_some_and(u8::is_ascii_digit) {
            i += 1;
            i += prefix_len(&s[i..], digits);
            float = true;
        }
        if matches!(s.get(i), Some(b'e' | b'E')) {
            i += 1;
            if matches!(s.get(i), Some(b'+' | b'-')) {
                i += 1;
            }
            i += prefix_len(&s[i..], digits);
            float = true;
        }
        if matches!(s.get(i), Some(b'f' | b'F')) {
            i += 1;
            float = true;
        }
        if float {
            return ("FLOAT_CONSTANT", i);
        }
    }
    if matches!(s.get(i), Some(b'u' | b'U')) {
        i += 1;
    }
    if matches!(s.get(i), Some(b'l' | b'L')) {
        i += 1;
    }
    ("INTEGER_LITERAL", i)
}

pub(super) fn keyword(s: &str) -> &'static str {
    const KEYWORDS: &[&str] = &[
        "as",
        "break",
        "class",
        "continue",
        "do",
        "else",
        "false",
        "for",
        "fun",
        "if",
        "in",
        "interface",
        "is",
        "null",
        "object",
        "package",
        "return",
        "super",
        "this",
        "throw",
        "true",
        "try",
        "typealias",
        "typeof",
        "val",
        "var",
        "when",
        "while",
    ];
    KEYWORDS
        .binary_search(&s)
        .map_or("IDENTIFIER", |i| KEYWORDS[i])
}

// Longest spelling first when one spelling is a prefix of another.
#[rustfmt::skip]
const OPERATORS: &[(&str, &str)] = &[
    ("...", "RESERVED"), ("===", "EQEQEQ"), ("!==", "EXCLEQEQEQ"), ("!in", "NOT_IN"),
    ("!is", "NOT_IS"), ("..<", "RANGE_UNTIL"), ("++", "PLUSPLUS"), ("--", "MINUSMINUS"),
    ("<=", "LTEQ"), (">=", "GTEQ"), ("==", "EQEQ"), ("!=", "EXCLEQ"),
    ("&&", "ANDAND"), ("||", "OROR"), ("*=", "MULTEQ"), ("/=", "DIVEQ"),
    ("%=", "PERCEQ"), ("+=", "PLUSEQ"), ("-=", "MINUSEQ"), ("->", "ARROW"),
    ("=>", "DOUBLE_ARROW"), ("..", "RANGE"), ("::", "COLONCOLON"), (";;", "DOUBLE_SEMICOLON"),
    ("[", "LBRACKET"), ("]", "RBRACKET"), ("{", "LBRACE"), ("}", "RBRACE"),
    ("(", "LPAR"), (")", "RPAR"), (".", "DOT"), ("*", "MUL"), ("+", "PLUS"),
    ("-", "MINUS"), ("!", "EXCL"), ("/", "DIV"), ("%", "PERC"), ("<", "LT"),
    (">", "GT"), ("?", "QUEST"), (":", "COLON"), (";", "SEMICOLON"), ("=", "EQ"),
    (",", "COMMA"), ("#", "HASH"), ("@", "AT"), ("&", "AND"), ("|", "OR"),
];

// Non-ASCII Unicode Letter and Decimal_Number range boundaries from the character
// classes of Kotlin v2.5.0's generated _JetLexer.java. Keeping the boundaries
// here avoids silently changing Kotlin identifiers when rustc updates its Unicode data.
#[rustfmt::skip]
const LETTER: &[u32] = &[
    0xaa, 0xab, 0xb5, 0xb6, 0xba, 0xbb, 0xc0, 0xd7, 0xd8, 0xf7, 0xf8, 0x2c2, 0x2c6, 0x2d2, 0x2e0,
    0x2e5, 0x2ec, 0x2ed, 0x2ee, 0x2ef, 0x370, 0x375, 0x376, 0x378, 0x37a, 0x37e, 0x37f, 0x380,
    0x386, 0x387, 0x388, 0x38b, 0x38c, 0x38d, 0x38e, 0x3a2, 0x3a3, 0x3f6, 0x3f7, 0x482, 0x48a,
    0x530, 0x531, 0x557, 0x559, 0x55a, 0x560, 0x589, 0x5d0, 0x5eb, 0x5ef, 0x5f3, 0x620, 0x64b,
    0x66e, 0x670, 0x671, 0x6d4, 0x6d5, 0x6d6, 0x6e5, 0x6e7, 0x6ee, 0x6f0, 0x6fa, 0x6fd, 0x6ff,
    0x700, 0x710, 0x711, 0x712, 0x730, 0x74d, 0x7a6, 0x7b1, 0x7b2, 0x7ca, 0x7eb, 0x7f4, 0x7f6,
    0x7fa, 0x7fb, 0x800, 0x816, 0x81a, 0x81b, 0x824, 0x825, 0x828, 0x829, 0x840, 0x859, 0x860,
    0x86b, 0x8a0, 0x8b5, 0x8b6, 0x8be, 0x904, 0x93a, 0x93d, 0x93e, 0x950, 0x951, 0x958, 0x962,
    0x971, 0x981, 0x985, 0x98d, 0x98f, 0x991, 0x993, 0x9a9, 0x9aa, 0x9b1, 0x9b2, 0x9b3, 0x9b6,
    0x9ba, 0x9bd, 0x9be, 0x9ce, 0x9cf, 0x9dc, 0x9de, 0x9df, 0x9e2, 0x9f0, 0x9f2, 0x9fc, 0x9fd,
    0xa05, 0xa0b, 0xa0f, 0xa11, 0xa13, 0xa29, 0xa2a, 0xa31, 0xa32, 0xa34, 0xa35, 0xa37, 0xa38,
    0xa3a, 0xa59, 0xa5d, 0xa5e, 0xa5f, 0xa72, 0xa75, 0xa85, 0xa8e, 0xa8f, 0xa92, 0xa93, 0xaa9,
    0xaaa, 0xab1, 0xab2, 0xab4, 0xab5, 0xaba, 0xabd, 0xabe, 0xad0, 0xad1, 0xae0, 0xae2, 0xaf9,
    0xafa, 0xb05, 0xb0d, 0xb0f, 0xb11, 0xb13, 0xb29, 0xb2a, 0xb31, 0xb32, 0xb34, 0xb35, 0xb3a,
    0xb3d, 0xb3e, 0xb5c, 0xb5e, 0xb5f, 0xb62, 0xb71, 0xb72, 0xb83, 0xb84, 0xb85, 0xb8b, 0xb8e,
    0xb91, 0xb92, 0xb96, 0xb99, 0xb9b, 0xb9c, 0xb9d, 0xb9e, 0xba0, 0xba3, 0xba5, 0xba8, 0xbab,
    0xbae, 0xbba, 0xbd0, 0xbd1, 0xc05, 0xc0d, 0xc0e, 0xc11, 0xc12, 0xc29, 0xc2a, 0xc3a, 0xc3d,
    0xc3e, 0xc58, 0xc5b, 0xc60, 0xc62, 0xc80, 0xc81, 0xc85, 0xc8d, 0xc8e, 0xc91, 0xc92, 0xca9,
    0xcaa, 0xcb4, 0xcb5, 0xcba, 0xcbd, 0xcbe, 0xcde, 0xcdf, 0xce0, 0xce2, 0xcf1, 0xcf3, 0xd05,
    0xd0d, 0xd0e, 0xd11, 0xd12, 0xd3b, 0xd3d, 0xd3e, 0xd4e, 0xd4f, 0xd54, 0xd57, 0xd5f, 0xd62,
    0xd7a, 0xd80, 0xd85, 0xd97, 0xd9a, 0xdb2, 0xdb3, 0xdbc, 0xdbd, 0xdbe, 0xdc0, 0xdc7, 0xe01,
    0xe31, 0xe32, 0xe34, 0xe40, 0xe47, 0xe81, 0xe83, 0xe84, 0xe85, 0xe86, 0xe8b, 0xe8c, 0xea4,
    0xea5, 0xea6, 0xea7, 0xeb1, 0xeb2, 0xeb4, 0xebd, 0xebe, 0xec0, 0xec5, 0xec6, 0xec7, 0xedc,
    0xee0, 0xf00, 0xf01, 0xf40, 0xf48, 0xf49, 0xf6d, 0xf88, 0xf8d, 0x1000, 0x102b, 0x103f, 0x1040,
    0x1050, 0x1056, 0x105a, 0x105e, 0x1061, 0x1062, 0x1065, 0x1067, 0x106e, 0x1071, 0x1075, 0x1082,
    0x108e, 0x108f, 0x10a0, 0x10c6, 0x10c7, 0x10c8, 0x10cd, 0x10ce, 0x10d0, 0x10fb, 0x10fc, 0x1249,
    0x124a, 0x124e, 0x1250, 0x1257, 0x1258, 0x1259, 0x125a, 0x125e, 0x1260, 0x1289, 0x128a, 0x128e,
    0x1290, 0x12b1, 0x12b2, 0x12b6, 0x12b8, 0x12bf, 0x12c0, 0x12c1, 0x12c2, 0x12c6, 0x12c8, 0x12d7,
    0x12d8, 0x1311, 0x1312, 0x1316, 0x1318, 0x135b, 0x1380, 0x1390, 0x13a0, 0x13f6, 0x13f8, 0x13fe,
    0x1401, 0x166d, 0x166f, 0x1680, 0x1681, 0x169b, 0x16a0, 0x16eb, 0x16f1, 0x16f9, 0x1700, 0x170d,
    0x170e, 0x1712, 0x1720, 0x1732, 0x1740, 0x1752, 0x1760, 0x176d, 0x176e, 0x1771, 0x1780, 0x17b4,
    0x17d7, 0x17d8, 0x17dc, 0x17dd, 0x1820, 0x1879, 0x1880, 0x1885, 0x1887, 0x18a9, 0x18aa, 0x18ab,
    0x18b0, 0x18f6, 0x1900, 0x191f, 0x1950, 0x196e, 0x1970, 0x1975, 0x1980, 0x19ac, 0x19b0, 0x19ca,
    0x1a00, 0x1a17, 0x1a20, 0x1a55, 0x1aa7, 0x1aa8, 0x1b05, 0x1b34, 0x1b45, 0x1b4c, 0x1b83, 0x1ba1,
    0x1bae, 0x1bb0, 0x1bba, 0x1be6, 0x1c00, 0x1c24, 0x1c4d, 0x1c50, 0x1c5a, 0x1c7e, 0x1c80, 0x1c89,
    0x1c90, 0x1cbb, 0x1cbd, 0x1cc0, 0x1ce9, 0x1ced, 0x1cee, 0x1cf4, 0x1cf5, 0x1cf7, 0x1cfa, 0x1cfb,
    0x1d00, 0x1dc0, 0x1e00, 0x1f16, 0x1f18, 0x1f1e, 0x1f20, 0x1f46, 0x1f48, 0x1f4e, 0x1f50, 0x1f58,
    0x1f59, 0x1f5a, 0x1f5b, 0x1f5c, 0x1f5d, 0x1f5e, 0x1f5f, 0x1f7e, 0x1f80, 0x1fb5, 0x1fb6, 0x1fbd,
    0x1fbe, 0x1fbf, 0x1fc2, 0x1fc5, 0x1fc6, 0x1fcd, 0x1fd0, 0x1fd4, 0x1fd6, 0x1fdc, 0x1fe0, 0x1fed,
    0x1ff2, 0x1ff5, 0x1ff6, 0x1ffd, 0x2071, 0x2072, 0x207f, 0x2080, 0x2090, 0x209d, 0x2102, 0x2103,
    0x2107, 0x2108, 0x210a, 0x2114, 0x2115, 0x2116, 0x2119, 0x211e, 0x2124, 0x2125, 0x2126, 0x2127,
    0x2128, 0x2129, 0x212a, 0x212e, 0x212f, 0x213a, 0x213c, 0x2140, 0x2145, 0x214a, 0x214e, 0x214f,
    0x2183, 0x2185, 0x2c00, 0x2c2f, 0x2c30, 0x2c5f, 0x2c60, 0x2ce5, 0x2ceb, 0x2cef, 0x2cf2, 0x2cf4,
    0x2d00, 0x2d26, 0x2d27, 0x2d28, 0x2d2d, 0x2d2e, 0x2d30, 0x2d68, 0x2d6f, 0x2d70, 0x2d80, 0x2d97,
    0x2da0, 0x2da7, 0x2da8, 0x2daf, 0x2db0, 0x2db7, 0x2db8, 0x2dbf, 0x2dc0, 0x2dc7, 0x2dc8, 0x2dcf,
    0x2dd0, 0x2dd7, 0x2dd8, 0x2ddf, 0x2e2f, 0x2e30, 0x3005, 0x3007, 0x3031, 0x3036, 0x303b, 0x303d,
    0x3041, 0x3097, 0x309d, 0x30a0, 0x30a1, 0x30fb, 0x30fc, 0x3100, 0x3105, 0x3130, 0x3131, 0x318f,
    0x31a0, 0x31bb, 0x31f0, 0x3200, 0x3400, 0x4db6, 0x4e00, 0x9ff0, 0xa000, 0xa48d, 0xa4d0, 0xa4fe,
    0xa500, 0xa60d, 0xa610, 0xa620, 0xa62a, 0xa62c, 0xa640, 0xa66f, 0xa67f, 0xa69e, 0xa6a0, 0xa6e6,
    0xa717, 0xa720, 0xa722, 0xa789, 0xa78b, 0xa7c0, 0xa7c2, 0xa7c7, 0xa7f7, 0xa802, 0xa803, 0xa806,
    0xa807, 0xa80b, 0xa80c, 0xa823, 0xa840, 0xa874, 0xa882, 0xa8b4, 0xa8f2, 0xa8f8, 0xa8fb, 0xa8fc,
    0xa8fd, 0xa8ff, 0xa90a, 0xa926, 0xa930, 0xa947, 0xa960, 0xa97d, 0xa984, 0xa9b3, 0xa9cf, 0xa9d0,
    0xa9e0, 0xa9e5, 0xa9e6, 0xa9f0, 0xa9fa, 0xa9ff, 0xaa00, 0xaa29, 0xaa40, 0xaa43, 0xaa44, 0xaa4c,
    0xaa60, 0xaa77, 0xaa7a, 0xaa7b, 0xaa7e, 0xaab0, 0xaab1, 0xaab2, 0xaab5, 0xaab7, 0xaab9, 0xaabe,
    0xaac0, 0xaac1, 0xaac2, 0xaac3, 0xaadb, 0xaade, 0xaae0, 0xaaeb, 0xaaf2, 0xaaf5, 0xab01, 0xab07,
    0xab09, 0xab0f, 0xab11, 0xab17, 0xab20, 0xab27, 0xab28, 0xab2f, 0xab30, 0xab5b, 0xab5c, 0xab68,
    0xab70, 0xabe3, 0xac00, 0xd7a4, 0xd7b0, 0xd7c7, 0xd7cb, 0xd7fc, 0xf900, 0xfa6e, 0xfa70, 0xfada,
    0xfb00, 0xfb07, 0xfb13, 0xfb18, 0xfb1d, 0xfb1e, 0xfb1f, 0xfb29, 0xfb2a, 0xfb37, 0xfb38, 0xfb3d,
    0xfb3e, 0xfb3f, 0xfb40, 0xfb42, 0xfb43, 0xfb45, 0xfb46, 0xfbb2, 0xfbd3, 0xfd3e, 0xfd50, 0xfd90,
    0xfd92, 0xfdc8, 0xfdf0, 0xfdfc, 0xfe70, 0xfe75, 0xfe76, 0xfefd, 0xff21, 0xff3b, 0xff41, 0xff5b,
    0xff66, 0xffbf, 0xffc2, 0xffc8, 0xffca, 0xffd0, 0xffd2, 0xffd8, 0xffda, 0xffdd, 0x10000,
    0x1000c, 0x1000d, 0x10027, 0x10028, 0x1003b, 0x1003c, 0x1003e, 0x1003f, 0x1004e, 0x10050,
    0x1005e, 0x10080, 0x100fb, 0x10280, 0x1029d, 0x102a0, 0x102d1, 0x10300, 0x10320, 0x1032d,
    0x10341, 0x10342, 0x1034a, 0x10350, 0x10376, 0x10380, 0x1039e, 0x103a0, 0x103c4, 0x103c8,
    0x103d0, 0x10400, 0x1049e, 0x104b0, 0x104d4, 0x104d8, 0x104fc, 0x10500, 0x10528, 0x10530,
    0x10564, 0x10600, 0x10737, 0x10740, 0x10756, 0x10760, 0x10768, 0x10800, 0x10806, 0x10808,
    0x10809, 0x1080a, 0x10836, 0x10837, 0x10839, 0x1083c, 0x1083d, 0x1083f, 0x10856, 0x10860,
    0x10877, 0x10880, 0x1089f, 0x108e0, 0x108f3, 0x108f4, 0x108f6, 0x10900, 0x10916, 0x10920,
    0x1093a, 0x10980, 0x109b8, 0x109be, 0x109c0, 0x10a00, 0x10a01, 0x10a10, 0x10a14, 0x10a15,
    0x10a18, 0x10a19, 0x10a36, 0x10a60, 0x10a7d, 0x10a80, 0x10a9d, 0x10ac0, 0x10ac8, 0x10ac9,
    0x10ae5, 0x10b00, 0x10b36, 0x10b40, 0x10b56, 0x10b60, 0x10b73, 0x10b80, 0x10b92, 0x10c00,
    0x10c49, 0x10c80, 0x10cb3, 0x10cc0, 0x10cf3, 0x10d00, 0x10d24, 0x10f00, 0x10f1d, 0x10f27,
    0x10f28, 0x10f30, 0x10f46, 0x10fe0, 0x10ff7, 0x11003, 0x11038, 0x11083, 0x110b0, 0x110d0,
    0x110e9, 0x11103, 0x11127, 0x11144, 0x11145, 0x11150, 0x11173, 0x11176, 0x11177, 0x11183,
    0x111b3, 0x111c1, 0x111c5, 0x111da, 0x111db, 0x111dc, 0x111dd, 0x11200, 0x11212, 0x11213,
    0x1122c, 0x11280, 0x11287, 0x11288, 0x11289, 0x1128a, 0x1128e, 0x1128f, 0x1129e, 0x1129f,
    0x112a9, 0x112b0, 0x112df, 0x11305, 0x1130d, 0x1130f, 0x11311, 0x11313, 0x11329, 0x1132a,
    0x11331, 0x11332, 0x11334, 0x11335, 0x1133a, 0x1133d, 0x1133e, 0x11350, 0x11351, 0x1135d,
    0x11362, 0x11400, 0x11435, 0x11447, 0x1144b, 0x1145f, 0x11460, 0x11480, 0x114b0, 0x114c4,
    0x114c6, 0x114c7, 0x114c8, 0x11580, 0x115af, 0x115d8, 0x115dc, 0x11600, 0x11630, 0x11644,
    0x11645, 0x11680, 0x116ab, 0x116b8, 0x116b9, 0x11700, 0x1171b, 0x11800, 0x1182c, 0x118a0,
    0x118e0, 0x118ff, 0x11900, 0x119a0, 0x119a8, 0x119aa, 0x119d1, 0x119e1, 0x119e2, 0x119e3,
    0x119e4, 0x11a00, 0x11a01, 0x11a0b, 0x11a33, 0x11a3a, 0x11a3b, 0x11a50, 0x11a51, 0x11a5c,
    0x11a8a, 0x11a9d, 0x11a9e, 0x11ac0, 0x11af9, 0x11c00, 0x11c09, 0x11c0a, 0x11c2f, 0x11c40,
    0x11c41, 0x11c72, 0x11c90, 0x11d00, 0x11d07, 0x11d08, 0x11d0a, 0x11d0b, 0x11d31, 0x11d46,
    0x11d47, 0x11d60, 0x11d66, 0x11d67, 0x11d69, 0x11d6a, 0x11d8a, 0x11d98, 0x11d99, 0x11ee0,
    0x11ef3, 0x12000, 0x1239a, 0x12480, 0x12544, 0x13000, 0x1342f, 0x14400, 0x14647, 0x16800,
    0x16a39, 0x16a40, 0x16a5f, 0x16ad0, 0x16aee, 0x16b00, 0x16b30, 0x16b40, 0x16b44, 0x16b63,
    0x16b78, 0x16b7d, 0x16b90, 0x16e40, 0x16e80, 0x16f00, 0x16f4b, 0x16f50, 0x16f51, 0x16f93,
    0x16fa0, 0x16fe0, 0x16fe2, 0x16fe3, 0x16fe4, 0x17000, 0x187f8, 0x18800, 0x18af3, 0x1b000,
    0x1b11f, 0x1b150, 0x1b153, 0x1b164, 0x1b168, 0x1b170, 0x1b2fc, 0x1bc00, 0x1bc6b, 0x1bc70,
    0x1bc7d, 0x1bc80, 0x1bc89, 0x1bc90, 0x1bc9a, 0x1d400, 0x1d455, 0x1d456, 0x1d49d, 0x1d49e,
    0x1d4a0, 0x1d4a2, 0x1d4a3, 0x1d4a5, 0x1d4a7, 0x1d4a9, 0x1d4ad, 0x1d4ae, 0x1d4ba, 0x1d4bb,
    0x1d4bc, 0x1d4bd, 0x1d4c4, 0x1d4c5, 0x1d506, 0x1d507, 0x1d50b, 0x1d50d, 0x1d515, 0x1d516,
    0x1d51d, 0x1d51e, 0x1d53a, 0x1d53b, 0x1d53f, 0x1d540, 0x1d545, 0x1d546, 0x1d547, 0x1d54a,
    0x1d551, 0x1d552, 0x1d6a6, 0x1d6a8, 0x1d6c1, 0x1d6c2, 0x1d6db, 0x1d6dc, 0x1d6fb, 0x1d6fc,
    0x1d715, 0x1d716, 0x1d735, 0x1d736, 0x1d74f, 0x1d750, 0x1d76f, 0x1d770, 0x1d789, 0x1d78a,
    0x1d7a9, 0x1d7aa, 0x1d7c3, 0x1d7c4, 0x1d7cc, 0x1e100, 0x1e12d, 0x1e137, 0x1e13e, 0x1e14e,
    0x1e14f, 0x1e2c0, 0x1e2ec, 0x1e800, 0x1e8c5, 0x1e900, 0x1e944, 0x1e94b, 0x1e94c, 0x1ee00,
    0x1ee04, 0x1ee05, 0x1ee20, 0x1ee21, 0x1ee23, 0x1ee24, 0x1ee25, 0x1ee27, 0x1ee28, 0x1ee29,
    0x1ee33, 0x1ee34, 0x1ee38, 0x1ee39, 0x1ee3a, 0x1ee3b, 0x1ee3c, 0x1ee42, 0x1ee43, 0x1ee47,
    0x1ee48, 0x1ee49, 0x1ee4a, 0x1ee4b, 0x1ee4c, 0x1ee4d, 0x1ee50, 0x1ee51, 0x1ee53, 0x1ee54,
    0x1ee55, 0x1ee57, 0x1ee58, 0x1ee59, 0x1ee5a, 0x1ee5b, 0x1ee5c, 0x1ee5d, 0x1ee5e, 0x1ee5f,
    0x1ee60, 0x1ee61, 0x1ee63, 0x1ee64, 0x1ee65, 0x1ee67, 0x1ee6b, 0x1ee6c, 0x1ee73, 0x1ee74,
    0x1ee78, 0x1ee79, 0x1ee7d, 0x1ee7e, 0x1ee7f, 0x1ee80, 0x1ee8a, 0x1ee8b, 0x1ee9c, 0x1eea1,
    0x1eea4, 0x1eea5, 0x1eeaa, 0x1eeab, 0x1eebc, 0x20000, 0x2a6d7, 0x2a700, 0x2b735, 0x2b740,
    0x2b81e, 0x2b820, 0x2cea2, 0x2ceb0, 0x2ebe1, 0x2f800, 0x2fa1e,
];
#[rustfmt::skip]
const DIGIT: &[u32] = &[
    0x660, 0x66a, 0x6f0, 0x6fa, 0x7c0, 0x7ca, 0x966, 0x970, 0x9e6, 0x9f0, 0xa66, 0xa70, 0xae6,
    0xaf0, 0xb66, 0xb70, 0xbe6, 0xbf0, 0xc66, 0xc70, 0xce6, 0xcf0, 0xd66, 0xd70, 0xde6, 0xdf0,
    0xe50, 0xe5a, 0xed0, 0xeda, 0xf20, 0xf2a, 0x1040, 0x104a, 0x1090, 0x109a, 0x17e0, 0x17ea,
    0x1810, 0x181a, 0x1946, 0x1950, 0x19d0, 0x19da, 0x1a80, 0x1a8a, 0x1a90, 0x1a9a, 0x1b50, 0x1b5a,
    0x1bb0, 0x1bba, 0x1c40, 0x1c4a, 0x1c50, 0x1c5a, 0xa620, 0xa62a, 0xa8d0, 0xa8da, 0xa900, 0xa90a,
    0xa9d0, 0xa9da, 0xa9f0, 0xa9fa, 0xaa50, 0xaa5a, 0xabf0, 0xabfa, 0xff10, 0xff1a, 0x104a0,
    0x104aa, 0x10d30, 0x10d3a, 0x11066, 0x11070, 0x110f0, 0x110fa, 0x11136, 0x11140, 0x111d0,
    0x111da, 0x112f0, 0x112fa, 0x11450, 0x1145a, 0x114d0, 0x114da, 0x11650, 0x1165a, 0x116c0,
    0x116ca, 0x11730, 0x1173a, 0x118e0, 0x118ea, 0x11c50, 0x11c5a, 0x11d50, 0x11d5a, 0x11da0,
    0x11daa, 0x16a60, 0x16a6a, 0x16b50, 0x16b5a, 0x1d7ce, 0x1d800, 0x1e140, 0x1e14a, 0x1e2f0,
    0x1e2fa, 0x1e950, 0x1e95a,
];

#[cfg(test)]
mod tests {
    use super::*;

    fn check(source: &str, expected: &[(&str, &str)]) {
        let tokens = lex(source);
        let mut end = 0;
        let actual: Vec<_> = tokens
            .iter()
            .filter_map(|t| {
                assert_eq!(t.start, end);
                end = t.end;
                (t.kind != "WHITE_SPACE").then(|| (t.kind, &source[t.range()]))
            })
            .collect();
        assert_eq!(end, source.len());
        assert_eq!(actual, expected);
    }

    #[test]
    fn interpolation_states_restore_the_enclosing_string() {
        check(
            r#"$$"a $x $$$this $${ { "$true" } }""#,
            &[
                ("INTERPOLATION_PREFIX", "$$"),
                ("OPEN_QUOTE", "\""),
                ("REGULAR_STRING_PART", "a "),
                ("REGULAR_STRING_PART", "$"),
                ("REGULAR_STRING_PART", "x "),
                ("REGULAR_STRING_PART", "$"),
                ("SHORT_TEMPLATE_ENTRY_START", "$$"),
                ("this", "this"),
                ("REGULAR_STRING_PART", " "),
                ("LONG_TEMPLATE_ENTRY_START", "$${"),
                ("LBRACE", "{"),
                ("OPEN_QUOTE", "\""),
                ("SHORT_TEMPLATE_ENTRY_START", "$"),
                ("IDENTIFIER", "true"),
                ("CLOSING_QUOTE", "\""),
                ("RBRACE", "}"),
                ("LONG_TEMPLATE_ENTRY_END", "}"),
                ("CLOSING_QUOTE", "\""),
            ],
        );
    }

    #[test]
    fn quotes_escapes_and_unterminated_strings() {
        check(
            "\"\"\"\\雪\n\"\"\"\" \"a\\u0041\\q\nb",
            &[
                ("OPEN_QUOTE", "\"\"\""),
                ("REGULAR_STRING_PART", "\\"),
                ("REGULAR_STRING_PART", "雪"),
                ("REGULAR_STRING_PART", "\n"),
                ("REGULAR_STRING_PART", "\""),
                ("CLOSING_QUOTE", "\"\"\""),
                ("OPEN_QUOTE", "\""),
                ("REGULAR_STRING_PART", "a"),
                ("ESCAPE_SEQUENCE", "\\u0041"),
                ("ESCAPE_SEQUENCE", "\\q"),
                ("DANGLING_NEWLINE", ""),
                ("IDENTIFIER", "b"),
            ],
        );
    }

    #[test]
    fn numeric_tokens_and_overlapping_operators() {
        check(
            "1..2 3..<4 .5e+ 0x_fUL 0b92u 9f 1.x !inside !in as? ?: !!",
            &[
                ("INTEGER_LITERAL", "1"),
                ("RANGE", ".."),
                ("INTEGER_LITERAL", "2"),
                ("INTEGER_LITERAL", "3"),
                ("RANGE_UNTIL", "..<"),
                ("INTEGER_LITERAL", "4"),
                ("FLOAT_CONSTANT", ".5e+"),
                ("INTEGER_LITERAL", "0x_fUL"),
                ("INTEGER_LITERAL", "0b92u"),
                ("FLOAT_CONSTANT", "9f"),
                ("INTEGER_LITERAL", "1"),
                ("DOT", "."),
                ("IDENTIFIER", "x"),
                ("EXCL", "!"),
                ("IDENTIFIER", "inside"),
                ("NOT_IN", "!in"),
                ("AS_SAFE", "as?"),
                ("QUEST", "?"),
                ("COLON", ":"),
                ("EXCL", "!"),
                ("EXCL", "!"),
            ],
        );
    }

    #[test]
    fn comments_and_unicode_identifiers() {
        check(
            "#!kotlin\n/**/ /** a /* b */ c */ val 𐐀٣ = $`🥔` /* unfinished",
            &[
                ("SHEBANG_COMMENT", "#!kotlin"),
                ("BLOCK_COMMENT", "/**/"),
                ("KDoc", "/** a /* b */ c */"),
                ("val", "val"),
                ("IDENTIFIER", "𐐀٣"),
                ("EQ", "="),
                ("FIELD_IDENTIFIER", "$`🥔`"),
                ("BLOCK_COMMENT", "/* unfinished"),
            ],
        );
        check("!in𐐀", &[("EXCL", "!i"), ("IDENTIFIER", "n𐐀")]);
    }
}
