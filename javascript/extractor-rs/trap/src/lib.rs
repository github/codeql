//! TRAP output for the JavaScript extractor: labels, keys, string escaping, tuple serialisation,
//! file/folder preludes, locations, the source archive and diagnostics, with gzip or zstd
//! compression.
//!
//! Port of `com.semmle.util.trap.TrapWriter` and related output helpers; see `../CONTRACTS.md`.

#![forbid(unsafe_code)]

pub mod diagnostics;
pub mod java_fmt;
pub mod layout;
pub mod location;
mod lru;
pub mod output;
pub mod paths;
pub mod writer;

pub use location::LocationManager;
pub use output::{ExtractorOutputConfig, SourceArchive, TrapWriterFactory};
pub use paths::PathTransformer;
pub use writer::{Compression, Label, LocalKey, TrapWriter, Value};

// Files are extracted in parallel: each worker thread owns its writers, and the output
// configuration is shared.
const _: () = {
    const fn send<T: Send>() {}
    const fn send_sync<T: Send + Sync>() {}
    send::<TrapWriter>();
    send::<LocationManager>();
    send::<diagnostics::DiagnosticWriter>();
    send_sync::<ExtractorOutputConfig>();
};

// Dependencies pre-added for later port tasks (see CONTRACTS.md); remove each line once used.
use flate2 as _;
use zstd as _;
