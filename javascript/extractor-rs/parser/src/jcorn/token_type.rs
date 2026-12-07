//! Token types.
//!
//! Port of `com.semmle.jcorn.TokenType` (Acorn's `tokentype.js`), together with the token types the
//! dialect extensions add (`JSXParser`, `ESNextParser`, `FlowParser`, `CustomParser`).

/// A token type. Java compares token types by identity; each Java `TokenType` object is one variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum TokenType {
    Num,
    Bigint,
    Regexp,
    String,
    Name,
    Eof,

    // Punctuation token types.
    BracketL,
    BracketR,
    BraceL,
    BraceR,
    ParenL,
    ParenR,
    Comma,
    Semi,
    Colon,
    Dot,
    QuestionDot,
    Question,
    Pound,
    Arrow,
    Template,
    InvalidTemplate,
    GeneratedCodeExpr,
    GeneratedCodeDelimiter,
    GeneratedCodeDelimiterEjs,
    Ellipsis,
    BackQuote,
    DollarBraceL,

    // Operators.
    Eq,
    Assign,
    IncDec,
    Prefix,
    QuestionQuestion,
    LogicalOr,
    LogicalAnd,
    BitwiseOr,
    BitwiseXor,
    BitwiseAnd,
    Equality,
    Relational,
    BitShift,
    PlusMin,
    Modulo,
    Star,
    Slash,
    Starstar,

    // Keywords.
    Break,
    Case,
    Catch,
    Continue,
    Debugger,
    Default,
    Do,
    Else,
    Finally,
    For,
    Function,
    If,
    Return,
    Switch,
    Throw,
    Try,
    Var,
    Const,
    While,
    With,
    New,
    This,
    Super,
    Class,
    Extends,
    Export,
    Import,
    Null,
    True,
    False,
    In,
    Instanceof,
    Typeof,
    Void,
    Delete,

    // com.semmle.jcorn.jsx.JSXParser
    JsxName,
    JsxText,
    JsxTagStart,
    JsxTagEnd,
    // com.semmle.jcorn.ESNextParser
    At,
    DoubleColon,
    // com.semmle.jcorn.flow.FlowParser
    BraceBarL,
    BraceBarR,
    // com.semmle.jcorn.CustomParser
    DoubleDot,
}

/// The token can be followed by an expression, so that a slash after it starts a regular
/// expression rather than a division.
const BEFORE_EXPR: u16 = 1 << 4;
/// The token can start an expression (like a quotation mark) or continue one (like the body of a
/// string); used to check whether it ends a `yield` expression.
const STARTS_EXPR: u16 = 1 << 5;
/// The keyword starts a loop, so that a label on it allows `continue`.
const LOOP: u16 = 1 << 6;
const ASSIGN: u16 = 1 << 7;
const PREFIX: u16 = 1 << 8;
const POSTFIX: u16 = 1 << 9;
/// The token is a keyword, whose name is its label.
const KEYWORD: u16 = 1 << 10;

/// A binary operator (which can be followed by an expression) with precedence `prec` (1 to 10).
const fn binop(prec: u16) -> u16 {
    BEFORE_EXPR | prec
}

