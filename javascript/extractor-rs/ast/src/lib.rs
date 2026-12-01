//! Arena-based syntax model shared by the JavaScript, TypeScript, JSON, `JSDoc` and regular
//! expression front ends of the JavaScript extractor.
//!
//! Port of the `com.semmle.js.ast` and `com.semmle.ts.ast` packages; see `../CONTRACTS.md`.

#![forbid(unsafe_code)]

pub mod jsdoc;
pub mod json;
pub mod regexp;
