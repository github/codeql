//! JavaScript extraction of the scripts, event handlers, URLs and template expressions in HTML.
//!
//! Port of `com.semmle.js.extractor.JSExtractor#extract` as `HTMLExtractor#extractSnippet` runs it
//! (to be replaced by the shared port of `JSExtractor` once there is one), with the parser behind
//! [`ScriptParser`]. The JSON check and the parse ([`prepare`]) are separate from the extraction
//! ([`extract_parsed`]) so that the AST extraction can call back into the HTML extractor for
//! templates in the script.

use std::path::Path;

use codeql_js_ast::ParseResult;
use codeql_js_trap::{Label, Value};

use crate::data::json;
use crate::driver::filetype::json_object_start;
use crate::extract::ast::{
    AstExtractor, AstHooks, AstOutput, ExtractError, NodeLabels, Platform, SourceType,
    TopLevelKind, add_default_constructors, resolve_platform,
};
use crate::extract::cfg::CfgExtractor;
use crate::extract::jsdoc;
use crate::extract::lexical::{LexicalExtractor, ParseResultInfo};
use crate::extract::scope::ScopeManager;
use crate::extract::textual::TextualExtractor;

/// Parses scripts the way `JSExtractor#extract` does before extracting them.
pub trait ScriptParser {
    /// Parses `source` with the extractor configuration of the HTML file and `source_type` as
    /// its source type: establishes the source type (`JSExtractor#establishSourceType`, leading
    /// whitespace allowed), parses (`JSParser#parse`; `extension` is the extension of the file the
    /// script is in), and re-parses as a script if a module was guessed but the program has no
    /// import or export (`ES2015Detector`). Returns the source type used and the parse result.
    fn parse(
        &mut self,
        source: &str,
        source_type: SourceType,
        extension: &str,
    ) -> Result<(SourceType, ParseResult), ExtractError>;
}

/// The parts of the extractor configuration that script extraction uses.
#[derive(Clone, Copy, Debug)]
pub struct ScriptConfig {
    /// `ExtractorConfig#isTolerateParseErrors`: whether syntax errors are recorded rather than
    /// ending the extraction.
    pub tolerate_parse_errors: bool,
    /// `ExtractorConfig#getExtractLines`.
    pub extract_lines: bool,
    /// `ExtractorConfig#isExterns`.
    pub externs: bool,
}

/// What [`prepare`] found: a script that is extracted as JSON, or a parse.
pub(super) enum Prepared {
    Json,
    Parsed(SourceType, ParseResult),
}

/// The first part of `JSExtractor#extract(TextualExtractor, String, TopLevelKind,
/// ScopeManager)`: a script that starts like a JSON object is extracted as JSON (Java's
/// `JSONExtractor` never throws the error that would make it try JavaScript instead); any other
/// script is parsed.
pub(super) fn prepare(
    tx: &mut TextualExtractor<'_>,
    source_type: SourceType,
    parser: &mut dyn ScriptParser,
) -> Result<Prepared, ExtractError> {
    let source = tx.source();
    if json_object_start(source.as_bytes()) {
        let units: Vec<u16> = source.encode_utf16().collect();
        json::extract(&units, tx.tw, tx.lm).map_err(|e| match e {
            codeql_js_parser::json::Crash::StackOverflow => ExtractError::StackOverflow,
            crash @ codeql_js_parser::json::Crash::EscapeTableOverrun => {
                ExtractError::Exception(crash.to_string())
            }
        })?;
        return Ok(Prepared::Json);
    }
    let extension = file_extension(tx.lm.source_file());
    let (source_type, result) = parser.parse(source, source_type, &extension)?;
    Ok(Prepared::Parsed(source_type, result))
}

