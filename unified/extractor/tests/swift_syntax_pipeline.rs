//! Integration test for the swift-syntax front-end pipeline:
//!
//!   swift-syntax JSON -> `swift_adapter::json_to_ast` -> yeast `Ast`
//!   -> `Desugarer::run_from_ast` (the real Swift translation rules) -> dump.
//!
//! The JSON fixture exercises desugaring over an externally-built AST. Live
//! parser tests also check the serialization/adapter boundary.

use yeast::dump::dump_ast;

#[path = "../src/languages/mod.rs"]
mod languages;

/// A real `swift-syntax-rs` JSON dump of the Swift source `let x = 1`.
const LET_X_JSON: &str = include_str!("fixtures/let_x.swiftsyntax.json");

#[test]
fn swift_syntax_json_runs_through_the_desugarer() {
    let lang = languages::all_language_specs()
        .into_iter()
        .find(|l| l.file_globs.iter().any(|g| g.contains("swift")))
        .expect("swift language spec");

    // Adapt the swift-syntax JSON into a yeast AST (pure Rust, no Swift FFI).
    let adapted =
        languages::swift_adapter::json_to_ast(LET_X_JSON).expect("adapter should succeed");
    assert_eq!(
        adapted
            .ast
            .get_node(adapted.ast.get_root())
            .unwrap()
            .kind_name(),
        "sourceFile"
    );

    // Run the real Swift desugaring rules over the externally-built AST. The
    // top-level swift-syntax rules map `sourceFile` to `top_level`/`block`;
    // kinds without swift-syntax rules yet fall back to `unsupported_node`.
    let desugared = lang
        .desugar(adapted.ast)
        .expect("desugaring an externally-built AST should not error");

    let dump = dump_ast(&desugared, desugared.get_root(), "");
    assert!(dump.contains("top_level"), "unexpected dump: {dump}");
    assert!(dump.contains("block"), "unexpected dump: {dump}");
}

#[test]
fn preserves_layout_fields_across_optional_children() {
    let source = "func f() {}\npublic func g(_ value: Int) -> Int { value }\nfunc h() {}\n";
    let json = swift_syntax_rs::parse_to_json(source).unwrap();
    let root: serde_json::Value = serde_json::from_str(&json).unwrap();
    let declarations: Vec<_> = root["statements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|statement| &statement["item"])
        .collect();

    for (declaration, name) in declarations.iter().zip(["f", "g", "h"]) {
        assert_eq!(declaration["kind"], "functionDecl");
        assert_eq!(declaration["name"]["text"], name);
        assert_eq!(
            declaration["signature"]["parameterClause"]["leftParen"]["text"],
            "("
        );
    }
    assert_eq!(declarations[0]["modifiers"], serde_json::json!([]));
    assert!(declarations[0]["signature"].get("returnClause").is_none());
    assert_eq!(declarations[1]["modifiers"][0]["name"]["text"], "public");
    let parameter = &declarations[1]["signature"]["parameterClause"]["parameters"][0];
    assert_eq!(parameter["firstName"]["text"], "_");
    assert_eq!(parameter["secondName"]["text"], "value");
    assert_eq!(parameter["type"]["name"]["text"], "Int");
    assert_eq!(
        declarations[1]["signature"]["returnClause"]["type"]["name"]["text"],
        "Int"
    );
    assert!(declarations[2]["signature"].get("returnClause").is_none());
    languages::swift_adapter::json_to_ast(&json).unwrap();
}

#[test]
fn preserves_comment_ranges_after_filtered_whitespace() {
    let source = "  // line\r\n\t/// doc\r  /* block */ /** doc block */\nlet x = 1 // tail\n";
    let json = swift_syntax_rs::parse_to_json(source).unwrap();
    let adapted = languages::swift_adapter::json_to_ast(&json).unwrap();
    let expected = [
        (1, "// line"),
        (3, "/// doc"),
        (2, "/* block */"),
        (4, "/** doc block */"),
        (1, "// tail"),
    ];
    assert_eq!(adapted.extras.len(), expected.len());
    for (extra, (kind, text)) in adapted.extras.iter().zip(expected) {
        let start = source.find(text).unwrap();
        assert_eq!(extra.kind, kind);
        assert_eq!(extra.text, text);
        assert_eq!(extra.range.start_byte, start);
        assert_eq!(extra.range.end_byte, start + text.len());
    }
}
