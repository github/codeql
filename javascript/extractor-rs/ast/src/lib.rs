//! Arena-based syntax model shared by the JavaScript, TypeScript, JSON, `JSDoc` and regular
//! expression front ends of the JavaScript extractor.
//!
//! Port of the `com.semmle.js.ast` and `com.semmle.ts.ast` packages, and of the parse result types
//! `Token`, `Comment`, `ParseError` and `JSParser.Result`; see `../CONTRACTS.md`.

#![forbid(unsafe_code)]

mod arena;
mod construct;
pub mod dump;
mod flags;
pub mod jsdoc;
pub mod json;
mod literal;
pub mod load;
mod location;
mod nodes;
mod parse;
pub mod regexp;
mod string;
mod token;
pub mod visitor;

pub use arena::{Ast, JsStr, LocId, Node, NodeId, Text};
pub use flags::DeclarationFlags;
pub use literal::{LiteralKind, LiteralValue, java_double_to_string};
pub use location::{Position, SourceLocation};
pub use nodes::*;
pub use parse::{ParseError, ParseResult};
pub use string::JavaString;
pub use token::{Comment, CommentKind, Token, TokenKind};

#[cfg(test)]
mod tests;
