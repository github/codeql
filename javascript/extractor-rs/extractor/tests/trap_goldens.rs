//! The Java extractor's golden tests (`javascript/extractor/tests/<group>/{input,output/trap}`),
//! run on the standalone extractor (`codeql-extractor-javascript extract`).
//!
//! Port of `com.semmle.js.extractor.test.TrapTests`: each input of a group (or, with a
//! `tsconfig.json`, the whole input directory) is extracted with the group's `options.json` as
//! flags plus `--extract-program-text --quiet --typescript` (`--typescript-full`), from the input
//! directory, with paths mapped by the goldens' project layout. Every TRAP file produced is
//! compared with the golden of the same name, without the non-deterministic `extraction_data` and
//! `extraction_time` tuples.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use codeql_js_trap::output::read_trap;
use codeql_js_trap::paths::{normalise_path, real_path};

/// Goldens compared after replacing U+FFFD by `?` in the Rust TRAP: Java's golden test converted
/// its TRAP text to UTF-8 and back, turning lone surrogates into `?`, while its production TRAP
/// writer (and the Rust one) writes U+FFFD.
const LONE_SURROGATES: &[&str] = &["encoding/surrogates.js"];

/// Goldens of inputs that are not extracted, in Java either (`tsx.tsx` starts with `<`, which
/// `FileType.TYPESCRIPT` rejects as XML). `TrapTests` only compared the TRAP files it produced,
/// so these goldens are stale; the test checks that they stay unproduced.
const NOT_EXTRACTED: &[&str] = &["ts/tsx.tsx"];

/// The flags of a group's `options.json`: `--<key>` for `true`, `--<key> <value>` for other
/// values, and one `--<key> <element>` per array element.
fn options(group: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(group.join("options.json")) else {
        return Vec::new();
    };
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut options = Vec::new();
    for (key, value) in json.as_object().unwrap() {
        let flag = format!("--{key}");
        match value {
            serde_json::Value::Bool(true) => options.push(flag),
            serde_json::Value::Array(elements) => {
                for element in elements {
                    options.push(flag.clone());
                    options.push(scalar(element));
                }
            }
            value => {
                options.push(flag);
                options.push(scalar(value));
            }
        }
    }
    options
}

/// Gson's `JsonPrimitive#getAsString`.
fn scalar(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s.clone(),
        value => value.to_string(),
    }
}

/// Drops the non-deterministic tuples, as `TrapTests`' TRAP writer does.
fn deterministic(trap: &str) -> Vec<&str> {
    trap.lines()
        .filter(|l| !l.starts_with("extraction_data(") && !l.starts_with("extraction_time("))
        .collect()
}

/// The extractions of a group: one per input, or one of the whole input directory if it has a
/// `tsconfig.json`; each with a name and its specific arguments.
fn runs(input: &Path) -> Vec<(String, Vec<String>)> {
    if input.join("tsconfig.json").exists() {
        let args = vec![
            "--typescript-full".to_owned(),
            input.to_string_lossy().into_owned(),
        ];
        return vec![("tsconfig".to_owned(), args)];
    }
    let mut names: Vec<String> = fs::read_dir(input)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    (names.into_iter())
        .map(|name| {
            let args = vec![
                "--typescript".to_owned(),
                input.join(&name).to_string_lossy().into_owned(),
            ];
            (name, args)
        })
        .collect()
}

/// The TRAP files under `dir`.
fn trap_files(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            trap_files(&path, files);
        } else {
            files.push(path);
        }
    }
}

#[test]
fn trap_goldens_match() {
    let tests = real_path(&common::golden_tests_dir()).unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let layout = scratch.path().join("project-layout");
    fs::write(&layout, common::golden_layout_text()).unwrap();

    let mut groups: Vec<PathBuf> = fs::read_dir(&tests)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("input").is_dir())
        .collect();
    groups.sort();
    let (mut compared, mut failures) = (Vec::new(), Vec::new());
    for group in &groups {
        let group_name = group.file_name().unwrap().to_string_lossy().into_owned();
        let input = group.join("input");
        for (test, args) in runs(&input) {
            let id = format!("{group_name}/{test}");
            let out = scratch.path().join("out");
            let _ = fs::remove_dir_all(&out);
            let output = Command::new(env!("CARGO_BIN_EXE_codeql-extractor-javascript"))
                .arg("extract")
                .args(options(group))
                .args(["--extract-program-text", "--quiet"])
                .args(&args)
                .current_dir(&input)
                .env_clear()
                .env("TRAP_FOLDER", out.join("trap"))
                .env("SOURCE_ARCHIVE", out.join("src"))
                .env("CODEQL_PATH_TRANSFORMER", &layout)
                .output()
                .unwrap();
            if !output.status.success() {
                failures.push(format!(
                    "{id}: exit {:?}: {}",
                    output.status.code(),
                    String::from_utf8_lossy(&output.stderr)
                ));
                continue;
            }
            let mut produced = Vec::new();
            trap_files(&out.join("trap"), &mut produced);
            for trap in produced {
                // `TrapTests` names the expected TRAP after the extracted file's name.
                let name = trap.file_name().unwrap().to_string_lossy();
                let name = name.strip_suffix(".zst").unwrap_or(&name);
                let golden = group.join("output/trap").join(name);
                let key = format!(
                    "{group_name}/{}",
                    name.strip_suffix(".trap").unwrap_or(name)
                );
                let Ok(expected) = fs::read_to_string(&golden) else {
                    failures.push(format!("{id}: no golden {}", golden.display()));
                    continue;
                };
                let mut actual = String::from_utf8(read_trap(&trap).unwrap()).unwrap();
                if LONE_SURROGATES.contains(&key.as_str()) {
                    actual = actual.replace('\u{FFFD}', "?");
                }
                compared.push(golden.clone());
                if deterministic(&actual) != deterministic(&expected) {
                    failures.push(format!("{id}: {} differs", golden.display()));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // Every golden was produced and compared, except those of inputs that are not extracted.
    let mut goldens = Vec::new();
    for group in &groups {
        trap_files(&group.join("output/trap"), &mut goldens);
    }
    let id = |golden: &PathBuf| {
        let rel = normalise_path(&golden.strip_prefix(&tests).unwrap().to_string_lossy());
        rel.replace("/output/trap/", "/")
            .trim_end_matches(".trap")
            .to_owned()
    };
    let unexpected: Vec<_> = (goldens.iter())
        .filter(|g| compared.contains(g) == NOT_EXTRACTED.contains(&id(g).as_str()))
        .collect();
    assert!(
        unexpected.is_empty(),
        "goldens (not) produced unexpectedly: {unexpected:?}"
    );
    assert_eq!(compared.len() + NOT_EXTRACTED.len(), goldens.len());
}
