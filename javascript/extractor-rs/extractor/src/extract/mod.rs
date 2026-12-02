//! Fact extraction for JavaScript and TypeScript syntax trees, and the per-file failure that every
//! extractor reports.

use std::fmt;

use codeql_js_java::exception::{OUT_OF_MEMORY, STACK_OVERFLOW};
use codeql_js_parser::{jcorn, json};
use codeql_js_ts::parse::NestingTooDeep;

use crate::data::yaml;

pub mod ast;
pub mod cfg;
pub mod config;
pub mod js_file;
pub mod jsdoc;
pub mod lexical;
pub mod metrics;
pub mod regexp;
pub mod scope;
pub mod source_map;
pub mod textual;

/// An exception that escapes the extraction of a file, which ends the whole extraction.
///
/// Java: the `Throwable` that `AutoBuild#extract` and `Main` catch around a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileError {
    /// A Java exception other than a `UserError`, as its `Throwable#toString`: `AutoBuild` reports
    /// an internal error and exits with status 1.
    Exception(String),
    /// A `UserError` (e.g. a syntax error that is not tolerated), with its message, which is also
    /// its `toString`.
    User(String),
    /// Java's `OutOfMemoryError` from a heap-bound guard (deviation D6): `AutoBuild` exits with
    /// status 137.
    OutOfMemory,
}

impl fmt::Display for FileError {
    /// Java's `Throwable#toString`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FileError::Exception(text) | FileError::User(text) => f.write_str(text),
            FileError::OutOfMemory => f.write_str(OUT_OF_MEMORY),
        }
    }
}

impl From<jcorn::Crash> for FileError {
    fn from(crash: jcorn::Crash) -> Self {
        FileError::Exception(crash.to_string())
    }
}

impl From<json::Crash> for FileError {
    fn from(crash: json::Crash) -> Self {
        FileError::Exception(crash.to_string())
    }
}

impl From<codeql_js_parser::jsdoc::Error> for FileError {
    fn from(e: codeql_js_parser::jsdoc::Error) -> Self {
        match e {
            codeql_js_parser::jsdoc::Error::OutOfMemory => FileError::OutOfMemory,
            e => FileError::Exception(e.to_string()),
        }
    }
}

impl From<codeql_js_parser::regexp::StackOverflow> for FileError {
    fn from(e: codeql_js_parser::regexp::StackOverflow) -> Self {
        FileError::Exception(e.to_string())
    }
}

/// Nesting beyond the TypeScript parser's guards made Java's parser or converter overflow its
/// stack (deviation D5).
impl From<NestingTooDeep> for FileError {
    fn from(_: NestingTooDeep) -> Self {
        FileError::Exception(STACK_OVERFLOW.to_owned())
    }
}

impl From<yaml::JavaException> for FileError {
    fn from(e: yaml::JavaException) -> Self {
        if e.class == yaml::USER_ERROR {
            FileError::User(e.to_string())
        } else {
            FileError::Exception(e.to_string())
        }
    }
}
