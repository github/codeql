//! AST and scope extraction of the synthetic inputs `tests/ast/{scopes.js,extensions.js,
//! components.jsx,types.ts}` by the extractor binary (`extract --experimental --typescript`),
//! against the TRAP of the frozen baseline extractor (`Main --experimental --typescript`, with the
//! files at `/fixtures/<name>`) restricted to the relations of AST and scope extraction (see
//! [`filter`]). The Java extractor's goldens are checked whole by `tests/trap_goldens.rs`.

mod common;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use codeql_js_trap::paths::{normalise_path, real_path};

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
    const FIXTURES: [&str; 4] = ["scopes.js", "extensions.js", "components.jsx", "types.ts"];
    // The files are extracted as `/fixtures/<name>`, like the baseline's.
    let scratch = tempfile::tempdir().unwrap();
    let root = real_path(scratch.path()).unwrap();
    let fixtures = root.join("fixtures");
    fs::create_dir(&fixtures).unwrap();
    let mut args = vec!["--experimental".to_owned(), "--typescript".to_owned()];
    for name in FIXTURES {
        fs::copy(test_dir().join(name), fixtures.join(name)).unwrap();
        args.push(fixtures.join(name).to_string_lossy().into_owned());
    }
    let layout = root.join("project-layout");
    fs::write(
        &layout,
        format!("{}//\n", normalise_path(&root.to_string_lossy())),
    )
    .unwrap();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let traps = common::extract(
        &args,
        &[("CODEQL_PATH_TRANSFORMER", &layout)],
        &root.join("out"),
    );
    assert_eq!(traps.len(), FIXTURES.len(), "{:?}", traps.keys());
    for name in FIXTURES {
        let expected = fs::read_to_string(test_dir().join(format!("{name}.trap"))).unwrap();
        assert_eq!(
            filter(&traps[&format!("fixtures/{name}.trap")]),
            filter(&expected),
            "{name}"
        );
    }
}