impl TokenType {
    /// The label and the properties (Java `TokenType.Properties`): the flags above, with the binary
    /// operator precedence in the low four bits.
    fn props(self) -> (&'static str, u16) {
        use TokenType as T;
        match self {
            T::Num => ("num", STARTS_EXPR),
            T::Bigint => ("bigint", STARTS_EXPR),
            T::Regexp => ("regexp", STARTS_EXPR),
            T::String => ("string", STARTS_EXPR),
            T::Name => ("name", STARTS_EXPR),
            T::Eof => ("eof", 0),
            T::BracketL => ("[", BEFORE_EXPR | STARTS_EXPR),
            T::BracketR => ("]", 0),
            T::BraceL => ("{", BEFORE_EXPR | STARTS_EXPR),
            T::BraceR => ("}", 0),
            T::ParenL => ("(", BEFORE_EXPR | STARTS_EXPR),
            T::ParenR => (")", 0),
            T::Comma => (",", BEFORE_EXPR),
            T::Semi => (";", BEFORE_EXPR),
            T::Colon => (":", BEFORE_EXPR),
            T::Dot => (".", 0),
            T::QuestionDot => ("?.", 0),
            T::Question => ("?", BEFORE_EXPR),
            T::Pound => ("#", KEYWORD),
            T::Arrow => ("=>", BEFORE_EXPR),
            T::Template => ("template", 0),
            T::InvalidTemplate => ("invalidTemplate", 0),
            T::GeneratedCodeExpr => ("generatedCodeExpr", 0),
            T::GeneratedCodeDelimiter => ("generatedCodeDelimiter", 0),
            T::GeneratedCodeDelimiterEjs => ("<%/%>", 0),
            T::Ellipsis => ("...", BEFORE_EXPR),
            T::BackQuote => ("`", STARTS_EXPR),
            T::DollarBraceL => ("${", BEFORE_EXPR | STARTS_EXPR),
            T::Eq => ("=", BEFORE_EXPR | ASSIGN),
            T::Assign => ("_=", BEFORE_EXPR | ASSIGN),
            T::IncDec => ("++/--", PREFIX | POSTFIX | STARTS_EXPR),
            T::Prefix => ("prefix", BEFORE_EXPR | PREFIX | STARTS_EXPR),
            T::QuestionQuestion => ("??", binop(1)),
            T::LogicalOr => ("||", binop(1)),
            T::LogicalAnd => ("&&", binop(2)),
            T::BitwiseOr => ("|", binop(3)),
            T::BitwiseXor => ("^", binop(4)),
            T::BitwiseAnd => ("&", binop(5)),
            T::Equality => ("==/!=", binop(6)),
            T::Relational => ("</>", binop(7)),
            T::BitShift => ("<</>>", binop(8)),
            T::PlusMin => ("+/-", binop(9) | PREFIX | STARTS_EXPR),
            T::Modulo => ("%", binop(10)),
            T::Star => ("*", binop(10)),
            T::Slash => ("/", binop(10)),
            T::Starstar => ("**", BEFORE_EXPR),
            T::Break => ("break", KEYWORD),
            T::Case => ("case", KEYWORD | BEFORE_EXPR),
            T::Catch => ("catch", KEYWORD),
            T::Continue => ("continue", KEYWORD),
            T::Debugger => ("debugger", KEYWORD),
            T::Default => ("default", KEYWORD | BEFORE_EXPR),
            T::Do => ("do", KEYWORD | LOOP | BEFORE_EXPR),
            T::Else => ("else", KEYWORD | BEFORE_EXPR),
            T::Finally => ("finally", KEYWORD),
            T::For => ("for", KEYWORD | LOOP),
            T::Function => ("function", KEYWORD | STARTS_EXPR),
            T::If => ("if", KEYWORD),
            T::Return => ("return", KEYWORD | BEFORE_EXPR),
            T::Switch => ("switch", KEYWORD),
            T::Throw => ("throw", KEYWORD | BEFORE_EXPR),
            T::Try => ("try", KEYWORD),
            T::Var => ("var", KEYWORD),
            T::Const => ("const", KEYWORD),
            T::While => ("while", KEYWORD | LOOP),
            T::With => ("with", KEYWORD),
            T::New => ("new", KEYWORD | BEFORE_EXPR | STARTS_EXPR),
            T::This => ("this", KEYWORD | STARTS_EXPR),
            T::Super => ("super", KEYWORD | STARTS_EXPR),
            T::Class => ("class", KEYWORD),
            T::Extends => ("extends", KEYWORD | BEFORE_EXPR),
            T::Export => ("export", KEYWORD),
            T::Import => ("import", KEYWORD | STARTS_EXPR),
            T::Null => ("null", KEYWORD | STARTS_EXPR),
            T::True => ("true", KEYWORD | STARTS_EXPR),
            T::False => ("false", KEYWORD | STARTS_EXPR),
            T::In => ("in", KEYWORD | binop(7)),
            T::Instanceof => ("instanceof", KEYWORD | binop(7)),
            T::Typeof => ("typeof", KEYWORD | BEFORE_EXPR | PREFIX | STARTS_EXPR),
            T::Void => ("void", KEYWORD | BEFORE_EXPR | PREFIX | STARTS_EXPR),
            T::Delete => ("delete", KEYWORD | BEFORE_EXPR | PREFIX | STARTS_EXPR),
            T::JsxName => ("jsxName", 0),
            T::JsxText => ("jsxText", BEFORE_EXPR),
            T::JsxTagStart => ("jsxTagStart", 0),
            T::JsxTagEnd => ("jsxTagEnd", 0),
            T::At => ("@", BEFORE_EXPR),
            T::DoubleColon => ("::", BEFORE_EXPR),
            T::BraceBarL => ("{|", BEFORE_EXPR | STARTS_EXPR),
            T::BraceBarR => ("|}", 0),
            // Java declares CustomParser.doubleDot with the label ":".
            T::DoubleDot => (":", BEFORE_EXPR),
        }
    }

    pub(crate) fn label(self) -> &'static str {
        self.props().0
    }

    fn has(self, flag: u16) -> bool {
        self.props().1 & flag != 0
    }

    pub(crate) fn keyword(self) -> Option<&'static str> {
        self.has(KEYWORD).then(|| self.label())
    }

    pub(crate) fn before_expr(self) -> bool {
        self.has(BEFORE_EXPR)
    }

    pub(crate) fn starts_expr(self) -> bool {
        self.has(STARTS_EXPR)
    }

    pub(crate) fn is_loop(self) -> bool {
        self.has(LOOP)
    }

    pub(crate) fn is_assign(self) -> bool {
        self.has(ASSIGN)
    }

    pub(crate) fn is_prefix(self) -> bool {
        self.has(PREFIX)
    }

    pub(crate) fn is_postfix(self) -> bool {
        self.has(POSTFIX)
    }

    pub(crate) fn binop(self) -> i32 {
        i32::from(self.props().1 & 15)
    }

    /// The keyword token type for a word (Java `TokenType.keywords.get(word)`).
    pub(crate) fn keyword_type(word: &str) -> Option<TokenType> {
        use TokenType as T;
        Some(match word {
            "#" => T::Pound,
            "break" => T::Break,
            "case" => T::Case,
            "catch" => T::Catch,
            "continue" => T::Continue,
            "debugger" => T::Debugger,
            "default" => T::Default,
            "do" => T::Do,
            "else" => T::Else,
            "finally" => T::Finally,
            "for" => T::For,
            "function" => T::Function,
            "if" => T::If,
            "return" => T::Return,
            "switch" => T::Switch,
            "throw" => T::Throw,
            "try" => T::Try,
            "var" => T::Var,
            "const" => T::Const,
            "while" => T::While,
            "with" => T::With,
            "new" => T::New,
            "this" => T::This,
            "super" => T::Super,
            "class" => T::Class,
            "extends" => T::Extends,
            "export" => T::Export,
            "import" => T::Import,
            "null" => T::Null,
            "true" => T::True,
            "false" => T::False,
            "in" => T::In,
            "instanceof" => T::Instanceof,
            "typeof" => T::Typeof,
            "void" => T::Void,
            "delete" => T::Delete,
            _ => return None,
        })
    }
}
