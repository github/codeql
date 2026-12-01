//! Runs the XML extraction like the CodeQL XML extractor's jar does
//! (`--fileList L --outputDir T --sourceArchiveDir S`), writing gzip TRAP, or, with
//! `--root DIR`, like `codeql database index-files --language xml` on that source root.
//! For differential testing against the Java XML extractor.

use std::path::PathBuf;
use std::sync::Arc;

use codeql_js_extractor::markup::xml::{self, XmlLog, XmlOutput};
use codeql_js_trap::{Compression, PathTransformer};

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut list, mut root, mut trap, mut src) = (None, None, None, None);
    while let Some(a) = args.next() {
        let v = args.next().map(PathBuf::from);
        match a.as_str() {
            "--fileList" => list = v,
            "--root" => root = v,
            "--outputDir" => trap = v,
            "--sourceArchiveDir" => src = v,
            _ => panic!("unknown argument {a}"),
        }
    }
    let out = XmlOutput {
        trap_dir: trap.expect("--outputDir"),
        source_archive_dir: src.expect("--sourceArchiveDir"),
        compression: match std::env::var("XML_EXTRACT_COMPRESSION").as_deref() {
            Ok("none") => Compression::None,
            Ok("zstd") => Compression::Zstd,
            _ => Compression::Gzip,
        },
        paths: Arc::new(PathTransformer::from_env().expect("path transformer")),
    };
    let mut log = |l: XmlLog| println!("{}", l.format(""));
    let stats = match (list, root) {
        (Some(list), _) => {
            let files: Vec<PathBuf> = std::fs::read_to_string(list)
                .expect("file list")
                .lines()
                .map(PathBuf::from)
                .collect();
            let tags = std::env::var("CODEQL_EXTRACTOR_XML_PRIMARY_TAGS").ok();
            xml::extract_files(&files, &out, tags.as_deref(), &mut log)
        }
        (None, Some(root)) => xml::index_files(&root, &["xml".to_owned()], &out, &mut log),
        _ => panic!("--fileList or --root"),
    };
    eprintln!("{stats:?}");
}
