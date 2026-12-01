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
use codeql_js_ast as _;
use codeql_js_parser as _;
use codeql_js_trap as _;
use codeql_js_ts as _;
use rayon as _;
use regex as _;
use serde as _;
use serde_json as _;
use sha1 as _;
