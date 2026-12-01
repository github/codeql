//! TypeScript front end of the JavaScript extractor: adapts the in-process TypeScript parser and
//! converts its syntax tree into the shared `codeql-js-ast` model.
//!
//! Port of `com.semmle.ts.extractor`; see `../CONTRACTS.md`.

#![forbid(unsafe_code)]

// Dependencies pre-added for later port tasks (see CONTRACTS.md); remove each line once used.
use codeql_js_ast as _;
use tsrs_ast as _;
use tsrs_core as _;
use tsrs_parser as _;
use tsrs_scanner as _;
