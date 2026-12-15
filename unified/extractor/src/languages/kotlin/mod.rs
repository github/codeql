//! Translation of Kotlin's ordered `LightTree` children into the common AST.

mod mapping;
mod parse;
mod strings;

use codeql_extractor::extractor::desugaring;
use std::{cell::RefCell, rc::Rc};
use yeast::{DesugaringConfig, Id, OutputId};

#[derive(Clone, Default)]
struct Context {
    strings: Rc<RefCell<Vec<(OutputId, String)>>>,
    loop_annotations: Vec<Id>,
}

pub fn language_spec(schema: &'static str, is_script: bool) -> desugaring::LanguageSpec {
    desugaring::LanguageSpecBuilder {
        prefix: "kotlin",
        parser: Box::new(move |source| parse::parse(source, is_script)),
        desugaring: DesugaringConfig::new()
            .add_phase("translate", mapping::rules())
            .with_output_node_types_yaml(schema),
        file_globs: vec![if is_script { "*.kts" } else { "*.kt" }.into()],
        post_extract: Some(Box::new(strings::write_values)),
    }
    .build()
    .expect("failed to build Kotlin desugarer")
}
