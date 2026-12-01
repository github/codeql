//! The JSON responses of the former Node.js TypeScript parser wrapper
//! (`javascript/extractor/lib/typescript`), produced from tsrs trees for the Java extractor.
//!
//! This is a migration step: the Rust extractor converts tsrs trees directly
//! ([`crate::convert`]); this module goes away with the Java extractor.

mod emit;

pub use emit::{ast_response, metadata_response};
