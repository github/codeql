//! The parser front end: options from the extractor configuration and the retry with extensions.
//!
//! Port of `com.semmle.js.parser.JcornWrapper`, plus the parts of
//! `com.semmle.js.extractor.ExtractorConfig` it reads (`SourceType`, the dialect flags).

use std::fmt;
use std::sync::Arc;

use codeql_js_ast::{ParseError, ParseResult};
use codeql_js_java::exception::STACK_OVERFLOW;

use super::options::Options;
use super::{Error, Parser, SyntaxError};

/// Port of `com.semmle.js.extractor.ExtractorConfig.SourceType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceType {
    /// A script executed in the global scope.
    Script,
    /// An ES2015 module.
    Module,
    /// A Closure-Library module, defined using `goog.module()`.
    ClosureModule,
    /// A `CommonJS` module that is not also an ES2015 module.
    CommonjsModule,
    /// A template expression, using a dialect similar to that of Angular.
    AngularStyleTemplate,
    /// Automatically determined source type.
    Auto,
}

impl SourceType {
    /// Java's `toString`: the lower-case constant name.
    pub fn as_str(self) -> &'static str {
        match self {
            SourceType::Script => "script",
            SourceType::Module => "module",
            SourceType::ClosureModule => "closure_module",
            SourceType::CommonjsModule => "commonjs_module",
            SourceType::AngularStyleTemplate => "angular_style_template",
            SourceType::Auto => "auto",
        }
    }

    /// The Java constant name (`name()`), as used by `LGTM_INDEX_SOURCE_TYPE`.
    pub fn java_name(self) -> &'static str {
        match self {
            SourceType::Script => "SCRIPT",
            SourceType::Module => "MODULE",
            SourceType::ClosureModule => "CLOSURE_MODULE",
            SourceType::CommonjsModule => "COMMONJS_MODULE",
            SourceType::AngularStyleTemplate => "ANGULAR_STYLE_TEMPLATE",
            SourceType::Auto => "AUTO",
        }
    }

    /// The source type with the given name in any case, as in `LGTM_INDEX_SOURCE_TYPE` (Java
    /// `SourceType.valueOf(StringUtil.uc(name))`).
    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.to_uppercase();
        [
            SourceType::Script,
            SourceType::Module,
            SourceType::ClosureModule,
            SourceType::CommonjsModule,
            SourceType::AngularStyleTemplate,
            SourceType::Auto,
        ]
        .into_iter()
        .find(|t| t.java_name() == name)
    }

    /// Whether the source has its own local scope. Port of `SourceType#hasLocalScope`.
    pub fn has_local_scope(self) -> bool {
        self != SourceType::Script
    }

    /// Whether undeclared variables are declared in the local scope.
    /// Port of `SourceType#hasNoGlobalScope`.
    pub fn has_no_global_scope(self) -> bool {
        self == SourceType::AngularStyleTemplate
    }

    /// Port of `SourceType#isStrictMode`.
    pub fn is_strict_mode(self) -> bool {
        self == SourceType::Module
    }
}

/// The extractor configuration that the parser reads.
///
/// Port of the parser-related part of `com.semmle.js.extractor.ExtractorConfig`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// `new ExtractorConfig(experimental)` sets the ECMAScript version to 2024 (else 2019) and
    /// `esnext`, `mozExtensions`, `jscript`, `v8Extensions` and `e4x` to `experimental`, and
    /// nothing changes them afterwards.
    pub experimental: bool,
    pub tolerate_parse_errors: bool,
}

impl Config {
    /// The defaults of `new ExtractorConfig(experimental)`; `AutoBuild` uses `experimental`, the
    /// legacy `Main` entry point does not unless given `--experimental`.
    pub fn new(experimental: bool) -> Self {
        Config {
            experimental,
            tolerate_parse_errors: true,
        }
    }
}

/// An unchecked Java error thrown by the parser, which fails the extraction of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crash {
    /// Nesting deeper than the parser's guard ([`super::MAX_STACK`]): Java's `StackOverflowError`.
    StackOverflow,
}

impl fmt::Display for Crash {
    /// Formats the crash as Java's `Throwable#toString`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Crash::StackOverflow => f.write_str(STACK_OVERFLOW),
        }
    }
}

impl std::error::Error for Crash {}

/// Whether files with this extension are parsed with JSX from the first attempt.
///
/// Port of com.semmle.js.parser.JcornWrapper#alwaysParseWithJsx.
pub fn always_parse_with_jsx(extension: &str) -> bool {
    // Note that .tsx is not relevant here since this is specifically for the JS parser.
    extension == ".jsx"
}

/// Parses `source` as a program.
///
/// The first attempt parses plain JavaScript (with the `esnext` extensions if configured, and JSX
/// for `.jsx` files); on a
/// syntax error, a second attempt enables all configured extensions and tolerates recoverable
/// errors. The result has no AST if the second attempt fails too.
///
/// Port of com.semmle.js.parser.JcornWrapper#parse.
pub fn parse(
    config: &Config,
    source_type: SourceType,
    extension: &str,
    source: Arc<str>,
) -> Result<ParseResult, Crash> {
    let mut options = Options {
        esnext: config.experimental,
        extensions: false,
        source_type,
        collect_recoverable_errors: false,
        // If the file extension implies JSX syntax, use that in the first parsing attempt. This
        // enables us to parse JSX files that the Flow parser cannot handle due to ambiguous
        // syntax.
        jsx: always_parse_with_jsx(extension),
    };
    let angular = source_type == SourceType::AngularStyleTemplate;

    // First try to parse as a regular JavaScript program.
    let mut parser = Parser::new(options.clone(), Arc::clone(&source), angular);
    match parser.parse() {
        Ok(root) => return Ok(finish(parser, Some(root), Vec::new())),
        Err(Error::StackOverflow) => return Err(Crash::StackOverflow),
        Err(Error::Syntax(_) | Error::InvalidTemplateEscape) => {}
    }

    // If that fails, try to enable all the extensions that we support.
    options.collect_recoverable_errors = config.tolerate_parse_errors;
    // `ExtractorConfig#isJsx` is always true: nothing calls `withJsx`.
    options.jsx = true;
    // Java enables each configured extension, and Flow types if `esnext` is on.
    options.extensions = config.experimental;
    let mut parser = Parser::new(options, source, angular);
    match parser.parse() {
        Ok(root) => Ok(finish(parser, Some(root), Vec::new())),
        Err(Error::Syntax(e)) => Ok(finish(parser, None, vec![*e])),
        Err(Error::StackOverflow) => Err(Crash::StackOverflow),
        Err(Error::InvalidTemplateEscape) => {
            unreachable!("invalid template escapes are caught by the tokenizer")
        }
    }
}

/// Builds the result of a parse attempt; the recoverable errors precede `failure`.
fn finish(
    parser: Parser,
    root: Option<codeql_js_ast::NodeId>,
    failure: Vec<SyntaxError>,
) -> ParseResult {
    let errors = parser
        .recoverable_errors
        .into_iter()
        .chain(failure)
        .map(|e| ParseError::new(e.message, e.position))
        .collect();
    ParseResult {
        ast: parser.ast,
        root,
        tokens: parser.tokens,
        comments: parser.comments,
        errors,
    }
}
