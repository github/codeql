//! Syntax model of ECMAScript regular expressions.
//!
//! Port of the `com.semmle.js.ast.regexp` package. Java's class hierarchy (`RegExpTerm` with
//! `Literal`, `EscapeSequence` and `Quantifier` subclasses) becomes one [`RegExpTerm`] struct with a
//! [`TermKind`] enum whose variants are named after the Java classes; [`TermKind::type_name`]
//! returns those names like `RegExpTerm#getType`.
//!
//! Offsets are UTF-16 code unit offsets into the parsed pattern, like Java string indices. In
//! strings, unpaired surrogates of the Java original are replaced by U+FFFD, as the Java TRAP
//! writer does when writing them.

/// The location of a term or error in the parsed pattern.
///
/// Port of `com.semmle.js.ast.SourceLocation` as the regular expression parser uses it: positions
/// are on line 1, and their column equals their offset.
// TODO: unify with the source location type of the JavaScript syntax model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    /// The text between `start` and `end`, cut off at the end of the pattern.
    pub source: String,
    /// The UTF-16 offset of the first code unit.
    pub start: usize,
    /// The UTF-16 offset just after the last code unit; for errors at the end of the pattern this
    /// is one past its length.
    pub end: usize,
}

/// A regular expression term.
///
/// Port of `com.semmle.js.ast.regexp.RegExpTerm`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegExpTerm {
    pub loc: Location,
    pub kind: TermKind,
}

/// The kind of a [`RegExpTerm`] with its kind-specific data; each variant ports the
/// `com.semmle.js.ast.regexp` class of the same name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TermKind {
    Disjunction(Vec<RegExpTerm>),
    Sequence(Vec<RegExpTerm>),
    Caret,
    Dollar,
    WordBoundary,
    NonWordBoundary,
    ZeroWidthPositiveLookahead(Box<RegExpTerm>),
    ZeroWidthNegativeLookahead(Box<RegExpTerm>),
    ZeroWidthPositiveLookbehind(Box<RegExpTerm>),
    ZeroWidthNegativeLookbehind(Box<RegExpTerm>),
    Star(Quantifier),
    Plus(Quantifier),
    Opt(Quantifier),
    Range(Range),
    Dot,
    Group(Group),
    /// One or more constant characters.
    Constant(String),
    HexEscapeSequence(EscapeSequence),
    UnicodeEscapeSequence(EscapeSequence),
    DecimalEscape(EscapeSequence),
    OctalEscape(EscapeSequence),
    ControlEscape(EscapeSequence),
    ControlLetter(EscapeSequence),
    IdentityEscape(EscapeSequence),
    CharacterClassEscape(CharacterClassEscape),
    BackReference(BackReference),
    NamedBackReference(NamedBackReference),
    CharacterClass(CharacterClass),
    CharacterClassRange(CharacterClassRange),
    UnicodePropertyEscape(UnicodePropertyEscape),
    /// `\q{...}` (`v` flag only); its contents are a [`TermKind::Constant`] or a
    /// [`TermKind::Disjunction`] of constants.
    CharacterClassQuotedString(Box<RegExpTerm>),
    /// The operands of `&&` in a `v`-flag character class.
    CharacterClassIntersection(Vec<RegExpTerm>),
    /// The operands of `--` in a `v`-flag character class.
    CharacterClassSubtraction(Vec<RegExpTerm>),
}

