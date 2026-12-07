//! The converter's AST dumps of the inputs in `convert/` equal the Java converter's for the same
//! TypeScript 7 trees, frozen in `<input>.json` (see `ast/DUMP_SCHEMA.md`); for
//! `import-assertions.ts`, Java's for the TypeScript 5.9 tree of its Node.js wrapper.

use std::path::Path;
use std::sync::Arc;

use codeql_js_ast::dump::to_json;
use codeql_js_ts::convert::parse;
use codeql_js_ts::parse::PARSER_STACK_SIZE;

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
                let source = Arc::from(std::fs::read_to_string(&input).unwrap());
                to_json(&parse(input.to_str().unwrap(), source).unwrap())
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(actual, expected.trim_end());
    }
}
