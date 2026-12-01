//! Template tags of template engines (Mustache/Handlebars, Jinja-style `{% %}`, EJS) inside string
//! literals.

use codeql_js_trap::Label;

use crate::extract::textual::TextualExtractor;
use crate::markup::html::template::find_template_tags;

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

/// The UTF-16 offset ranges of the template tags in `text`, from left to right, as found by
/// repeated `Matcher#find` with `TemplateEngines.TEMPLATE_TAGS` (see
/// [`crate::markup::html::template::find_template_tags`]).
pub fn template_tags(text: &str) -> Vec<(i32, i32)> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut tags = Vec::new();
    find_template_tags(&units, 0, units.len(), |tag| {
        tags.push((tag.begin as i32, tag.end as i32));
    });
    tags
}

#[cfg(test)]
mod tests {
    use super::template_tags;

    #[test]
    fn finds_tags_like_java() {
        assert_eq!(template_tags("a {{ x }} b"), [(2, 9)]);
        assert_eq!(template_tags("{{{ x }}}"), [(0, 9)]);
        // `{{{` without a closing `}}}` is not a double-brace tag either.
        assert_eq!(template_tags("{{{ x }}"), [(1, 8)]);
        assert_eq!(template_tags("{% if %}<%= y %><%% z %>"), [(0, 8), (8, 16)]);
        assert_eq!(template_tags("{%> x %}"), []);
        assert_eq!(template_tags("é{{x}}{{y"), [(1, 6)]);
        assert_eq!(template_tags("{{a\n}}"), [(0, 6)]);
    }
}
