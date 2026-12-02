//! HTML parsing and facts, including inline scripts and event handlers. Clean-room reimplementation
//! of the observable behaviour of `com.semmle.js.extractor.HTMLExtractor`; do not port Jericho.

mod entities;
pub mod extract;
mod html_extractor;
pub mod parser;
pub mod template;

pub use extract::HtmlHandling;
pub use html_extractor::{HtmlExtractor, TypeScriptSnippets, VirtualSourceRoot};
