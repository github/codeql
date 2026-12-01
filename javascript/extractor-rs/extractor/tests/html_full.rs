//! Whole-file differential checks of HTML extraction, with the scripts parsed by the Rust jcorn
//! port, against the Java extractor's TRAP.
//!
//! The hermetic [`fixtures_match_java`] extracts the synthetic inputs in `tests/html/` (an HTML
//! page, a module script, a Vue component with a TypeScript script, an EJS template, and
//! JavaScript files (a script, an ES2015 module and a `CommonJS` module by `package.json`) and a
//! TypeScript file with Angular inline templates) and compares the TRAP after the
//! path-dependent prelude with the TRAP the Java extractor wrote for them. The TypeScript file's
//! AST is JDUMP's (`component.ts.jdump.jsonl`). `tests/js_file.rs` checks the Java extractor's
//! HTML goldens.
//!
//! The ignored [`html_files_match_java`] compares the HTML files of a corpus with the TRAP of the
//! Java extractor (`AutoBuild`'s configuration), except for `extraction_data` and
//! `extraction_time`. Paths must be absolute (tests run in the package directory):
//!
//! ```text
//! HTML_FULL_INPUTS=<dir>[:<dir>...]   inputs with the expected TRAP next to them (`<file>.trap`)
//! HTML_FULL_LIST=<file>               or: a list of input files, one per line
//! HTML_FULL_EXPECTED=<dir>            the expected TRAP is `<dir>/<absolute input path>.trap`
//! cargo test -p codeql-js-extractor --release --test html_full -- --ignored --nocapture
//! ```
//!
//! JavaScript and TypeScript files with inline templates are extracted by `tests/js_file.rs`'s
//! `extract_jdump_output`. The corpora are not part of the repository (third-party code).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use codeql_js_ast::ParseResult;
use codeql_js_ast::load::{JdumpOutcome, from_jdump_line};
use codeql_js_extractor::extract::ast::{SourceType, TopLevelKind};
use codeql_js_extractor::extract::js_file::{
    FileError, FileSnippet, Jcorn, JsConfig, JsContext, JsFileType, PackageTypes, write_trap,
};
use codeql_js_extractor::markup::html::{
    self, HtmlConfig, HtmlExtractor, HtmlHandling, TypeScriptSnippets, VirtualSourceRoot,
};
use codeql_js_extractor::text::{Charset, decode_source};
use codeql_js_parser::jcorn;
use codeql_js_trap::{PathTransformer, TrapWriter};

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

/// `AutoBuild`'s configuration of HTML extraction.
fn html_config() -> HtmlConfig {
    HtmlConfig {
        js: JsConfig::new(true),
        handling: HtmlHandling::Elements,
    }
}

/// Runs `f` on a thread with jcorn's stack size.
fn on_jcorn_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(jcorn::STACK_SIZE)
            .spawn_scoped(s, f)
            .unwrap()
            .join()
            .unwrap()
    })
}

/// Extracts an HTML file the way `FileExtractor` does.
fn extract_html_file(path: &Path, typescript: &TypeScriptSnippets) -> Result<Vec<u8>, FileError> {
    let source = decode_source(&std::fs::read(path).unwrap(), Charset::UTF_8);
    let mut tw = TrapWriter::in_memory(Arc::new(PathTransformer::new(None, false)));
    let jcorn = Jcorn(jcorn::Config::new(true));
    let mut html = HtmlExtractor::new(html_config(), &jcorn, Some(typescript));
    html::write_trap(&mut tw, path, &source, &mut html)?;
    Ok(tw.finish().unwrap())
}

