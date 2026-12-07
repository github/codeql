// Derived from SnakeYAML 2.6, org/yaml/snakeyaml/tokens/*.java,
// Copyright (c) 2008, SnakeYAML, licensed under the Apache License, Version 2.0; see NOTICE.

//! Port of `org.yaml.snakeyaml.tokens`.

use std::fmt;

use super::error::Mark;

/// The value of a `DirectiveToken`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DirectiveValue {
    /// `%YAML major.minor` (the parser only checks the major version).
    Yaml { major: i32 },
    /// `%TAG handle prefix`.
    Tag { handle: String, prefix: String },
    /// Any other directive.
    None,
}

/// The kind of a token (`org.yaml.snakeyaml.tokens.Token.ID`) and the data the parser uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum TokenKind {
    Alias(String),
    Anchor(String),
    BlockEnd,
    BlockEntry,
    BlockMappingStart,
    BlockSequenceStart,
    /// A directive; the parser only needs its value.
    Directive(DirectiveValue),
    DocumentEnd,
    DocumentStart,
    FlowEntry,
    FlowMappingEnd,
    FlowMappingStart,
    FlowSequenceEnd,
    FlowSequenceStart,
    Key,
    Scalar {
        value: String,
        style: Option<char>,
    },
    StreamEnd,
    StreamStart,
    /// `TagTuple(handle, suffix)`.
    Tag {
        handle: Option<String>,
        suffix: String,
    },
    Value,
    /// A comment's text, or `None` for a blank line (`CommentType.BLANK_LINE`).
    Comment(Option<String>),
}

/// `Token.ID#toString()`: the description of the kind used in error messages.
impl fmt::Display for TokenKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            TokenKind::Alias(_) => "<alias>",
            TokenKind::Anchor(_) => "<anchor>",
            TokenKind::BlockEnd => "<block end>",
            TokenKind::BlockEntry => "-",
            TokenKind::BlockMappingStart => "<block mapping start>",
            TokenKind::BlockSequenceStart => "<block sequence start>",
            TokenKind::Directive(_) => "<directive>",
            TokenKind::DocumentEnd => "<document end>",
            TokenKind::DocumentStart => "<document start>",
            TokenKind::FlowEntry => ",",
            TokenKind::FlowMappingEnd => "}",
            TokenKind::FlowMappingStart => "{",
            TokenKind::FlowSequenceEnd => "]",
            TokenKind::FlowSequenceStart => "[",
            TokenKind::Key => "?",
            TokenKind::Scalar { .. } => "<scalar>",
            TokenKind::StreamEnd => "<stream end>",
            TokenKind::StreamStart => "<stream start>",
            TokenKind::Tag { .. } => "<tag>",
            TokenKind::Value => ":",
            TokenKind::Comment(_) => "#",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Token {
    pub kind: TokenKind,
    pub start_mark: Mark,
    pub end_mark: Mark,
}

impl Token {
    pub(super) fn new(kind: TokenKind, start_mark: Mark, end_mark: Mark) -> Self {
        Token {
            kind,
            start_mark,
            end_mark,
        }
    }
}
