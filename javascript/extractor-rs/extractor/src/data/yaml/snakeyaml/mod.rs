//! Event-level YAML parser derived from `SnakeYAML` 2.6.
//!
//! `SnakeYAML` (<https://bitbucket.org/snakeyaml/snakeyaml>) is Copyright (c) 2008, `SnakeYAML`,
//! licensed under the Apache License, Version 2.0 (see `NOTICE` in the root of this crate). This
//! is a port of `org.yaml.snakeyaml.{reader,scanner,parser,resolver}`.
//!
//! Only the subset that `com.semmle.extractor.yaml.YamlPopulator` uses is ported: a `ParserImpl`
//! over a `StreamReader` on a `String`, with `LoaderOptions.processComments` enabled and no code
//! point limit, plus the default implicit tag `Resolver`. Behaviour that is observable through the
//! extracted facts is kept exactly, including `SnakeYAML`'s quirks: marks count code points, errors
//! carry `SnakeYAML`'s messages and positions, and the reader decodes the input in chunks of 1023
//! UTF-16 units, so an unprintable character is only reported once the scanner first looks into
//! its chunk.

mod chars;
mod error;
mod events;
mod parser;
mod reader;
mod resolver;
mod scanner;
mod tokens;

pub use error::{JavaException, Mark, USER_ERROR, YamlError, reader_exception_string};
pub use events::{CommentType, Event, EventId, EventKind};
pub use parser::Parser;
pub use resolver::{NodeKind, resolve};