/// Extracts the parsed script `tx.source()` as a toplevel of kind `kind`, returning its label and
/// lines of code. `parse` numbers the script's AST among the parses extracted into the same TRAP
/// writer.
///
/// Port of `JSExtractor#extract(TextualExtractor, String, TopLevelKind, ScopeManager,
/// SourceType, JSParser.Result)` for HTML (platform `WEB`), including `HTMLExtractor#extractSnippet`'s
/// handling of syntax errors that are not tolerated.
#[allow(clippy::too_many_arguments)]
pub(super) fn extract_parsed(
    tx: &mut TextualExtractor<'_>,
    kind: TopLevelKind,
    scopes: &mut ScopeManager,
    source_type: SourceType,
    mut result: ParseResult,
    config: ScriptConfig,
    hooks: &mut dyn AstHooks,
    parse: u32,
    depth: u32,
) -> Result<(Label, ParseResultInfo), ExtractError> {
    let source = tx.source();
    let mut platform = Platform::Web;
    let mut source_type = source_type;
    let mut errors = std::mem::take(&mut result.errors);
    let (tokens, comments) = if result.root.is_some() {
        (
            std::mem::take(&mut result.tokens),
            std::mem::take(&mut result.comments),
        )
    } else {
        (Vec::new(), Vec::new())
    };
    if let Some(root) = result.root {
        (platform, source_type) = resolve_platform(&result.ast, root, platform, source_type);
        add_default_constructors(&mut result.ast);
    }
    let ast = &result.ast;
    let keys = NodeLabels { parse };
    let extractor = AstExtractor::new(tx.tw, tx.lm, keys);
    let toplevel = extractor.toplevel_label();
    let mut lex = LexicalExtractor::new(tx, ast, &tokens, &comments);
    let mut loc = ParseResultInfo::new(0, 0, Vec::new());
    if let Some(root) = result.root {
        lex.extract_comments(toplevel);
        loc = lex.extract_lines(source, toplevel);
        lex.extract_tokens(toplevel);
        jsdoc::extract(&mut lex).map_err(|e| ExtractError::Exception(e.to_string()))?;
        lex.purge();
        let mut out = AstOutput {
            tx: lex.textual(),
            scopes,
            hooks,
            depth,
        };
        errors.extend(extractor.extract(&mut out, ast, root, platform, source_type, kind)?);
        CfgExtractor::new(lex.textual(), toplevel, parse).extract(ast, root);
    } else {
        let tx = lex.textual();
        tx.tw
            .add_tuple("toplevels", &[toplevel.into(), Value::Int(kind as i64)]);
        tx.lm.emit_snippet_location(tx.tw, toplevel, 1, 1, 1, 1);
    }

    for error in &errors {
        let tx = lex.textual();
        if !config.tolerate_parse_errors {
            // HTMLExtractor#extractSnippet: the error, at its position in the file, as a user
            // error.
            let (line, column) = tx
                .lm
                .translate_position(error.position.line, error.position.column);
            let mut translated = error.clone();
            translated.position.line = line;
            translated.position.column = column;
            return Err(ExtractError::User(
                translated
                    .user_error_message()
                    .to_string_lossy()
                    .into_owned(),
            ));
        }
        let key = tx.tw.fresh_label();
        let message = format!("Error: {}", error.message.to_string_lossy());
        let line = tx.line(error.position.line);
        tx.tw.add_tuple(
            "js_parse_errors",
            &[
                key.into(),
                toplevel.into(),
                message.as_str().into(),
                line.into(),
            ],
        );
        let num_lines = tx.num_lines();
        tx.lm.emit_error_location(
            tx.tw,
            key,
            error.position.line,
            error.position.column,
            num_lines,
        );
        lex.extract_lines(source, toplevel);
    }

    let tx = lex.textual();
    if config.externs {
        tx.tw.add_tuple("is_externs", &[toplevel.into()]);
    }
    if platform == Platform::Node && source_type == SourceType::CommonJsModule {
        tx.tw.add_tuple("is_nodejs", &[toplevel.into()]);
    }
    Ok((toplevel, loc))
}

/// The extension of a file name, from its last `.` (Java `FileUtil.extension`, which only
/// differs for compression suffixes such as `.gz`; the parser only looks for `.jsx`).
fn file_extension(file: &Path) -> String {
    let name = file
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    name.rfind('.')
        .map_or_else(String::new, |i| name[i..].to_owned())
}
