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

#[test]
fn file_worker_extracts_requested_files() {
    let dir = std::env::temp_dir().join(format!("codeql-js-file-worker-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("src");
    std::fs::create_dir_all(&src).unwrap();
    let src = std::fs::canonicalize(src).unwrap();
    let (trap, archive) = (dir.join("trap"), dir.join("archive"));
    std::fs::write(src.join("ok.json"), "{\"a\": 1}").unwrap();
    // An unpaired surrogate (in CESU-8) has no `String`, so the file is left to Java.
    std::fs::write(src.join("surrogate.json"), b"\"\xED\xA0\x80\"").unwrap();
    std::fs::write(src.join("crash.json"), "\"\\\t\"").unwrap();
    let mut requests = String::new();
    for f in ["ok.json", "surrogate.json", "crash.json", "missing.json"] {
        let encoding = if f == "surrogate.json" {
            "CESU-8"
        } else {
            "UTF-8"
        };
        let request = serde_json::json!({
            "file": src.join(f),
            "fileType": "json",
            "defaultEncoding": encoding,
        });
        requests.push_str(&request.to_string());
        requests.push('\n');
    }

    let mut child = Command::new(env!("CARGO_BIN_EXE_codeql-extractor-javascript"))
        .arg("file-worker")
        .env("CODEQL_EXTRACTOR_JAVASCRIPT_TRAP_DIR", &trap)
        .env("CODEQL_EXTRACTOR_JAVASCRIPT_SOURCE_ARCHIVE_DIR", &archive)
        .env_remove("CODEQL_PATH_TRANSFORMER")
        .env_remove("SEMMLE_PATH_TRANSFORMER")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), requests.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let missing = src.join("missing.json");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!(
            "{{\"status\":\"ok\",\"linesOfCode\":0,\"linesOfComments\":0}}\n\
             {{\"status\":\"unsupported\"}}\n\
             {{\"status\":\"error\",\"message\":\"java.lang.StringIndexOutOfBoundsException: \
             Index 16 out of bounds for length 16\"}}\n\
             {{\"status\":\"error\",\"message\":\"Failed to read file {0}\\n(eventual cause: \
             FileNotFoundException \\\"{0} (No such file or directory)\\\")\"}}\n",
            missing.display()
        )
    );
    let under = |root: &std::path::Path, f: &str, ext: &str| {
        root.join(format!(
            "{}{ext}",
            src.join(f).strip_prefix("/").unwrap().display()
        ))
    };
    // A crash still leaves the TRAP file and the archived source, as in Java.
    for f in ["ok.json", "crash.json"] {
        assert!(under(&trap, f, ".trap.zst").is_file(), "{f}");
        let archived = std::fs::read(under(&archive, f, "")).unwrap();
        assert_eq!(archived, std::fs::read(src.join(f)).unwrap());
    }
    assert!(!under(&trap, "surrogate.json", ".trap.zst").exists());
    assert!(!under(&archive, "surrogate.json", "").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
