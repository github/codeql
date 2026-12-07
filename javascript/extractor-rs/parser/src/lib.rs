//! JavaScript parser of the JavaScript extractor, including its JSX, Flow and other dialect
//! extensions.
//!
//! Port of `com.semmle.jcorn` and `com.semmle.js.parser`; see `../CONTRACTS.md`.

#![forbid(unsafe_code)]

pub mod html_entities;
pub mod jcorn;
pub mod jsdoc;
pub mod json;
pub mod regexp;
