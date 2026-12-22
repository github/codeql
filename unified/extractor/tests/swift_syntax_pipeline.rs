//! Exercise the typed translation independently of the native parser.

#[path = "../src/languages/mod.rs"]
mod languages;

use languages::{out, syntax};

#[test]
fn swift_syntax_json_runs_through_the_desugarer() {
    let json = include_str!("fixtures/let_x.swiftsyntax.json");
    let parsed = languages::swift_adapter::json_to_ast(json).unwrap();
    assert!(matches!(
        parsed.ast[parsed.ast.get_root()].data,
        syntax::Node::SourceFile(_)
    ));

    let output = languages::desugar(parsed.ast).unwrap();
    let out::Node::TopLevel(root) = &output[output.get_root()].data else {
        panic!()
    };
    let out::Node::Block(body) = &output[root.body].data else {
        panic!()
    };
    assert!(matches!(
        output[body.stmt[0]].data,
        out::Node::VariableDeclaration(_)
    ));
}

#[test]
fn missing_required_syntax_does_not_drop_the_file() {
    let parsed = languages::parse_swift(b"func incomplete( {").unwrap();
    let output = languages::desugar(parsed.ast).unwrap();
    assert!(matches!(
        output[output.get_root()].data,
        out::Node::TopLevel(_)
    ));
}
