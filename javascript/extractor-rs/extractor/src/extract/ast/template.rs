//! Locations of template tags of template engines (Mustache/Handlebars, Jinja-style `{% %}`, EJS)
//! inside string literals; the tags are found by [`crate::markup::html::template`].

use codeql_js_trap::Label;

use crate::extract::textual::TextualExtractor;

/// The location label of a template tag between the given UTF-16 offsets of the extracted text.
///
/// Port of `com.semmle.js.extractor.TemplateEngines#makeLocation`.
pub fn make_template_location(
    tx: &mut TextualExtractor<'_>,
    start_offset: i32,
    end_offset: i32,
) -> Label {
    let map = tx.source_map();
    let start = map.get_start(start_offset);
    let end = map.get_end(end_offset - 1);
    // An inclusive end column (still 1-based).
    let end_column = end.column - 1;
    tx.lm
        .emit_locations_default(tx.tw, start.line, start.column, end.line, end_column)
}
