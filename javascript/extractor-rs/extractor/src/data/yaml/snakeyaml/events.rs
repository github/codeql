// Derived from SnakeYAML 2.6, org/yaml/snakeyaml/events/*.java,
// Copyright (c) 2008, SnakeYAML, licensed under the Apache License, Version 2.0; see NOTICE.

//! Port of `org.yaml.snakeyaml.events`.

use super::error::Mark;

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

/// The event-specific data of a `SnakeYAML` event.
///
/// The extractor does not use, so this does not keep, a `DocumentStartEvent`'s directives, a
/// collection's flow style and implicit flag, or a comment's type beyond whether it is a blank
/// line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventKind {
    Alias {
        anchor: String,
    },
    /// A comment's text, or `None` for a blank line.
    Comment(Option<String>),
    DocumentEnd,
    DocumentStart,
    MappingEnd,
    MappingStart {
        anchor: Option<String>,
        tag: Option<String>,
    },
    Scalar {
        anchor: Option<String>,
        tag: Option<String>,
        /// `ImplicitTuple#canOmitTagInPlainScalar()`.
        plain_implicit: bool,
        value: String,
        /// `ScalarStyle#getChar()`: the indicator of a quoted or block scalar, `None` if plain.
        style: Option<char>,
    },
    SequenceEnd,
    SequenceStart {
        anchor: Option<String>,
        tag: Option<String>,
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
            EventKind::Comment(_) => EventId::Comment,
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
