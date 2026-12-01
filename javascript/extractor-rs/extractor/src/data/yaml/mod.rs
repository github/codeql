//! YAML facts. Port of `com.semmle.js.extractor.YAMLExtractor` and
//! `com.semmle.extractor.yaml.YamlPopulator`, on top of a port of the `SnakeYAML` parser.

mod populator;
pub mod snakeyaml;

pub use populator::{TrapSink, TrapValue, YamlExtractError, extract};
