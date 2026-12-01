//! JavaScript parser of the JavaScript extractor, including its JSX, Flow and other dialect
//! extensions.
//!
//! Port of `com.semmle.jcorn` and `com.semmle.js.parser`; see `../CONTRACTS.md`.

#![forbid(unsafe_code)]

mod java_chars;
pub mod jcorn;
pub mod jsdoc;
pub mod json;
pub mod regexp;

// Dependencies pre-added for later port tasks (see CONTRACTS.md); remove each line once used.
use codeql_js_ast as _;
