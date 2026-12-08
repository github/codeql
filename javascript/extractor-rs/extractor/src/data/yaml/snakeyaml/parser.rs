// Derived from SnakeYAML 2.6, org/yaml/snakeyaml/parser/ParserImpl.java,
// Copyright (c) 2008, SnakeYAML, licensed under the Apache License, Version 2.0; see NOTICE.

//! Port of `org.yaml.snakeyaml.parser.ParserImpl`.

use std::collections::{HashMap, VecDeque};

use super::error::{Mark, YamlError};
use super::events::{Event, EventKind};
use super::reader::StreamReader;
use super::scanner::Scanner;
use super::tokens::{DirectiveValue, Token, TokenKind};

type Result<T> = std::result::Result<T, YamlError>;

/// `scanner.checkToken(Token.ID...)`: whether the next token is of one of the given kinds.
macro_rules! check {
    ($self:ident, $($kind:ident)|+) => {
        matches!(
            $self.scanner.check_token()?,
            Some(Token { kind: $(TokenKind::$kind { .. })|+, .. })
        )
    };
}

/// Number of consecutive comments after a block mapping's `:` beyond which parsing fails like
/// Java's `StackOverflowError`: `ParseBlockMappingValueComment#produce` recurses
/// once per comment. With `-Xss16m`, Java handled up to 311,000 with a cold JIT and up to 415,643
/// with a JIT warmed up by a long extraction run. This port uses a loop, so the guard leaves a
/// generous margin (more than twice Java's deepest run) for the JIT's run-to-run variation.
const MAX_VALUE_COMMENTS: usize = 850_000;

/// `org.yaml.snakeyaml.nodes.Tag.PREFIX`.
const TAG_PREFIX: &str = "tag:yaml.org,2002:";

/// The parser's productions (Java's `Production` classes); data they hold is kept in the variant.
enum State {
    StreamStart,
    ImplicitDocumentStart,
    DocumentStart,
    DocumentEnd,
    DocumentContent,
    BlockNode,
    BlockSequenceFirstEntry,
    /// Holds whether the sequence is indentless.
    BlockSequenceEntryKey(bool),
    /// Holds whether the sequence is indentless and the end mark of the `BlockEntryToken`.
    BlockSequenceEntryValue(bool, Mark),
    BlockMappingFirstKey,
    BlockMappingKey,
    BlockMappingValue,
    BlockMappingValueComment(VecDeque<Token>),
    BlockMappingValueCommentList(VecDeque<Token>),
    FlowSequenceFirstEntry,
    FlowSequenceEntry(bool),
    FlowEndComment,
    FlowSequenceEntryMappingKey,
    FlowSequenceEntryMappingValue,
    FlowSequenceEntryMappingEnd,
    FlowMappingFirstKey,
    FlowMappingKey(bool),
    FlowMappingValue,
    FlowMappingEmptyValue,
}

/// The properties of a node: its anchor, its resolved tag and the start and end marks of both.
struct NodeProperties {
    anchor: Option<String>,
    tag: Option<String>,
    marks: Option<(Mark, Mark)>,
}

/// Port of `org.yaml.snakeyaml.parser.ParserImpl`, constructed like
/// `new ParserImpl(new StreamReader(source), loaderOptions)` with comments enabled.
pub struct Parser<'a> {
    scanner: Scanner<'a>,
    current_event: Option<Event>,
    states: Vec<State>,
    /// The size of Java's `marks`, the start marks of the open collections, which are never read.
    marks: usize,
    state: Option<State>,
    /// The tag handles of `directives` (its version is only checked within `process_directives`).
    tag_handles: HashMap<String, String>,
}

fn default_tags() -> HashMap<String, String> {
    HashMap::from([
        ("!".to_owned(), "!".to_owned()),
        ("!!".to_owned(), TAG_PREFIX.to_owned()),
    ])
}

fn comment_event(token: Token) -> Event {
    let text = match token.kind {
        TokenKind::Comment(text) => text,
        // Callers only pass tokens they checked to be comments.
        _ => None,
    };
    Event::new(EventKind::Comment(text), token.start_mark, token.end_mark)
}

/// A token of another kind than the parser checked for; cannot happen.
fn unexpected_token() -> YamlError {
    YamlError::other("java.lang.ClassCastException", "unexpected token")
}

