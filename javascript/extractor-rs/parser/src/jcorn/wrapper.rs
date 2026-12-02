//! The parser front end: options from the extractor configuration and the retry with extensions.
//!
//! Port of `com.semmle.js.parser.JcornWrapper`, plus the parts of
//! `com.semmle.js.extractor.ExtractorConfig` it reads (`ECMAVersion`, `SourceType`, the dialect
//! flags).

use std::fmt;
use std::sync::Arc;

use codeql_js_ast::{ParseError, ParseResult};
use codeql_js_java::exception::STACK_OVERFLOW;

use super::options::Options;
use super::{Error, Parser, SyntaxError};

/// Port of `com.semmle.js.extractor.ExtractorConfig.ECMAVersion`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EcmaVersion {
    Ecma3,
    Ecma5,
    Ecma2015,
    Ecma2016,
    Ecma2017,
    Ecma2018,
    Ecma2019,
    Ecma2020,
    Ecma2024,
}

impl EcmaVersion {
    const ALL: [EcmaVersion; 9] = [
        EcmaVersion::Ecma3,
        EcmaVersion::Ecma5,
        EcmaVersion::Ecma2015,
        EcmaVersion::Ecma2016,
        EcmaVersion::Ecma2017,
        EcmaVersion::Ecma2018,
        EcmaVersion::Ecma2019,
        EcmaVersion::Ecma2020,
        EcmaVersion::Ecma2024,
    ];

    /// The version number (`3`, `5`, `2015`, ...).
    pub fn version(self) -> i32 {
        match self {
            EcmaVersion::Ecma3 => 3,
            EcmaVersion::Ecma5 => 5,
            EcmaVersion::Ecma2015 => 2015,
            EcmaVersion::Ecma2016 => 2016,
            EcmaVersion::Ecma2017 => 2017,
            EcmaVersion::Ecma2018 => 2018,
            EcmaVersion::Ecma2019 => 2019,
            EcmaVersion::Ecma2020 => 2020,
            EcmaVersion::Ecma2024 => 2024,
        }
    }

    /// The legacy version number (`3`, `5`, `6`, ...), which jcorn uses.
    pub fn legacy_version(self) -> i32 {
        match self {
            EcmaVersion::Ecma3 => 3,
            EcmaVersion::Ecma5 => 5,
            EcmaVersion::Ecma2015 => 6,
            EcmaVersion::Ecma2016 => 7,
            EcmaVersion::Ecma2017 => 8,
            EcmaVersion::Ecma2018 => 9,
            EcmaVersion::Ecma2019 => 10,
            EcmaVersion::Ecma2020 => 11,
            EcmaVersion::Ecma2024 => 15,
        }
    }

    /// The version with the given (legacy) version number.
    ///
    /// Port of com.semmle.js.extractor.ExtractorConfig.ECMAVersion#of.
    pub fn of(version: i32) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|v| v.version() == version || v.legacy_version() == version)
    }
}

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
    pub ecma_version: EcmaVersion,
    pub esnext: bool,
    pub moz_extensions: bool,
    pub jscript: bool,
    pub jsx: bool,
    pub v8_extensions: bool,
    pub e4x: bool,
    pub tolerate_parse_errors: bool,
}

impl Config {
    /// The defaults of `new ExtractorConfig(experimental)`; `AutoBuild` uses `experimental`, the
    /// legacy `Main` entry point does not unless given `--experimental`.
    pub fn new(experimental: bool) -> Self {
        Config {
            ecma_version: if experimental {
                EcmaVersion::Ecma2024
            } else {
                EcmaVersion::Ecma2019
            },
            esnext: experimental,
            moz_extensions: experimental,
            jscript: experimental,
            jsx: true,
            v8_extensions: experimental,
            e4x: experimental,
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
    let mut options = first_attempt_options(config, source_type, extension);
    let angular = source_type == SourceType::AngularStyleTemplate;

    // First try to parse as a regular JavaScript program.
    let mut parser = Parser::new(options.clone(), Arc::clone(&source), angular);
    match parser.parse() {
        Ok(root) => return Ok(finish(parser, Some(root), Vec::new())),
        Err(Error::StackOverflow) => return Err(Crash::StackOverflow),
        Err(Error::Syntax(_) | Error::InvalidTemplateEscape) => {}
    }

    // If that fails, try to enable all the extensions that we support.
    if config.tolerate_parse_errors {
        options.collect_recoverable_errors = true;
    }
    if config.moz_extensions {
        options.moz_extensions = true;
    }
    if config.jscript {
        options.jscript = true;
    }
    if config.jsx {
        options = options.into_jsx();
    }
    if config.v8_extensions {
        options.v8_extensions = true;
    }
    if config.e4x {
        options.e4x = true;
    }
    if config.esnext {
        // allow the flow-parser to parse types.
        options.allow_flow_types = true;
    }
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

/// The options of [`parse`]'s first attempt.
fn first_attempt_options(config: &Config, source_type: SourceType, extension: &str) -> Options {
    let mut options = Options::default();
    options.set_ecma_version(config.ecma_version.legacy_version());
    options.source_type = source_type;
    options.preserve_parens = true;
    options.allow_return_outside_function = true;
    if config.esnext {
        options.esnext = true;
    }
    // If the file extension implies JSX syntax, use that in the first parsing attempt. This
    // enables us to parse JSX files that the Flow parser cannot handle due to ambiguous syntax.
    if always_parse_with_jsx(extension) {
        options = options.into_jsx();
    }
    options
}

/// The outcome of [`parse`]'s first attempt only, for differential tests of the core parser.
///
/// `Err` holds the syntax error's message, including its position suffix.
#[doc(hidden)]
pub fn first_attempt(
    config: &Config,
    source_type: SourceType,
    extension: &str,
    source: Arc<str>,
) -> Result<(), String> {
    let options = first_attempt_options(config, source_type, extension);
    let angular = source_type == SourceType::AngularStyleTemplate;
    match Parser::new(options, source, angular).parse() {
        Ok(_) => Ok(()),
        Err(Error::Syntax(e)) => Err(e.message.to_string()),
        Err(Error::StackOverflow) => Err(Crash::StackOverflow.to_string()),
        Err(Error::InvalidTemplateEscape) => Err("invalid template escape".into()),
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
