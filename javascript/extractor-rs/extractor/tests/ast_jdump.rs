//! AST and scope extraction of Java-parsed ASTs (JDUMP output, loaded with `codeql_js_ast::load`),
//! compared with the Java extractor's TRAP restricted to the relations that `extract::ast` and
//! `extract::scope` own (see [`filter`]).
//!
//! The hermetic tests use the dumps in `tests/ast/`:
//! - `fixtures.jdump.jsonl`: the synthetic inputs `tests/ast/{scopes.js,extensions.js,
//!   components.jsx,types.ts}`, with the expected TRAP `tests/ast/*.trap`, produced by the
//!   frozen baseline extractor (`Main --experimental --typescript`) and filtered;
//! - `goldens.jdump.jsonl`: a selection of the Java extractor's golden inputs
//!   (`javascript/extractor/tests/*/input`, chosen to cover the remaining node classes and
//!   relations), compared with the goldens in place.
//!
//! To regenerate a dump, run the harness's `jdump` (Java side, outside this repository) on the
//! input and replace the `file` field by the path used here.
//!
//! The ignored test `extract_jdump_output` extracts arbitrary JDUMP output, for differential runs
//! on corpora:
//!
//! ```text
//! JDUMP_JSONL=<file|dir>[:...] AST_TRAP_OUT=<dir> [AST_PROJECT_LAYOUT=<file>] [AST_PLATFORM=node] \
//!     [AST_TRAP_NAMING=golden] cargo test -p codeql-js-extractor --release --test ast_jdump -- --ignored
//! ```
//!
//! Each file goes through `JSExtractor#extract` as ported here (lexical, `JSDoc`, AST, CFG
//! extraction and parse errors), so the TRAP of a differential run is complete apart from the
//! steps of `FileExtractor`/`ScriptExtractor` (`filetype`, the file's `numlines`, the shebang
//! line), the externs flag and inline HTML templates (the hook is a stub).

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use codeql_js_ast::load::{JdumpOutcome, from_jdump_line};
use codeql_js_extractor::extract::ast::{
    AstExtractor, AstHooks, AstOutput, ExtractError, NodeLabels, Platform, SourceType,
    TopLevelKind, add_default_constructors, resolve_platform,
};
use codeql_js_extractor::extract::cfg::CfgExtractor;
use codeql_js_extractor::extract::jsdoc;
use codeql_js_extractor::extract::lexical::LexicalExtractor;
use codeql_js_extractor::extract::metrics::ExtractionMetrics;
use codeql_js_extractor::extract::scope::{FileKind, ScopeManager};
use codeql_js_extractor::extract::textual::TextualExtractor;
use codeql_js_trap::paths::load_layout;
use codeql_js_trap::{Label, LocationManager, PathTransformer, TrapWriter, Value};

struct StubHooks;

impl AstHooks for StubHooks {
    fn extract_embedded_html(
        &mut self,
        _tx: &mut TextualExtractor<'_>,
        _depth: u32,
    ) -> Result<Vec<Label>, ExtractError> {
        Ok(Vec::new())
    }
}

fn source_type(name: &str) -> SourceType {
    match name {
        "SCRIPT" => SourceType::Script,
        "MODULE" => SourceType::Module,
        "CLOSURE_MODULE" => SourceType::ClosureModule,
        "COMMONJS_MODULE" => SourceType::CommonJsModule,
        "ANGULAR_STYLE_TEMPLATE" => SourceType::AngularStyleTemplate,
        _ => SourceType::Auto,
    }
}