/// Drops the non-deterministic `extraction_data` and `extraction_time` tuples.
fn deterministic(trap: &[u8]) -> String {
    String::from_utf8_lossy(trap)
        .split_inclusive('\n')
        .filter(|l| !l.starts_with("extraction_data(") && !l.starts_with("extraction_time("))
        .collect()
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

/// The expected TRAP of an input file.
fn expected_trap(file: &str) -> PathBuf {
    match std::env::var("HTML_FULL_EXPECTED") {
        Ok(dir) => PathBuf::from(format!("{dir}{file}.trap")),
        Err(_) => PathBuf::from(format!("{file}.trap")),
    }
}

#[test]
#[ignore = "needs a corpus and the Java extractor's TRAP; see the module documentation"]
fn html_files_match_java() {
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
    assert!(
        files.iter().all(|f| f.is_absolute()),
        "input paths must be absolute"
    );
    files.retain(|f| {
        let name = f.to_string_lossy();
        HTML_EXTENSIONS.iter().any(|e| name.ends_with(e)) && expected_trap(&name).exists()
    });
    assert!(!files.is_empty(), "no HTML inputs with expected TRAP");
    let virtual_root = tempfile::tempdir().unwrap();
    let typescript = TypeScriptSnippets::new(VirtualSourceRoot::new(
        Some(PathBuf::from("/")),
        Some(virtual_root.path().to_owned()),
    ));
    let mut bad = Vec::new();
    for f in &files {
        let name = f.to_string_lossy();
        let expected = deterministic(&std::fs::read(expected_trap(&name)).unwrap());
        match on_jcorn_stack(|| extract_html_file(f, &typescript)) {
            Err(e) => bad.push(format!("{name}: {e}")),
            Ok(got) => {
                let got = deterministic(&got);
                if got != expected {
                    let i = (expected.lines().zip(got.lines()))
                        .take_while(|(a, b)| a == b)
                        .count();
                    let line = |s: &str| {
                        s.lines()
                            .nth(i)
                            .unwrap_or("")
                            .chars()
                            .take(200)
                            .collect::<String>()
                    };
                    bad.push(format!(
                        "{name}:{}\n  exp: {}\n  got: {}",
                        i + 1,
                        line(&expected),
                        line(&got)
                    ));
                }
            }
        }
    }
    for b in bad.iter().take(40) {
        eprintln!("{b}");
    }
    eprintln!("{}/{} files differ", bad.len(), files.len());
    assert_eq!(bad.len(), 0);
}

/// The TRAP after the path-dependent prelude (which ends with `extraction_data`), without
/// `extraction_time`.
fn after_prelude(trap: &[u8]) -> String {
    let text = String::from_utf8_lossy(trap);
    let start = text
        .find("\nextraction_data(")
        .and_then(|i| text[i + 1..].find('\n').map(|j| i + 1 + j + 1))
        .expect("extraction_data");
    deterministic(text[start..].as_bytes())
}

/// Extracts the JavaScript or TypeScript fixture `file` (TypeScript with the AST in `dump`).
fn extract_js_file(file: &Path, dump: &str) -> Result<Vec<u8>, FileError> {
    let source = std::fs::read_to_string(file).unwrap();
    let typescript = file.extension().is_some_and(|e| e == "ts");
    let ts_result = typescript.then(|| match from_jdump_line(dump).unwrap().outcome {
        JdumpOutcome::Parsed { result, .. } => *result,
        _ => panic!("not parsed"),
    });
    let ts_result = std::cell::RefCell::new(ts_result);
    let ts_parser = |_: &Path, src: &str| -> Result<ParseResult, FileError> {
        let result = ts_result.borrow_mut().take().expect("parsed once");
        assert_eq!(result.source(), src, "stale dump");
        Ok(result)
    };
    let jcorn = Jcorn(jcorn::Config::new(true));
    let config = html_config();
    let package_types = PackageTypes::default();
    let mut cx = JsContext {
        config: &config.js,
        package_types: &package_types,
        js_parser: &jcorn,
        ts_parser: &ts_parser,
        hooks: &mut HtmlExtractor::new(config.clone(), &jcorn, None),
        depth: 0,
    };
    let file_type = if typescript {
        JsFileType::TypeScript
    } else {
        JsFileType::JavaScript
    };
    let mut tw = TrapWriter::in_memory(Arc::new(PathTransformer::new(None, false)));
    write_trap(&mut tw, file, &source, file_type, None, &mut cx)?;
    Ok(tw.finish().unwrap())
}

#[test]
fn fixtures_match_java() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/html");
    let temp = tempfile::tempdir().unwrap();
    let virtual_root = temp.path().to_owned();
    let typescript = TypeScriptSnippets::new(VirtualSourceRoot::new(
        Some(dir.clone()),
        Some(virtual_root.clone()),
    ));
    let dump = std::fs::read_to_string(dir.join("component.ts.jdump.jsonl")).unwrap();
    let mut failures = Vec::new();
    for name in [
        "page.html",
        "module.html",
        "component.vue",
        "view.ejs",
        "widget.js",
        "widget.mjs",
        "pkg/widget.js",
        "component.ts",
    ] {
        let file = dir.join(name);
        let got = on_jcorn_stack(|| {
            if HTML_EXTENSIONS.iter().any(|e| name.ends_with(e)) {
                extract_html_file(&file, &typescript)
            } else {
                extract_js_file(&file, &dump)
            }
        })
        .unwrap();
        let expected = std::fs::read_to_string(dir.join(format!("{name}.trap"))).unwrap();
        if after_prelude(&got) != expected {
            failures.push(name);
        }
    }
    assert_eq!(failures, Vec::<&str>::new());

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
