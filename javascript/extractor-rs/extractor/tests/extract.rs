//! The `extract` mode of the `codeql-extractor-javascript` binary: the standalone extractor that
//! `codeql test run` runs. Expected outputs were checked against the Java `Main`.

mod common;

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
        Fixture { _dir: dir, root }
    }

    /// Runs `extract` in the source directory, with the outputs in `TRAP_FOLDER` and
    /// `SOURCE_ARCHIVE` and the database in `ODASA_DB`, as `codeql test run` sets them.
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_codeql-extractor-javascript"))
            .arg("extract")
            .args(args)
            .current_dir(self.root.join("src"))
            .env_clear()
            .env("TRAP_FOLDER", self.root.join("trap"))
            .env("SOURCE_ARCHIVE", self.root.join("archive"))
            .env("ODASA_DB", self.root.join("db"))
            .output()
            .unwrap()
    }

    fn trap(&self, file: &Path) -> PathBuf {
        append_absolute_path(
            &self.root.join("trap"),
            &format!("{}.trap.zst", file.display()),
        )
    }
}

#[test]
fn extracts_named_files_and_the_typescript_scripts_of_html() {
    let f = Fixture::new(&[
        ("a.js", "var x = 1;"),
        (
            "page.html",
            "<script lang=\"ts\">let t: number = 2;</script>",
        ),
    ]);
    let out = f.run(&["--quiet", "--experimental", "a.js", "page.html"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(stdout(&out), "");
    let src = f.root.join("src");
    assert!(f.trap(&src.join("a.js")).is_file());
    assert!(f.trap(&src.join("page.html")).is_file());
    // The script is set aside under the database's scratch directory and extracted from there.
    let snippet = f.root.join("db/working/page.html.snippet.1.19.ts");
    assert!(snippet.is_file());
    assert!(f.trap(&snippet).is_file());
    assert!(
        append_absolute_path(&f.root.join("archive"), &src.join("a.js").to_string_lossy())
            .is_file()
    );
}

/// Java infers the source root by comparing the parents' names with `Path#equals`, and finds a
/// file's virtual file with `Path#relativize`; on Windows, both ignore case.
#[test]
fn infers_the_source_root_ignoring_case_on_windows() {
    let vue = "<template></template><script lang=\"ts\">let x: number = 1;</script>";
    let f = Fixture::new(&[("Src/a.vue", vue), ("Src/b.vue", vue)]);
    let a = f.root.join("src").join("Src").join("a.vue");
    let b = (f.root.join("src"))
        .join(if cfg!(windows) { "sRC" } else { "Src" })
        .join("b.vue");
    let out = f.run(&["--quiet", a.to_str().unwrap(), b.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    for name in ["a.vue.ts", "b.vue.ts"] {
        assert!(f.root.join("db/working").join(name).is_file(), "{name}");
    }
}

/// Files whose parents share no first directory name end the run like Java's `subpath(0, 0)`.
#[test]
fn files_without_a_shared_first_directory_fail_like_java() {
    let f = Fixture::new(&[("a.js", "a;")]);
    let a = f.root.join("src").join("a.js");
    // An existing file outside the temporary directory's first directory.
    let b = Path::new(if cfg!(windows) {
        r"C:\Windows\win.ini"
    } else {
        "/etc/passwd"
    });
    let out = f.run(&[a.to_str().unwrap(), b.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        stderr(&out),
        "Exception in thread \"main\" java.lang.IllegalArgumentException\n"
    );
}

#[test]
fn syntax_errors_are_user_errors_when_aborting_on_them() {
    let f = Fixture::new(&[("a.js", "let = ;"), ("b.yml", "a: [")]);
    for (file, message) in [
        ("a.js", "Unexpected token: 1:6\n"),
        (
            "b.yml",
            "expected the node content, but found '<stream end>': 1:5\n",
        ),
    ] {
        let out = f.run(&["--quiet", "--abort-on-parse-errors", file]);
        assert_eq!(out.status.code(), Some(1), "{file}");
        assert_eq!(stderr(&out), message);
        // Tolerated otherwise.
        let out = f.run(&["--quiet", file]);
        assert_eq!(out.status.code(), Some(0), "{file}: {}", stderr(&out));
    }
}

/// With `--abort-on-parse-errors`, the parser does not tolerate recoverable errors either (Java has
/// one `tolerateParseErrors`): the file's TRAP ends at its top-level, without an AST.
#[test]
fn aborting_on_parse_errors_extracts_no_ast() {
    let f = Fixture::new(&[("a.js", "var o = {__proto__: 1, __proto__: 2};\n")]);
    let trap = |out: &Output| {
        assert!(out.status.code().is_some(), "{}", stderr(out));
        let trap = codeql_js_trap::output::read_trap(&f.trap(&f.root.join("src/a.js"))).unwrap();
        String::from_utf8(trap).unwrap()
    };
    let out = f.run(&["--quiet", "--abort-on-parse-errors", "a.js"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(stderr(&out), "Redefinition of __proto__ property: 1:23\n");
    let aborted = trap(&out);
    assert!(aborted.contains("toplevels(#20001,0)\n"), "{aborted}");
    assert!(
        aborted.ends_with(
            "#20002=@\"loc,{#10000},1,1,1,1\"\nlocations_default(#20002,#10000,1,1,1,1)\n\
             hasLocation(#20001,#20002)\n"
        ),
        "{aborted}"
    );
    assert!(!aborted.contains("\nexprs(") && !aborted.contains("\nstmts("));
    // The error is tolerated otherwise, and the whole AST is extracted.
    let out = f.run(&["--quiet", "a.js"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(trap(&out).contains("\nexprs("));
}

#[test]
fn reports_progress_and_usage_like_java() {
    let f = Fixture::new(&[("a.js", "var x = 1;")]);
    let out = f.run(&["a.js"]);
    let file = f.root.join("src").join("a.js");
    assert_eq!(
        stdout(&out),
        format!("Extracting {}... done (0 seconds).\n", file.display())
    );
    let out = f.run(&["--help"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(stderr(&out).starts_with("Usage: <command> [--exclude <param>] [--experimental]"));
    let out = f.run(&["--quiet", "missing.js"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).starts_with(
        "The argument of files (here, missing.js) must be a valid file or directory.\nUsage: "
    ));
    let out = f.run(&["--quiet", "--html", "all", "--html", "none", "a.js"]);
    assert_eq!(stderr(&out), "Argument --html is not repeatable.\n");
}
