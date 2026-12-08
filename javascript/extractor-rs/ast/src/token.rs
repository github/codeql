//! Tokens and comments.

use crate::location::SourceLocation;
use crate::{Ast, Text, dump::Value, java_enum};

java_enum! {
    /// Port of `com.semmle.js.ast.Token.Type`.
    pub enum TokenKind {
        Eof = "EOF",
        Null = "NULL",
        True = "TRUE",
        False = "FALSE",
        Num = "NUM",
        String = "STRING",
        Regexp = "REGEXP",
        Name = "NAME",
        Keyword = "KEYWORD",
        Punctuator = "PUNCTUATOR",
    }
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
}

/// A source code token; its value is the source text of its location.
///
/// Port of `com.semmle.js.ast.Token`.
#[derive(Clone, Copy, Debug)]
pub struct Token {
    pub loc: SourceLocation,
    pub kind: TokenKind,
}

java_enum! {
    /// Port of `com.semmle.js.ast.Comment.Kind`.
    pub enum CommentKind {
        /// `// ...`
        Line = "LINE",
        /// `/* ... */`
        Block = "BLOCK",
        /// `<!--`
        HtmlStart = "HTML_START",
        /// `-->`
        HtmlEnd = "HTML_END",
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
