use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use yeast::dump::{DumpOptions, dump_ast_with_options, dump_ast_with_type_errors_and_options};
use yeast::schema::FieldCardinality;

#[path = "../src/languages/mod.rs"]
mod languages;

#[cfg(bazel)]
fn corpus_dir() -> PathBuf {
    let base = PathBuf::from(std::env::var("RUNFILES_DIR").expect("RUNFILES_DIR not set"));
    fs::read_dir(&base)
        .expect("failed to read RUNFILES_DIR")
        .filter_map(Result::ok)
        .map(|entry| entry.path().join("unified/extractor/tests/corpus"))
        .find(|path| path.exists())
        .expect("corpus not found under any runfiles repo root")
}

#[cfg(not(bazel))]
fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus")
}

// Discover expectations as well as sources: an orphan must fail in update mode too.
fn collect_cases(
    dir: &Path,
    extensions: &BTreeMap<&str, usize>,
    cases: &mut BTreeMap<PathBuf, Option<(PathBuf, usize)>>,
) {
    for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.expect("cannot read corpus entry").path();
        if path.is_dir() {
            collect_cases(&path, extensions, cases);
        } else if let Some(ext) = path.extension().and_then(|ext| ext.to_str()) {
            if ext == "output" {
                cases.entry(path).or_default();
            } else if let Some(&spec) = extensions.get(ext) {
                let expected = path.with_extension("output");
                assert!(
                    cases
                        .entry(expected.clone())
                        .or_default()
                        .replace((path, spec))
                        .is_none(),
                    "multiple sources for {}",
                    expected.display()
                );
            }
        }
    }
}

fn check_corpus(prefix: &str, raw_options: &DumpOptions) {
    let update = std::env::var("UNIFIED_UPDATE_CORPUS")
        .is_ok_and(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"));
    let specs = languages::all_language_specs();
    let mut extensions = BTreeMap::new();
    for (index, spec) in specs.iter().enumerate().filter(|(_, s)| s.prefix == prefix) {
        for glob in &spec.file_globs {
            let ext = glob.strip_prefix("*.").expect("expected an extension glob");
            assert!(extensions.insert(ext, index).is_none());
        }
    }
    let mut cases = BTreeMap::new();
    collect_cases(&corpus_dir().join(prefix), &extensions, &mut cases);
    assert!(!cases.is_empty(), "empty corpus for {prefix}");
    let schema = yeast::node_types_yaml::schema_from_yaml(languages::OUTPUT_AST_SCHEMA).unwrap();
    for (output, source) in cases {
        let (path, index) = source.unwrap_or_else(|| panic!("{} has no source", output.display()));
        let text = fs::read_to_string(&path).unwrap();
        let input = text.trim();
        let lang = &specs[index];
        let parsed = lang
            .parse(input.as_bytes())
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let raw = dump_ast_with_options(&parsed.ast, parsed.ast.get_root(), input, raw_options);
        let ast = lang
            .desugar(parsed.ast)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mapped = dump_ast_with_type_errors_and_options(
            &ast,
            ast.get_root(),
            input,
            &schema,
            &DumpOptions {
                show_abridged_source: true,
                ..DumpOptions::default()
            },
        );
        let actual = format!(
            "{input}\n\n---\n\n{}\n\n---\n\n{}\n",
            raw.trim(),
            mapped.trim()
        );
        let expected = match fs::read_to_string(&output) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => panic!("{}: {e}", output.display()),
        };
        if expected.as_ref() != Some(&actual) {
            if update {
                fs::write(output, actual).unwrap();
            } else {
                panic!(
                    "{}: snapshot mismatch; rerun scripts/update-corpus.sh to regenerate\nEXPECTED:\n{}\nACTUAL:\n{actual}",
                    output.display(),
                    expected.as_deref().unwrap_or("(missing)")
                );
            }
        }
    }
}

#[test]
fn swift_corpus() {
    let mut schema =
        yeast::node_types_yaml::schema_from_yaml(include_str!("../swift_node_types.yml")).unwrap();
    // SwiftSyntax represents even an empty #if branch as a collection.
    let elements = schema.field_id_for_name("elements").unwrap();
    schema.set_field_cardinality(
        "ifConfigClause",
        elements,
        FieldCardinality {
            multiple: true,
            required: false,
        },
    );
    check_corpus(
        "swift",
        &DumpOptions {
            empty_fields_schema: Some(schema),
            ..DumpOptions::default()
        },
    );
}

#[test]
fn kotlin_corpus() {
    check_corpus("kotlin", &DumpOptions::default());
}