/// Extracts one JDUMP line as `JSExtractor` would (without `JSDoc` and CFG); `None` for lines
/// without an AST dump. `base` resolves relative `file` fields.
#[allow(clippy::too_many_lines)] // Follows `ScriptExtractor` and `JSExtractor` step by step.
fn extract_line(
    line: &str,
    paths: &Arc<PathTransformer>,
    config_platform: Platform,
    extract_lines: bool,
    base: Option<&Path>,
) -> Option<(String, Vec<u8>)> {
    let parsed = from_jdump_line(line).unwrap_or_else(|e| panic!("bad JDUMP line: {e}"));
    let JdumpOutcome::Parsed {
        parser,
        source_type: st,
        start_line,
        mut result,
    } = parsed.outcome
    else {
        return None;
    };
    let file = base.map_or_else(|| PathBuf::from(&parsed.file), |b| b.join(&parsed.file));
    let mut tw = TrapWriter::in_memory(Arc::clone(paths));
    let file_label = tw.populate_file(&file);
    let mut lm = LocationManager::new(file.clone(), file_label);
    lm.emit_file_location(&mut tw, file_label, 0, 0, 0, 0);
    tw.bump_id_count(20_000);

    let mut platform = config_platform;
    let mut source_type = source_type(&st);
    let typescript = parser == "typescript";
    if !typescript {
        // ScriptExtractor: a shebang line or a CommonJS module means Node.js.
        if start_line == 2 {
            lm.set_start(2, 1);
            if platform != Platform::Web {
                platform = Platform::Node;
            }
        }
        if source_type == SourceType::CommonJsModule {
            platform = Platform::Node;
        }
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
    let source = Arc::clone(result.ast.source_arc());
    let mut metrics = ExtractionMetrics::new();
    let mut tx = TextualExtractor::new(
        &mut tw,
        &mut lm,
        &source,
        extract_lines,
        &mut metrics,
        &file,
    );
    // Port of JSExtractor#extract(TextualExtractor, String, TopLevelKind, ScopeManager,
    // SourceType, JSParser.Result), minus the externs flag.
    let mut errors = std::mem::take(&mut result.errors);
    let mut lex_tokens = Vec::new();
    let mut lex_comments = Vec::new();
    if result.root.is_some() {
        lex_tokens = std::mem::take(&mut result.tokens);
        lex_comments = std::mem::take(&mut result.comments);
    }
    if let Some(root) = result.root {
        (platform, source_type) = resolve_platform(&result.ast, root, platform, source_type);
        add_default_constructors(&mut result.ast);
    }
    let ast = &result.ast;
    let mut lex = LexicalExtractor::new(&mut tx, ast, &lex_tokens, &lex_comments);
    if let Some(root) = result.root {
        lex.extract_comments(toplevel);
        lex.extract_lines(&source, toplevel);
        lex.extract_tokens(toplevel);
        jsdoc::extract(&mut lex).unwrap_or_else(|e| panic!("{}: {e}", parsed.file));
        lex.purge();
        let mut hooks = StubHooks;
        let mut out = AstOutput {
            tx: lex.textual(),
            scopes: &mut scopes,
            hooks: &mut hooks,
            depth: 0,
        };
        let additional = extractor
            .extract(
                &mut out,
                ast,
                root,
                platform,
                source_type,
                TopLevelKind::Script,
            )
            .unwrap_or_else(|e| panic!("{}: {e}", parsed.file));
        errors.extend(additional);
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
    Some((parsed.file, tw.finish().expect("in-memory TRAP")))
}

fn inputs(spec: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for part in spec.split(':') {
        let p = Path::new(part);
        if p.is_dir() {
            let mut entries: Vec<_> = fs::read_dir(p)
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
                .collect();
            entries.sort();
            files.extend(entries);
        } else {
            files.push(p.to_owned());
        }
    }
    files
}

#[test]
#[ignore = "needs JDUMP output; see the module documentation"]
fn extract_jdump_output() {
    let spec = std::env::var("JDUMP_JSONL").expect("JDUMP_JSONL");
    let out = PathBuf::from(std::env::var("AST_TRAP_OUT").expect("AST_TRAP_OUT"));
    let layout = std::env::var("AST_PROJECT_LAYOUT")
        .ok()
        .map(|l| load_layout(Path::new(&l)).unwrap());
    let paths = Arc::new(PathTransformer::new(layout, false));
    let platform = match std::env::var("AST_PLATFORM").as_deref() {
        Ok("node") => Platform::Node,
        Ok("web") => Platform::Web,
        _ => Platform::Auto,
    };
    let golden_naming = std::env::var("AST_TRAP_NAMING").is_ok_and(|n| n == "golden");
    let (mut extracted, mut failed) = (0, 0);
    for input in inputs(&spec) {
        let text = fs::read_to_string(&input).unwrap();
        for line in text.lines() {
            let line = line.to_owned();
            let paths2 = Arc::clone(&paths);
            let res = std::thread::Builder::new()
                .stack_size(256 << 20)
                .spawn(move || extract_line(&line, &paths2, platform, golden_naming, None))
                .unwrap()
                .join();
            match res {
                Ok(Some((file, trap))) => {
                    let name = if golden_naming {
                        format!(
                            "{}.trap",
                            Path::new(&file).file_name().unwrap().to_string_lossy()
                        )
                    } else {
                        let db = paths
                            .file_as_database_string(Path::new(&file))
                            .replace(':', "_");
                        format!("{}.trap", db.trim_start_matches('/'))
                    };
                    let dest = out.join(name);
                    fs::create_dir_all(dest.parent().unwrap()).unwrap();
                    fs::write(dest, trap).unwrap();
                    extracted += 1;
                }
                Ok(None) => {}
                Err(_) => failed += 1,
            }
        }
    }
    eprintln!("extracted {extracted} files, {failed} failed");
}

/// Restricts TRAP text to the relations owned by AST and scope extraction: tuples of other
/// relations are dropped, `hasLocation` is kept for entities that occur in a kept tuple, and label
/// definitions are kept if a kept tuple (or a kept key) refers to them.
///
/// `locations_default` is dropped because it is emitted once per location, by whichever extractor
/// uses the location first; `hasLocation` tuples refer to locations by their keys.
fn filter(trap: &str) -> String {
    const EXCLUDED: &[&str] = &[
        // Prelude and driver.
        "files",
        "folders",
        "filetype",
        "containerparent",
        "locations_default",
        "extraction_time",
        "extraction_data",
        "js_parse_errors",
        "is_externs",
        "is_nodejs",
        // Lexical and textual extraction.
        "lines",
        "numlines",
        "indentation",
        "tokeninfo",
        "next_token",
        "comments",
        // JSDoc and CFG extraction.
        "jsdoc",
        "jsdoc_tags",
        "jsdoc_tag_descriptions",
        "jsdoc_tag_names",
        "jsdoc_type_exprs",
        "jsdoc_record_field_name",
        "jsdoc_prefix_qualifier",
        "jsdoc_has_new_parameter",
        "jsdoc_errors",
        "successor",
        "entry_cfg_node",
        "exit_cfg_node",
        "guard_node",
        // Template tags and embedded HTML.
        "expr_contains_template_tag_location",
        "xml_element_parent_expression",
        "toplevel_parent_xml_node",
    ];
    let owned = |rel: &str| {
        !EXCLUDED.contains(&rel)
            && !["xml", "json", "yaml", "html", "template_placeholder"]
                .iter()
                .any(|p| rel.starts_with(p))
    };
    let mut defs = std::collections::BTreeMap::new();
    let mut tuples = Vec::new();
    for item in trap_items(trap) {
        if let Some(def) = item.strip_prefix('#') {
            let (id, value) = def.split_once('=').expect("label definition");
            defs.insert(id.parse::<u32>().expect("label"), value);
        } else if !item.starts_with("//") {
            let (rel, args) = item.split_once('(').expect("tuple");
            let args = args.strip_suffix(')').expect("tuple");
            tuples.push((rel, split_args(args)));
        }
    }
    let label = |a: &str| {
        a.strip_prefix('#')
            .map(|l| l.parse::<u32>().expect("label"))
    };
    let mut kept: Vec<&(&str, Vec<&str>)> = tuples
        .iter()
        .filter(|(rel, _)| *rel != "hasLocation" && owned(rel))
        .collect();
    let entities: std::collections::HashSet<u32> = kept
        .iter()
        .flat_map(|(_, args)| args.iter().filter_map(|a| label(a)))
        .collect();
    kept.extend(tuples.iter().filter(|(rel, args)| {
        *rel == "hasLocation" && label(args[0]).is_some_and(|e| entities.contains(&e))
    }));
    let mut used = std::collections::BTreeSet::new();
    let mut todo: Vec<u32> = kept
        .iter()
        .flat_map(|(_, args)| args.iter().filter_map(|a| label(a)))
        .collect();
    while let Some(l) = todo.pop() {
        if let Some(value) = defs.get(&l)
            && used.insert(l)
        {
            // Labels referenced from keys, as in `{#10000}`.
            todo.extend(
                value
                    .split("{#")
                    .skip(1)
                    .filter_map(|r| r.split_once('}')?.0.parse::<u32>().ok()),
            );
        }
    }
    let mut out = String::new();
    for l in used {
        let _ = writeln!(out, "#{l}={}", defs[&l]);
    }
    for (rel, args) in kept {
        let _ = writeln!(out, "{rel}({})", args.join(","));
    }
    out
}

/// The label definitions, tuples and comments of TRAP text (newlines inside strings are content).
fn trap_items(trap: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let (mut start, mut in_string) = (0, false);
    for (i, c) in trap.char_indices() {
        match c {
            '"' => in_string = !in_string,
            '\n' if !in_string => {
                if i > start {
                    items.push(&trap[start..i]);
                }
                start = i + 1;
            }
            _ => {}
        }
    }
    items
}

/// The comma-separated values of a tuple.
fn split_args(args: &str) -> Vec<&str> {
    let mut values = Vec::new();
    let (mut start, mut in_string) = (0, false);
    for (i, c) in args.char_indices() {
        match c {
            '"' => in_string = !in_string,
            ',' if !in_string => {
                values.push(&args[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    values.push(&args[start..]);
    values
}

fn test_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ast")
}

fn on_big_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap()
}

#[test]
fn synthetic_fixtures_match_java() {
    let dump = fs::read_to_string(test_dir().join("fixtures.jdump.jsonl")).unwrap();
    let paths = Arc::new(PathTransformer::new(None, false));
    let mut count = 0;
    for line in dump.lines() {
        let (line, paths) = (line.to_owned(), Arc::clone(&paths));
        let (file, trap) =
            on_big_stack(move || extract_line(&line, &paths, Platform::Auto, false, None)).unwrap();
        let name = Path::new(&file).file_name().unwrap().to_string_lossy();
        let expected = fs::read_to_string(test_dir().join(format!("{name}.trap"))).unwrap();
        assert_eq!(
            filter(&String::from_utf8(trap).unwrap()),
            filter(&expected),
            "{file}"
        );
        count += 1;
    }
    assert_eq!(count, 4);
}

#[test]
fn golden_selection_matches_java() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extractor/tests");
    let dump = fs::read_to_string(test_dir().join("goldens.jdump.jsonl")).unwrap();
    let layout = load_layout(&tests.join("project-layout")).unwrap();
    let paths = Arc::new(PathTransformer::new(Some(layout), false));
    let mut count = 0;
    for line in dump.lines() {
        let (line, paths, base) = (line.to_owned(), Arc::clone(&paths), tests.clone());
        let (file, trap) =
            on_big_stack(move || extract_line(&line, &paths, Platform::Auto, true, Some(&base)))
                .unwrap();
        // The golden of `<group>/input/<name>` is `<group>/output/trap/<name>.trap`.
        let file = tests.join(file);
        let group = file.parent().unwrap().parent().unwrap();
        let name = file.file_name().unwrap().to_string_lossy();
        let golden = group.join(format!("output/trap/{name}.trap"));
        let expected = fs::read_to_string(&golden).unwrap();
        assert_eq!(
            filter(&String::from_utf8(trap).unwrap()),
            filter(&expected),
            "{}",
            golden.display()
        );
        count += 1;
    }
    assert!(count >= 16, "{count} goldens");
}
