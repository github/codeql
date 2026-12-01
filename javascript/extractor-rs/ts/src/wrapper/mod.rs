//! The JSON responses of the former Node.js TypeScript parser wrapper
//! (`javascript/extractor/lib/typescript`), produced from tsrs trees for the Java extractor.
//!
//! This is a migration step: once the Java `TypeScriptASTConverter` is ported, the extractor
//! converts tsrs trees directly and this module goes away.

mod children;
mod emit;

pub use emit::{ast_response, metadata_response};
