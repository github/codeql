//! CodeQL JavaScript/TypeScript extractor: per-file fact extraction, markup and data formats, and
//! the driver that discovers and schedules files.
//!
//! See `../../CONTRACTS.md` for the crate layout and module ownership.

#![forbid(unsafe_code)]

pub mod data;
pub mod driver;
pub mod extract;
pub mod file_extractor;
pub mod file_worker;
pub mod markup;
pub mod text;
pub mod ts_wrapper;

// Dependencies pre-added for later port tasks (see CONTRACTS.md); remove each line once used.
use sha1 as _;
