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

/// A template tag found by [`find_template_tags`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TemplateTag {
    pub begin: usize,
    pub end: usize,
    /// The tag body: the capture group of the alternative that matched.
    pub body: (usize, usize),
}

/// One alternative of the pattern: an opening delimiter with a lookahead and optional prefix
/// characters, a lazy body, and a closing delimiter with an optional prefix character.
struct Alternative {
    open: &'static [u8],
    not_followed_by: &'static [u8],
    open_optional: &'static [u8],
    close_optional: &'static [u8],
    close: &'static [u8],
}

const ALTERNATIVES: [Alternative; 4] = [
    Alternative {
        open: b"{{",
        not_followed_by: b"{",
        open_optional: b"~&!=",
        close_optional: b"~",
        close: b"}}",
    },
    Alternative {
        open: b"{{{",
        not_followed_by: b"",
        open_optional: b"~",
        close_optional: b"~",
        close: b"}}}",
    },
    Alternative {
        open: b"{%",
        not_followed_by: b">",
        open_optional: b"",
        close_optional: b"",
        close: b"%}",
    },
    Alternative {
        open: b"<%",
        not_followed_by: b"%<>}",
        open_optional: b"-=",
        close_optional: b"_-",
        close: b"%>",
    },
];

fn is_one_of(c: u16, set: &[u8]) -> bool {
    set.iter().any(|&b| u16::from(b) == c)
}

fn starts_with(t: &[u16], i: usize, end: usize, s: &[u8]) -> bool {
    i + s.len() <= end
        && t[i..i + s.len()]
            .iter()
            .zip(s)
            .all(|(&a, &b)| a == u16::from(b))
}

/// Finds the closing delimiter of one alternative, remembering the last answer: the search only
/// depends on the position it starts from, and successive searches mostly start further on, so
/// this keeps the overall search linear when there are many unterminated tags.
struct CloseFinder {
    last: Option<(usize, Option<(usize, usize)>)>,
}

impl CloseFinder {
    /// The first body end `e >= from` at which the closing delimiter (optionally preceded by one
    /// of its prefix characters) matches, with the end of the match.
    fn find(
        &mut self,
        t: &[u16],
        region_end: usize,
        alt: &Alternative,
        from: usize,
    ) -> Option<(usize, usize)> {
        if let Some((last_from, result)) = self.last
            && last_from <= from
            && result.is_none_or(|(e, _)| from <= e)
        {
            return result;
        }
        let result = (from..region_end).find_map(|e| {
            if e < region_end
                && is_one_of(t[e], alt.close_optional)
                && starts_with(t, e + 1, region_end, alt.close)
            {
                Some((e, e + 1 + alt.close.len()))
            } else if starts_with(t, e, region_end, alt.close) {
                Some((e, e + alt.close.len()))
            } else {
                None
            }
        });
        self.last = Some((from, result));
        result
    }
}

/// Calls `f` for each template tag in `text[start..end]`, in order (like repeated
/// `Matcher#find` on the region).
pub fn find_template_tags(text: &[u16], start: usize, end: usize, mut f: impl FnMut(TemplateTag)) {
    let end = end.min(text.len());
    let mut finders: [CloseFinder; 4] = std::array::from_fn(|_| CloseFinder { last: None });
    let mut pos = start;
    while pos < end {
        let found = ALTERNATIVES
            .iter()
            .zip(finders.iter_mut())
            .find_map(|(alt, finder)| match_at(text, end, pos, alt, finder));
        match found {
            Some(tag) => {
                f(tag);
                pos = tag.end;
            }
            None => pos += 1,
        }
    }
}

fn match_at(
    t: &[u16],
    region_end: usize,
    pos: usize,
    alt: &Alternative,
    finder: &mut CloseFinder,
) -> Option<TemplateTag> {
    if !starts_with(t, pos, region_end, alt.open) {
        return None;
    }
    let after = pos + alt.open.len();
    if after < region_end && is_one_of(t[after], alt.not_followed_by) {
        return None;
    }
    // The optional prefix is greedy: try with it first.
    let with_prefix =
        (after < region_end && is_one_of(t[after], alt.open_optional)).then_some(after + 1);
    with_prefix
        .into_iter()
        .chain([after])
        .find_map(|body_start| {
            finder
                .find(t, region_end, alt, body_start)
                .map(|(body_end, end)| TemplateTag {
                    begin: pos,
                    end,
                    body: (body_start, body_end),
                })
        })
}

/// Whether a template tag's body is parsed as an expression: the tag starts with `{{` or `<%-`
/// or `<%=`. Port of `TemplateEngines#TEMPLATE_EXPR_OPENING_TAG`.
pub fn is_expression_tag(text: &[u16], tag: &TemplateTag) -> bool {
    let end = tag.end;
    starts_with(text, tag.begin, end, b"{{")
        || starts_with(text, tag.begin, end, b"<%-")
        || starts_with(text, tag.begin, end, b"<%=")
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
        // Lookaheads do not see past the region end, and matches stay inside it.
        assert_eq!(tags("{{x}}{", 0, 5), [tag("{{x}}", "x", true)]);
        assert_eq!(tags("a{{x}}", 1, 5), []);
        assert_eq!(tags("{{{x}}", 1, 6), [tag("{{x}}", "x", true)]);
    }
}
