//! Whole-file differential checks of HTML extraction with its JavaScript, against the Java
//! extractor's TRAP.
//!
//! Until the Rust JavaScript parser is wired in, the scripts are parsed by the Java extractor's
//! parser through JDUMP's snippet mode (`harness/jdump`, `--snippets=requests.jsonl`): extraction
//! runs in rounds, collecting the scripts it has no parse for, until every script is parsed.
//! Parses are cached in `HTML_FULL_CACHE` (JSONL files keyed by a hash of the request).
//!
//! ```text
//! HTML_FULL_INPUTS=<dir>[:<dir>...]   inputs with the expected TRAP next to them (`<file>.trap`,
//!                                     without `extraction_time`), e.g. the M0 corpus fixtures
//! HTML_FULL_LIST=<file>               or: a list of input files, one per line
//! HTML_FULL_EXPECTED=<dir>            the expected TRAP is `<dir>/<absolute input path>.trap`
//! HTML_FULL_JDUMP=<jdump launcher>    run as `<launcher> --snippets=requests.jsonl > out.jsonl`
//! HTML_FULL_CACHE=<dir>               parse cache
//! HTML_FULL_PARSER=jcorn|jcorn-all    parse with the Rust parser (with the source type Java chose),
//!                                     except Angular template expressions unless `jcorn-all`
//! cargo test -p codeql-js-extractor --release --test html_full -- --ignored --nocapture
//! ```
//!
//! The inputs and the corpus are not part of the repository (third-party code). The hermetic
//! [`fixtures_match_java`] runs the same pipeline on the synthetic inputs in `tests/html/`, with
//! JDUMP's parses of their scripts (`snippets.jdump.jsonl`, by request hash) and JavaScript and
//! TypeScript files (`files.jdump.jsonl`), and the TRAP the Java extractor wrote for them (after
//! the path-dependent prelude, i.e. from the line after `extraction_data`).

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use codeql_js_ast::load::{JdumpOutcome, from_jdump_line};
use codeql_js_ast::{Ast, ParseResult};
use codeql_js_extractor::extract::ast::{ExtractError, SourceType};
use codeql_js_extractor::extract::metrics::ExtractionMetrics;
use codeql_js_extractor::extract::textual::{self, TextualExtractor};
use codeql_js_extractor::markup::html::{
    HtmlConfig, HtmlExtractor, HtmlHandling, ScriptConfig, ScriptParser, TypeScriptSnippets,
    VirtualSourceRoot,
};
use codeql_js_extractor::text::{Charset, decode_source};
use codeql_js_trap::{LocationManager, PathTransformer, TrapWriter};
use sha1::{Digest, Sha1};

const HTML_EXTENSIONS: &[&str] = &[
    ".htm",
    ".html",
    ".xhtm",
    ".xhtml",
    ".vue",
    ".hbs",
    ".ejs",
    ".njk",
    ".jsp",
    ".html.erb",
    ".html.dot",
];

fn source_type_name(st: SourceType) -> &'static str {
    match st {
        SourceType::Script => "SCRIPT",
        SourceType::Module => "MODULE",
        SourceType::ClosureModule => "CLOSURE_MODULE",
        SourceType::CommonJsModule => "COMMONJS_MODULE",
        SourceType::AngularStyleTemplate => "ANGULAR_STYLE_TEMPLATE",
        SourceType::Auto => "AUTO",
    }
}

fn parse_source_type(name: &str) -> SourceType {
    match name {
        "SCRIPT" => SourceType::Script,
        "MODULE" => SourceType::Module,
        "CLOSURE_MODULE" => SourceType::ClosureModule,
        "COMMONJS_MODULE" => SourceType::CommonJsModule,
        "ANGULAR_STYLE_TEMPLATE" => SourceType::AngularStyleTemplate,
        _ => SourceType::Auto,
    }
}

