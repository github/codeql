//! HTML parsing and facts, including inline scripts and event handlers. Clean-room reimplementation
//! of the observable behaviour of `com.semmle.js.extractor.HTMLExtractor`; do not port Jericho.

mod chars;
pub mod dump;
mod entities;
pub mod extract;
mod html_extractor;
pub mod parser;
pub mod script;
pub mod template;

pub use extract::{
    HtmlHandling, HtmlOptions, HtmlOutcome, Snippet, SnippetExtractor, SnippetOutcome,
    SnippetScope, extract,
};
pub use html_extractor::{
    FileSnippet, HtmlConfig, HtmlExtractor, TypeScriptSnippets, VirtualSourceRoot,
};
pub use parser::{Attribute, AttributeValue, Document, Element, Quote, TagKind, parse};
pub use script::{ScriptConfig, ScriptParser};
