//! Parser-independent utilities shared by CodeQL extractors.

pub mod autobuilder;
pub mod cardinality;
pub mod diagnostics;
pub mod extractor;
pub mod file_paths;
pub mod generator;
pub mod node_types;
pub mod options;
mod range;
mod scalar;
pub mod trap;

pub use range::{Point, Range};
