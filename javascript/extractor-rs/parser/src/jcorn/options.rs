//! Parser options.
//!
//! Port of `com.semmle.jcorn.Options` and `com.semmle.jcorn.jsx.JSXOptions`, restricted to the
//! options `JcornWrapper` sets: the callbacks become the parser's token, comment and error lists.
//!
//! The options `JcornWrapper` never varies are left out and the code is specialised to their
//! values: the ECMAScript version is always 2019 or later (so reserved words are never allowed
//! and the reserved words are those of `Dialect.ECMA_7`), and `allowReturnOutsideFunction`,
//! `allowImportExportEverywhere` (set by `ESNextParser`), `allowGeneratedCodeExprs`,
//! `preserveParens` and both `JSXOptions` namespace flags are always on.

use super::{EcmaVersion, SourceType};

/// Port of `com.semmle.jcorn.Options` (plus `JSXOptions`).
#[derive(Clone, Debug)]
pub(crate) struct Options {
    pub(crate) moz_extensions: bool,
    pub(crate) jscript: bool,
    pub(crate) esnext: bool,
    pub(crate) v8_extensions: bool,
    pub(crate) e4x: bool,
    pub(crate) allow_flow_types: bool,
    /// `Ecma2019` or `Ecma2024`, which only differ in the allowed regular expression flags.
    pub(crate) ecma_version: EcmaVersion,
    /// Java keeps its `SourceType#toString`, `script`, `module`, ...
    pub(crate) source_type: SourceType,
    /// Whether recoverable errors are collected (Java: an `onRecoverableError` callback is set)
    /// rather than thrown.
    pub(crate) collect_recoverable_errors: bool,
    /// Java `options instanceof JSXOptions`.
    pub(crate) jsx: bool,
}
