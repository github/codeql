// Derived from SnakeYAML 2.6, org/yaml/snakeyaml/events/*.java, comments/CommentType.java and DumperOptions.java (ScalarStyle),
// Copyright (c) 2008, SnakeYAML, licensed under the Apache License, Version 2.0; see NOTICE.

//! Port of `org.yaml.snakeyaml.events` (and `comments.CommentType`, `DumperOptions.ScalarStyle`).

use super::error::Mark;

/// Port of `org.yaml.snakeyaml.comments.CommentType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentType {
    BlankLine,
    Block,
    InLine,
}

/// Port of `org.yaml.snakeyaml.DumperOptions.ScalarStyle` (without the dumper-only JSON style).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalarStyle {
    DoubleQuoted,
    SingleQuoted,
    Literal,
    Folded,
    Plain,
}

impl ScalarStyle {
    /// `ScalarStyle#createStyle(Character)` for the indicator of a quoted or block scalar.
    pub(super) fn from_indicator(c: char) -> Self {
        match c {
            '"' => ScalarStyle::DoubleQuoted,
            '\'' => ScalarStyle::SingleQuoted,
            '|' => ScalarStyle::Literal,
            '>' => ScalarStyle::Folded,
            _ => ScalarStyle::Plain,
        }
    }

    /// `ScalarStyle#getChar()`.
    pub fn indicator(self) -> Option<char> {
        match self {
            ScalarStyle::DoubleQuoted => Some('"'),
            ScalarStyle::SingleQuoted => Some('\''),
            ScalarStyle::Literal => Some('|'),
            ScalarStyle::Folded => Some('>'),
            ScalarStyle::Plain => None,
        }
    }
}

/// Port of `org.yaml.snakeyaml.events.Event.ID`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventId {
    Alias,
    Comment,
    DocumentEnd,
    DocumentStart,
    MappingEnd,
    MappingStart,
    Scalar,
    SequenceEnd,
    SequenceStart,
    StreamEnd,
    StreamStart,
}

/// The event-specific data of a `SnakeYAML` event (directive data of `DocumentStartEvent` and
/// flow styles of collections are not kept, since the extractor does not use them).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventKind {
    Alias {
        anchor: String,
    },
    Comment {
        comment_type: CommentType,
        value: String,
    },
    DocumentEnd,
    DocumentStart,
    MappingEnd,
    MappingStart {
        anchor: Option<String>,
        tag: Option<String>,
        implicit: bool,
    },
    Scalar {
        anchor: Option<String>,
        tag: Option<String>,
        /// `ImplicitTuple#canOmitTagInPlainScalar()`.
        plain_implicit: bool,
        value: String,
        style: ScalarStyle,
    },
    SequenceEnd,
    SequenceStart {
        anchor: Option<String>,
        tag: Option<String>,
        implicit: bool,
    },
    StreamEnd,
    StreamStart,
}

/// Port of `org.yaml.snakeyaml.events.Event`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub kind: EventKind,
    pub start_mark: Mark,
    pub end_mark: Mark,
}

impl Event {
    pub(super) fn new(kind: EventKind, start_mark: Mark, end_mark: Mark) -> Self {
        Event {
            kind,
            start_mark,
            end_mark,
        }
    }

    pub fn id(&self) -> EventId {
        match self.kind {
            EventKind::Alias { .. } => EventId::Alias,
            EventKind::Comment { .. } => EventId::Comment,
            EventKind::DocumentEnd => EventId::DocumentEnd,
            EventKind::DocumentStart => EventId::DocumentStart,
            EventKind::MappingEnd => EventId::MappingEnd,
            EventKind::MappingStart { .. } => EventId::MappingStart,
            EventKind::Scalar { .. } => EventId::Scalar,
            EventKind::SequenceEnd => EventId::SequenceEnd,
            EventKind::SequenceStart { .. } => EventId::SequenceStart,
            EventKind::StreamEnd => EventId::StreamEnd,
            EventKind::StreamStart => EventId::StreamStart,
        }
    }
}
