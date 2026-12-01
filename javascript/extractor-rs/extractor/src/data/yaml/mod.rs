//! YAML facts. Port of `com.semmle.js.extractor.YAMLExtractor` and
//! `com.semmle.extractor.yaml.YamlPopulator`, on top of a port of the `SnakeYAML` parser.

mod populator;
mod snakeyaml;

pub use populator::extract;
pub use snakeyaml::{EventKind, JavaException, Parser, USER_ERROR};
