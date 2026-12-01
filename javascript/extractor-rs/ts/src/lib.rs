//! TypeScript front end of the JavaScript extractor: adapts the in-process TypeScript parser and
//! converts its syntax tree into the shared `codeql-js-ast` model.
//!
//! Port of `com.semmle.ts.extractor`; see `../CONTRACTS.md`.

#![forbid(unsafe_code)]

mod children;
pub mod convert;
pub mod parse;
mod source;
mod tree;
pub mod wrapper;