fn empty_scalar(mark: Mark) -> Event {
    Event::new(
        EventKind::Scalar {
            anchor: None,
            tag: None,
            plain_implicit: true,
            value: String::new(),
            style: None,
        },
        mark,
        mark,
    )
}

impl<'a> Parser<'a> {
    /// A parser for `code_points`, the input's code points.
    pub fn new(code_points: &'a [char]) -> Self {
        Parser {
            scanner: Scanner::new(StreamReader::new(code_points)),
            current_event: None,
            states: Vec::new(),
            marks: 0,
            state: Some(State::StreamStart),
            tag_handles: default_tags(),
        }
    }

    pub fn peek_event(&mut self) -> std::result::Result<Option<&Event>, YamlError> {
        if self.current_event.is_none()
            && let Some(state) = self.state.take()
        {
            self.current_event = Some(self.produce(state)?);
        }
        Ok(self.current_event.as_ref())
    }

    pub fn get_event(&mut self) -> std::result::Result<Option<Event>, YamlError> {
        self.peek_event()?;
        Ok(self.current_event.take())
    }

    fn pop_state(&mut self) -> Result<State> {
        self.states.pop().ok_or_else(|| YamlError::empty_list(-1))
    }

    fn pop_mark(&mut self) -> Result<()> {
        self.marks = (self.marks.checked_sub(1)).ok_or_else(|| YamlError::empty_list(-1))?;
        Ok(())
    }

    fn peek_token_start(&mut self) -> Result<Mark> {
        Ok(self.scanner.peek_token()?.start_mark)
    }

    /// Runs `state`'s `produce()`. Each production sets `self.state` unless Java leaves the
    /// production itself as the current state, in which case it is put back.
    fn produce(&mut self, state: State) -> Result<Event> {
        match state {
            State::StreamStart => {
                let token = self.scanner.get_token()?;
                self.state = Some(State::ImplicitDocumentStart);
                Ok(Event::new(
                    EventKind::StreamStart,
                    token.start_mark,
                    token.end_mark,
                ))
            }
            State::ImplicitDocumentStart => self.parse_implicit_document_start(),
            State::DocumentStart => self.parse_document_start(),
            State::DocumentEnd => self.parse_document_end(),
            State::DocumentContent => self.parse_document_content(),
            State::BlockNode => self.parse_node(true, false),
            State::BlockSequenceFirstEntry => {
                self.marks += self.scanner.get_token().map(|_| 1)?;
                self.parse_sequence_entry_key(false)
            }
            State::BlockSequenceEntryKey(indentless) => self.parse_sequence_entry_key(indentless),
            State::BlockSequenceEntryValue(indentless, entry_end) => {
                self.parse_sequence_entry_value(indentless, entry_end)
            }
            State::BlockMappingFirstKey => {
                self.marks += self.scanner.get_token().map(|_| 1)?;
                self.parse_block_mapping_key()
            }
            State::BlockMappingKey => self.parse_block_mapping_key(),
            State::BlockMappingValue => self.parse_block_mapping_value(),
            State::BlockMappingValueComment(tokens) => {
                self.parse_block_mapping_value_comment(tokens)
            }
            State::BlockMappingValueCommentList(mut tokens) => {
                if let Some(token) = tokens.pop_front() {
                    self.state = Some(State::BlockMappingValueCommentList(tokens));
                    return Ok(comment_event(token));
                }
                self.parse_block_mapping_key()
            }
            State::FlowSequenceFirstEntry => {
                self.marks += self.scanner.get_token().map(|_| 1)?;
                self.parse_flow_sequence_entry(true)
            }
            State::FlowSequenceEntry(first) => self.parse_flow_sequence_entry(first),
            State::FlowEndComment => {
                let event = comment_event(self.scanner.get_token()?);
                self.state = Some(if check!(self, Comment) {
                    State::FlowEndComment
                } else {
                    self.pop_state()?
                });
                Ok(event)
            }
            State::FlowSequenceEntryMappingKey => self.parse_flow_sequence_entry_mapping_key(),
            State::FlowSequenceEntryMappingValue => self.parse_flow_value(
                &TokenKind::FlowSequenceEnd,
                State::FlowSequenceEntryMappingEnd,
            ),
            State::FlowSequenceEntryMappingEnd => {
                self.state = Some(State::FlowSequenceEntry(false));
                let token = self.scanner.peek_token()?;
                Ok(Event::new(
                    EventKind::MappingEnd,
                    token.start_mark,
                    token.end_mark,
                ))
            }
            State::FlowMappingFirstKey => {
                self.marks += self.scanner.get_token().map(|_| 1)?;
                self.parse_flow_mapping_key(true)
            }
            State::FlowMappingKey(first) => self.parse_flow_mapping_key(first),
            State::FlowMappingValue => {
                self.parse_flow_value(&TokenKind::FlowMappingEnd, State::FlowMappingKey(false))
            }
            State::FlowMappingEmptyValue => {
                self.state = Some(State::FlowMappingKey(false));
                Ok(empty_scalar(self.peek_token_start()?))
            }
        }
    }

