//! Parser for ECMAScript 2018 regular expressions, plus the `v`-flag (ECMAScript 2024) features
//! the Java original supports.
//!
//! Port of `com.semmle.js.parser.RegExpParser`. The parser works on UTF-16 code units so that
//! offsets, surrogate handling and error positions match the Java original exactly.

use codeql_js_ast::regexp::{
    BackReference, CharacterClass, CharacterClassEscape, CharacterClassRange, Error, ErrorCode,
    EscapeSequence, Group, Location, NamedBackReference, Quantifier, Range, RegExpTerm, TermKind,
    UnicodePropertyEscape,
};

use codeql_js_java::chars::is_java_identifier_part;
use codeql_js_java::exception::STACK_OVERFLOW;

/// The maximum nesting depth of groups and lookarounds.
///
/// Deeper patterns fail with [`StackOverflow`], as the Java parser does at a depth that depends on
/// the JVM's state: with `-Xss16m`, it was measured at up to about 78,000 nested groups and 88,000
/// nested lookarounds. Parsing needs no call stack per level, so the guard leaves a generous margin
/// (twice Java's deepest run) for that variation.
pub const MAX_DEPTH: usize = 180_000;

/// The maximum nesting depth of `v`-flag character classes; Java managed up to about 174,000.
pub const MAX_CLASS_DEPTH: usize = 350_000;

/// Java's `StackOverflowError` for patterns nested deeper than [`MAX_DEPTH`] or
/// [`MAX_CLASS_DEPTH`]; the extractor reports it as an internal error for the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StackOverflow;

impl std::fmt::Display for StackOverflow {
    /// Formats the error as Java's `Throwable#toString`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(STACK_OVERFLOW)
    }
}

impl std::error::Error for StackOverflow {}

/// The result of a parse.
///
/// Port of `com.semmle.js.parser.RegExpParser.Result`.
pub struct ParseResult {
    /// The root of the parsed syntax tree.
    pub ast: RegExpTerm,
    /// The errors encountered during parsing, in the order Java reports them.
    pub errors: Vec<Error>,
}

/// Parses `src` as a regular expression with the given flags (e.g. `"gu"`, or `"/gu"` as the
/// extractor passes them; only `u` and `v` matter).
///
/// Port of `com.semmle.js.parser.RegExpParser#parse(String, String)`.
pub fn parse(src: &str, flags: &str) -> Result<ParseResult, StackOverflow> {
    let src: Vec<u16> = src.encode_utf16().collect();
    parse_utf16(&src, flags)
}

/// Like [`parse`], for a pattern given as UTF-16 code units (which may include unpaired
/// surrogates, e.g. from the value of a string literal).
pub fn parse_utf16(src: &[u16], flags: &str) -> Result<ParseResult, StackOverflow> {
    let mut parser = Parser {
        src,
        pos: 0,
        errors: Vec::new(),
        backrefs: Vec::new(),
        maxbackref: 0,
        v_flag: flags.contains('v'),
        u_flag: flags.contains('u'),
    };
    let ast = parser.parse_pattern()?;
    for (value, start, end) in std::mem::take(&mut parser.backrefs) {
        if value > i64::from(parser.maxbackref) {
            parser.error_range(ErrorCode::InvalidBackref, start, end);
        }
    }
    Ok(ParseResult {
        ast,
        errors: parser.errors,
    })
}

/// The characters that end a run of constant characters in `parseAtom`.
const SPECIAL_CHARS: &[u8] = b"^$\\.*+?()[]{}|";

/// Port of the `RegExpParser.CharacterClassType` enum.
#[derive(Clone, Copy)]
enum CharacterClassType {
    Standard,
    Intersection,
    Subtraction,
}

/// What a disjunction is parsed for, with what is needed to finish that construct.
enum Opener {
    Pattern,
    /// The operand of a lookaround starting at `loc`.
    Lookaround {
        loc: Location,
        kind: fn(Box<RegExpTerm>) -> TermKind,
    },
    /// The operand of a group starting at `loc`.
    Group {
        loc: Location,
        capture: bool,
        number: i32,
        name: Option<String>,
    },
}

