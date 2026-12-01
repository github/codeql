//! Tokens and comments.

use crate::location::SourceLocation;
use crate::{Ast, Text};

/// Port of `com.semmle.js.ast.Token.Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TokenKind {
    Eof,
    Null,
    True,
    False,
    Num,
    String,
    Regexp,
    Name,
    Keyword,
    Punctuator,
}

impl TokenKind {
    /// Classifies a jcorn token by its token type label and keyword.
    ///
    /// Port of com.semmle.js.ast.Token#getType.
    pub fn from_jcorn(type_label: &str, keyword: Option<&str>) -> Self {
        match (type_label, keyword) {
            ("eof", _) => TokenKind::Eof,
            ("num", _) => TokenKind::Num,
            ("name" | "jsxName", _) => TokenKind::Name,
            ("string" | "template" | "jsxText", _) => TokenKind::String,
            ("regexp", _) => TokenKind::Regexp,
            (_, Some("true")) => TokenKind::True,
            (_, Some("false")) => TokenKind::False,
            (_, Some("null")) => TokenKind::Null,
            (_, Some(_)) => TokenKind::Keyword,
            (_, None) => TokenKind::Punctuator,
        }
    }

    /// The Java constant name.
    pub fn java_name(self) -> &'static str {
        match self {
            TokenKind::Eof => "EOF",
            TokenKind::Null => "NULL",
            TokenKind::True => "TRUE",
            TokenKind::False => "FALSE",
            TokenKind::Num => "NUM",
            TokenKind::String => "STRING",
            TokenKind::Regexp => "REGEXP",
            TokenKind::Name => "NAME",
            TokenKind::Keyword => "KEYWORD",
            TokenKind::Punctuator => "PUNCTUATOR",
        }
    }
}

/// A source code token; its value is the source text of its location.
///
/// Port of `com.semmle.js.ast.Token`.
#[derive(Clone, Copy, Debug)]
pub struct Token {
    pub loc: SourceLocation,
    pub kind: TokenKind,
}

/// Port of `com.semmle.js.ast.Comment.Kind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommentKind {
    /// `// ...`
    Line,
    /// `/* ... */`
    Block,
    /// `<!--`
    HtmlStart,
    /// `-->`
    HtmlEnd,
}

impl CommentKind {
    /// The Java constant name.
    pub fn java_name(self) -> &'static str {
        match self {
            CommentKind::Line => "LINE",
            CommentKind::Block => "BLOCK",
            CommentKind::HtmlStart => "HTML_START",
            CommentKind::HtmlEnd => "HTML_END",
        }
    }
}

/// A source code comment.
///
/// Port of `com.semmle.js.ast.Comment`.
#[derive(Clone, Copy, Debug)]
pub struct Comment {
    pub loc: SourceLocation,
    /// The text without delimiters; for documentation comments it starts with the second `*`.
    pub text: Text,
    pub kind: CommentKind,
}

impl Comment {
    /// Creates a comment, classifying it by its source text.
    ///
    /// Port of com.semmle.js.ast.Comment#Comment.
    pub fn new(ast: &Ast, loc: SourceLocation, text: Text) -> Self {
        let raw = loc.source.map_or("", |s| ast.text(s));
        let kind = if raw.starts_with("//") {
            CommentKind::Line
        } else if raw.starts_with("/*") {
            CommentKind::Block
        } else if raw.starts_with("<!--") {
            CommentKind::HtmlStart
        } else {
            CommentKind::HtmlEnd
        };
        Comment { loc, text, kind }
    }

    // Port of com.semmle.js.ast.Comment#isDocComment.
    pub fn is_doc_comment(&self, ast: &Ast) -> bool {
        self.kind == CommentKind::Block && ast.text(self.text).starts_with('*')
    }
}