    fn parse_document_end(&mut self) -> Result<Event> {
        let start_mark = self.peek_token_start()?;
        let mut end_mark = start_mark;
        if check!(self, DocumentEnd) {
            end_mark = self.scanner.get_token()?.end_mark;
        }
        self.state = Some(State::DocumentStart);
        Ok(Event::new(EventKind::DocumentEnd, start_mark, end_mark))
    }

    fn parse_document_content(&mut self) -> Result<Event> {
        if check!(self, Comment) {
            self.state = Some(State::DocumentContent);
            return Ok(comment_event(self.scanner.get_token()?));
        }
        if check!(self, Directive | DocumentStart | DocumentEnd | StreamEnd) {
            let event = empty_scalar(self.peek_token_start()?);
            self.state = Some(self.pop_state()?);
            return Ok(event);
        }
        self.parse_node(true, false)
    }

    fn parse_flow_sequence_entry_mapping_key(&mut self) -> Result<Event> {
        let token = self.scanner.get_token()?;
        if !check!(self, Value | FlowEntry | FlowSequenceEnd) {
            self.states.push(State::FlowSequenceEntryMappingValue);
            self.parse_node(false, false)
        } else {
            self.state = Some(State::FlowSequenceEntryMappingValue);
            Ok(empty_scalar(token.end_mark))
        }
    }

    /// Port of `ParseFlowSequenceEntryMappingValue` and `ParseFlowMappingValue`: the value of a
    /// flow mapping entry that ends at a `,` or `end`, followed by `next`.
    fn parse_flow_value(&mut self, end: &TokenKind, next: State) -> Result<Event> {
        if check!(self, Value) {
            let token = self.scanner.get_token()?;
            if !(check!(self, FlowEntry)
                || self.scanner.check_token()?.is_some_and(|t| t.kind == *end))
            {
                self.states.push(next);
                self.parse_node(false, false)
            } else {
                self.state = Some(next);
                Ok(empty_scalar(token.end_mark))
            }
        } else {
            self.state = Some(next);
            Ok(empty_scalar(self.peek_token_start()?))
        }
    }

    fn parse_implicit_document_start(&mut self) -> Result<Event> {
        if check!(self, Comment) {
            self.state = Some(State::ImplicitDocumentStart);
            return Ok(comment_event(self.scanner.get_token()?));
        }
        if !check!(self, Directive | DocumentStart | StreamEnd) {
            let start_mark = self.peek_token_start()?;
            self.states.push(State::DocumentEnd);
            self.state = Some(State::BlockNode);
            return Ok(Event::new(EventKind::DocumentStart, start_mark, start_mark));
        }
        self.parse_document_start()
    }

    fn parse_document_start(&mut self) -> Result<Event> {
        while check!(self, DocumentEnd) {
            self.scanner.get_token()?;
        }
        if !check!(self, StreamEnd) {
            let start_mark = self.peek_token_start()?;
            self.process_directives()?;
            while check!(self, Comment) {
                self.scanner.get_token()?;
            }
            if !check!(self, StreamEnd) {
                if !check!(self, DocumentStart) {
                    let token = self.scanner.peek_token()?;
                    return Err(YamlError::marked(
                        format!("expected '<document start>', but found '{}'", token.kind),
                        token.start_mark,
                    ));
                }
                let token = self.scanner.get_token()?;
                self.states.push(State::DocumentEnd);
                self.state = Some(State::DocumentContent);
                return Ok(Event::new(
                    EventKind::DocumentStart,
                    start_mark,
                    token.end_mark,
                ));
            }
        }
        let token = self.scanner.get_token()?;
        if !self.states.is_empty() {
            return Err(YamlError::yaml_exception(
                "Unexpected end of stream. States left: [...]",
            ));
        }
        if self.marks != 0 {
            return Err(YamlError::yaml_exception(
                "Unexpected end of stream. Marks left: [...]",
            ));
        }
        self.state = None;
        Ok(Event::new(
            EventKind::StreamEnd,
            token.start_mark,
            token.end_mark,
        ))
    }