/// A disjunction being parsed, with its current alternative.
struct Disjunction {
    opener: Opener,
    loc: Location,
    disjuncts: Vec<RegExpTerm>,
    alternative: Location,
    elements: Vec<RegExpTerm>,
}

impl Disjunction {
    fn new(opener: Opener, loc: Location) -> Self {
        Disjunction {
            opener,
            loc,
            disjuncts: Vec::new(),
            alternative: loc,
            elements: Vec::new(),
        }
    }
}

enum TermOrOpener {
    Term(RegExpTerm),
    Opener(Opener),
}

/// A `v`-flag character class being parsed.
struct NestedClass {
    loc: Location,
    elements: Vec<RegExpTerm>,
    class_type: CharacterClassType,
    inverted: bool,
}

struct Parser<'a> {
    src: &'a [u16],
    pos: usize,
    errors: Vec<Error>,
    /// The value, start and end of each back reference, to check them against `maxbackref` at
    /// the end.
    backrefs: Vec<(i64, usize, usize)>,
    maxbackref: i32,
    v_flag: bool,
    u_flag: bool,
}

fn is_ascii_digit(c: u16) -> bool {
    (u16::from(b'0')..=u16::from(b'9')).contains(&c)
}

fn is_high_surrogate(c: u16) -> bool {
    (0xD800..=0xDBFF).contains(&c)
}

fn is_low_surrogate(c: u16) -> bool {
    (0xDC00..=0xDFFF).contains(&c)
}

fn is_one_of(c: u16, chars: &[u8]) -> bool {
    chars.iter().any(|&b| c == u16::from(b))
}

/// Port of `RegExpParser#fromCodePoint`; unpaired surrogates become U+FFFD as described in the
/// module documentation of the model.
fn from_code_point(codepoint: i32) -> String {
    u32::try_from(codepoint)
        .ok()
        .and_then(char::from_u32)
        .unwrap_or(char::REPLACEMENT_CHARACTER)
        .to_string()
}

/// Java's `(int) (double) v` for a non-negative `long`, which saturates.
fn long_to_int(v: i64) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

/// Java's `Long.parseLong(s, radix)` for strings of ASCII digits, with the `catch
/// (NumberFormatException)` fallback of 0 the parser uses at every call site.
fn parse_long_or_zero(s: &[u16], radix: u32) -> i64 {
    let mut value: i64 = 0;
    for &c in s {
        let Some(digit) = char::from_u32(u32::from(c)).and_then(|c| c.to_digit(radix)) else {
            return 0;
        };
        match value
            .checked_mul(i64::from(radix))
            .and_then(|v| v.checked_add(i64::from(digit)))
        {
            Some(v) => value = v,
            None => return 0,
        }
    }
    value
}