/// A JSON string literal.
fn json(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Parses from the cache of JDUMP snippet parses, recording the requests it cannot answer (and
/// answering them with a failed parse).
struct CachedParser<'c> {
    cache: &'c HashMap<String, String>,
    missing: Vec<String>,
    /// `HTML_FULL_PARSER=jcorn`: parse with the Rust parser (jcorn) instead, with the source type
    /// Java chose (from the cache); `jcorn-all` also for Angular template expressions, whose
    /// parser is not ported yet.
    jcorn: Option<bool>,
}

fn jcorn_mode() -> Option<bool> {
    match std::env::var("HTML_FULL_PARSER").as_deref() {
        Ok("jcorn") => Some(false),
        Ok("jcorn-all") => Some(true),
        _ => None,
    }
}

impl ScriptParser for CachedParser<'_> {
    fn parse(
        &mut self,
        source: &str,
        source_type: SourceType,
        extension: &str,
    ) -> Result<(SourceType, ParseResult), ExtractError> {
        let st = source_type;
        let digest = Sha1::digest(format!("{}\0{extension}\0{source}", source_type_name(st)));
        let id = digest.iter().fold(String::new(), |mut id, b| {
            let _ = write!(id, "{b:02x}");
            id
        });
        let Some(line) = self.cache.get(&id) else {
            self.missing.push(format!(
                "{{\"id\":{},\"source\":{},\"sourceType\":\"{}\",\"extension\":{}}}",
                json(&id),
                json(source),
                source_type_name(st),
                json(extension)
            ));
            let result = ParseResult {
                ast: Ast::new(Arc::from(source)),
                root: None,
                tokens: Vec::new(),
                comments: Vec::new(),
                errors: Vec::new(),
            };
            return Ok((st, result));
        };
        if let Some(all) = self.jcorn
            && (all || st != SourceType::AngularStyleTemplate)
            && line.contains("\"sourceType\":")
        {
            return jcorn_parse(line, source, extension);
        }
        match from_jdump_line(line)
            .unwrap_or_else(|e| panic!("bad JDUMP line: {e}"))
            .outcome
        {
            JdumpOutcome::Parsed {
                source_type: used,
                result,
                ..
            } => Ok((parse_source_type(&used), *result)),
            JdumpOutcome::Skipped(r) => panic!("snippet skipped: {r}"),
            JdumpOutcome::Exception(e) => Err(ExtractError::Exception(
                e.lines().next().unwrap_or_default().to_owned(),
            )),
        }
    }
}

/// Parses with the Rust parser, with the source type Java chose (in the JDUMP `line`).
fn jcorn_parse(
    line: &str,
    source: &str,
    extension: &str,
) -> Result<(SourceType, ParseResult), ExtractError> {
    use codeql_js_parser::jcorn;
    let used = line
        .split_once("\"sourceType\":\"")
        .and_then(|(_, r)| r.split('"').next())
        .expect("sourceType");
    let used = parse_source_type(used);
    let jcorn_type = match used {
        SourceType::Script => jcorn::SourceType::Script,
        SourceType::Module => jcorn::SourceType::Module,
        SourceType::ClosureModule => jcorn::SourceType::ClosureModule,
        SourceType::CommonJsModule => jcorn::SourceType::CommonjsModule,
        SourceType::AngularStyleTemplate => jcorn::SourceType::AngularStyleTemplate,
        SourceType::Auto => jcorn::SourceType::Auto,
    };
    let result = jcorn::parse(
        &jcorn::Config::new(true),
        jcorn_type,
        extension,
        Arc::from(source),
    )
    .map_err(|_| ExtractError::StackOverflow)?;
    Ok((used, result))
}

fn load_cache(dir: &Path) -> HashMap<String, String> {
    let mut cache = HashMap::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return cache;
    };
    for entry in entries.flatten() {
        if entry.path().extension().is_some_and(|e| e == "jsonl") {
            add_to_cache(&mut cache, &entry.path());
        }
    }
    cache
}

/// Adds the JDUMP lines of `file` to the cache, keyed by their `file` field.
fn add_to_cache(cache: &mut HashMap<String, String>, file: &Path) {
    let text = std::fs::read_to_string(file).unwrap();
    for line in text.lines() {
        let id = line
            .strip_prefix("{\"file\":\"")
            .and_then(|l| l.split('"').next())
            .unwrap_or_else(|| panic!("bad cache line in {}", file.display()));
        cache.insert(id.to_owned(), line.to_owned());
    }
}

