//! Parser options.
//!
//! Port of `com.semmle.jcorn.Options` and `com.semmle.jcorn.jsx.JSXOptions`, restricted to the
//! options `JcornWrapper` sets: the callbacks become the parser's token, comment and error lists.

use super::SourceType;
use super::identifiers::Dialect;

/// Port of `com.semmle.jcorn.Options.AllowReserved`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AllowReserved {
    Yes,
    No,
}

/// Port of `com.semmle.jcorn.Options` (plus `JSXOptions`).
#[derive(Clone, Debug)]
pub(crate) struct Options {
    pub(crate) allow_return_outside_function: bool,
    pub(crate) allow_import_export_everywhere: bool,
    pub(crate) allow_generated_code_exprs: bool,
    pub(crate) preserve_parens: bool,
    pub(crate) moz_extensions: bool,
    pub(crate) jscript: bool,
    pub(crate) esnext: bool,
    pub(crate) v8_extensions: bool,
    pub(crate) e4x: bool,
    pub(crate) allow_flow_types: bool,
    /// The legacy version number (3, 5, 6, ...).
    pub(crate) ecma_version: i32,
    pub(crate) allow_reserved: AllowReserved,
    /// Java keeps its `SourceType#toString`, `script`, `module`, ...
    pub(crate) source_type: SourceType,
    /// Whether recoverable errors are collected (Java: an `onRecoverableError` callback is set)
    /// rather than thrown.
    pub(crate) collect_recoverable_errors: bool,
    /// Java `options instanceof JSXOptions`.
    pub(crate) jsx: bool,
    /// `JSXOptions.allowNamespacedObjects`.
    pub(crate) jsx_allow_namespaced_objects: bool,
    /// `JSXOptions.allowNamespaces`.
    pub(crate) jsx_allow_namespaces: bool,
}

impl Default for Options {
    // Port of com.semmle.jcorn.Options#Options().
    fn default() -> Self {
        Options {
            allow_return_outside_function: false,
            allow_import_export_everywhere: false,
            allow_generated_code_exprs: true,
            preserve_parens: false,
            moz_extensions: false,
            jscript: false,
            esnext: false,
            v8_extensions: false,
            e4x: false,
            allow_flow_types: false,
            ecma_version: 10,
            allow_reserved: AllowReserved::Yes,
            source_type: SourceType::Script,
            collect_recoverable_errors: false,
            jsx: false,
            jsx_allow_namespaced_objects: true,
            jsx_allow_namespaces: true,
        }
    }
}

impl Options {
    // Port of com.semmle.jcorn.Options#ecmaVersion(int).
    pub(crate) fn set_ecma_version(&mut self, mut ecma_version: i32) {
        if ecma_version >= 2015 {
            ecma_version -= 2009;
        }
        self.ecma_version = ecma_version;
        if ecma_version >= 5 {
            self.allow_reserved = AllowReserved::No;
        }
    }

    // Port of com.semmle.jcorn.Options#getDialect.
    pub(crate) fn dialect(&self) -> Dialect {
        match self.ecma_version {
            3 => Dialect::Ecma3,
            5 => Dialect::Ecma5,
            6 => Dialect::Ecma6,
            8 => Dialect::Ecma8,
            _ => Dialect::Ecma7,
        }
    }

    /// Port of com.semmle.jcorn.jsx.JSXOptions#JSXOptions(Options): turns on JSX, with the
    /// `JSXOptions` defaults.
    pub(crate) fn into_jsx(mut self) -> Self {
        if !self.jsx {
            self.jsx = true;
            self.jsx_allow_namespaced_objects = true;
            self.jsx_allow_namespaces = true;
        }
        self
    }
}