    fn process_directives(&mut self) -> Result<()> {
        let mut tag_handles = std::mem::take(&mut self.tag_handles);
        tag_handles.remove("!");
        tag_handles.remove("!!");
        let mut has_version = false;
        while check!(self, Directive) {
            let token = self.scanner.get_token()?;
            match token.kind {
                TokenKind::Directive(DirectiveValue::Yaml { major }) => {
                    if has_version {
                        return Err(YamlError::marked(
                            "found duplicate YAML directive",
                            token.start_mark,
                        ));
                    }
                    if major != 1 {
                        return Err(YamlError::marked(
                            "found incompatible YAML document (version 1.* is required)",
                            token.start_mark,
                        ));
                    }
                    has_version = true;
                }
                TokenKind::Directive(DirectiveValue::Tag { handle, prefix }) => {
                    if tag_handles.contains_key(&handle) {
                        return Err(YamlError::marked(
                            format!("duplicate tag handle {handle}"),
                            token.start_mark,
                        ));
                    }
                    tag_handles.insert(handle, prefix);
                }
                _ => {}
            }
        }
        for (handle, prefix) in default_tags() {
            tag_handles.entry(handle).or_insert(prefix);
        }
        self.tag_handles = tag_handles;
        Ok(())
    }

    fn parse_node(&mut self, block: bool, indentless_sequence: bool) -> Result<Event> {
        if check!(self, Alias) {
            let token = self.scanner.get_token()?;
            let TokenKind::Alias(anchor) = token.kind else {
                return Err(unexpected_token());
            };
            self.state = Some(self.pop_state()?);
            return Ok(Event::new(
                EventKind::Alias { anchor },
                token.start_mark,
                token.end_mark,
            ));
        }
        let NodeProperties { anchor, tag, marks } = self.parse_node_properties()?;
        let (start_mark, end_mark) = if let Some(marks) = marks {
            marks
        } else {
            let start = self.peek_token_start()?;
            (start, start)
        };
        // A collection start: whether it is a mapping, its end mark and the next state.
        let collection = if indentless_sequence && check!(self, BlockEntry) {
            let end_mark = self.scanner.peek_token()?.end_mark;
            Some((false, end_mark, State::BlockSequenceEntryKey(true)))
        } else if check!(self, Scalar) {
            let token = self.scanner.get_token()?;
            let TokenKind::Scalar { value, style } = token.kind else {
                return Err(unexpected_token());
            };
            let plain_implicit = (style.is_none() && tag.is_none()) || tag.as_deref() == Some("!");
            self.state = Some(self.pop_state()?);
            return Ok(Event::new(
                EventKind::Scalar {
                    anchor,
                    tag,
                    plain_implicit,
                    value,
                    style,
                },
                start_mark,
                token.end_mark,
            ));
        } else if check!(self, FlowSequenceStart) {
            let end_mark = self.scanner.peek_token()?.end_mark;
            Some((false, end_mark, State::FlowSequenceFirstEntry))
        } else if check!(self, FlowMappingStart) {
            let end_mark = self.scanner.peek_token()?.end_mark;
            Some((true, end_mark, State::FlowMappingFirstKey))
        } else if block && check!(self, BlockSequenceStart) {
            Some((
                false,
                self.peek_token_start()?,
                State::BlockSequenceFirstEntry,
            ))
        } else if block && check!(self, BlockMappingStart) {
            Some((true, self.peek_token_start()?, State::BlockMappingFirstKey))
        } else {
            None
        };
        if let Some((is_mapping, end_mark, next)) = collection {
            let kind = if is_mapping {
                EventKind::MappingStart { anchor, tag }
            } else {
                EventKind::SequenceStart { anchor, tag }
            };
            self.state = Some(next);
            return Ok(Event::new(kind, start_mark, end_mark));
        }
        if anchor.is_some() || tag.is_some() {
            // Empty scalars are allowed even if a tag or an anchor is specified.
            let plain_implicit = tag.as_deref().is_none_or(|t| t == "!");
            let event = Event::new(
                EventKind::Scalar {
                    anchor,
                    tag,
                    plain_implicit,
                    value: String::new(),
                    style: None,
                },
                start_mark,
                end_mark,
            );
            self.state = Some(self.pop_state()?);
            return Ok(event);
        }
        let token = self.scanner.peek_token()?;
        Err(YamlError::marked(
            format!("expected the node content, but found '{}'", token.kind),
            token.start_mark,
        ))
    }