/// Extracts an HTML file the way `FileExtractor` does (prelude, HTML extraction, `numlines`,
/// `filetype`), returning the TRAP and the scripts without a parse.
fn extract_html_file(
    path: &Path,
    cache: &HashMap<String, String>,
    typescript: &TypeScriptSnippets,
) -> Extracted {
    // Port of FileExtractor's `WholeIO#strictread`.
    let source = decode_source(&std::fs::read(path).unwrap(), Charset::UTF_8);
    let mut tw = TrapWriter::in_memory(Arc::new(PathTransformer::new(None, false)));
    let file = tw.populate_file(path);
    let mut lm = LocationManager::new(path.to_owned(), file);
    lm.emit_file_location(&mut tw, file, 0, 0, 0, 0);
    let mut metrics = ExtractionMetrics::new();
    metrics.set_file_label(file);
    metrics.set_length(source.encode_utf16().count() as i32);
    metrics.write_data_to_trap(&mut tw);
    tw.bump_id_count(20_000);
    let mut parser = CachedParser {
        cache,
        missing: Vec::new(),
        jcorn: jcorn_mode(),
    };
    let loc = {
        let mut tx = TextualExtractor::new(&mut tw, &mut lm, &source, false, &mut metrics, path);
        let mut html = HtmlExtractor::new(html_config(), &mut parser, Some(typescript), 0);
        html.extract(&mut tx)?
    };
    tw.add_tuple(
        "numlines",
        &[
            file.into(),
            textual::num_lines(&source).into(),
            loc.lines_of_code.into(),
            loc.lines_of_comments.into(),
        ],
    );
    tw.add_tuple("filetype", &[file.into(), "html".into()]);
    Ok((tw.finish().unwrap(), parser.missing))
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// Runs JDUMP on the requests and adds the parses to the cache directory.
fn fetch_parses(jdump: &str, cache_dir: &Path, round: usize, requests: &[String]) {
    std::fs::create_dir_all(cache_dir).unwrap();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let req = std::env::temp_dir().join(format!("html-full-requests-{stamp}-{round}.json"));
    std::fs::write(&req, requests.join("\n") + "\n").unwrap();
    let out = Command::new(jdump)
        .arg(format!("--snippets={}", req.display()))
        .output()
        .unwrap();
    std::fs::remove_file(&req).unwrap();
    assert!(
        out.status.success(),
        "jdump failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    // Published by renaming, so that a cache is never read half-written.
    let partial = cache_dir.join(format!("parses-{stamp}-{round}.partial"));
    std::fs::write(&partial, out.stdout).unwrap();
    std::fs::rename(
        &partial,
        cache_dir.join(format!("parses-{stamp}-{round}.jsonl")),
    )
    .unwrap();
}

#[test]
#[ignore = "needs the M0 corpus and JDUMP; see the module documentation"]
fn html_files_match_java() {
    let jdump = std::env::var("HTML_FULL_JDUMP").expect("HTML_FULL_JDUMP");
    let cache_dir = PathBuf::from(std::env::var("HTML_FULL_CACHE").expect("HTML_FULL_CACHE"));
    let mut files = Vec::new();
    if let Ok(list) = std::env::var("HTML_FULL_LIST") {
        let text = std::fs::read_to_string(list).unwrap();
        files.extend(text.lines().filter(|l| !l.is_empty()).map(PathBuf::from));
    } else {
        let inputs = std::env::var("HTML_FULL_INPUTS").expect("HTML_FULL_INPUTS");
        for dir in inputs.split(':') {
            walk(Path::new(dir), &mut files);
        }
    }
    files.retain(|f| {
        let name = f.to_string_lossy();
        HTML_EXTENSIONS.iter().any(|e| name.ends_with(e)) && expected_trap(&name).exists()
    });
    assert!(!files.is_empty(), "no HTML inputs with expected TRAP");
    let virtual_root = cache_dir.join("virtual");
    let mut round = 0;
    loop {
        let cache = load_cache(&cache_dir.join("parses"));
        let typescript = TypeScriptSnippets::new(VirtualSourceRoot::new(
            Some(PathBuf::from("/")),
            Some(virtual_root.clone()),
        ));
        let mut requests = Vec::new();
        let mut results = Vec::new();
        for f in &files {
            let res = std::thread::scope(|s| {
                std::thread::Builder::new()
                    .stack_size(codeql_js_parser::jcorn::STACK_SIZE)
                    .spawn_scoped(s, || extract_html_file(f, &cache, &typescript))
                    .unwrap()
                    .join()
                    .unwrap()
            });
            if let Ok((_, missing)) = &res {
                requests.extend(missing.iter().cloned());
            }
            results.push(res);
        }
        requests.sort();
        requests.dedup();
        if !requests.is_empty() && round < 6 {
            eprintln!("round {round}: {} scripts to parse", requests.len());
            fetch_parses(&jdump, &cache_dir.join("parses"), round, &requests);
            round += 1;
            continue;
        }
        let results = (files.iter())
            .map(|f| f.to_string_lossy().into_owned())
            .zip(results)
            .collect();
        assert_eq!(compare(results), 0);
        break;
    }
}

/// Extracts a JavaScript or TypeScript file parsed by JDUMP (`line`) as `FileExtractor` and
/// `JSExtractor` do, with the HTML extractor for inline templates. Returns the TRAP and the
/// template scripts without a parse.
///
/// Port of `JSExtractor#extract` as in `tests/ast_jdump.rs` (without the shebang line and the
/// externs flag), plus `FileExtractor`'s prelude, `numlines` and `filetype`.
#[allow(clippy::too_many_lines)]
fn extract_js_file(line: &str, cache: &HashMap<String, String>, base: Option<&Path>) -> Extracted {
    use codeql_js_extractor::extract::ast::{
        AstExtractor, AstOutput, NodeLabels, Platform, TopLevelKind, add_default_constructors,
        resolve_platform,
    };
    use codeql_js_extractor::extract::cfg::CfgExtractor;
    use codeql_js_extractor::extract::jsdoc;
    use codeql_js_extractor::extract::lexical::LexicalExtractor;
    use codeql_js_extractor::extract::scope::{FileKind, ScopeManager};
    use codeql_js_trap::Value;

    let parsed = from_jdump_line(line).unwrap_or_else(|e| panic!("bad JDUMP line: {e}"));
    let JdumpOutcome::Parsed {
        parser,
        source_type: st,
        start_line,
        mut result,
    } = parsed.outcome
    else {
        panic!("{}: not parsed", parsed.file);
    };
    assert_eq!(start_line, 1, "shebang lines are not supported here");
    let file = base.map_or_else(|| PathBuf::from(&parsed.file), |b| b.join(&parsed.file));
    let typescript = parser == "typescript";
    let source = Arc::clone(result.ast.source_arc());
    let mut tw = TrapWriter::in_memory(Arc::new(PathTransformer::new(None, false)));
    let file_label = tw.populate_file(&file);
    let mut lm = LocationManager::new(file.clone(), file_label);
    lm.emit_file_location(&mut tw, file_label, 0, 0, 0, 0);
    let mut metrics = ExtractionMetrics::new();
    metrics.set_file_label(file_label);
    metrics.set_length(source.encode_utf16().count() as i32);
    metrics.write_data_to_trap(&mut tw);
    tw.bump_id_count(20_000);

    let mut platform = Platform::Auto;
    let mut source_type = parse_source_type(&st);
    if source_type == SourceType::CommonJsModule {
        platform = Platform::Node;
    }
    let (ecma, file_kind) = if typescript {
        let dts = parsed.file.ends_with(".d.ts");
        (
            2017,
            if dts {
                FileKind::TypeScriptDeclaration
            } else {
                FileKind::Plain
            },
        )
    } else {
        (2024, FileKind::Plain)
    };
    let mut scopes = ScopeManager::new(&mut tw, ecma, file_kind);
    let extractor = AstExtractor::new(&mut tw, &lm, NodeLabels { parse: 0 });
    let toplevel = extractor.toplevel_label();
    let mut tx = TextualExtractor::new(&mut tw, &mut lm, &source, false, &mut metrics, &file);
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
    let mut parser = CachedParser {
        cache,
        missing: Vec::new(),
        jcorn: jcorn_mode(),
    };
    let mut lex = LexicalExtractor::new(&mut tx, ast, &tokens, &comments);
    let (mut lines_of_code, mut lines_of_comments) = (0, 0);
    if let Some(root) = result.root {
        lex.extract_comments(toplevel);
        let loc = lex.extract_lines(&source, toplevel);
        (lines_of_code, lines_of_comments) = (loc.lines_of_code, loc.lines_of_comments);
        lex.extract_tokens(toplevel);
        jsdoc::extract(&mut lex).unwrap();
        lex.purge();
        let mut html = HtmlExtractor::new(html_config(), &mut parser, None, 1);
        let mut out = AstOutput {
            tx: lex.textual(),
            scopes: &mut scopes,
            hooks: &mut html,
            depth: 0,
        };
        errors.extend(extractor.extract(
            &mut out,
            ast,
            root,
            platform,
            source_type,
            TopLevelKind::Script,
        )?);
        CfgExtractor::new(lex.textual(), toplevel, 0).extract(ast, root);
    } else {
        let tx = lex.textual();
        tx.tw
            .add_tuple("toplevels", &[toplevel.into(), Value::Int(0)]);
        tx.lm.emit_snippet_location(tx.tw, toplevel, 1, 1, 1, 1);
    }
    for error in &errors {
        let tx = lex.textual();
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
        lex.extract_lines(&source, toplevel);
    }
    let tx = lex.textual();
    if platform == Platform::Node && source_type == SourceType::CommonJsModule {
        tx.tw.add_tuple("is_nodejs", &[toplevel.into()]);
    }
    drop(lex);
    tw.add_tuple(
        "numlines",
        &[
            file_label.into(),
            textual::num_lines(&source).into(),
            lines_of_code.into(),
            lines_of_comments.into(),
        ],
    );
    let file_type = if typescript {
        "typescript"
    } else {
        "javascript"
    };
    tw.add_tuple("filetype", &[file_label.into(), file_type.into()]);
    Ok((tw.finish().unwrap(), parser.missing))
}

fn html_config() -> HtmlConfig {
    HtmlConfig {
        ecma_version: 2024,
        source_type: SourceType::Auto,
        handling: HtmlHandling::Elements,
        script: ScriptConfig {
            tolerate_parse_errors: true,
            extract_lines: false,
            externs: false,
        },
    }
}

/// JavaScript and TypeScript files with Angular inline templates (`template: '...'`):
/// `HTML_FULL_JS_DUMPS` is JDUMP's output for the files (file mode), whose expected TRAP is next
/// to them as for `html_files_match_java`.
#[test]
#[ignore = "needs JDUMP output for the inputs; see the module documentation"]
fn js_files_with_templates_match_java() {
    let dumps = std::env::var("HTML_FULL_JS_DUMPS").expect("HTML_FULL_JS_DUMPS");
    let jdump = std::env::var("HTML_FULL_JDUMP").expect("HTML_FULL_JDUMP");
    let cache_dir = PathBuf::from(std::env::var("HTML_FULL_CACHE").expect("HTML_FULL_CACHE"));
    let mut lines = Vec::new();
    for f in dumps.split(':') {
        let text = std::fs::read_to_string(f).unwrap();
        lines.extend(text.lines().map(str::to_owned));
    }
    assert!(!lines.is_empty(), "no JDUMP lines");
    let mut round = 0;
    loop {
        let cache = load_cache(&cache_dir.join("parses"));
        let mut requests = Vec::new();
        let mut results = Vec::new();
        for line in &lines {
            let file = line
                .strip_prefix("{\"file\":\"")
                .and_then(|l| l.split('"').next())
                .unwrap()
                .to_owned();
            let l = line.clone();
            let cache2 = &cache;
            let res = std::thread::scope(|s| {
                std::thread::Builder::new()
                    .stack_size(codeql_js_parser::jcorn::STACK_SIZE)
                    .spawn_scoped(s, move || extract_js_file(&l, cache2, None))
                    .unwrap()
                    .join()
                    .unwrap()
            });
            if let Ok((_, missing)) = &res {
                requests.extend(missing.iter().cloned());
            }
            results.push((file, res));
        }
        requests.sort();
        requests.dedup();
        if !requests.is_empty() && round < 6 {
            eprintln!("round {round}: {} scripts to parse", requests.len());
            fetch_parses(&jdump, &cache_dir.join("parses"), round, &requests);
            round += 1;
            continue;
        }
        let bad = compare(results);
        assert_eq!(bad, 0);
        break;
    }
}

/// The expected TRAP of an input file.
fn expected_trap(file: &str) -> PathBuf {
    match std::env::var("HTML_FULL_EXPECTED") {
        Ok(dir) => PathBuf::from(format!("{dir}{file}.trap")),
        Err(_) => PathBuf::from(format!("{file}.trap")),
    }
}

/// The TRAP of a file and the scripts without a parse.
type Extracted = Result<(Vec<u8>, Vec<String>), ExtractError>;

/// Compares extraction results with the expected TRAP files `<file>.trap`, returning the number
/// of differences.
fn compare(results: Vec<(String, Extracted)>) -> usize {
    let total = results.len();
    let mut bad = Vec::new();
    for (name, res) in results {
        let expected = std::fs::read(expected_trap(&name)).unwrap();
        match res {
            Err(e) => bad.push(format!("{name}: {e}")),
            Ok((got, _)) if got != expected => {
                let (got, expected) = (
                    String::from_utf8_lossy(&got),
                    String::from_utf8_lossy(&expected),
                );
                let line = got
                    .lines()
                    .zip(expected.lines())
                    .position(|(a, b)| a != b)
                    .unwrap_or(0);
                bad.push(format!(
                    "{name}:{}\n  exp: {}\n  got: {}",
                    line + 1,
                    expected
                        .lines()
                        .nth(line)
                        .unwrap_or("")
                        .chars()
                        .take(200)
                        .collect::<String>(),
                    got.lines()
                        .nth(line)
                        .unwrap_or("")
                        .chars()
                        .take(200)
                        .collect::<String>()
                ));
            }
            Ok(_) => {}
        }
    }
    for b in bad.iter().take(40) {
        eprintln!("{b}");
    }
    eprintln!("{}/{total} files differ", bad.len());
    bad.len()
}

/// The TRAP after the path-dependent prelude (which ends with `extraction_data`).
fn after_prelude(trap: &[u8]) -> String {
    let text = String::from_utf8_lossy(trap);
    let start = text
        .find("\nextraction_data(")
        .and_then(|i| text[i + 1..].find('\n').map(|j| i + 1 + j + 1))
        .expect("extraction_data");
    text[start..].to_owned()
}

#[test]
fn fixtures_match_java() {
    use codeql_js_extractor::extract::ast::TopLevelKind;
    use codeql_js_extractor::markup::html::FileSnippet;

    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/html");
    let mut cache = HashMap::new();
    add_to_cache(&mut cache, &dir.join("snippets.jdump.jsonl"));
    let temp = tempfile::tempdir().unwrap();
    let virtual_root = temp.path().to_owned();
    let typescript = TypeScriptSnippets::new(VirtualSourceRoot::new(
        Some(dir.clone()),
        Some(virtual_root.clone()),
    ));
    let mut failures = Vec::new();
    for name in ["page.html", "module.html", "component.vue", "view.ejs"] {
        let (got, missing) = std::thread::scope(|s| {
            std::thread::Builder::new()
                .stack_size(codeql_js_parser::jcorn::STACK_SIZE)
                .spawn_scoped(s, || {
                    extract_html_file(&dir.join(name), &cache, &typescript)
                })
                .unwrap()
                .join()
                .unwrap()
        })
        .unwrap();
        assert_eq!(
            missing,
            Vec::<String>::new(),
            "{name}: scripts without a parse"
        );
        let expected = std::fs::read_to_string(dir.join(format!("{name}.trap"))).unwrap();
        if after_prelude(&got) != expected {
            failures.push(name.to_owned());
        }
    }
    let files = std::fs::read_to_string(dir.join("files.jdump.jsonl")).unwrap();
    for line in files.lines() {
        let line = line.to_owned();
        let (dir2, cache2) = (&dir, &cache);
        let (name, got, missing) = std::thread::scope(|s| {
            std::thread::Builder::new()
                .stack_size(codeql_js_parser::jcorn::STACK_SIZE)
                .spawn_scoped(s, move || {
                    let name = from_jdump_line(&line).unwrap().file;
                    let (got, missing) = extract_js_file(&line, cache2, Some(dir2)).unwrap();
                    (name, got, missing)
                })
                .unwrap()
                .join()
                .unwrap()
        });
        assert_eq!(
            missing,
            Vec::<String>::new(),
            "{name}: scripts without a parse"
        );
        let expected = std::fs::read_to_string(dir.join(format!("{name}.trap"))).unwrap();
        if after_prelude(&got) != expected {
            failures.push(name);
        }
    }
    assert_eq!(failures, Vec::<String>::new());

    // The TypeScript script of the Vue file, for the TypeScript phase.
    let vue_ts = virtual_root.join("component.vue.ts");
    assert_eq!(
        std::fs::read_to_string(&vue_ts).unwrap(),
        "\nlet n: number = 1;\n"
    );
    assert_eq!(
        typescript.snippets(),
        [(
            vue_ts,
            FileSnippet {
                original_file: dir.join("component.vue"),
                line: 7,
                column: 19,
                toplevel_kind: TopLevelKind::InlineScript,
                source_type: SourceType::Module,
            }
        )]
    );
}
