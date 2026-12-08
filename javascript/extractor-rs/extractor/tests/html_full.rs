//! Whole-file checks of HTML extraction, and of JavaScript and TypeScript files with inline HTML
//! templates, by the extractor binary against the Java extractor's TRAP.
//!
//! [`fixtures_match_java`] extracts the synthetic inputs in `tests/html/` (an HTML page, a module
//! script, a Vue component with a TypeScript script, an EJS template, JavaScript files (a script,
//! an ES2015 module and a `CommonJS` module by `package.json`) and a TypeScript file with Angular
//! inline templates) with `AutoBuild`'s configuration and compares the TRAP after the
//! path-dependent prelude with the TRAP the Java extractor wrote for them. `tests/trap_goldens.rs`
//! checks the Java extractor's HTML goldens.

mod common;

use std::path::Path;

use codeql_js_trap::paths::{normalise_path, real_path};

/// Drops the non-deterministic `extraction_data` and `extraction_time` tuples.
fn deterministic(trap: &str) -> String {
    trap.split_inclusive('\n')
        .filter(|l| !l.starts_with("extraction_data(") && !l.starts_with("extraction_time("))
        .collect()
}

/// The TRAP after the path-dependent prelude (which ends with `extraction_data`), without
/// `extraction_time`.
fn after_prelude(text: &str) -> String {
    let start = text
        .find("\nextraction_data(")
        .and_then(|i| text[i + 1..].find('\n').map(|j| i + 1 + j + 1))
        .expect("extraction_data");
    deterministic(&text[start..])
}

/// The name of the TRAP file of `file` in [`common::extract`]'s result: its database path, laid
/// out like `append_absolute_path` (a drive's `:` becomes `_`).
fn trap_name(file: &Path) -> String {
    let path = normalise_path(&file.to_string_lossy()).replace(':', "_");
    format!("{}.trap", path.trim_start_matches('/'))
}

#[test]
fn fixtures_match_java() {
    const FIXTURES: [&str; 8] = [
        "page.html",
        "module.html",
        "component.vue",
        "view.ejs",
        "widget.js",
        "widget.mjs",
        "pkg/widget.js",
        "component.ts",
    ];
    let dir = real_path(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/html")).unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let root = real_path(scratch.path()).unwrap();
    // `AutoBuild`'s parser and HTML configuration; with a database, the TypeScript script of the
    // Vue file is set aside under `<db>/working` and extracted in the TypeScript phase.
    let mut args = vec!["--experimental", "--html", "elements", "--typescript"];
    let files: Vec<String> = (FIXTURES.iter())
        .map(|name| dir.join(name).to_string_lossy().into_owned())
        .collect();
    args.extend(files.iter().map(String::as_str));
    let db = root.join("db");
    let traps = common::extract(&args, &[("ODASA_DB", &db)], &root.join("out"));
    let mut failures = Vec::new();
    for name in FIXTURES {
        let expected = std::fs::read_to_string(dir.join(format!("{name}.trap"))).unwrap();
        let got = traps.get(&trap_name(&dir.join(name)));
        if got.is_none_or(|got| after_prelude(got) != expected) {
            failures.push(name);
        }
    }
    assert_eq!(failures, Vec::<&str>::new());

    // The TypeScript script of the Vue file, for the TypeScript phase.
    let vue_ts = db.join("working/component.vue.ts");
    assert_eq!(
        std::fs::read_to_string(&vue_ts).unwrap(),
        "\nlet n: number = 1;\n"
    );
    // Its TRAP belongs to the Vue file, at the script's position, as an inline module script.
    let snippet = &traps[&trap_name(&vue_ts)];
    let vue = format!(
        "files(#10000,\"{}\")",
        normalise_path(&dir.join("component.vue").to_string_lossy())
    );
    for tuple in [
        vue.as_str(),
        "#20001=@\"script;{#10000},7,19\"",
        "toplevels(#20001,1)",
        "is_module(#20001)",
        "extraction_data(#10000,\"\",false,20)",
    ] {
        assert!(
            snippet.lines().any(|l| l == tuple),
            "{tuple} not in {snippet}"
        );
    }
}