    /// The anchor and tag of a node, and their start and end marks if present.
    fn parse_node_properties(&mut self) -> Result<NodeProperties> {
        let mut marks = None;
        let (mut anchor, mut tag) = (None, None);
        // At most one anchor and one tag, in either order.
        while anchor.is_none() && check!(self, Anchor) || tag.is_none() && check!(self, Tag) {
            let token = self.scanner.get_token()?;
            marks = Some((
                marks.map_or(token.start_mark, |(start, _)| start),
                token.end_mark,
            ));
            match token.kind {
                TokenKind::Anchor(value) => anchor = Some(value),
                TokenKind::Tag { handle, suffix } => tag = Some((handle, suffix, token.start_mark)),
                _ => {}
            }
        }
        let tag = match tag {
            Some((Some(handle), suffix, tag_mark)) => {
                let Some(prefix) = self.tag_handles.get(&handle) else {
                    return Err(YamlError::marked(
                        format!("found undefined tag handle {handle}"),
                        tag_mark,
                    ));
                };
                Some(format!("{prefix}{suffix}"))
            }
            tag => tag.map(|(_, suffix, _)| suffix),
        };
        Ok(NodeProperties { anchor, tag, marks })
    }

    /// Port of `ParseBlockSequenceEntryKey`, or of `ParseIndentlessSequenceEntryKey` if
    /// `indentless`: such a sequence ends at any other token, without a `BlockEnd` or a mark.
    fn parse_sequence_entry_key(&mut self, indentless: bool) -> Result<Event> {
        if check!(self, Comment) {
            self.state = Some(State::BlockSequenceEntryKey(indentless));
            return Ok(comment_event(self.scanner.get_token()?));
        }
        if check!(self, BlockEntry) {
            let token = self.scanner.get_token()?;
            return self.parse_sequence_entry_value(indentless, token.end_mark);
        }
        if !indentless {
            return self.parse_block_collection_end(EventKind::SequenceEnd);
        }
        let token = self.scanner.peek_token()?;
        let event = Event::new(EventKind::SequenceEnd, token.start_mark, token.end_mark);
        self.state = Some(self.pop_state()?);
        Ok(event)
    }

    /// The end of a block collection: a `BlockEnd` token, or an error.
    fn parse_block_collection_end(&mut self, kind: EventKind) -> Result<Event> {
        if !check!(self, BlockEnd) {
            let token = self.scanner.peek_token()?;
            return Err(YamlError::marked(
                format!("expected <block end>, but found '{}'", token.kind),
                token.start_mark,
            ));
        }
        let token = self.scanner.get_token()?;
        self.state = Some(self.pop_state()?);
        self.pop_mark()?;
        Ok(Event::new(kind, token.start_mark, token.end_mark))
    }

    /// Port of `ParseBlockSequenceEntryValue`, or of `ParseIndentlessSequenceEntryValue` if
    /// `indentless`: such an entry also ends at a key or value of the enclosing mapping.
    fn parse_sequence_entry_value(&mut self, indentless: bool, entry_end: Mark) -> Result<Event> {
        if check!(self, Comment) {
            self.state = Some(State::BlockSequenceEntryValue(indentless, entry_end));
            return Ok(comment_event(self.scanner.get_token()?));
        }
        if !(check!(self, BlockEntry | BlockEnd) || indentless && check!(self, Key | Value)) {
            self.states.push(State::BlockSequenceEntryKey(indentless));
            self.parse_node(true, false)
        } else {
            self.state = Some(State::BlockSequenceEntryKey(indentless));
            Ok(empty_scalar(entry_end))
        }
    }

    fn parse_block_mapping_key(&mut self) -> Result<Event> {
        if check!(self, Comment) {
            self.state = Some(State::BlockMappingKey);
            return Ok(comment_event(self.scanner.get_token()?));
        }
        if check!(self, Key) {
            let token = self.scanner.get_token()?;
            if !check!(self, Key | Value | BlockEnd) {
                self.states.push(State::BlockMappingValue);
                return self.parse_node(true, true);
            }
            self.state = Some(State::BlockMappingValue);
            return Ok(empty_scalar(token.end_mark));
        }
        self.parse_block_collection_end(EventKind::MappingEnd)
    }

