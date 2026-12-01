//! The `java.lang` behaviour that the JavaScript extractor's output depends on: `Double` and
//! `Float` formatting, `Integer` parsing, `String#trim`, the regex `\s` class, the text of
//! `StackOverflowError` and `OutOfMemoryError`, and the `Character` tables of the JDK bundled
//! with the CodeQL CLI. Shared by all crates of the extractor; see `../CONTRACTS.md`.

#![forbid(unsafe_code)]

pub mod chars;
pub mod exception;
pub mod fmt;
pub mod number;
pub mod string;
