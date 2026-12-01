//! JavaScript and TypeScript file extraction (`extract::js_file`) of Java-parsed ASTs: JDUMP
//! output, loaded with `codeql_js_ast::load`, stands in for the parsers. The TRAP is compared with
//! the Java extractor's.
//!
//! The hermetic tests use the dumps in `tests/ast/`:
//! - `goldens.jdump.jsonl`: a selection of the Java extractor's golden inputs
//!   (`javascript/extractor/tests/*/input`), whose whole TRAP files are compared with the goldens
//!   in place;
//! - `fixtures.jdump.jsonl`: the synthetic inputs `tests/ast/{scopes.js,extensions.js,
//!   components.jsx,types.ts}`, with expected TRAP from the frozen baseline extractor (`Main
//!   --experimental --typescript`) restricted to the relations of AST and scope extraction (see
//!   [`filter`]).
//!
//! To regenerate a dump, run the harness's `jdump` (Java side, outside this repository) on the
//! input and replace the `file` field by the path used here.
//!
//! The ignored test `extract_jdump_output` extracts arbitrary JDUMP output, for differential runs
//! on corpora and the goldens:
//!
//! ```text
//! JDUMP_JSONL=<file|dir>[:...] AST_TRAP_OUT=<dir> [AST_GOLDEN=1] [AST_PARSER=jcorn] \
//!     cargo test -p codeql-js-extractor --release --test js_file -- --ignored
//! ```
//!
//! Files are read from disk (the dump's `file`), as `FileExtractor` does; the TRAP files are named
//! after the database path, or with `AST_GOLDEN=1` after the file name with the golden layout and
//! each golden group's `options.json`. With `AST_PARSER=jcorn`, JavaScript files are parsed with
//! the Rust jcorn port (the dumps then only select the files and provide TypeScript ASTs).

mod common;

use std::cell::RefCell;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use codeql_js_ast::load::{JdumpOutcome, from_jdump_line};
use codeql_js_ast::{Ast, ParseResult};
use codeql_js_extractor::extract::ast::{AstHooks, Platform, SourceType};
use codeql_js_extractor::extract::js_file::{
    FileError, Jcorn, JsConfig, JsContext, JsFileType, JsParser, PackageTypes, write_trap,
};
use codeql_js_extractor::extract::textual::TextualExtractor;
use codeql_js_extractor::text::{Charset, decode_source};
use codeql_js_parser::jcorn;
use codeql_js_trap::{Label, PathTransformer, TrapWriter};

struct StubHooks;

impl AstHooks for StubHooks {
    fn extract_embedded_html(&mut self, _tx: &mut TextualExtractor<'_>, _depth: u32) -> Vec<Label> {
        Vec::new()
    }
}

/// The options of a golden test group (`<group>/options.json`), as `TrapTests` passes them to
/// `Main`: `--experimental`, `--externs`, `--nodejs`, `--default-encoding`; lines are extracted.
struct GoldenOptions {
    config: JsConfig,
    encoding: String,
    experimental: bool,
}

fn golden_options(group: &Path) -> GoldenOptions {
    let options = fs::read_to_string(group.join("options.json")).unwrap_or_default();
    let options: serde_json::Value = serde_json::from_str(&options).unwrap_or_default();
    let flag = |name: &str| options.get(name).and_then(|v| v.as_bool()) == Some(true);
    let mut config = JsConfig::new(flag("experimental"));
    config.externs = flag("externs");
    if flag("nodejs") {
        config.platform = Platform::Node;
    }
    config.extract_lines = true;
    let encoding = options
        .get("default-encoding")
        .and_then(|v| v.as_str())
        .unwrap_or("UTF-8")
        .to_owned();
    GoldenOptions {
        config,
        encoding,
        experimental: flag("experimental"),
    }
}

fn source_type(name: &str) -> SourceType {
    SourceType::from_name(name).expect("source type")
}