    fn parse_block_mapping_value(&mut self) -> Result<Event> {
        if check!(self, Value) {
            let token = self.scanner.get_token()?;
            if check!(self, Comment) {
                return self.parse_block_mapping_value_comment(VecDeque::new());
            } else if !check!(self, Key | Value | BlockEnd) {
                self.states.push(State::BlockMappingKey);
                return self.parse_node(true, true);
            }
            self.state = Some(State::BlockMappingKey);
            return Ok(empty_scalar(token.end_mark));
        } else if check!(self, Scalar) {
            self.states.push(State::BlockMappingKey);
            return self.parse_node(true, true);
        }
        self.state = Some(State::BlockMappingKey);
        Ok(empty_scalar(self.peek_token_start()?))
    }

    /// Port of `ParseBlockMappingValueComment#produce`, which remains the current state while it
    /// returns the comments it collected.
    fn parse_block_mapping_value_comment(&mut self, mut tokens: VecDeque<Token>) -> Result<Event> {
        let mut comments = 0;
        while check!(self, Comment) {
            comments += 1;
            if comments > MAX_VALUE_COMMENTS {
                return Err(YamlError::stack_overflow());
            }
            tokens.push_back(self.scanner.get_token()?);
        }
        if !check!(self, Key | Value | BlockEnd) {
            if let Some(token) = tokens.pop_front() {
                self.state = Some(State::BlockMappingValueComment(tokens));
                return Ok(comment_event(token));
            }
            self.states.push(State::BlockMappingKey);
            return self.parse_node(true, true);
        }
        let mark = self.peek_token_start()?;
        self.state = Some(State::BlockMappingValueCommentList(tokens));
        Ok(empty_scalar(mark))
    }

    fn parse_flow_sequence_entry(&mut self, first: bool) -> Result<Event> {
        if check!(self, Comment) {
            self.state = Some(State::FlowSequenceEntry(first));
            return Ok(comment_event(self.scanner.get_token()?));
        }
        if !check!(self, FlowSequenceEnd) {
            if !first {
                if check!(self, FlowEntry) {
                    self.scanner.get_token()?;
                    if check!(self, Comment) {
                        self.state = Some(State::FlowSequenceEntry(true));
                        return Ok(comment_event(self.scanner.get_token()?));
                    }
                } else {
                    let token = self.scanner.peek_token()?;
                    return Err(YamlError::marked(
                        format!("expected ',' or ']', but got {}", token.kind),
                        token.start_mark,
                    ));
                }
            }
            if check!(self, Key) {
                let token = self.scanner.peek_token()?;
                let event = Event::new(
                    EventKind::MappingStart {
                        anchor: None,
                        tag: None,
                    },
                    token.start_mark,
                    token.end_mark,
                );
                self.state = Some(State::FlowSequenceEntryMappingKey);
                return Ok(event);
            } else if !check!(self, FlowSequenceEnd) {
                self.states.push(State::FlowSequenceEntry(false));
                return self.parse_node(false, false);
            }
        }
        let token = self.scanner.get_token()?;
        let event = Event::new(EventKind::SequenceEnd, token.start_mark, token.end_mark);
        self.state = Some(if !check!(self, Comment) {
            self.pop_state()?
        } else {
            State::FlowEndComment
        });
        self.pop_mark()?;
        Ok(event)
    }

