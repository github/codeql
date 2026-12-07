//! Template tags of the template engines the extractor knows about (`{{ x }}`, `{{{ x }}}`,
//! `{% x %}`, `<% x %>`).
//!
//! Port of `com.semmle.js.extractor.TemplateEngines#TEMPLATE_TAGS`, a Java regular expression
//! (DOTALL) applied with `Matcher#region`, matched here by hand:
//!
//! ```text
//! \{\{(?!\{)[~&!=]?(.*?)[~]?\}\}  |  \{\{\{[~]?(.*?)[~]?\}\}\}  |  \{%(?!>)(.*?)%\}  |  <%(?![%<>}])[-=]?(.*?)[_-]?%>
//! ```
//!
//! Lookaheads cannot see past the region end (Java's default opaque bounds).

use codeql_js_trap::{Label, LocationManager, TrapWriter};

use super::parser::starts_with;
use crate::extract::source_map::SourceMap;

/// A template tag found by [`find_template_tags`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TemplateTag {
    pub begin: usize,
    pub end: usize,
    /// The tag body: the capture group of the alternative that matched.
    pub body: (usize, usize),
}

/// The alternatives of the pattern: the opening delimiter, the characters its lookahead rejects,
/// the optional characters after it, the optional characters before the closing delimiter, and
/// the closing delimiter.
const ALTERNATIVES: [[&[u8]; 5]; 4] = [
    [b"{{", b"{", b"~&!=", b"~", b"}}"],
    [b"{{{", b"", b"~", b"~", b"}}}"],
    [b"{%", b">", b"", b"", b"%}"],
    [b"<%", b"%<>}", b"-=", b"_-", b"%>"],
];

/// Calls `f` for each template tag in `text[start..end]`, in order (like repeated
/// `Matcher#find` on the region).
pub fn find_template_tags(text: &[u16], start: usize, end: usize, mut f: impl FnMut(TemplateTag)) {
    let t = &text[..end.min(text.len())];
    let is_one_of = |i: usize, set: &[u8]| {
        t.get(i)
            .is_some_and(|&c| set.iter().any(|&b| c == u16::from(b)))
    };
    // A failed search for a closing delimiter is remembered per alternative: it fails from any
    // later position too. This keeps the overall search linear when there are many unterminated
    // tags (a successful search is consumed by the match).
    let mut none_from = [t.len(); 4];
    let mut pos = start;
    while pos < t.len() {
        let found = ALTERNATIVES.iter().zip(&mut none_from).find_map(
            |(&[open, not_followed_by, open_optional, close_optional, close], none_from)| {
                let after = pos + open.len();
                if !starts_with(t, pos, open) || is_one_of(after, not_followed_by) {
                    return None;
                }
                // The optional prefix is greedy. Backtracking to leave it out cannot help: no
                // closing delimiter starts with a prefix character.
                let body_start = after + usize::from(is_one_of(after, open_optional));
                // The lazy body ends before the first closing delimiter, or before the optional
                // character preceding it.
                let Some(close_at) = (body_start..*none_from).find(|&i| starts_with(t, i, close))
                else {
                    *none_from = body_start;
                    return None;
                };
                let body_end = close_at
                    - usize::from(close_at > body_start && is_one_of(close_at - 1, close_optional));
                Some(TemplateTag {
                    begin: pos,
                    end: close_at + close.len(),
                    body: (body_start, body_end),
                })
            },
        );
        match found {
            Some(tag) => {
                f(tag);
                pos = tag.end;
            }
            None => pos += 1,
        }
    }
}

/// Whether a template tag's body is parsed as an expression: the tag starts with `{{` or `<%-`
/// or `<%=`. Port of `TemplateEngines#TEMPLATE_EXPR_OPENING_TAG`.
pub fn is_expression_tag(text: &[u16], tag: &TemplateTag) -> bool {
    let text = &text[..tag.end];
    starts_with(text, tag.begin, b"{{")
        || starts_with(text, tag.begin, b"<%-")
        || starts_with(text, tag.begin, b"<%=")
}

/// The location of the template tag `text[start..end]`, where `source_map` maps offsets in `text`
/// to file positions. Port of `TemplateEngines#makeLocation`.
pub fn make_location(
    tw: &mut TrapWriter,
    location_manager: &mut LocationManager,
    source_map: &SourceMap,
    start: usize,
    end: usize,
) -> Label {
    let start = source_map.get_start(start as i32);
    let end = source_map.get_end(end as i32 - 1);
    // Inclusive end column.
    location_manager.emit_locations_default(tw, start.line, start.column, end.line, end.column - 1)
}

#[cfg(test)]
mod tests {
    use super::{find_template_tags, is_expression_tag};

    fn tags(s: &str, start: usize, end: usize) -> Vec<(String, String, bool)> {
        let t: Vec<u16> = s.encode_utf16().collect();
        let mut out = Vec::new();
        find_template_tags(&t, start, end, |tag| {
            out.push((
                String::from_utf16_lossy(&t[tag.begin..tag.end]),
                String::from_utf16_lossy(&t[tag.body.0..tag.body.1]),
                is_expression_tag(&t, &tag),
            ));
        });
        out
    }

    fn all(s: &str) -> Vec<(String, String, bool)> {
        tags(s, 0, s.encode_utf16().count())
    }

    fn tag(raw: &str, body: &str, expr: bool) -> (String, String, bool) {
        (raw.to_owned(), body.to_owned(), expr)
    }

    #[test]
    fn delimiters() {
        assert_eq!(
            all("a {{ x }} {{{~y~}}} {% z %} <%= w -%> <%# c %>"),
            [
                tag("{{ x }}", " x ", true),
                tag("{{{~y~}}}", "y", true),
                tag("{% z %}", " z ", false),
                tag("<%= w -%>", " w ", true),
                tag("<%# c %>", "# c ", false),
            ]
        );
    }

    #[test]
    fn lazy_and_alternation_order() {
        assert_eq!(
            all("{{ c ? '}}' : d }}"),
            [tag("{{ c ? '}}", " c ? '", true)]
        );
        // `{{{` is not a `{{` tag; without `}}}` the `{{` at the next position matches.
        assert_eq!(all("{{{ a }}"), [tag("{{ a }}", " a ", true)]);
        assert_eq!(all("{{~}}"), [tag("{{~}}", "", true)]);
        assert_eq!(all("<%% x %> <%> <%} %>"), []);
        assert_eq!(all("<%==raw%>"), [tag("<%==raw%>", "=raw", true)]);
        assert_eq!(all("{%> x %}{{ \n }}"), [tag("{{ \n }}", " \n ", true)]);
    }

    #[test]
    fn region() {
        // Matches stay inside the region.
        assert_eq!(tags("a{{x}}", 1, 5), []);
        assert_eq!(tags("{{x}}", 1, 5), []);
        assert_eq!(tags("a{{x}}b", 1, 6), [tag("{{x}}", "x", true)]);
    }
}
