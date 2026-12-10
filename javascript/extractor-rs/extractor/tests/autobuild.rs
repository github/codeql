//! The `autobuild` mode of the `codeql-extractor-javascript` binary: extraction of synthetic source
//! trees into TRAP, source archive and diagnostics, configured by the environment as
//! `codeql database create` does.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use codeql_js_trap::paths::append_absolute_path;
use common::{stderr, stdout};

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Fixture {
    fn new(files: &[(&str, &str)]) -> Fixture {
        let (dir, root) = common::source_tree(files);
        let externs = root.join("dist/tools/data/externs/web");
        fs::create_dir_all(&externs).unwrap();
        fs::write(externs.join("dom.js"), "/** @externs */ var window;").unwrap();
        for dir in ["scratch", "diagnostics", "db/src"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        Fixture { _dir: dir, root }
    }

    fn src(&self) -> PathBuf {
        self.root.join("src")
    }

    /// Runs `autobuild` with the outputs under `<root>/<out>` and the given extra variables.
    fn run(&self, out: &str, vars: &[(&str, &str)]) -> Output {
        let root = &self.root;
        let mut command = Command::new(env!("CARGO_BIN_EXE_codeql-extractor-javascript"));
        command
            .arg("autobuild")
            .env_clear()
            .env("LGTM_SRC", self.src())
            .env("SEMMLE_DIST", root.join("dist"))
            .env(
                "CODEQL_EXTRACTOR_JAVASCRIPT_SCRATCH_DIR",
                root.join("scratch"),
            )
            .env(
                "CODEQL_EXTRACTOR_JAVASCRIPT_TRAP_DIR",
                root.join(out).join("trap"),
            )
            .env(
                "CODEQL_EXTRACTOR_JAVASCRIPT_SOURCE_ARCHIVE_DIR",
                root.join(out).join("archive"),
            )
            .env(
                "CODEQL_EXTRACTOR_JAVASCRIPT_DIAGNOSTIC_DIR",
                root.join("diagnostics"),
            )
            .env("CODEQL_EXTRACTOR_JAVASCRIPT_WIP_DATABASE", root.join("db"));
        for (k, v) in vars {
            command.env(k, v);
        }
        command.output().unwrap()
    }

    /// The TRAP file of `file` (relative to the source root) in the outputs `out`.
    fn trap(&self, out: &str, file: &str) -> PathBuf {
        under(
            &self.root.join(out).join("trap"),
            &self.src().join(file),
            ".trap.zst",
        )
    }

    fn diagnostics(&self) -> String {
        let mut all = String::new();
        for entry in fs::read_dir(self.root.join("diagnostics")).unwrap() {
            all.push_str(&fs::read_to_string(entry.unwrap().path()).unwrap());
        }
        all
    }
}

/// Where `file` goes in an output directory that mirrors absolute paths.
fn under(root: &Path, file: &Path, extension: &str) -> PathBuf {
    append_absolute_path(root, &format!("{}{extension}", file.display()))
}

#[test]
fn extracts_javascript_typescript_json_and_yaml_with_the_externs() {
    let f = Fixture::new(&[
        ("a.js", "let x = 1;"),
        ("package.json", "{\"a\": 1}"),
        ("c.yml", "a: 1"),
        ("d.js", "let = ;"),
        ("e.ts", "let y: number = 1;"),
        ("f.ts", "let = ;"),
    ]);
    let out = f.run("out", &[]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    for file in ["a.js", "package.json", "c.yml", "d.js", "e.ts", "f.ts"] {
        assert!(f.trap("out", file).is_file(), "{file}");
        let archived = under(&f.root.join("out/archive"), &f.src().join(file), "");
        assert_eq!(
            fs::read(archived).unwrap(),
            fs::read(f.src().join(file)).unwrap()
        );
        assert!(stdout(&out).contains(&format!("Extracting {}\n", f.src().join(file).display())));
    }
    let dom = f.root.join("dist/tools/data/externs/web/dom.js");
    assert!(under(&f.root.join("out/trap"), &dom, ".trap.zst").is_file());
    assert!(
        stderr(&out).contains("No externs trap cache found"),
        "{}",
        stderr(&out)
    );
    let diagnostics = f.diagnostics();
    assert!(
        diagnostics.contains("\"id\":\"js/parse-error\""),
        "{diagnostics}"
    );
    assert!(diagnostics.contains("\"file\":\"d.js\""), "{diagnostics}");
    assert!(diagnostics.contains("\"file\":\"f.ts\""), "{diagnostics}");
}

#[test]
fn extracts_html_with_its_typescript_scripts_in_the_typescript_phase() {
    let f = Fixture::new(&[
        (
            "a.html",
            "<p>x</p>\n<script lang=\"ts\">let x: number = 1;</script>\n",
        ),
        (
            "b.vue",
            "<template><p/></template>\n<script lang=\"ts\">let y = 1;</script>\n",
        ),
        ("c.ts", "let c;"),
        ("d.js", "let d;"),
    ]);
    let out = f.run("out", &[]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    for file in ["a.html", "b.vue"] {
        assert!(f.trap("out", file).is_file(), "{file}");
    }
    // The scripts are written to virtual files under the scratch directory, which get TRAP files
    // of their own but no source archive entries.
    let scratch = f.root.join("scratch");
    let snippets = [
        scratch.join("a.html.snippet.2.19.ts"),
        scratch.join("b.vue.ts"),
    ];
    let stdout = stdout(&out);
    for snippet in &snippets {
        assert!(snippet.is_file(), "{}", snippet.display());
        assert!(under(&f.root.join("out/trap"), snippet, ".trap.zst").is_file());
        assert!(!under(&f.root.join("out/archive"), snippet, "").exists());
    }
    // The HTML files come first, then the TypeScript files and the scripts, then the rest.
    let pos = |file: &PathBuf| stdout.find(&format!("Extracting {}\n", file.display()));
    let ([a, b], src) = (snippets, f.src());
    let files = [src.join("b.vue"), src.join("c.ts"), a, b, src.join("d.js")];
    let ordered = |x: &Option<usize>, y: &Option<usize>| x.is_some() && x < y;
    assert!(files.iter().map(pos).is_sorted_by(ordered), "{stdout}");
}

#[test]
fn reuses_the_trap_cache() {
    // TypeScript is never cached.
    let f = Fixture::new(&[("a.js", "let x = 1;"), ("b.ts", "let y = 1;")]);
    let cache = f.root.join("cache");
    let vars = [(
        "CODEQL_EXTRACTOR_JAVASCRIPT_OPTION_TRAP_CACHE_DIR",
        cache.to_str().unwrap(),
    )];
    let cold = f.run("cold", &vars);
    assert_eq!(cold.status.code(), Some(0), "{}", stderr(&cold));
    // The externs use the configured cache as well.
    let entries: Vec<PathBuf> = fs::read_dir(&cache)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(entries.len(), 2, "{entries:?}");
    assert!(
        entries
            .iter()
            .all(|e| e.to_string_lossy().ends_with(".trap.zst"))
    );
    let warm = f.run("warm", &vars);
    assert_eq!(warm.status.code(), Some(0), "{}", stderr(&warm));
    // Each TRAP file is its prelude followed by the cache entry (zstd frames concatenate).
    let cold_trap = fs::read(f.trap("cold", "a.js")).unwrap();
    let warm_trap = fs::read(f.trap("warm", "a.js")).unwrap();
    let (entry_file, entry) = entries
        .iter()
        .map(|e| (e, fs::read(e).unwrap()))
        .find(|(_, e)| cold_trap.ends_with(e))
        .expect("the TRAP file ends with a cache entry");
    assert!(warm_trap.ends_with(&entry));
    assert!(warm_trap.len() > entry.len());
    // The name hashes `CACHE_VERSION`, the file type, the configuration
    // (`ExtractorConfig::cache_key`) and the source, so it changes only when one of them does. The
    // externs' entry does not depend on where the test runs: their configuration has no virtual
    // source root.
    let externs_entry = entries.iter().find(|e| *e != entry_file).unwrap();
    assert_eq!(
        externs_entry.file_name().unwrap(),
        "c68c57237efe9d00f38aa677f5d28b5e4ef40450.trap.zst"
    );
}

/// A cache hit replays a file's TRAP without running its extractor, so an HTML or Vue file with a
/// TypeScript script is not cached: its script is set aside for the TypeScript phase on every run,
/// also when the database is recreated at the same path (where Java lost the script).
#[test]
fn html_with_typescript_scripts_is_not_cached() {
    let f = Fixture::new(&[
        (
            "b.vue",
            "<template><p/></template>\n<script lang=\"ts\">let y = 1;</script>\n",
        ),
        ("c.html", "<p>x</p>"),
    ]);
    let cache = f.root.join("cache");
    let vars = [(
        "CODEQL_EXTRACTOR_JAVASCRIPT_OPTION_TRAP_CACHE_DIR",
        cache.to_str().unwrap(),
    )];
    let snippet = f.root.join("scratch/b.vue.ts");
    for run in ["cold", "warm"] {
        let _ = fs::remove_dir_all(f.root.join("out"));
        let _ = fs::remove_file(&snippet);
        let out = f.run("out", &vars);
        assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
        assert!(snippet.is_file(), "{run}");
        let trap = under(&f.root.join("out/trap"), &snippet, ".trap.zst");
        assert!(trap.is_file(), "{run}: {}", trap.display());
    }
    // Only `c.html` and the externs are cached.
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 2);
}

#[test]
fn writes_the_overlay_base_metadata() {
    let f = Fixture::new(&[("a.js", "let x = 1;")]);
    let metadata = f.root.join("overlay-metadata");
    let out = f.run(
        "out",
        &[(
            "CODEQL_EXTRACTOR_JAVASCRIPT_OVERLAY_BASE_METADATA_OUT",
            metadata.to_str().unwrap(),
        )],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(fs::read(metadata).unwrap(), b"");
}

#[test]
fn extracts_only_the_changed_files_of_an_overlay() {
    let f = Fixture::new(&[("a.js", "let a;"), ("b.js", "let b;")]);
    let changes = f.root.join("changes.json");
    let changed = f.src().join("b.js");
    fs::write(
        &changes,
        serde_json::json!({ "changes": [changed] }).to_string(),
    )
    .unwrap();
    let out = f.run(
        "out",
        &[(
            "CODEQL_EXTRACTOR_JAVASCRIPT_OVERLAY_CHANGES",
            changes.to_str().unwrap(),
        )],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(!f.trap("out", "a.js").exists());
    assert!(f.trap("out", "b.js").is_file());
    // No externs in an overlay change run.
    assert!(!stdout(&out).contains("dom.js"));
}

#[test]
fn deletes_the_source_archive_if_there_is_no_code() {
    let f = Fixture::new(&[("a.js", "")]);
    fs::write(f.root.join("db/src/x"), "").unwrap();
    let out = f.run("out", &[]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(stderr(&out).contains(
        "Only found JavaScript or TypeScript files that were empty or contained syntax errors."
    ));
    assert!(!f.root.join("db/src").exists());
}

/// A parse error in an extern under the source root gets a location relative to it. The extractor
/// root is not made a real path, and Java's `file.startsWith(LGTM_SRC)` ignores case on Windows.
#[test]
fn parse_errors_in_externs_under_the_source_root_are_located() {
    let f = Fixture::new(&[
        ("a.js", "a;"),
        ("pack/tools/data/externs/bad.js", "let = ;"),
    ]);
    let dist = f
        .root
        .join(if cfg!(windows) { "SRC" } else { "src" })
        .join("pack");
    let vars = [
        ("SEMMLE_DIST", dist.to_str().unwrap()),
        ("LGTM_INDEX_EXCLUDE", "pack"),
    ];
    let out = f.run("out", &vars);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let file = Path::new("pack/tools/data/externs/bad.js")
        .components()
        .collect::<PathBuf>();
    let location = serde_json::json!({ "file": file, "startLine": 1 }).to_string();
    assert!(
        f.diagnostics().contains(&location[1..location.len() - 1]),
        "{}",
        f.diagnostics()
    );
}

#[test]
fn an_exception_ends_the_run() {
    let f = Fixture::new(&[("package.json", "\"\\\t\"")]);
    let out = f.run("out", &[]);
    assert_eq!(out.status.code(), Some(1));
    let file = f.src().join("package.json");
    assert!(
        stderr(&out).contains(&format!(
            "Exception while extracting {}.\njava.lang.StringIndexOutOfBoundsException",
            file.display()
        )),
        "{}",
        stderr(&out)
    );
    assert!(
        f.diagnostics()
            .contains("Internal error: java.lang.StringIndexOutOfBoundsException")
    );
}

/// An output directory that cannot be created ends the run with the message of Java's
/// `ResourceError`, whose banner names the exception of the step that failed.
#[test]
fn output_directory_errors_match_java() {
    let f = Fixture::new(&[("a.js", "a;")]);
    let file_at = |path: &Path| {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    };
    let check = |out: &str, vars: &[(&str, &str)], expected: &str| {
        let out = f.run(out, vars);
        assert_eq!(out.status.code(), Some(1));
        assert!(stderr(&out).contains(expected), "{}", stderr(&out));
    };
    // `NestedError` cuts a cause longer than 100 UTF-16 units to 80. A cut-off half of a surrogate
    // pair is `?`, as Java prints it on stderr (its JSON diagnostic has the escaped half instead).
    let banner = |class: &str, cause: String| {
        let units: Vec<u16> = cause.encode_utf16().collect();
        let cause = match units.get(..80) {
            Some(cut) if units.len() > 100 => {
                char::decode_utf16(cut.iter().copied())
                    .map(|c| c.unwrap_or('?'))
                    .collect::<String>()
                    + "..."
            }
            _ => cause,
        };
        format!("(eventual cause: {class} \"{cause}\")")
    };
    let trap = f.root.join("startup").join("trap");
    file_at(&trap);
    check(
        "startup",
        &[],
        &format!(
            "Exception in thread \"main\" Can't create {} -- already exists as a file\n{}",
            trap.display(),
            banner("FileAlreadyExistsException", trap.display().to_string())
        ),
    );
    let cache = f.root.join("cache-file");
    file_at(&cache);
    check(
        "cache",
        &[(
            "CODEQL_EXTRACTOR_JAVASCRIPT_OPTION_TRAP_CACHE_DIR",
            cache.to_str().unwrap(),
        )],
        &format!(
            "Could not initialize trap cache at {}\n{}",
            cache.display(),
            banner("FileAlreadyExistsException", cache.display().to_string())
        ),
    );
    // The file is two levels above the TRAP file's directory: creating the level below it fails.
    let parent = f.trap("per-file", "a.js").parent().unwrap().to_owned();
    let failed = parent.parent().unwrap();
    file_at(failed.parent().unwrap());
    let cause = if cfg!(windows) {
        banner("NoSuchFileException", failed.display().to_string())
    } else {
        banner(
            "FileSystemException",
            format!("{}: Not a directory", failed.display()),
        )
    };
    let body = format!("Can't create {}\n{cause}", parent.display());
    let file = f.src().join("a.js");
    check(
        "per-file",
        &[],
        &format!("Exception while extracting {}.\n{body}\n", file.display()),
    );
    assert!(
        f.diagnostics()
            .contains(&serde_json::json!(format!("Internal error: {body}")).to_string())
    );
}

/// On Unix, a `\` in a file name becomes a separator of its output paths, so `..` can follow a
/// directory. As in Java, such a directory is only there if extracting another file created it;
/// otherwise the TRAP file cannot be opened and the run ends.
#[cfg(unix)]
#[test]
fn backslashes_in_file_names_resolve_output_paths_like_java() {
    let f = Fixture::new(&[("d/a.js", "a;"), ("d\\..\\b.js", "b;")]);
    let out = f.run("out", &[("LGTM_THREADS", "1")]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(f.trap("out", "b.js").exists());

    let f = Fixture::new(&[("sub\\..\\c.js", "c;")]);
    let out = f.run("out", &[]);
    assert_eq!(out.status.code(), Some(1));
    let trap = f.trap("out", "sub/../c.js");
    assert!(
        stderr(&out).contains(&format!(
            "Exception while extracting {}.\nFailed to created the parent directory for output \
             file {}, or could not write to this directory\n(eventual cause: \
             FileNotFoundException \"",
            f.src().join("sub\\..\\c.js").display(),
            trap.display()
        )),
        "{}",
        stderr(&out)
    );
    assert!(!under(&f.root.join("out/trap"), &f.src().join("sub"), "").exists());
    assert!(
        f.diagnostics()
            .contains("Internal error: Failed to created the parent directory for output file")
    );
}

#[test]
fn typescript_is_parsed_as_the_extractor_decoded_it() {
    // A CESU-8 style surrogate (`ED A0 80`) decodes to a different number of characters in Java
    // and in TypeScript's UTF-8 reader, which made Java fail the run; the Rust extractor decodes
    // the file once.
    let f = Fixture::new(&[]);
    fs::write(f.src().join("a.ts"), b"let s: string = '\xED\xA0\x80';\n").unwrap();
    for encoding in ["UTF-8", "ISO-8859-1"] {
        let out = f.run(encoding, &[("LGTM_INDEX_DEFAULT_ENCODING", encoding)]);
        assert_eq!(out.status.code(), Some(0), "{encoding}: {}", stderr(&out));
        assert!(f.trap(encoding, "a.ts").is_file(), "{encoding}");
    }
}

#[test]
fn typescript_nested_beyond_the_guards_fails_like_a_stack_overflow() {
    let depth = 200_000;
    let source = format!("let x = {}1{};", "(".repeat(depth), ")".repeat(depth));
    let f = Fixture::new(&[("a.ts", &source)]);
    let out = f.run("out", &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains(&format!(
            "Exception while extracting {}.\njava.lang.StackOverflowError\n",
            f.src().join("a.ts").display()
        )),
        "{}",
        stderr(&out)
    );
}

#[test]
fn extracts_xml_in_process_like_the_cli() {
    let f = Fixture::new(&[
        ("a.js", "let a;"),
        ("b.xml", "<r><s/></r>"),
        ("c.foo", "<r></s>"),
        ("d.txt", "<r/>"),
    ]);
    fs::write(
        f.root.join("db/codeql-database.yml"),
        format!("sourceLocationPrefix: {}\n", f.src().display()),
    )
    .unwrap();
    let out = f.run(
        "out",
        &[
            ("CODEQL_DIST", "/no/cli"),
            ("LGTM_INDEX_XML_MODE", "all"),
            ("LGTM_INDEX_FILETYPES", ".foo:xml"),
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    for file in ["b.xml", "c.foo"] {
        assert!(f.trap("out", file).exists(), "{file}");
    }
    assert!(!f.trap("out", "d.txt").exists());
    assert!(f.root.join("db/diagnostic/extractors/xml").is_dir());
    // `[<time>] [build-stdout] [<time>] [WARN] ...`, as `index-files` prints its child's lines.
    let stdout = String::from_utf8_lossy(&out.stdout);
    let warning = format!(
        "] [WARN] Parsing error in file {}: Unexpected close tag </s>; expected </r>.",
        f.src().join("c.foo").display()
    );
    let line = stdout.lines().find(|l| l.contains(&warning));
    assert!(
        line.is_some_and(|l| l.starts_with('[') && l.contains("] [build-stdout] [")),
        "{stdout}"
    );
    assert!(
        stdout.contains("[XMLExtractor] Processed 2 files in "),
        "{stdout}"
    );
}
