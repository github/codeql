//! File discovery of the database extraction driver (`autobuild --discover-only`), on synthetic
//! source trees. The expected plans were checked against the Java `AutoBuild` on the same trees.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use codeql_js_extractor::driver::autobuild::discover_only;
use codeql_js_extractor::driver::config::Env;
use codeql_js_extractor::driver::output::CapturedOutput;

struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn new(name: &str, files: &[(&str, &[u8])]) -> Fixture {
        let dir =
            std::env::temp_dir().join(format!("codeql-js-discovery-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for (path, contents) in files {
            let path = dir.join("src").join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }
        let externs = dir.join("dist/tools/data/externs");
        fs::create_dir_all(externs.join("web")).unwrap();
        fs::write(externs.join("web/dom.js"), "").unwrap();
        fs::write(externs.join("README"), "").unwrap();
        fs::create_dir_all(dir.join("scratch")).unwrap();
        Fixture {
            dir: fs::canonicalize(dir).unwrap(),
        }
    }

    fn src(&self) -> PathBuf {
        self.dir.join("src")
    }

    /// Runs discovery with the given variables (on top of the required ones) and returns the
    /// exit status and the output, with the fixture directory replaced by `$`.
    fn discover(&self, vars: &[(&str, &str)]) -> (i32, String) {
        let mut env: HashMap<String, String> = [
            ("LGTM_SRC", self.src()),
            ("SEMMLE_DIST", self.dir.join("dist")),
            (
                "CODEQL_EXTRACTOR_JAVASCRIPT_SCRATCH_DIR",
                self.dir.join("scratch"),
            ),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_string_lossy().into_owned()))
        .collect();
        for (k, v) in vars {
            env.insert((*k).to_owned(), v.replace('$', &self.dir.to_string_lossy()));
        }
        let out = CapturedOutput::default();
        let status = discover_only(&Env::from_map(env), &out);
        let dir = self.dir.to_string_lossy().into_owned();
        (status, out.lines().join("\n").replace(&dir, "$"))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

const BINARY: &[u8] = b"\x00\x01binary";

fn tree(name: &str) -> Fixture {
    Fixture::new(
        name,
        &[
            ("a.js", b""),
            ("a.ts", b""),
            ("b.js", b""),
            ("c.mjs", b""),
            ("c.tsx", b""),
            ("Z.js", b""),
            ("_.js", b""),
            ("\u{e9}.js", b""),
            ("x.min.js", b""),
            ("node_modules/m.js", b""),
            (".hidden/h.js", b""),
            (".hidden.js", b""),
            (".github/workflows/w.yml", b""),
            ("sub/deep/d.js", b""),
            ("sub/s.ts", b""),
            ("index.html", b""),
            ("t.erb", b""),
            ("t.html.erb", b""),
            ("data.json", b""),
            ("package.json", b"{}"),
            (
                "tsconfig.json",
                br#"{"compilerOptions": {"outDir": "out"}}"#,
            ),
            ("out/gen.js", b""),
            (
                "trail/tsconfig.json",
                br#"{"compilerOptions": {"outDir": "dist",}}"#,
            ),
            ("trail/dist/x.js", b""),
            (".babelrc", b"\n  {\n \"presets\": []"),
            (".foorc", b"not json"),
            ("yarn.lock", b""),
            ("a.yml", b""),
            ("Makefile", b""),
            ("script", b"#!/usr/bin/env node\n"),
            ("script2", b"#!/usr/bin/env python\n"),
            ("bin.js", BINARY),
            ("bin.json", BINARY),
            ("xml.ts", b"<?xml?>"),
            ("sb.ts", b"#!/usr/bin/python\nx"),
            ("db/codeql-database.yml", b""),
            ("db/x.js", b""),
            ("a.txt", b""),
            ("big.js", &[b' '; 3000]),
        ],
    )
}

#[test]
fn plans_like_autobuild() {
    let fixture = tree("plans_like_autobuild");
    #[cfg(unix)]
    std::os::unix::fs::symlink("a.js", fixture.src().join("link.js")).unwrap();
    let (status, out) = fixture.discover(&[]);
    assert_eq!(status, 0);
    assert_eq!(
        out,
        "Single-threaded extraction.
html\thtml\t$/src/index.html
html\thtml\t$/src/t.html.erb
typescript\ttypescript\t$/src/sub/s.ts
typescript\ttypescript\t$/src/a.ts
typescript\ttypescript\t$/src/c.tsx
rest\tyaml\t$/src/.github/workflows/w.yml
rest\tjavascript\t$/src/sub/deep/d.js
rest\tjavascript\t$/src/trail/dist/x.js
rest\tjson\t$/src/trail/tsconfig.json
rest\tjavascript\t$/src/.hidden.js
rest\tjavascript\t$/src/Z.js
rest\tjavascript\t$/src/_.js
rest\tyaml\t$/src/a.yml
rest\tjavascript\t$/src/b.js
rest\tjavascript\t$/src/big.js
rest\tjson\t$/src/package.json
rest\tjavascript\t$/src/script
rest\tjson\t$/src/tsconfig.json
rest\tjavascript\t$/src/\u{e9}.js
externs\tjavascript\t$/dist/tools/data/externs/web/dom.js"
    );
}

#[test]
fn applies_environment_options() {
    let fixture = tree("applies_environment_options");
    let (status, out) = fixture.discover(&[
        ("LGTM_INDEX_INCLUDE", "sub\nmissing\n.hidden\n"),
        ("LGTM_INDEX_EXCLUDE", "sub/deep"),
        ("LGTM_INDEX_FILTERS", "exclude:**/*.ts\ninclude:**/*.txt"),
        ("LGTM_INDEX_FILETYPES", ".txt:js\n.yml:xml"),
        ("LGTM_THREADS", "x"),
        ("CODEQL_THREADS", "3"),
    ]);
    assert_eq!(status, 0);
    assert_eq!(
        out,
        "err: Skipping path $/src/missing, which does not exist.
Parallel extraction with 3 threads.
rest\tjavascript\t$/src/.hidden/h.js
externs\tjavascript\t$/dist/tools/data/externs/web/dom.js"
    );
    let (_, out) = fixture.discover(&[
        ("LGTM_INDEX_FILETYPES", ".txt:js"),
        ("CODEQL_EXTRACTOR_JAVASCRIPT_ALLOW_MINIFIED_FILES", "true"),
        ("LGTM_INDEX_DEFAULT_ENCODING", "latin1"),
    ]);
    assert!(out.contains("rest\tjavascript\t$/src/a.txt\n"));
    assert!(out.contains("rest\tjavascript\t$/src/x.min.js\n"));
    // Binary files are only recognised with UTF-8.
    assert!(out.contains("rest\tjavascript\t$/src/bin.js\n"));
    // 0.4 MB rounds to 0 MB.
    let (_, out) = fixture.discover(&[("LGTM_MAX_FILE_SIZE", "0.4")]);
    assert!(
        out.contains(
            "err: Skipping $/src/big.js because it is too large (0.003 MB). The limit is 0 MB.\n"
        ),
        "{out}"
    );
}

#[test]
fn filters_overlay_changes() {
    let fixture = tree("filters_overlay_changes");
    let changes = fixture.dir.join("changes.json");
    let src = fixture.src();
    fs::write(
        &changes,
        format!(
            r#"{{"changes": ["{}/b.js", "{}/sub/s.ts", "{}/./a.ts"]}}"#,
            src.display(),
            src.display(),
            src.display()
        ),
    )
    .unwrap();
    let (status, out) = fixture.discover(&[(
        "CODEQL_EXTRACTOR_JAVASCRIPT_OVERLAY_CHANGES",
        &changes.to_string_lossy(),
    )]);
    assert_eq!(status, 0);
    // No externs in an overlay change run.
    assert_eq!(
        out,
        "Single-threaded extraction.
Overlay filter removed 20 out of 22 files from extraction.
typescript\ttypescript\t$/src/sub/s.ts
rest\tjavascript\t$/src/b.js"
    );
}

#[test]
fn reports_errors_like_java() {
    let fixture = tree("reports_errors_like_java");
    let check = |vars: &[(&str, &str)], expected: &str| {
        let (status, out) = fixture.discover(vars);
        assert_eq!((status, out.as_str()), (1, expected), "{vars:?}");
    };
    check(&[("LGTM_SRC", "")], "err: LGTM_SRC must be set.");
    check(
        &[("LGTM_SRC", "$/nope//")],
        "err: Exception in thread \"main\" Could not compute real path for $/nope.
(eventual cause: NoSuchFileException \"$/nope\")",
    );
    check(
        &[("LGTM_INDEX_FILETYPES", ".a:foo")],
        "err: Invalid file type 'FOO'.",
    );
    check(
        &[("LGTM_INDEX_XML_MODE", "some")],
        "err: Invalid XML mode 'SOME' (should be either ALL or DISABLED).",
    );
    check(
        &[("LGTM_MAX_FILE_SIZE", "12 xb")],
        "err: Invalid value for LGTM_MAX_FILE_SIZE: '12 xb'",
    );
    check(
        &[("LGTM_INDEX_FILTERS", "include:a/**")],
        "err: Illegal use of '**' in include path",
    );
    // Errors while extracting are internal errors; closing the missing diagnostics writer then
    // fails as well.
    check(
        &[("LGTM_INDEX_SOURCE_TYPE", "esm")],
        "Single-threaded extraction.
err: No diagnostics directory, so not writing diagnostic: Internal error: esm is not a valid source type.
err: esm is not a valid source type.
err: Exception in thread \"main\" java.lang.NullPointerException",
    );
    let diagnostics = fixture.dir.join("diagnostics");
    fs::create_dir_all(&diagnostics).unwrap();
    check(
        &[
            ("LGTM_INDEX_DEFAULT_ENCODING", "bad name"),
            (
                "CODEQL_EXTRACTOR_JAVASCRIPT_DIAGNOSTIC_DIR",
                &diagnostics.to_string_lossy(),
            ),
        ],
        "Single-threaded extraction.
err: Unsupported encoding bad name.
(eventual cause: IllegalCharsetNameException \"bad name\")",
    );
    let jsonl = fs::read_to_string(diagnostics.join("autobuilder-1.jsonl")).unwrap();
    assert!(
        jsonl.contains("Internal error: Unsupported encoding bad name."),
        "{jsonl}"
    );
}

#[test]
fn finds_no_code() {
    let fixture = Fixture::new("empty", &[("README.md", b"")]);
    let (status, out) = fixture.discover(&[("CODEQL_EXTRACTOR_JAVASCRIPT_WIP_DATABASE", "$/db")]);
    assert_eq!(status, 0);
    assert_eq!(
        out,
        "Single-threaded extraction.
err: No JavaScript or TypeScript code found."
    );
    assert!(!Path::new(&fixture.dir.join("db")).exists());
}
