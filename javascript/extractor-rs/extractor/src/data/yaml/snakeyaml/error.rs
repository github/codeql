// Derived from SnakeYAML 2.6, org/yaml/snakeyaml/error/{Mark,MarkedYAMLException,YAMLException}.java and reader/ReaderException.java,
// Copyright (c) 2008, SnakeYAML, licensed under the Apache License, Version 2.0; see NOTICE.

//! Marks and errors. Port of `org.yaml.snakeyaml.error` and the exceptions the parser can throw.

use std::fmt;

/// Port of `org.yaml.snakeyaml.error.Mark`, restricted to what the extractor reads.
///
/// Positions count code points, lines are broken by `\n`, `\r` (unless followed by `\n` or at
/// the end of the input), U+0085, U+2028 and U+2029, and columns do not count U+FEFF.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    /// 0-based code point offset.
    pub index: usize,
    /// 0-based line.
    pub line: usize,
    /// 0-based column in code points.
    pub column: usize,
}

/// A Java exception other than the YAML errors the extractor handles. The driver reports these
/// like the Java extractor reports an unexpected exception.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JavaException {
    /// Fully qualified Java class name, e.g. `org.yaml.snakeyaml.error.YAMLException`.
    pub class: &'static str,
    /// `Throwable#getMessage()`.
    pub message: String,
}

impl fmt::Display for JavaException {
    /// `Throwable#toString()`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.class, self.message)
    }
}

/// An exception thrown by the `SnakeYAML` parser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum YamlError {
    /// A `MarkedYAMLException` (`ScannerException` or `ParserException`).
    Marked {
        /// `MarkedYAMLException#getProblem()`.
        problem: String,
        /// `MarkedYAMLException#getProblemMark()`.
        problem_mark: Mark,
    },
    /// Port of `org.yaml.snakeyaml.reader.ReaderException`: an unprintable character.
    Reader {
        /// `ReaderException#getPosition()`: the code point offset of the character.
        position: usize,
        /// `ReaderException#getCodePoint()`.
        code_point: char,
    },
    /// Any other exception.
    Other(JavaException),
}

impl YamlError {
    pub(super) fn marked(problem: impl Into<String>, problem_mark: Mark) -> Self {
        YamlError::Marked {
            problem: problem.into(),
            problem_mark,
        }
    }

    pub(super) fn other(class: &'static str, message: impl Into<String>) -> Self {
        YamlError::Other(JavaException {
            class,
            message: message.into(),
        })
    }

    /// `org.yaml.snakeyaml.error.YAMLException`.
    pub(super) fn yaml_exception(message: impl Into<String>) -> Self {
        Self::other("org.yaml.snakeyaml.error.YAMLException", message)
    }

    /// The exception `java.util.ArrayList#remove(index)` throws for an empty list.
    pub(super) fn empty_list(index: i32) -> Self {
        Self::other(
            "java.lang.IndexOutOfBoundsException",
            format!("Index {index} out of bounds for length 0"),
        )
    }
}

impl fmt::Display for YamlError {
    /// `Throwable#toString()`, except that marked errors omit `SnakeYAML`'s source snippet.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            YamlError::Marked {
                problem,
                problem_mark,
            } => write!(
                f,
                "{problem} in 'string', line {}, column {}",
                problem_mark.line + 1,
                problem_mark.column + 1
            ),
            // Port of org.yaml.snakeyaml.reader.ReaderException#toString
            YamlError::Reader {
                position,
                code_point,
            } => write!(
                f,
                "unacceptable code point '{code_point}' (0x{:X}) special characters are not allowed\nin \"'string'\", position {position}",
                u32::from(*code_point)
            ),
            YamlError::Other(e) => e.fmt(f),
        }
    }
}