    fn parse_flow_mapping_key(&mut self, first: bool) -> Result<Event> {
        if check!(self, Comment) {
            self.state = Some(State::FlowMappingKey(first));
            return Ok(comment_event(self.scanner.get_token()?));
        }
        if !check!(self, FlowMappingEnd) {
            if !first {
                if check!(self, FlowEntry) {
                    self.scanner.get_token()?;
                    if check!(self, Comment) {
                        self.state = Some(State::FlowMappingKey(true));
                        return Ok(comment_event(self.scanner.get_token()?));
                    }
                } else {
                    let token = self.scanner.peek_token()?;
                    return Err(YamlError::marked(
                        format!("expected ',' or '}}', but got {}", token.kind),
                        token.start_mark,
                    ));
                }
            }
            if check!(self, Key) {
                let token = self.scanner.get_token()?;
                if !check!(self, Value | FlowEntry | FlowMappingEnd) {
                    self.states.push(State::FlowMappingValue);
                    return self.parse_node(false, false);
                }
                self.state = Some(State::FlowMappingValue);
                return Ok(empty_scalar(token.end_mark));
            } else if !check!(self, FlowMappingEnd) {
                self.states.push(State::FlowMappingEmptyValue);
                return self.parse_node(false, false);
            }
        }
        let token = self.scanner.get_token()?;
        let event = Event::new(EventKind::MappingEnd, token.start_mark, token.end_mark);
        self.pop_mark()?;
        self.state = Some(if !check!(self, Comment) {
            self.pop_state()?
        } else {
            State::FlowEndComment
        });
        Ok(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(source: &str) -> (Vec<String>, Option<YamlError>) {
        let code_points: Vec<char> = source.chars().collect();
        let mut parser = Parser::new(&code_points);
        let mut ids = Vec::new();
        loop {
            match parser.get_event() {
                Ok(Some(event)) => {
                    let debug = format!("{:?}", event.kind);
                    ids.push(debug.split([' ', '(']).next().unwrap().to_owned());
                }
                Ok(None) => return (ids, None),
                Err(e) => return (ids, Some(e)),
            }
        }
    }

    #[test]
    fn block_mapping_with_comments() {
        let (ids, error) = events("# c\na: [b, *x] # d\n");
        assert_eq!(error, None);
        assert_eq!(
            ids,
            [
                "StreamStart",
                "Comment",
                "DocumentStart",
                "MappingStart",
                "Scalar",
                "SequenceStart",
                "Scalar",
                "Alias",
                "SequenceEnd",
                "Comment",
                "MappingEnd",
                "DocumentEnd",
                "StreamEnd"
            ]
        );
    }

    #[test]
    fn escaped_surrogates_pair_like_java_strings() {
        let value = |source: &str| {
            let code_points: Vec<char> = source.chars().collect();
            let mut parser = Parser::new(&code_points);
            loop {
                if let EventKind::Scalar { value, .. } = parser.get_event().unwrap().unwrap().kind {
                    return value;
                }
            }
        };
        assert_eq!(value(r#""\uD83D\uDE00""#), "\u{1F600}");
        // An escaped line break with no further breaks appends nothing.
        assert_eq!(value("\"\\uD83D\\\n\\uDE00\""), "\u{1F600}");
        assert_eq!(value(r#""\uD83D \uDE00""#), "\u{FFFD} \u{FFFD}");
    }

    #[test]
    fn node_properties_in_either_order() {
        // Stops after one anchor and one tag: resolving `!u!x` would fail.
        for source in ["&a !t x", "!t &a x", "&a !t &b x", "!t &a !u!x"] {
            let code_points: Vec<char> = source.chars().collect();
            let mut parser = Parser::new(&code_points);
            parser.scanner.get_token().unwrap();
            let p = parser.parse_node_properties().unwrap();
            let marks = p.marks.map(|(s, e)| s.index..e.index);
            let properties = (p.anchor.as_deref(), p.tag.as_deref(), marks);
            assert_eq!(properties, (Some("a"), Some("!t"), Some(0..5)), "{source}");
        }
    }

    #[test]
    fn required_simple_keys_go_stale_after_1024_code_points() {
        let error = |n| events(&format!("a: b\n{}: v\n", "k".repeat(n))).1;
        assert_eq!(error(1024), None);
        let problem = "could not find expected ':'";
        assert!(matches!(error(1025), Some(YamlError::Marked { problem: p, .. }) if p == problem));
    }

    #[test]
    fn runs_stop_before_an_unprintable_character_in_the_next_chunk() {
        // The first chunk ends at index 1022, the unprintable character follows the `!`.
        let error = |n| events(&format!("%{}!\u{1}", "Y".repeat(n))).1;
        let problem = "expected alphabetic or numeric character, but found !(33)";
        assert!(matches!(error(1021), Some(YamlError::Marked { problem: p, .. }) if p == problem));
        assert!(matches!(
            error(1022),
            Some(YamlError::Reader { position: 1024, .. })
        ));
    }

    #[test]
    fn error_after_events() {
        let (ids, error) = events("a: [b\n");
        assert_eq!(ids.last(), Some(&"Scalar".to_owned()));
        assert_eq!(
            error,
            Some(YamlError::Marked {
                problem: "expected ',' or ']', but got <stream end>".to_owned(),
                problem_mark: Mark {
                    index: 6,
                    line: 1,
                    column: 0
                },
            })
        );
    }
}
