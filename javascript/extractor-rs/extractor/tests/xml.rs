//! Compares the XML extraction (`markup::xml`) with the output of the CodeQL XML extractor on
//! the synthetic files in `tests/xml/input` (see `tests/xml/regenerate.sh`): the files
//! `index-files` selects, the TRAP of each file, the source archive and the log.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use codeql_js_extractor::markup::xml::{self, XmlLog, XmlOutput};
use codeql_js_trap::PathTransformer;
use codeql_js_trap::layout::ProjectLayout;
use codeql_js_trap::output::read_trap;
use codeql_js_trap::paths::{normalise_path, real_path};

fn relative_files(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                dirs.push(p);
            } else {
                out.push(normalise_path(
                    &p.strip_prefix(root).unwrap().to_string_lossy(),
                ));
            }
        }
    }
    out.sort();
    out
}

/// Log lines without timings and with continuation lines unindented.
fn normalise_log(log: &str, input: &Path) -> Vec<String> {
    log.lines()
        .map(|l| {
            let l = l.replace(
                &format!("{}{}", input.display(), std::path::MAIN_SEPARATOR),
                "<input>/",
            );
            let l = match l.find(" in ") {
                Some(a) if l.starts_with("[XMLExtractor] Processed") => {
                    format!("{} in T ms; produced B bytes of compressed TRAP", &l[..a])
                }
                _ => l,
            };
            l.trim_start().to_owned()
        })
        .collect()
}

/// Woodstox ends the lines of its messages with the platform's line separator, which is `\n` in
/// the goldens (written on Linux). On Windows, where it is `\r\n`, `NestedError` keeps the `\r`
/// of a message it cuts at the `\n`, which the log then breaks the line at, as Java does there.
fn without_carriage_returns(log: XmlLog) -> XmlLog {
    match log {
        XmlLog::Warn(m) => XmlLog::Warn(m.replace('\r', "")),
        XmlLog::Error(m) => XmlLog::Error(m.replace('\r', "")),
        other => other,
    }
}

#[test]
fn matches_java_xml_extractor() {
    let tests = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/xml");
    let input = real_path(&tests.join("input")).unwrap();
    let expected = tests.join("output");

    let files = xml::resolve_files(&input, &["xml".to_owned()], xml::SIZE_LIMIT);
    let names: Vec<String> = files
        .iter()
        .map(|f| normalise_path(&f.strip_prefix(&input).unwrap().to_string_lossy()))
        .collect();
    let expected_names = std::fs::read_to_string(expected.join("files.txt")).unwrap();
    assert_eq!(names, expected_names.lines().collect::<Vec<_>>());

    let out_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("xml-extraction");
    let _ = std::fs::remove_dir_all(&out_dir);
    let layout = ProjectLayout::parse(
        &format!("{}//\n", normalise_path(&input.to_string_lossy())),
        None,
    )
    .unwrap();
    let out = XmlOutput {
        trap_dir: out_dir.join("trap"),
        source_archive_dir: out_dir.join("src"),
        paths: Arc::new(PathTransformer::new(Some(layout), false)),
    };
    let mut log = String::new();
    xml::extract_files(&files, &out, None, &mut |l: XmlLog| {
        let l = if cfg!(windows) {
            without_carriage_returns(l)
        } else {
            l
        };
        log.push_str(&l.format(""));
        log.push('\n');
    });

    let archived = relative_files(&out.source_archive_dir);
    let expected_archive = std::fs::read_to_string(expected.join("archive.txt")).unwrap();
    assert_eq!(archived, expected_archive.lines().collect::<Vec<_>>());
    for name in &archived {
        assert_eq!(
            std::fs::read(out.source_archive_dir.join(name)).unwrap(),
            std::fs::read(input.join(name)).unwrap(),
            "archived {name}"
        );
    }

    let traps: Vec<String> = relative_files(&out.trap_dir)
        .iter()
        .map(|f| f.strip_suffix(".zst").unwrap().to_owned())
        .collect();
    let mut expected_traps: Vec<String> = relative_files(&expected)
        .into_iter()
        .filter(|f| Path::new(f).extension().is_some_and(|e| e == "trap"))
        .collect();
    expected_traps.sort();
    assert_eq!(traps, expected_traps);
    for name in &traps {
        let actual = read_trap(&out.trap_dir.join(format!("{name}.zst"))).unwrap();
        let actual = String::from_utf8(actual).unwrap();
        let golden = std::fs::read_to_string(expected.join(name)).unwrap();
        assert!(actual == golden, "TRAP of {name} differs");
    }

    let golden_log = std::fs::read_to_string(expected.join("log.txt")).unwrap();
    assert_eq!(
        normalise_log(&log, &input),
        normalise_log(&golden_log, &input)
    );
}

/// `index-files` selection as the CLI makes it (checked against `codeql resolve files
/// --include-extension=xml --size-limit=10m`): names ending in `xml` (case-sensitive, any
/// prefix, dot files included), sizes up to and including the limit, no symbolic links.
#[cfg(unix)]
#[test]
fn resolves_files_like_index_files() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let tree = root.join("tree");
    for dir in ["sub/.hid", "realdir", "dir.xml"] {
        std::fs::create_dir_all(tree.join(dir)).unwrap();
    }
    for file in [
        "a.xml",
        "fooxml",
        "A.XML",
        "sub/.hid/h.xml",
        "realdir/r.xml",
        "dir.xml/in.xml",
        "b.txt",
    ] {
        std::fs::write(tree.join(file), "<a/>").unwrap();
    }
    for (name, len) in [
        ("exact.xml", xml::SIZE_LIMIT),
        ("over.xml", xml::SIZE_LIMIT + 1),
    ] {
        std::fs::File::create(tree.join(name))
            .unwrap()
            .set_len(len)
            .unwrap();
    }
    symlink("a.xml", tree.join("link.xml")).unwrap();
    symlink("realdir", tree.join("linkdir")).unwrap();
    symlink(&tree, root.join("treelink")).unwrap();

    let found: Vec<String> = xml::resolve_files(&tree, &["xml".to_owned()], xml::SIZE_LIMIT)
        .iter()
        .map(|f| {
            f.strip_prefix(&tree)
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(
        found,
        [
            "a.xml",
            "dir.xml/in.xml",
            "exact.xml",
            "fooxml",
            "realdir/r.xml",
            "sub/.hid/h.xml"
        ]
    );
    // A symbolic link as the root is not followed.
    let via_link = xml::resolve_files(&root.join("treelink"), &["xml".to_owned()], xml::SIZE_LIMIT);
    assert_eq!(via_link, [] as [std::path::PathBuf; 0]);
}
