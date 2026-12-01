//! TRAP output for the JavaScript extractor: labels, keys, string escaping, tuple serialisation,
//! file/folder preludes, locations, the source archive and diagnostics, with gzip or zstd
//! compression.
//!
//! Port of `com.semmle.util.trap.TrapWriter` and related output helpers; see `../CONTRACTS.md`.

#![forbid(unsafe_code)]

pub mod layout;
pub mod paths;

pub use paths::PathTransformer;

// Dependencies pre-added for later port tasks (see CONTRACTS.md); remove each line once used.
use flate2 as _;
use zstd as _;