impl Parser<'_> {
    fn text(&self, start: usize, end: usize) -> String {
        String::from_utf16_lossy(&self.src[start..end])
    }

    fn error_range(&mut self, code: ErrorCode, start: usize, end: usize) {
        let loc = Location { start, end };
        self.errors.push(Error { loc, code });
    }

    fn error_at(&mut self, code: ErrorCode, start: usize) {
        self.error_range(code, start, start + 1);
    }

    fn error(&mut self, code: ErrorCode) {
        self.error_at(code, self.pos);
    }

    fn at_eos(&self) -> bool {
        self.pos >= self.src.len()
    }

    /// Port of `RegExpParser#peekChar`; returns 0 at the end of the pattern.
    fn peek_char(&mut self, opt: bool) -> u16 {
        if self.at_eos() {
            if !opt {
                self.error(ErrorCode::UnexpectedEos);
            }
            0
        } else {
            self.src[self.pos]
        }
    }

    fn next_char(&mut self) -> u16 {
        let c = self.peek_char(false);
        if self.pos < self.src.len() {
            self.pos += 1;
        }
        c
    }

    /// Port of `RegExpParser#readHexDigit`.
    fn read_hex_digit(&mut self, res: &mut Vec<u16>) {
        let c = self.peek_char(false);
        if char::from_u32(u32::from(c)).is_some_and(|c| c.is_ascii_hexdigit()) {
            self.pos += 1;
            res.push(c);
        } else if c != 0 {
            self.error_at(ErrorCode::ExpectedHexDigit, self.pos);
        }
    }

    /// Port of `RegExpParser#readHexDigits`.
    fn read_hex_digits(&mut self, n: usize) -> Vec<u16> {
        let mut res = Vec::new();
        for _ in 0..n {
            self.read_hex_digit(&mut res);
        }
        if res.is_empty() {
            res.push(u16::from(b'0'));
        }
        res
    }

    /// Port of `RegExpParser#readDigits`.
    fn read_digits(&mut self, opt: bool) -> Vec<u16> {
        let mut res = Vec::new();
        loop {
            let c = self.peek_char(true);
            if !is_ascii_digit(c) {
                break;
            }
            res.push(c);
            self.next_char();
        }
        if res.is_empty() && !opt {
            self.error(ErrorCode::ExpectedDigit);
        }
        res
    }

    /// Port of `RegExpParser#readIdentifier`.
    fn read_identifier(&mut self) -> String {
        let start = self.pos;
        loop {
            let c = self.peek_char(true);
            if c == 0 || !is_java_identifier_part(c) {
                break;
            }
            self.next_char();
        }
        if start == self.pos {
            self.error(ErrorCode::ExpectedIdentifier);
        }
        self.text(start, self.pos)
    }

    fn expect(&mut self, s: &str, code: ErrorCode) {
        if !self.match_(s) {
            self.error_at(code, self.pos - 1);
        }
    }

    /// Port of `RegExpParser#lookahead` for a non-null prefix.
    fn lookahead(&self, prefix: &str) -> bool {
        let rest = self.src.get(self.pos..).unwrap_or_default();
        let mut rest = rest.iter();
        prefix.encode_utf16().all(|c| rest.next() == Some(&c))
    }

    /// Port of `RegExpParser#match` for a non-null prefix.
    fn match_(&mut self, prefix: &str) -> bool {
        if self.lookahead(prefix) {
            self.pos += prefix.encode_utf16().count();
            true
        } else {
            false
        }
    }

    fn start_loc(&self) -> Location {
        Location {
            start: self.pos,
            end: self.pos,
        }
    }

    /// Port of `RegExpParser#finishTerm`: ends the location at the current position.
    fn finish(&self, loc: Location) -> Location {
        Location {
            start: loc.start,
            end: self.pos,
        }
    }

    fn finish_term(&self, loc: Location, kind: TermKind) -> RegExpTerm {
        RegExpTerm {
            loc: self.finish(loc),
            kind,
        }
    }

    /// The end of `RegExpParser#parseDisjunction` and `#parseAlternative`: a single term stands
    /// for itself.
    fn finish_list(
        &self,
        loc: Location,
        mut terms: Vec<RegExpTerm>,
        kind: fn(Vec<RegExpTerm>) -> TermKind,
    ) -> RegExpTerm {
        if terms.len() == 1
            && let Some(term) = terms.pop()
        {
            return term;
        }
        self.finish_term(loc, kind(terms))
    }

    /// Port of `RegExpParser#parsePattern`, including the mutually recursive
    /// `#parseDisjunction`, `#parseAlternative`, `#parseTerm` and `#parseAtom`, with an explicit
    /// stack of the disjunctions being parsed instead of recursion.
    fn parse_pattern(&mut self) -> Result<RegExpTerm, StackOverflow> {
        let mut current = Disjunction::new(Opener::Pattern, self.start_loc());
        let mut outer: Vec<Disjunction> = Vec::new();
        loop {
            if !(self.at_eos() || self.lookahead("|") || self.lookahead(")")) {
                match self.parse_term()? {
                    TermOrOpener::Term(term) => current.elements.push(term),
                    TermOrOpener::Opener(opener) => {
                        if outer.len() >= MAX_DEPTH {
                            return Err(StackOverflow);
                        }
                        let inner = Disjunction::new(opener, self.start_loc());
                        outer.push(std::mem::replace(&mut current, inner));
                    }
                }
                continue;
            }
            let elements = std::mem::take(&mut current.elements);
            let alternative = self.finish_list(current.alternative, elements, TermKind::Sequence);
            current.disjuncts.push(alternative);
            if self.match_("|") {
                current.alternative = self.start_loc();
                continue;
            }
            let disjuncts = std::mem::take(&mut current.disjuncts);
            let dis = self.finish_list(current.loc, disjuncts, TermKind::Disjunction);
            let term = match std::mem::replace(&mut current.opener, Opener::Pattern) {
                Opener::Pattern => {
                    if !self.at_eos() {
                        self.error(ErrorCode::ExpectedEos);
                    }
                    return Ok(dis);
                }
                Opener::Lookaround { loc, kind } => {
                    self.expect(")", ErrorCode::ExpectedClosingParen);
                    self.finish_term(loc, kind(Box::new(dis)))
                }
                Opener::Group {
                    loc,
                    capture,
                    number,
                    name,
                } => {
                    self.expect(")", ErrorCode::ExpectedClosingParen);
                    let group = Group {
                        capture,
                        number,
                        name,
                        operand: Box::new(dis),
                    };
                    // The term and the atom start at the same position.
                    let atom = self.finish_term(loc, TermKind::Group(group));
                    self.parse_quantifier_opt(loc, atom)
                }
            };
            let Some(parent) = outer.pop() else {
                return Ok(term);
            };
            current = parent;
            current.elements.push(term);
        }
    }

    /// Port of `RegExpParser#parseTerm` and `#parseAtom`, except that for a lookaround or group
    /// it stops after the opening and returns what [`Parser::parse_pattern`] needs to finish it.
    fn parse_term(&mut self) -> Result<TermOrOpener, StackOverflow> {
        let loc = self.start_loc();

        let assertion = if self.match_("^") {
            Some(TermKind::Caret)
        } else if self.match_("$") {
            Some(TermKind::Dollar)
        } else if self.match_("\\b") {
            Some(TermKind::WordBoundary)
        } else if self.match_("\\B") {
            Some(TermKind::NonWordBoundary)
        } else {
            None
        };
        if let Some(kind) = assertion {
            return Ok(TermOrOpener::Term(self.finish_term(loc, kind)));
        }
        let lookaround: Option<fn(Box<RegExpTerm>) -> TermKind> = if self.match_("(?=") {
            Some(TermKind::ZeroWidthPositiveLookahead)
        } else if self.match_("(?!") {
            Some(TermKind::ZeroWidthNegativeLookahead)
        } else if self.match_("(?<=") {
            Some(TermKind::ZeroWidthPositiveLookbehind)
        } else if self.match_("(?<!") {
            Some(TermKind::ZeroWidthNegativeLookbehind)
        } else {
            None
        };
        if let Some(kind) = lookaround {
            return Ok(TermOrOpener::Opener(Opener::Lookaround { loc, kind }));
        }

        // parseAtom
        let atom = if self.match_(".") {
            self.finish_term(loc, TermKind::Dot)
        } else if self.match_("\\") {
            self.parse_atom_escape(loc, false)
        } else if self.lookahead("[") {
            self.parse_character_class()?
        } else if self.match_("(") {
            let capture = !self.match_("?:");
            let mut name = None;
            if self.match_("?<") {
                name = Some(self.read_identifier());
                self.expect(">", ErrorCode::ExpectedClosingAngle);
            }
            if capture {
                self.maxbackref += 1;
            }
            let number = self.maxbackref;
            return Ok(TermOrOpener::Opener(Opener::Group {
                loc,
                capture,
                number,
                name,
            }));
        } else {
            self.parse_constants(loc)
        };
        // Java calls `finishTerm` on the result again, which is a no-op: its location already ends
        // at the current position.
        Ok(TermOrOpener::Term(self.parse_quantifier_opt(loc, atom)))
    }

    /// Port of `RegExpParser#parseDisjunctionInsideQuotedString`.
    fn parse_disjunction_inside_quoted_string(&mut self) -> RegExpTerm {
        let loc = self.start_loc();
        let mut disjuncts = vec![self.parse_alternative_inside_quoted_string()];
        while self.match_("|") {
            disjuncts.push(self.parse_alternative_inside_quoted_string());
        }
        if disjuncts.len() == 1 {
            return disjuncts.remove(0);
        }
        self.finish_term(loc, TermKind::Disjunction(disjuncts))
    }

    /// Port of `RegExpParser#parseAlternativeInsideQuotedString`.
    fn parse_alternative_inside_quoted_string(&mut self) -> RegExpTerm {
        let loc = self.start_loc();
        let mut escaped = false;
        loop {
            if self.at_eos() {
                self.error(ErrorCode::UnexpectedEos);
                break;
            }
            // An unescaped `|` separates alternatives, an unescaped `}` ends the quoted string.
            if !escaped && (self.lookahead("|") || self.lookahead("}")) {
                break;
            }
            let c = self.next_char();
            escaped = !escaped && c == u16::from(b'\\');
        }
        let loc = self.finish(loc);
        let literal = loc.source(self.src);
        RegExpTerm {
            loc,
            kind: TermKind::Constant(literal),
        }
    }

    fn parse_quantifier_opt(&mut self, loc: Location, atom: RegExpTerm) -> RegExpTerm {
        let quantifier: Option<fn(Quantifier) -> TermKind> = if self.match_("*") {
            Some(TermKind::Star)
        } else if self.match_("+") {
            Some(TermKind::Plus)
        } else if self.match_("?") {
            Some(TermKind::Opt)
        } else {
            None
        };
        if let Some(make) = quantifier {
            let greedy = !self.match_("?");
            let operand = Box::new(atom);
            return self.finish_term(loc, make(Quantifier { operand, greedy }));
        }
        if !self.match_("{") {
            return atom;
        }
        // The text matched so far, in case this turns out not to be a quantifier.
        let mut matched = vec![u16::from(b'{')];
        let digits = self.read_digits(false);
        matched.extend_from_slice(&digits);
        let lo = to_number(&digits);
        let hi = if self.match_(",") {
            matched.push(u16::from(b','));
            // atom{lo,hi} or, if `}` follows, atom{lo,}
            (!self.lookahead("}")).then(|| {
                let digits = self.read_digits(false);
                matched.extend_from_slice(&digits);
                to_number(&digits)
            })
        } else {
            // atom{lo}
            Some(lo)
        };
        if !self.match_("}") {
            // Not a quantifier (e.g. `/a{|X/`): the text read so far is a constant. Java gives the
            // constant the same location object as the sequence.
            let loc = self.finish(loc);
            let constant = RegExpTerm {
                loc,
                kind: TermKind::Constant(String::from_utf16_lossy(&matched)),
            };
            return RegExpTerm {
                loc,
                kind: TermKind::Sequence(vec![atom, constant]),
            };
        }
        let greedy = !self.match_("?");
        self.finish_term(
            loc,
            TermKind::Range(Range {
                operand: Box::new(atom),
                greedy,
                lower_bound: lo as i64,
                upper_bound: hi.map(|hi| hi as i64),
            }),
        )
    }

    /// The part of `RegExpParser#parseAtom` that parses consecutive constants into a single
    /// Constant node.
    fn parse_constants(&mut self, loc: Location) -> RegExpTerm {
        let start = self.pos;
        let mut end = start
            + self.src[start..]
                .iter()
                .take_while(|&&c| !is_one_of(c, SPECIAL_CHARS))
                .count();
        if start == end {
            self.error_at(ErrorCode::UnexpectedCharacter, end);
            // To ensure progress, make sure we parse at least one character.
            end = start + 1;
        }
        // Check if the end of the constant belongs under an upcoming quantifier.
        if end != start + 1 && end < self.src.len() && is_one_of(self.src[end], b"*+?{") {
            if is_low_surrogate(self.src[end - 1]) && is_high_surrogate(self.src[end - 2]) {
                // Don't split the surrogate pair; if it is the whole constant, keep it.
                if end != start + 2 {
                    end -= 2;
                }
            } else {
                end -= 1;
            }
        }
        self.pos = end;
        let loc = self.finish(loc);
        let value = loc.source(self.src);
        RegExpTerm {
            loc,
            kind: TermKind::Constant(value),
        }
    }

    #[allow(clippy::too_many_lines)]
    fn parse_atom_escape(&mut self, loc: Location, in_char_class: bool) -> RegExpTerm {
        if self.match_("x") {
            let raw = self.read_hex_digits(2);
            let codepoint = parse_long_or_zero(&raw, 16) as i32;
            let escape = EscapeSequence {
                value: from_code_point(codepoint),
                codepoint,
                raw: format!("\\x{}", String::from_utf16_lossy(&raw)),
            };
            return self.finish_term(loc, TermKind::HexEscapeSequence(escape));
        }

        if self.match_("u") {
            let (raw, codepoint) = if self.match_("{") {
                let close = self.src[self.pos..]
                    .iter()
                    .position(|&c| c == u16::from(b'}'));
                let n = match close {
                    // Don't attempt to read any digits, but report the missing `}`.
                    None => 0,
                    // Empty escape sequence: trigger an error.
                    Some(0) => 1,
                    Some(n) => n,
                };
                let raw = self.read_hex_digits(n);
                self.expect("}", ErrorCode::ExpectedClosingBrace);
                let codepoint = parse_long_or_zero(&raw, 16);
                (format!("{{{}}}", String::from_utf16_lossy(&raw)), codepoint)
            } else {
                let raw = self.read_hex_digits(4);
                let codepoint = parse_long_or_zero(&raw, 16);
                (String::from_utf16_lossy(&raw), codepoint)
            };
            let codepoint = long_to_int(codepoint);
            let escape = EscapeSequence {
                value: from_code_point(codepoint),
                codepoint,
                raw: format!("\\u{raw}"),
            };
            return self.finish_term(loc, TermKind::UnicodeEscapeSequence(escape));
        }

        if self.match_("k<") {
            let name = self.read_identifier();
            self.expect(">", ErrorCode::ExpectedClosingAngle);
            let raw = format!("\\k<{name}>");
            return self.finish_term(
                loc,
                TermKind::NamedBackReference(NamedBackReference { name, raw }),
            );
        }

        if self.v_flag && self.match_("q{") {
            let term = self.parse_disjunction_inside_quoted_string();
            self.expect("}", ErrorCode::ExpectedClosingBrace);
            return self.finish_term(loc, TermKind::CharacterClassQuotedString(Box::new(term)));
        }

        if (self.v_flag || self.u_flag) && (self.match_("p{") || self.match_("P{")) {
            let name = self.read_identifier();
            let (value, raw) = if self.match_("=") {
                let value = self.read_identifier();
                let raw = format!("\\p{{{name}={value}}}");
                (Some(value), raw)
            } else {
                (None, format!("\\p{{{name}}}"))
            };
            self.expect("}", ErrorCode::ExpectedClosingBrace);
            return self.finish_term(
                loc,
                TermKind::UnicodePropertyEscape(UnicodePropertyEscape { name, value, raw }),
            );
        }

        let startpos = self.pos - 1;
        let c = self.next_char();

        if is_ascii_digit(c) {
            let mut raw = vec![c];
            raw.extend(self.read_digits(true));
            let raw_str = format!("\\{}", String::from_utf16_lossy(&raw));
            if c == u16::from(b'0') || in_char_class {
                let octal = c == u16::from(b'0') && raw.len() > 1;
                let parsed = parse_long_or_zero(&raw, if octal { 8 } else { 10 });
                // A number that Java's `Long.parseLong` rejects becomes code point 0 and value
                // "\0", which is also what `fromCodePoint(0)` gives.
                let codepoint = long_to_int(parsed);
                let escape = EscapeSequence {
                    value: from_code_point(codepoint),
                    codepoint,
                    raw: raw_str,
                };
                if octal {
                    self.error_range(ErrorCode::OctalEscape, startpos, self.pos);
                    return self.finish_term(loc, TermKind::OctalEscape(escape));
                }
                return self.finish_term(loc, TermKind::DecimalEscape(escape));
            }
            // Java passes the value through a `double`, which rounds values above 2^53.
            #[allow(clippy::cast_precision_loss)]
            let value = parse_long_or_zero(&raw, 10) as f64 as i64;
            let term = self.finish_term(
                loc,
                TermKind::BackReference(BackReference {
                    value,
                    raw: raw_str,
                }),
            );
            self.backrefs.push((value, term.loc.start, term.loc.end));
            return term;
        }

        let control = match char::from_u32(u32::from(c)) {
            Some('f') => Some('\u{c}'),
            Some('n') => Some('\n'),
            Some('r') => Some('\r'),
            Some('t') => Some('\t'),
            Some('v') => Some('\u{b}'),
            _ => None,
        };
        if let Some(control) = control {
            let escape = EscapeSequence {
                value: control.to_string(),
                codepoint: control as i32,
                raw: format!("\\{}", String::from_utf16_lossy(&[c])),
            };
            return self.finish_term(loc, TermKind::ControlEscape(escape));
        }

        if c == u16::from(b'c') {
            let c = self.next_char();
            if !char::from_u32(u32::from(c)).is_some_and(|c| c.is_ascii_alphabetic()) {
                self.error_at(ErrorCode::ExpectedControlLetter, self.pos - 1);
            }
            let codepoint = i32::from(c % 32);
            let escape = EscapeSequence {
                value: from_code_point(codepoint),
                codepoint,
                raw: format!("\\c{}", String::from_utf16_lossy(&[c])),
            };
            return self.finish_term(loc, TermKind::ControlLetter(escape));
        }

        let raw = format!("\\{}", String::from_utf16_lossy(&[c]));
        if is_one_of(c, b"dDsSwW") {
            let escape = CharacterClassEscape {
                class_identifier: String::from_utf16_lossy(&[c]),
                raw,
            };
            return self.finish_term(loc, TermKind::CharacterClassEscape(escape));
        }

        let escape = EscapeSequence {
            value: String::from_utf16_lossy(&[c]),
            codepoint: i32::from(c),
            raw,
        };
        self.finish_term(loc, TermKind::IdentityEscape(escape))
    }

    fn parse_character_class(&mut self) -> Result<RegExpTerm, StackOverflow> {
        if self.v_flag {
            return self.parse_nested_character_class();
        }
        let loc = self.start_loc();
        let mut elements = Vec::new();
        self.match_("[");
        let inverted = self.match_("^");
        while !self.match_("]") {
            if self.at_eos() {
                self.error(ErrorCode::ExpectedRbracket);
                break;
            }
            elements.push(self.parse_character_class_element());
        }
        Ok(self.finish_term(
            loc,
            TermKind::CharacterClass(CharacterClass { elements, inverted }),
        ))
    }

    /// Port of `RegExpParser#parseNestedCharacterClass`: with the ECMAScript 2024 `v` flag,
    /// character classes can nest. Uses an explicit stack of the open classes instead of
    /// recursion.
    fn parse_nested_character_class(&mut self) -> Result<RegExpTerm, StackOverflow> {
        let mut current = self.open_nested_character_class();
        let mut outer: Vec<NestedClass> = Vec::new();
        loop {
            let closed = self.match_("]");
            if closed || self.at_eos() {
                if !closed {
                    self.error(ErrorCode::ExpectedRbracket);
                }
                let class = self.finish_nested_character_class(current);
                let Some(parent) = outer.pop() else {
                    return Ok(class);
                };
                current = parent;
                current.elements.push(class);
            } else if self.lookahead("[") {
                if outer.len() + 1 >= MAX_CLASS_DEPTH {
                    return Err(StackOverflow);
                }
                let inner = self.open_nested_character_class();
                outer.push(std::mem::replace(&mut current, inner));
            } else if self.match_("&&") {
                current.class_type = CharacterClassType::Intersection;
            } else if self.match_("--") {
                current.class_type = CharacterClassType::Subtraction;
            } else {
                let element = self.parse_character_class_element();
                current.elements.push(element);
            }
        }
    }

    fn open_nested_character_class(&mut self) -> NestedClass {
        let loc = self.start_loc();
        self.match_("[");
        let inverted = self.match_("^");
        NestedClass {
            loc,
            elements: Vec::new(),
            class_type: CharacterClassType::Standard,
            inverted,
        }
    }

    fn finish_nested_character_class(&self, class: NestedClass) -> RegExpTerm {
        let NestedClass {
            loc,
            elements,
            class_type,
            inverted,
        } = class;
        let loc = self.finish(loc);
        // Java gives the intersection or subtraction the same location object as the class.
        let elements = match class_type {
            CharacterClassType::Standard => elements,
            CharacterClassType::Intersection => vec![RegExpTerm {
                loc,
                kind: TermKind::CharacterClassIntersection(elements),
            }],
            CharacterClassType::Subtraction => vec![RegExpTerm {
                loc,
                kind: TermKind::CharacterClassSubtraction(elements),
            }],
        };
        RegExpTerm {
            loc,
            kind: TermKind::CharacterClass(CharacterClass { elements, inverted }),
        }
    }

    fn parse_character_class_element(&mut self) -> RegExpTerm {
        let loc = self.start_loc();
        let atom = self.parse_character_class_atom();
        if self.lookahead("-\\")
            && self
                .src
                .get(self.pos + 2)
                .is_some_and(|&c| is_one_of(c, b"dDsSwW"))
        {
            return atom;
        }
        // Note that a `-` after a character class escape is consumed and dropped.
        if !self.lookahead("-]")
            && !self.lookahead("--")
            && self.match_("-")
            && !matches!(atom.kind, TermKind::CharacterClassEscape(_))
        {
            let right = self.parse_character_class_atom();
            return self.finish_term(
                loc,
                TermKind::CharacterClassRange(CharacterClassRange {
                    left: Box::new(atom),
                    right: Box::new(right),
                }),
            );
        }
        atom
    }

    fn parse_character_class_atom(&mut self) -> RegExpTerm {
        let loc = self.start_loc();
        let c = self.next_char();
        if c == u16::from(b'\\') {
            if self.match_("b") {
                let escape = EscapeSequence {
                    value: "\u{8}".to_string(),
                    codepoint: 8,
                    raw: "\\b".to_string(),
                };
                return self.finish_term(loc, TermKind::ControlEscape(escape));
            }
            return self.parse_atom_escape(loc, true);
        }
        // Extract a surrogate pair as a single constant. At the end of the pattern, `c` is 0 and
        // the value "\0" differs from the (empty) source.
        let value = if is_high_surrogate(c) && is_low_surrogate(self.peek_char(true)) {
            String::from_utf16_lossy(&[c, self.next_char()])
        } else {
            String::from_utf16_lossy(&[c])
        };
        self.finish_term(loc, TermKind::Constant(value))
    }
}

