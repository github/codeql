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

/// The properties of a token type (Java `TokenType.Properties`).
struct Props {
    label: &'static str,
    keyword: Option<&'static str>,
    /// Whether the token can be followed by an expression, so that a slash after it starts a
    /// regular expression rather than a division.
    before_expr: bool,
    /// Whether the token can start an expression (like a quotation mark) or continue one (like
    /// the body of a string); used to check whether it ends a `yield` expression.
    starts_expr: bool,
    /// Whether the keyword starts a loop, so that a label on it allows `continue`.
    is_loop: bool,
    is_assign: bool,
    prefix: bool,
    postfix: bool,
    binop: i32,
}

const fn p(label: &'static str) -> Props {
    Props {
        label,
        keyword: None,
        before_expr: false,
        starts_expr: false,
        is_loop: false,
        is_assign: false,
        prefix: false,
        postfix: false,
        binop: 0,
    }
}

const fn kw(name: &'static str) -> Props {
    Props {
        keyword: Some(name),
        ..p(name)
    }
}

const fn binop(name: &'static str, prec: i32) -> Props {
    Props {
        binop: prec,
        before_expr: true,
        ..p(name)
    }
}

impl Props {
    const fn before_expr(self) -> Props {
        Props {
            before_expr: true,
            ..self
        }
    }

    const fn starts_expr(self) -> Props {
        Props {
            starts_expr: true,
            ..self
        }
    }

    const fn looping(self) -> Props {
        Props {
            is_loop: true,
            ..self
        }
    }

    const fn assigning(self) -> Props {
        Props {
            is_assign: true,
            ..self
        }
    }

    const fn prefix(self) -> Props {
        Props {
            prefix: true,
            ..self
        }
    }

    const fn postfix(self) -> Props {
        Props {
            postfix: true,
            ..self
        }
    }

    const fn binop(self, prec: i32) -> Props {
        Props {
            binop: prec,
            ..self
        }
    }
}

