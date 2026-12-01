//! Smoke tests of the `codeql-extractor-javascript` binary.

use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_codeql-extractor-javascript"))
        .args(args)
        .output()
        .expect("failed to run codeql-extractor-javascript")
}

#[test]
fn version_succeeds() {
    let out = run(&["--version"]);
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!(
            "codeql-extractor-javascript {}\n",
            env!("CARGO_PKG_VERSION")
        )
    );
}

#[test]
fn unimplemented_mode_fails() {
    for args in [&[][..], &["--quiet", "foo.js"][..]] {
        let out = run(args);
        assert_eq!(out.status.code(), Some(2), "args: {args:?}");
    }
}

#[test]
fn typescript_parser_wrapper_parses_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.ts");
    std::fs::write(&file, "let x: number = 1;").unwrap();
    let file = file.to_str().unwrap();
    let out = run(&["typescript-parser-wrapper", file]);
    assert!(out.status.success());
    assert!(out.stdout.starts_with(br#"{"type":"ast","ast":{"#));
    // A failure ends the process with status 1, like an uncaught exception in Node.js did.
    let out = run(&["typescript-parser-wrapper", &format!("{file}.missing")]);
    assert_eq!(out.status.code(), Some(1));
}