/// Port of `RegExpParser#toNumber` (`Double.valueOf`) for a string of ASCII digits.
fn to_number(digits: &[u16]) -> f64 {
    String::from_utf16_lossy(digits).parse().unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_CLASS_DEPTH, MAX_DEPTH, StackOverflow, long_to_int, parse, parse_long_or_zero,
    };

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn parse_long_falls_back_to_zero_like_java() {
        assert_eq!(parse_long_or_zero(&utf16("777"), 8), 511);
        assert_eq!(parse_long_or_zero(&utf16("7FFFFFFFFFFFFFFF"), 16), i64::MAX);
        // Overflow and invalid digits make `Long.parseLong` throw.
        assert_eq!(parse_long_or_zero(&utf16("8000000000000000"), 16), 0);
        assert_eq!(parse_long_or_zero(&utf16("08"), 8), 0);
    }

    #[test]
    fn deep_nesting_is_limited_but_needs_no_call_stack() {
        // Java's maximum depths, the guards and one level more.
        let cases = [
            ("(", ")", "", 78_000, MAX_DEPTH),
            ("(?=", ")", "", 88_000, MAX_DEPTH),
            ("[", "]", "v", 174_000, MAX_CLASS_DEPTH),
        ];
        let run = move || {
            for (open, close, flags, java_depth, guard) in cases {
                let nest = |depth: usize| open.repeat(depth) + &close.repeat(depth);
                assert!(parse(&nest(java_depth), flags).is_ok(), "{open}");
                assert!(parse(&nest(guard), flags).is_ok(), "{open}");
                let too_deep = parse(&nest(guard + 1), flags);
                assert!(matches!(too_deep, Err(StackOverflow)), "{open}");
            }
        };
        // A small stack shows that parsing, extraction and dropping the terms don't recurse.
        std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(run)
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn long_to_int_saturates() {
        assert_eq!(long_to_int(0x10_FFFF), 0x10_FFFF);
        assert_eq!(long_to_int(i64::MAX), i32::MAX);
    }
}
