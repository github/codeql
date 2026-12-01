//! TypeScript front end of the JavaScript extractor: adapts the in-process TypeScript parser and
//! converts its syntax tree into the shared `codeql-js-ast` model.
//!
//! Port of `com.semmle.ts.extractor`; see `../CONTRACTS.md`.

#![forbid(unsafe_code)]

mod children;
pub mod parse;
mod source;
mod tree;
pub mod wrapper;

// Dependencies pre-added for later port tasks (see CONTRACTS.md); remove each line once used.
use codeql_js_ast as _;