/// Extracts the file of one JDUMP line as `FileExtractor` would, with the dumped parse result as
/// the parser's; `None` for lines of files that are neither JavaScript nor TypeScript.
///
/// The file is read from `base`/`file` (or `file`), and the TRAP gets path `trap_path` if given.
/// With `jcorn`, JavaScript files are parsed with the Rust jcorn port instead.
fn extract_line(
    line: &str,
    paths: &Arc<PathTransformer>,
    config: &JsConfig,
    encoding: &str,
    base: Option<&Path>,
    trap_path: Option<&Path>,
    jcorn: Option<jcorn::Config>,
) -> Option<(PathBuf, Result<Vec<u8>, FileError>)> {
    let parsed = from_jdump_line(line).unwrap_or_else(|e| panic!("bad JDUMP line: {e}"));
    let file = base.map_or_else(|| PathBuf::from(&parsed.file), |b| b.join(&parsed.file));
    let (file_type, dumped) = match parsed.outcome {
        JdumpOutcome::Parsed {
            parser,
            source_type: st,
            result,
            ..
        } => {
            let file_type = if parser == "typescript" {
                JsFileType::TypeScript
            } else {
                JsFileType::JavaScript
            };
            (file_type, Some((source_type(&st), *result)))
        }
        // Minified files and JSON objects in JavaScript files are not parsed by Java.
        JdumpOutcome::Skipped(reason)
            if reason.contains("minified") || reason.contains("as JSON") =>
        {
            (JsFileType::JavaScript, None)
        }
        _ => return None,
    };
    let bytes = fs::read(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    let source = decode_source(&bytes, Charset::for_name(encoding).expect("charset"));

    // The dumped result is the final parse; an earlier parse (a module guess that Java then
    // re-parsed as a script) only needs to fail the ES2015 check.
    let (dumped_type, dumped_result) = dumped.unzip();
    let result = RefCell::new(dumped_result);
    let dumped_parser = |src: &str, st: SourceType, _ext: &str| -> Result<ParseResult, FileError> {
        if Some(st) == dumped_type {
            let result = result.borrow_mut().take().expect("parsed twice");
            assert_eq!(result.source(), src, "{}", file.display());
            Ok(result)
        } else {
            assert_eq!(
                st,
                SourceType::Module,
                "{}: unexpected parse",
                file.display()
            );
            Ok(ParseResult {
                ast: Ast::new(src.into()),
                root: None,
                tokens: Vec::new(),
                comments: Vec::new(),
                errors: Vec::new(),
            })
        }
    };
    let jcorn = jcorn.map(Jcorn);
    let js_parser: &dyn JsParser = match &jcorn {
        Some(jcorn) => jcorn,
        None => &dumped_parser,
    };
    let ts_parser = |_file: &Path, _src: &str| -> Result<ParseResult, FileError> {
        Ok(result.borrow_mut().take().expect("parsed twice"))
    };
    let package_types = PackageTypes::default();
    let mut hooks = StubHooks;
    let mut cx = JsContext {
        config,
        package_types: &package_types,
        js_parser,
        ts_parser: &ts_parser,
        hooks: &mut hooks,
    };
    let mut tw = TrapWriter::in_memory(Arc::clone(paths));
    let trap_file = trap_path.unwrap_or(&file);
    let res = write_trap(&mut tw, trap_file, &source, file_type, None, &mut cx)
        .map(|_| tw.finish().expect("in-memory TRAP"));
    Some((file, res))
}

/// Drops the non-deterministic `extraction_data` and `extraction_time` tuples (Java's golden tests
/// do not write them).
fn deterministic(trap: &[u8]) -> String {
    let text = String::from_utf8(trap.to_vec()).expect("UTF-8 TRAP");
    text.split_inclusive('\n')
        .filter(|l| !l.starts_with("extraction_data(") && !l.starts_with("extraction_time("))
        .collect()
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

fn on_big_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(jcorn::STACK_SIZE)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap()
}

#[test]
#[ignore = "needs JDUMP output; see the module documentation"]
fn extract_jdump_output() {
    let spec = std::env::var("JDUMP_JSONL").expect("JDUMP_JSONL");
    let out = PathBuf::from(std::env::var("AST_TRAP_OUT").expect("AST_TRAP_OUT"));
    let golden = std::env::var("AST_GOLDEN").is_ok_and(|g| g == "1");
    let use_jcorn = std::env::var("AST_PARSER").is_ok_and(|p| p == "jcorn");
    let layout = golden.then(common::golden_layout);
    let paths = Arc::new(PathTransformer::new(layout, false));
    let (mut extracted, mut failed) = (0, 0);
    for input in inputs(&spec) {
        let text = fs::read_to_string(&input).unwrap();
        for line in text.lines() {
            let (line, paths2) = (line.to_owned(), Arc::clone(&paths));
            let res = std::thread::Builder::new()
                .stack_size(jcorn::STACK_SIZE)
                .spawn(move || {
                    let file = from_jdump_line(&line).ok()?.file;
                    let (config, encoding, experimental) = if golden {
                        let group = Path::new(&file).parent()?.parent()?;
                        let options = golden_options(group);
                        (options.config, options.encoding, options.experimental)
                    } else {
                        (JsConfig::new(true), "UTF-8".to_owned(), true)
                    };
                    let parser = use_jcorn.then(|| {
                        let mut parser = jcorn::Config::new(experimental);
                        parser.tolerate_parse_errors = config.tolerate_parse_errors;
                        parser
                    });
                    extract_line(&line, &paths2, &config, &encoding, None, None, parser)
                })
                .unwrap()
                .join();
            match res {
                Ok(Some((file, Ok(trap)))) => {
                    let name = if golden {
                        format!("{}.trap", file.file_name().unwrap().to_string_lossy())
                    } else {
                        let db = paths.file_as_database_string(&file).replace(':', "_");
                        format!("{}.trap", db.trim_start_matches('/'))
                    };
                    let dest = out.join(name);
                    fs::create_dir_all(dest.parent().unwrap()).unwrap();
                    fs::write(dest, trap).unwrap();
                    extracted += 1;
                }
                Ok(Some((file, Err(e)))) => {
                    eprintln!("{}: {e}", file.display());
                    failed += 1;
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

#[test]
fn synthetic_fixtures_match_java() {
    let dump = fs::read_to_string(test_dir().join("fixtures.jdump.jsonl")).unwrap();
    let paths = Arc::new(PathTransformer::new(None, false));
    let mut count = 0;
    for line in dump.lines() {
        let (line, paths) = (line.to_owned(), Arc::clone(&paths));
        let (file, trap) = on_big_stack(move || {
            // The dump names the file `/fixtures/<name>`; it is in `tests/ast`.
            let name = from_jdump_line(&line).unwrap().file;
            let name = Path::new(&name).file_name().unwrap().to_owned();
            let file = test_dir().join(&name);
            let line = line.replacen(
                &format!("/fixtures/{}", name.to_string_lossy()),
                &file.to_string_lossy(),
                1,
            );
            let trap_path = Path::new("/fixtures").join(&name);
            let config = JsConfig::new(true);
            let (_, trap) = extract_line(
                &line,
                &paths,
                &config,
                "UTF-8",
                None,
                Some(&trap_path),
                None,
            )
            .unwrap();
            (trap_path, trap.unwrap())
        });
        let name = file.file_name().unwrap().to_string_lossy();
        let expected = fs::read_to_string(test_dir().join(format!("{name}.trap"))).unwrap();
        assert_eq!(
            filter(&String::from_utf8(trap).unwrap()),
            filter(&expected),
            "{}",
            file.display()
        );
        count += 1;
    }
    assert_eq!(count, 4);
}

#[test]
fn golden_selection_matches_java() {
    let tests = common::golden_tests_dir();
    let dump = fs::read_to_string(test_dir().join("goldens.jdump.jsonl")).unwrap();
    let paths = Arc::new(PathTransformer::new(Some(common::golden_layout()), false));
    let mut count = 0;
    for line in dump.lines() {
        let (line, paths, base) = (line.to_owned(), Arc::clone(&paths), tests.clone());
        let (file, trap) = on_big_stack(move || {
            let file = base.join(from_jdump_line(&line).unwrap().file);
            let options = golden_options(file.parent().unwrap().parent().unwrap());
            let (file, trap) = extract_line(
                &line,
                &paths,
                &options.config,
                &options.encoding,
                Some(&base),
                None,
                None,
            )
            .unwrap();
            (file, trap.unwrap())
        });
        // The golden of `<group>/input/<name>` is `<group>/output/trap/<name>.trap`.
        let group = file.parent().unwrap().parent().unwrap();
        let name = file.file_name().unwrap().to_string_lossy();
        let golden = group.join(format!("output/trap/{name}.trap"));
        let expected = fs::read_to_string(&golden).unwrap();
        assert_eq!(deterministic(&trap), expected, "{}", golden.display());
        count += 1;
    }
    assert!(count >= 16, "{count} goldens");
}

/// Golden inputs that need the jcorn extensions that are not ported yet (JSX, E4X, Flow, Mozilla,
/// `JScript` and V8 syntax), and goldens that differ for other reasons.
const JCORN_GOLDEN_EXCEPTIONS: &[&str] = &[
    // JSX and E4X.
    "e4x/tst.js",
    "jsx/err1.jsx",
    "jsx/err2.jsx",
    "jsx/err3.jsx",
    "jsx/err4.jsx",
    "jsx/repro1.jsx",
    "jsx/tst.js",
    "jsx/tst2.js",
    // Mozilla, JScript and V8 extensions.
    "esnext/catchGuardAndNoBinding.js",
    "jscript/tst.js",
    "mozilla/array_comprehensions.js",
    "mozilla/exprfns.js",
    "mozilla/foreach.js",
    "mozilla/generator_expressions.js",
    "mozilla/guardedCatch.js",
    "mozilla/letExpr.js",
    "mozilla/letStmt.js",
    "mozilla/letStmt2.js",
    "mozilla/new-with-trailing-arg.js",
    "v8/tst.js",
    // Flow.
    "flow/ambig.js",
    "flow/anonFunctionOptionalParm.js",
    "flow/anonFunctionReturnType.js",
    "flow/anonFunctionWithoutParens.js",
    "flow/anonIndexer.js",
    "flow/array-types.js",
    "flow/async.js",
    "flow/atAtIteratorProp.js",
    "flow/complexParamTypes.js",
    "flow/complexParamTypes2.js",
    "flow/declareExport.js",
    "flow/declareModuleExports.js",
    "flow/declared-module-imports.js",
    "flow/explicitTypeParameters.js",
    "flow/explicitTypeParametersForArgumentlessConstructorCall.js",
    "flow/export.js",
    "flow/exportOpaqueType.js",
    "flow/get-set-methods.js",
    "flow/importNonTypeInDeclaredModule.js",
    "flow/importTypeInDeclaredModule.js",
    "flow/methodTypeParams.js",
    "flow/objectTypeSpread.js",
    "flow/optParms.js",
    "flow/parmAnonFunctionType.js",
    "flow/predicate-function-annotation.js",
    "flow/qualifiedInterface.js",
    "flow/tst.js",
    "flow/variance.js",
    // Java's golden test writes lone surrogates as `?`, its TrapWriter as U+FFFD.
    "encoding/surrogates.js",
    // An inline Angular template, extracted by the HTML extractor.
    "ng-templates/component.js",
];

/// The golden inputs extracted as JavaScript: files with a JavaScript extension, and files with a
/// Node.js shebang line.
fn javascript_inputs(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            javascript_inputs(&path, files);
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let js_extension = [
            ".js", ".jsx", ".mjs", ".cjs", ".es6", ".es", ".xsjs", ".xsjslib",
        ]
        .iter()
        .any(|e| name.ends_with(e));
        let node_script = !name.contains('.')
            && fs::read_to_string(&path).is_ok_and(|s| s.starts_with("#!") && s.contains("node"));
        if js_extension || node_script {
            files.push(path);
        }
    }
}

/// The whole TRAP files of the JavaScript goldens, parsed with the Rust jcorn port.
#[test]
fn javascript_goldens_match_java() {
    let tests = common::golden_tests_dir();
    let paths = Arc::new(PathTransformer::new(Some(common::golden_layout()), false));
    let mut groups: Vec<PathBuf> = fs::read_dir(&tests)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("input").is_dir())
        .collect();
    groups.sort();
    let (mut checked, mut failures) = (0, Vec::new());
    for group in groups {
        let mut files = Vec::new();
        javascript_inputs(&group.join("input"), &mut files);
        files.sort();
        for file in files {
            let name = file.file_name().unwrap().to_string_lossy().into_owned();
            let golden = group.join(format!("output/trap/{name}.trap"));
            let id = format!("{}/{name}", group.file_name().unwrap().to_string_lossy());
            if !golden.is_file() || JCORN_GOLDEN_EXCEPTIONS.contains(&id.as_str()) {
                continue;
            }
            let options = golden_options(&group);
            let mut parser = jcorn::Config::new(options.experimental);
            parser.tolerate_parse_errors = options.config.tolerate_parse_errors;
            let paths = Arc::clone(&paths);
            let (input, trap) = (file, golden);
            let actual = std::thread::Builder::new()
                .stack_size(jcorn::STACK_SIZE)
                .spawn(move || {
                    let bytes = fs::read(&input).unwrap();
                    let charset = Charset::for_name(&options.encoding).unwrap();
                    let source = decode_source(&bytes, charset);
                    let package_types = PackageTypes::default();
                    let no_ts = |_: &Path, _: &str| -> Result<ParseResult, FileError> {
                        unreachable!("not a TypeScript file")
                    };
                    let mut cx = JsContext {
                        config: &options.config,
                        package_types: &package_types,
                        js_parser: &Jcorn(parser),
                        ts_parser: &no_ts,
                        hooks: &mut StubHooks,
                    };
                    let mut tw = TrapWriter::in_memory(paths);
                    write_trap(
                        &mut tw,
                        &input,
                        &source,
                        JsFileType::JavaScript,
                        None,
                        &mut cx,
                    )
                    .map(|_| deterministic(&tw.finish().unwrap()))
                })
                .unwrap()
                .join()
                .unwrap();
            checked += 1;
            if actual.as_ref() != Ok(&fs::read_to_string(&trap).unwrap()) {
                failures.push(id);
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    assert!(checked >= 180, "{checked} goldens");
}