impl TokenType {
    fn props(self) -> &'static Props {
        use TokenType as T;
        // Each arm is a `static` promoted constant, so this returns a `'static` reference.
        match self {
            T::Num => &const { p("num").starts_expr() },
            T::Bigint => &const { p("bigint").starts_expr() },
            T::Regexp => &const { p("regexp").starts_expr() },
            T::String => &const { p("string").starts_expr() },
            T::Name => &const { p("name").starts_expr() },
            T::Eof => &const { p("eof") },
            T::BracketL => &const { p("[").before_expr().starts_expr() },
            T::BracketR => &const { p("]") },
            T::BraceL => &const { p("{").before_expr().starts_expr() },
            T::BraceR => &const { p("}") },
            T::ParenL => &const { p("(").before_expr().starts_expr() },
            T::ParenR => &const { p(")") },
            T::Comma => &const { p(",").before_expr() },
            T::Semi => &const { p(";").before_expr() },
            T::Colon => &const { p(":").before_expr() },
            T::Dot => &const { p(".") },
            T::QuestionDot => &const { p("?.") },
            T::Question => &const { p("?").before_expr() },
            T::Pound => &const { kw("#") },
            T::Arrow => &const { p("=>").before_expr() },
            T::Template => &const { p("template") },
            T::InvalidTemplate => &const { p("invalidTemplate") },
            T::GeneratedCodeExpr => &const { p("generatedCodeExpr") },
            T::GeneratedCodeDelimiter => &const { p("generatedCodeDelimiter") },
            T::GeneratedCodeDelimiterEjs => &const { p("<%/%>") },
            T::Ellipsis => &const { p("...").before_expr() },
            T::BackQuote => &const { p("`").starts_expr() },
            T::DollarBraceL => &const { p("${").before_expr().starts_expr() },
            T::Eq => &const { p("=").before_expr().assigning() },
            T::Assign => &const { p("_=").before_expr().assigning() },
            T::IncDec => &const { p("++/--").prefix().postfix().starts_expr() },
            T::Prefix => &const { p("prefix").before_expr().prefix().starts_expr() },
            T::QuestionQuestion => &const { binop("??", 1) },
            T::LogicalOr => &const { binop("||", 1) },
            T::LogicalAnd => &const { binop("&&", 2) },
            T::BitwiseOr => &const { binop("|", 3) },
            T::BitwiseXor => &const { binop("^", 4) },
            T::BitwiseAnd => &const { binop("&", 5) },
            T::Equality => &const { binop("==/!=", 6) },
            T::Relational => &const { binop("</>", 7) },
            T::BitShift => &const { binop("<</>>", 8) },
            T::PlusMin => &const { p("+/-").before_expr().binop(9).prefix().starts_expr() },
            T::Modulo => &const { binop("%", 10) },
            T::Star => &const { binop("*", 10) },
            T::Slash => &const { binop("/", 10) },
            T::Starstar => &const { p("**").before_expr() },
            T::Break => &const { kw("break") },
            T::Case => &const { kw("case").before_expr() },
            T::Catch => &const { kw("catch") },
            T::Continue => &const { kw("continue") },
            T::Debugger => &const { kw("debugger") },
            T::Default => &const { kw("default").before_expr() },
            T::Do => &const { kw("do").looping().before_expr() },
            T::Else => &const { kw("else").before_expr() },
            T::Finally => &const { kw("finally") },
            T::For => &const { kw("for").looping() },
            T::Function => &const { kw("function").starts_expr() },
            T::If => &const { kw("if") },
            T::Return => &const { kw("return").before_expr() },
            T::Switch => &const { kw("switch") },
            T::Throw => &const { kw("throw").before_expr() },
            T::Try => &const { kw("try") },
            T::Var => &const { kw("var") },
            T::Const => &const { kw("const") },
            T::While => &const { kw("while").looping() },
            T::With => &const { kw("with") },
            T::New => &const { kw("new").before_expr().starts_expr() },
            T::This => &const { kw("this").starts_expr() },
            T::Super => &const { kw("super").starts_expr() },
            T::Class => &const { kw("class") },
            T::Extends => &const { kw("extends").before_expr() },
            T::Export => &const { kw("export") },
            T::Import => &const { kw("import").starts_expr() },
            T::Null => &const { kw("null").starts_expr() },
            T::True => &const { kw("true").starts_expr() },
            T::False => &const { kw("false").starts_expr() },
            T::In => &const { kw("in").before_expr().binop(7) },
            T::Instanceof => &const { kw("instanceof").before_expr().binop(7) },
            T::Typeof => &const { kw("typeof").before_expr().prefix().starts_expr() },
            T::Void => &const { kw("void").before_expr().prefix().starts_expr() },
            T::Delete => &const { kw("delete").before_expr().prefix().starts_expr() },
            T::JsxName => &const { p("jsxName") },
            T::JsxText => &const { p("jsxText").before_expr() },
            T::JsxTagStart => &const { p("jsxTagStart") },
            T::JsxTagEnd => &const { p("jsxTagEnd") },
            T::At => &const { p("@").before_expr() },
            T::DoubleColon => &const { p("::").before_expr() },
            T::BraceBarL => &const { p("{|").before_expr().starts_expr() },
            T::BraceBarR => &const { p("|}") },
            // Java declares CustomParser.doubleDot with the label ":".
            T::DoubleDot => &const { p(":").before_expr() },
        }
    }

    pub(crate) fn label(self) -> &'static str {
        self.props().label
    }

    pub(crate) fn keyword(self) -> Option<&'static str> {
        self.props().keyword
    }

    pub(crate) fn before_expr(self) -> bool {
        self.props().before_expr
    }

    pub(crate) fn starts_expr(self) -> bool {
        self.props().starts_expr
    }

    pub(crate) fn is_loop(self) -> bool {
        self.props().is_loop
    }

    pub(crate) fn is_assign(self) -> bool {
        self.props().is_assign
    }

    pub(crate) fn is_prefix(self) -> bool {
        self.props().prefix
    }

    pub(crate) fn is_postfix(self) -> bool {
        self.props().postfix
    }

    pub(crate) fn binop(self) -> i32 {
        self.props().binop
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
