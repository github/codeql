//! HTML parsing and facts, including inline scripts and event handlers. Clean-room reimplementation
//! of the observable behaviour of `com.semmle.js.extractor.HTMLExtractor`; do not port Jericho.

mod chars;
pub mod dump;
mod entities;
pub mod extract;
pub mod parser;
pub mod positions;
pub mod template;

pub use extract::{
    HtmlHandling, HtmlOptions, HtmlOutcome, Snippet, SnippetExtractor, SnippetKind, SnippetOutcome,
    SnippetScope, SnippetSourceType, extract,
};
pub use parser::{Attribute, Document, Element, Quote, TagKind, parse};
pub use positions::{LineTable, SourceMap};
