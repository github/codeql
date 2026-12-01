//! Syntax model for JSON values.
//!
//! Port of the `com.semmle.js.ast.json` package. Java's `Visitor` interface is replaced by matching
//! on [`JsonValue`].
//!
//! Positions count UTF-16 code units, like Java's `String` indices. A node's source text (Java's
//! `SourceLocation#getSource`) is the slice `start.offset..end.offset` of the UTF-16 source, so
//! locations do not store it. Strings derived from the source (property names, string values) can
//! hold unpaired surrogates in Java; they are stored with each unpaired surrogate replaced by
//! U+FFFD, which is what the Java TRAP writer outputs for them.

use std::fmt;

// TODO(AST0): replace `Position`, `SourceLocation` and `ParseError` with the shared types of the
// `ast` crate once they exist.

/// Port of `com.semmle.js.ast.Position`: a 1-based line, a 0-based column and a 0-based offset,
/// both counted in UTF-16 code units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub line: i64,
    pub column: i64,
    pub offset: usize,
}

impl fmt::Display for Position {
    // Port of com.semmle.js.ast.Position#toString
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

/// Port of `com.semmle.js.ast.SourceLocation`, without the source text (see the module docs).
/// The end position is exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceLocation {
    pub start: Position,
    pub end: Position,
}

/// Port of `com.semmle.js.parser.ParseError`: a message and the position it refers to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    message: String,
    pub position: Position,
}

impl ParseError {
    // Port of com.semmle.js.parser.ParseError#ParseError(String, Position)
    pub fn new(message: &str, position: Position) -> Self {
        Self {
            message: massage(message),
            position,
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

/// Port of `com.semmle.js.parser.ParseError#massage`: drops a trailing parenthesised location (and
/// the character before it) from parser messages.
fn massage(message: &str) -> String {
    match message.rfind('(') {
        Some(paren) => {
            let cut = message[..paren]
                .char_indices()
                .next_back()
                .map_or(0, |(i, _)| i);
            message[..cut].to_owned()
        }
        None => message.to_owned(),
    }
}

impl fmt::Display for ParseError {
    // Port of com.semmle.js.parser.ParseError#toString
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ParseError {}

// The recursive types below deliberately do not derive `Clone`, `PartialEq` or `Debug`: derived
// implementations recurse and would overflow the stack on deeply nested input.

/// Port of `com.semmle.js.ast.json.JSONValue`.
pub enum JsonValue {
    Object(JsonObject),
    Array(JsonArray),
    Literal(JsonLiteral),
}

impl JsonValue {
    pub fn loc(&self) -> &SourceLocation {
        match self {
            Self::Object(o) => &o.loc,
            Self::Array(a) => &a.loc,
            Self::Literal(l) => &l.loc,
        }
    }
}

/// Port of `com.semmle.js.ast.json.JSONObject`. Properties keep source order and duplicates.
pub struct JsonObject {
    pub loc: SourceLocation,
    pub properties: Vec<(String, JsonValue)>,
}

/// Port of `com.semmle.js.ast.json.JSONArray`.
pub struct JsonArray {
    pub loc: SourceLocation,
    pub elements: Vec<JsonValue>,
}

/// Port of `com.semmle.js.ast.json.JSONLiteral`. Its raw text is the source text of `loc`.
#[derive(Clone, Debug, PartialEq)]
pub struct JsonLiteral {
    pub loc: SourceLocation,
    pub value: LiteralValue,
}

// Nesting can be arbitrarily deep, so objects and arrays drop their contents iteratively instead
// of recursing.
impl Drop for JsonObject {
    fn drop(&mut self) {
        let values = std::mem::take(&mut self.properties).into_iter();
        drop_nested(values.map(|(_, value)| value).collect());
    }
}

impl Drop for JsonArray {
    fn drop(&mut self) {
        drop_nested(std::mem::take(&mut self.elements));
    }
}

fn drop_nested(mut values: Vec<JsonValue>) {
    while let Some(value) = values.pop() {
        match value {
            JsonValue::Object(mut o) => {
                values.extend(
                    std::mem::take(&mut o.properties)
                        .into_iter()
                        .map(|(_, v)| v),
                );
            }
            JsonValue::Array(mut a) => values.append(&mut a.elements),
            JsonValue::Literal(_) => {}
        }
    }
}

/// The value of a [`JsonLiteral`]: Java's `null`, `Boolean`, `Long`, `Double` or `String`.
#[derive(Clone, Debug, PartialEq)]
pub enum LiteralValue {
    Null,
    Boolean(bool),
    /// A number whose value is integral and in range for a Java `long`.
    Long(i64),
    Double(f64),
    String(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn massage_drops_parenthesised_suffix() {
        assert_eq!(massage("Expected e found ("), "Expected e found");
        assert_eq!(massage("Unexpected token (1:2)"), "Unexpected token");
        assert_eq!(massage("Unexpected token"), "Unexpected token");
    }
}
