// Derived from SnakeYAML 2.6, org/yaml/snakeyaml/tokens/*.java,
// Copyright (c) 2008, SnakeYAML, licensed under the Apache License, Version 2.0; see NOTICE.

//! Port of `org.yaml.snakeyaml.tokens`.

use std::fmt;

use super::error::Mark;
use super::events::{CommentType, ScalarStyle};

/// Port of `org.yaml.snakeyaml.tokens.Token.ID`; `Display` gives the description used in error
/// messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TokenId {
    Alias,
    Anchor,
    BlockEnd,
    BlockEntry,
    BlockMappingStart,
    BlockSequenceStart,
    Directive,
    DocumentEnd,
    DocumentStart,
    FlowEntry,
    FlowMappingEnd,
    FlowMappingStart,
    FlowSequenceEnd,
    FlowSequenceStart,
    Key,
    Scalar,
    StreamEnd,
    StreamStart,
    Tag,
    Value,
    Comment,
}

impl fmt::Display for TokenId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            TokenId::Alias => "<alias>",
            TokenId::Anchor => "<anchor>",
            TokenId::BlockEnd => "<block end>",
            TokenId::BlockEntry => "-",
            TokenId::BlockMappingStart => "<block mapping start>",
            TokenId::BlockSequenceStart => "<block sequence start>",
            TokenId::Directive => "<directive>",
            TokenId::DocumentEnd => "<document end>",
            TokenId::DocumentStart => "<document start>",
            TokenId::FlowEntry => ",",
            TokenId::FlowMappingEnd => "}",
            TokenId::FlowMappingStart => "{",
            TokenId::FlowSequenceEnd => "]",
            TokenId::FlowSequenceStart => "[",
            TokenId::Key => "?",
            TokenId::Scalar => "<scalar>",
            TokenId::StreamEnd => "<stream end>",
            TokenId::StreamStart => "<stream start>",
            TokenId::Tag => "<tag>",
            TokenId::Value => ":",
            TokenId::Comment => "#",
        })
    }
}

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
        plain: bool,
        style: ScalarStyle,
    },
    StreamEnd,
    StreamStart,
    /// `TagTuple(handle, suffix)`.
    Tag {
        handle: Option<String>,
        suffix: String,
    },
    Value,
    Comment {
        comment_type: CommentType,
        value: String,
    },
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

    pub(super) fn id(&self) -> TokenId {
        match self.kind {
            TokenKind::Alias(_) => TokenId::Alias,
            TokenKind::Anchor(_) => TokenId::Anchor,
            TokenKind::BlockEnd => TokenId::BlockEnd,
            TokenKind::BlockEntry => TokenId::BlockEntry,
            TokenKind::BlockMappingStart => TokenId::BlockMappingStart,
            TokenKind::BlockSequenceStart => TokenId::BlockSequenceStart,
            TokenKind::Directive(_) => TokenId::Directive,
            TokenKind::DocumentEnd => TokenId::DocumentEnd,
            TokenKind::DocumentStart => TokenId::DocumentStart,
            TokenKind::FlowEntry => TokenId::FlowEntry,
            TokenKind::FlowMappingEnd => TokenId::FlowMappingEnd,
            TokenKind::FlowMappingStart => TokenId::FlowMappingStart,
            TokenKind::FlowSequenceEnd => TokenId::FlowSequenceEnd,
            TokenKind::FlowSequenceStart => TokenId::FlowSequenceStart,
            TokenKind::Key => TokenId::Key,
            TokenKind::Scalar { .. } => TokenId::Scalar,
            TokenKind::StreamEnd => TokenId::StreamEnd,
            TokenKind::StreamStart => TokenId::StreamStart,
            TokenKind::Tag { .. } => TokenId::Tag,
            TokenKind::Value => TokenId::Value,
            TokenKind::Comment { .. } => TokenId::Comment,
        }
    }
}
