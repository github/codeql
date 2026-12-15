#[path = "../test-runner/snapshot.rs"]
mod snapshot;

use std::{env, fs, path::PathBuf};

fn fixtures() -> PathBuf {
    if let (Some(root), Some(workspace)) =
        (env::var_os("TEST_SRCDIR"), env::var_os("TEST_WORKSPACE"))
    {
        return PathBuf::from(root)
            .join(workspace)
            .join("unified/kotlin-parser/tests/fixtures");
    }
    PathBuf::from(
        env::var_os("CARGO_MANIFEST_DIR").expect("missing Cargo manifest or Bazel runfiles"),
    )
    .join("tests/fixtures")
}

#[test]
fn matches_compiler_light_tree() {
    let mut paths: Vec<_> = fs::read_dir(fixtures())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|p| matches!(p.extension().and_then(|s| s.to_str()), Some("kt" | "kts")))
        .collect();
    paths.sort_unstable();
    assert_ne!(paths.len(), 0, "no fixtures found");
    for path in paths {
        let text = fs::read_to_string(&path).unwrap();
        let actual = snapshot::snapshot(&text, path.extension().unwrap() == "kts");
        let expected = fs::read_to_string(path.with_extension("tree")).unwrap();
        assert_eq!(actual, expected, "{}", path.display());
    }
}
