//! The converter's AST dumps of the inputs in `convert/` equal the Java converter's (fed by the
//! Rust parser wrapper), recorded with JDUMP in `<input>.json` (see `ast/DUMP_SCHEMA.md`); for
//! `import-assertions.ts`, Java fed by the TypeScript 5.9 Node.js wrapper.

use std::path::Path;
use std::sync::Arc;

use codeql_js_ast::dump::to_json;
use codeql_js_ts::convert::parse;
use codeql_js_ts::parse::{PARSER_STACK_SIZE, read_source};

#[test]
fn converts_like_java() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/convert");
    let mut inputs: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x != "json"))
        .collect();
    inputs.sort();
    assert_eq!(inputs.len(), 7);
    for input in inputs {
        let expected = std::fs::read_to_string(input.with_extension(format!(
            "{}.json",
            input.extension().unwrap().to_str().unwrap()
        )))
        .unwrap();
        let actual = std::thread::Builder::new()
            .stack_size(PARSER_STACK_SIZE)
            .spawn(move || {
                let text = read_source(&input).unwrap();
                let source: Arc<str> = text.as_str().into();
                to_json(&parse(input.to_str().unwrap(), text, source).unwrap())
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(actual, expected.trim_end());
    }
}