impl TermKind {
    /// The Java class name of this kind.
    ///
    /// Port of `com.semmle.js.ast.regexp.RegExpTerm#getType`.
    pub fn type_name(&self) -> &'static str {
        match self {
            TermKind::Disjunction(_) => "Disjunction",
            TermKind::Sequence(_) => "Sequence",
            TermKind::Caret => "Caret",
            TermKind::Dollar => "Dollar",
            TermKind::WordBoundary => "WordBoundary",
            TermKind::NonWordBoundary => "NonWordBoundary",
            TermKind::ZeroWidthPositiveLookahead(_) => "ZeroWidthPositiveLookahead",
            TermKind::ZeroWidthNegativeLookahead(_) => "ZeroWidthNegativeLookahead",
            TermKind::ZeroWidthPositiveLookbehind(_) => "ZeroWidthPositiveLookbehind",
            TermKind::ZeroWidthNegativeLookbehind(_) => "ZeroWidthNegativeLookbehind",
            TermKind::Star(_) => "Star",
            TermKind::Plus(_) => "Plus",
            TermKind::Opt(_) => "Opt",
            TermKind::Range(_) => "Range",
            TermKind::Dot => "Dot",
            TermKind::Group(_) => "Group",
            TermKind::Constant(_) => "Constant",
            TermKind::HexEscapeSequence(_) => "HexEscapeSequence",
            TermKind::UnicodeEscapeSequence(_) => "UnicodeEscapeSequence",
            TermKind::DecimalEscape(_) => "DecimalEscape",
            TermKind::OctalEscape(_) => "OctalEscape",
            TermKind::ControlEscape(_) => "ControlEscape",
            TermKind::ControlLetter(_) => "ControlLetter",
            TermKind::IdentityEscape(_) => "IdentityEscape",
            TermKind::CharacterClassEscape(_) => "CharacterClassEscape",
            TermKind::BackReference(_) => "BackReference",
            TermKind::NamedBackReference(_) => "NamedBackReference",
            TermKind::CharacterClass(_) => "CharacterClass",
            TermKind::CharacterClassRange(_) => "CharacterClassRange",
            TermKind::UnicodePropertyEscape(_) => "UnicodePropertyEscape",
            TermKind::CharacterClassQuotedString(_) => "CharacterClassQuotedString",
            TermKind::CharacterClassIntersection(_) => "CharacterClassIntersection",
            TermKind::CharacterClassSubtraction(_) => "CharacterClassSubtraction",
        }
    }
}

/// The data of `*`, `+` and `?`.
///
/// Port of `com.semmle.js.ast.regexp.Quantifier`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quantifier {
    pub operand: Box<RegExpTerm>,
    pub greedy: bool,
}

/// A range quantifier `{lo}`, `{lo,}` or `{lo,hi}`.
///
/// Port of `com.semmle.js.ast.regexp.Range`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Range {
    pub operand: Box<RegExpTerm>,
    pub greedy: bool,
    /// The bound converted like Java's `Double#longValue`, so huge bounds saturate.
    pub lower_bound: i64,
    /// `None` for `{lo,}`.
    pub upper_bound: Option<i64>,
}

/// Port of `com.semmle.js.ast.regexp.Group`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub capture: bool,
    /// The number of capture groups opened so far, including this one if it captures.
    pub number: i32,
    pub name: Option<String>,
    pub operand: Box<RegExpTerm>,
}

/// An escape sequence representing a single character.
///
/// Port of `com.semmle.js.ast.regexp.EscapeSequence`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EscapeSequence {
    /// The represented string (`Literal#getValue`).
    pub value: String,
    pub codepoint: i32,
    /// The escape as the parser reconstructs it, which can differ from the source text (e.g. for
    /// missing hex digits).
    pub raw: String,
}

/// A shorthand character class escape such as `\w`.
///
/// Port of `com.semmle.js.ast.regexp.CharacterClassEscape`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharacterClassEscape {
    /// One of `d`, `D`, `s`, `S`, `w`, `W`.
    pub class_identifier: String,
    pub raw: String,
}

/// Port of `com.semmle.js.ast.regexp.BackReference`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackReference {
    pub value: i64,
    pub raw: String,
}

/// Port of `com.semmle.js.ast.regexp.NamedBackReference`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedBackReference {
    pub name: String,
    pub raw: String,
}

/// Port of `com.semmle.js.ast.regexp.CharacterClass`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharacterClass {
    pub elements: Vec<RegExpTerm>,
    pub inverted: bool,
}

/// Port of `com.semmle.js.ast.regexp.CharacterClassRange`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharacterClassRange {
    pub left: Box<RegExpTerm>,
    pub right: Box<RegExpTerm>,
}

/// A Unicode property escape such as `\p{Number}` or `\P{Script=Greek}`.
///
/// Port of `com.semmle.js.ast.regexp.UnicodePropertyEscape`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnicodePropertyEscape {
    pub name: String,
    pub value: Option<String>,
    /// Spelled with `\p` even for `\P`, like the Java original.
    pub raw: String,
}

/// An error encountered while parsing a regular expression.
///
/// Port of `com.semmle.js.ast.regexp.Error`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub loc: Location,
    pub code: ErrorCode,
}

/// The error codes of `com.semmle.js.ast.regexp.Error`, with the same numeric values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    UnexpectedEos = 0,
    UnexpectedCharacter = 1,
    ExpectedDigit = 2,
    ExpectedHexDigit = 3,
    ExpectedControlLetter = 4,
    ExpectedClosingParen = 5,
    ExpectedClosingBrace = 6,
    ExpectedEos = 7,
    OctalEscape = 8,
    InvalidBackref = 9,
    ExpectedRbracket = 10,
    ExpectedIdentifier = 11,
    ExpectedClosingAngle = 12,
}
