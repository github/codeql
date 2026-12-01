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
