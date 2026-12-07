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

use super::SourceType;

/// Port of `com.semmle.jcorn.Options` (plus `JSXOptions`).
#[derive(Clone, Debug)]
pub(crate) struct Options {
    /// `esnext`, which is on exactly when the ECMAScript version is 2024 rather than 2019 (they
    /// only differ in the allowed regular expression flags).
    pub(crate) esnext: bool,
    /// `mozExtensions`, `jscript`, `v8Extensions`, `e4x` and `allowFlowTypes`, which are on
    /// together.
    pub(crate) extensions: bool,
    /// Java keeps its `SourceType#toString`, `script`, `module`, ...
    pub(crate) source_type: SourceType,
    /// Whether recoverable errors are collected (Java: an `onRecoverableError` callback is set)
    /// rather than thrown.
    pub(crate) collect_recoverable_errors: bool,
    /// Java `options instanceof JSXOptions`.
    pub(crate) jsx: bool,
}
