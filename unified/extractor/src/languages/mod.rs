use yeast::{Ast, Id, OutputId, Range, Shape, build};

#[path = "swift/swift.rs"]
mod swift;
#[path = "swift/adapter.rs"]
pub mod swift_adapter;

#[allow(dead_code)]
pub mod syntax {
    yeast::input_ast!("swift_node_types.yml");
}

pub mod out {
    yeast::output_ast!("ast_types.yml");
}

type InputAst = Ast<syntax::Node>;
pub type OutputAst = Ast<out::Node>;

impl build::Translation for swift::SwiftContext {
    type Input = syntax::Node;
    type Output = out::Node;

    fn translate(ctx: &mut build::BuildCtx<'_, Self>, id: Id) -> Vec<OutputId> {
        swift::translate_node(ctx, id)
    }

    fn range(ast: &InputAst, id: Id) -> Option<Range> {
        let mut range = ast[id].source_range()?;
        ast[id].data.fields(|name, children| {
            if name == "trailingComma" {
                range = range.ignoring_boundary_ranges(
                    children.iter().filter_map(|&id| ast[id].source_range()),
                );
            }
        });
        Some(range)
    }
}

pub fn parse_swift(source: &[u8]) -> Result<swift_adapter::AdaptedTree, String> {
    let source =
        std::str::from_utf8(source).map_err(|e| format!("Swift source is not valid UTF-8: {e}"))?;
    let json =
        swift_syntax_rs::parse_to_json(source).map_err(|e| format!("Swift parser failed: {e}"))?;
    let mut parsed = swift_adapter::json_to_ast(&json)?;
    parsed.ast.set_source(source);
    Ok(parsed)
}

pub fn desugar(ast: InputAst) -> Result<OutputAst, String> {
    build::run::<swift::SwiftContext>(ast)
}
