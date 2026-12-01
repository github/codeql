//! Template tags of template engines (Mustache/Handlebars, Jinja-style `{% %}`, EJS) inside string
//! literals.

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

/// The UTF-16 offset ranges of the template tags in `text`, from left to right, as found by
/// repeated `Matcher#find` with `TemplateEngines.TEMPLATE_TAGS`:
///
/// ```text
/// \{\{(?!\{)[~&!=]?(.*?)[~]?\}\}  |  \{\{\{[~]?(.*?)[~]?\}\}\}  |  \{%(?!>)(.*?)%\}  |  <%(?![%<>}])[-=]?(.*?)[_-]?%>
/// ```
///
/// (with `DOTALL`). The optional characters inside the delimiters never change where a match ends:
/// each alternative ends at the first closing delimiter after its opening one.
///
/// Port of `com.semmle.js.extractor.TemplateEngines#TEMPLATE_TAGS`.
pub fn template_tags(text: &str) -> Vec<(i32, i32)> {
    let bytes = text.as_bytes();
    let find = |from: usize, close: &[u8]| {
        bytes
            .get(from..)
            .and_then(|rest| rest.windows(close.len()).position(|w| w == close))
            .map(|i| from + i + close.len())
    };
    let mut matches = Vec::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        let next = bytes.get(i + 2).copied();
        let end = match (bytes[i], bytes[i + 1]) {
            (b'{', b'{') if next != Some(b'{') => find(i + 2, b"}}"),
            (b'{', b'{') => find(i + 3, b"}}}"),
            (b'{', b'%') if next != Some(b'>') => find(i + 2, b"%}"),
            (b'<', b'%') if !matches!(next, Some(b'%' | b'<' | b'>' | b'}')) => find(i + 2, b"%>"),
            _ => None,
        };
        match end {
            Some(end) => {
                matches.push((i, end));
                i = end;
            }
            None => i += 1,
        }
    }
    // Convert byte offsets to UTF-16 offsets.
    let mut units = 0;
    let mut pos = 0;
    let mut to_utf16 = |byte: usize| {
        units += text[pos..byte].encode_utf16().count();
        pos = byte;
        units as i32
    };
    matches
        .into_iter()
        .map(|(start, end)| (to_utf16(start), to_utf16(end)))
        .collect()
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
