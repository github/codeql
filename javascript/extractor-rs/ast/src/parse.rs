//! Parse errors and parse results.

use std::fmt;

use crate::location::Position;
use crate::token::{Comment, Token};
use crate::{Ast, JavaString, NodeId};

/// A parse error with a message and a position.
///
/// Port of `com.semmle.js.parser.ParseError`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// The message; it can contain unpaired surrogates taken from string literals.
    pub message: JavaString<'static>,
    pub position: Position,
}

impl ParseError {
    /// Creates a parse error, removing the location suffix `" (line:column)"` that parser messages
    /// may carry.
    pub fn new<'a>(message: impl Into<JavaString<'a>>, position: Position) -> Self {
        ParseError {
            message: massage(message.into()),
            position,
        }
    }

    /// The message of the user error Java's `asUserError` creates.
    pub fn user_error_message(&self) -> JavaString<'static> {
        self.message
            .concat(&JavaString::from(format!(": {}", self.position)))
    }
}

/// Port of com.semmle.js.parser.ParseError#massage: drops everything from the UTF-16 code unit
/// before the last `(`. Like Java, this fails (panics, see `CONTRACTS.md`) if the message starts
/// with `(`.
fn massage(message: JavaString<'_>) -> JavaString<'static> {
    if let JavaString::Str(s) = &message
        && let Some(paren) = s.rfind('(')
        && s[..paren]
            .chars()
            .next_back()
            .is_some_and(|c| c.len_utf16() == 1)
    {
        // The common case: the unit before `(` is a whole character.
        let before = s[..paren].char_indices().next_back().map_or(0, |(i, _)| i);
        return JavaString::from(s[..before].to_owned());
    }
    let units = message.utf16_units();
    match units.iter().rposition(|&u| u == u16::from(b'(')) {
        Some(0) => panic!(
            "java.lang.StringIndexOutOfBoundsException: Range [0, -1) out of bounds for length {}",
            units.len()
        ),
        Some(paren) => JavaString::from_utf16(&units[..paren - 1]),
        None => message.into_owned(),
    }
}

// Port of com.semmle.js.parser.ParseError#toString.
impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ParseError {}

/// The result of parsing a JavaScript or TypeScript text.
///
/// Port of `com.semmle.js.parser.JSParser.Result`.
#[derive(Clone, Debug)]
pub struct ParseResult {
    /// The arena; its source is the parsed text.
    pub ast: Ast,
    /// The `Program` node, or `None` if parsing failed.
    pub root: Option<NodeId>,
    pub tokens: Vec<Token>,
    pub comments: Vec<Comment>,
    pub errors: Vec<ParseError>,
}

impl ParseResult {
    /// The parsed text.
    pub fn source(&self) -> &str {
        self.ast.source()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn massage_strips_location_suffix() {
        let pos = Position::new(1, 2, 2);
        assert_eq!(
            ParseError::new("Unexpected token (1:2)", pos).message,
            "Unexpected token"
        );
        assert_eq!(
            ParseError::new("Unexpected token", pos).message,
            "Unexpected token"
        );
        assert_eq!(ParseError::new("a (b) (1:2)", pos).message, "a (b)");
        assert_eq!(ParseError::new("é(1:2)", pos).message, "");
        // Java cuts the UTF-16 unit before `(`, which can split a surrogate pair.
        assert_eq!(
            ParseError::new("x😀(note)", pos).message.utf16_units(),
            [0x78, 0xD83D]
        );
        let lone = JavaString::from_utf16(&[0x27, 0xD800, 0x27]);
        assert_eq!(ParseError::new(lone.clone(), pos).message, lone);
        assert_eq!(
            ParseError::new("Unexpected token", pos).user_error_message(),
            "Unexpected token: 1:2"
        );
        let lone = ParseError::new(JavaString::from_utf16(&[0xD800]), pos);
        assert_eq!(lone.user_error_message().utf16_units()[0], 0xD800);
    }

    #[test]
    #[should_panic(
        expected = "java.lang.StringIndexOutOfBoundsException: Range [0, -1) out of bounds for length 5"
    )]
    fn massage_fails_like_java_on_leading_paren() {
        ParseError::new("(1:2)", Position::new(1, 2, 2));
    }
}
