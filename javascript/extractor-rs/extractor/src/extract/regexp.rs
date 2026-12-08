//! Regular expression facts.
//!
//! Port of `com.semmle.js.extractor.RegExpExtractor`. `ASTExtractor` calls [`extract`] for every
//! regular expression literal, and speculatively for string literals (raw text shorter than 1000
//! characters, outside types, not an operand of a binary expression) and for folded string
//! concatenations. The [`SourceMap`] maps pattern offsets to file positions; `ASTExtractor` builds
//! it from the expression's raw text, a translation and its start position
//! `Position::new(line, column0 + 1, offset)`:
//!
//! ```text
//! SourceMap::from_text(text).offset_by(0, translation).with_start_pos(start)
//! ```
//!
//! - Regular expression literal `/src/flags`: `text` is the raw literal, the translation has the
//!   single anchor `set(0, 1)` (skipping the initial `/`), not speculative, and the flags are
//!   passed as `"/flags"`, including the closing slash.
//! - String literal: `src` is its value, `text` the raw literal, the translation
//!   [`make_string_literal_offsets`](super::source_map::make_string_literal_offsets)`(raw)`,
//!   speculative, flags `""`.
//! - Concatenation `a + b` (`ASTExtractor.V#getStringConcatResult`): `src` is the folded value,
//!   `text` the source text of the whole expression, and the translation `ta.append(&tb,
//!   len(a), offset(b) - offset(a))` of the operands' translations, recursively; speculative,
//!   flags `""`.

use codeql_js_ast::regexp::{Location, RegExpTerm, TermKind};
use codeql_js_parser::regexp::{StackOverflow, parse_utf16};
use codeql_js_trap::{Label, LocationManager, TrapWriter, Value};

use super::source_map::SourceMap;

/// The `regexpterm` kind of a term.
///
/// Port of `RegExpExtractor.termkinds`.
fn term_kind(kind: &TermKind) -> i32 {
    match kind {
        TermKind::Disjunction(_) => 0,
        TermKind::Sequence(_) => 1,
        TermKind::Caret => 2,
        TermKind::Dollar => 3,
        TermKind::WordBoundary => 4,
        TermKind::NonWordBoundary => 5,
        TermKind::ZeroWidthPositiveLookahead(_) => 6,
        TermKind::ZeroWidthNegativeLookahead(_) => 7,
        TermKind::Star(_) => 8,
        TermKind::Plus(_) => 9,
        TermKind::Opt(_) => 10,
        TermKind::Range(_) => 11,
        TermKind::Dot => 12,
        TermKind::Group(_) => 13,
        TermKind::Constant(_) => 14,
        TermKind::HexEscapeSequence(_) => 15,
        TermKind::UnicodeEscapeSequence(_) => 16,
        TermKind::DecimalEscape(_) => 17,
        TermKind::OctalEscape(_) => 18,
        // Not a typo: these two are merged in the database.
        TermKind::ControlEscape(_) | TermKind::ControlLetter(_) => 19,
        TermKind::CharacterClassEscape(_) => 20,
        TermKind::IdentityEscape(_) => 21,
        // Merged in the database.
        TermKind::BackReference(_) | TermKind::NamedBackReference(_) => 22,
        TermKind::CharacterClass(_) => 23,
        TermKind::CharacterClassRange(_) => 24,
        TermKind::ZeroWidthPositiveLookbehind(_) => 25,
        TermKind::ZeroWidthNegativeLookbehind(_) => 26,
        TermKind::UnicodePropertyEscape(_) => 27,
        TermKind::CharacterClassQuotedString(_) => 28,
        TermKind::CharacterClassIntersection(_) => 29,
        TermKind::CharacterClassSubtraction(_) => 30,
    }
}

/// The messages of the error codes. Port of `RegExpExtractor.errmsgs`.
const ERROR_MESSAGES: [&str; 13] = [
    "unexpected end of regular expression",
    "unexpected character",
    "expected digit",
    "expected hexadecimal digit",
    "expected control letter",
    "expected ')'",
    "expected '}'",
    "trailing characters",
    "octal escape sequence",
    "invalid back reference",
    "expected ']'",
    "expected identifier",
    "expected '>'",
];

/// Extracts the regular expression `src` as the child of `parent`.
///
/// `src` is in UTF-16 code units and may include unpaired surrogates. With
/// `is_speculative_parsing`, nothing is extracted if the pattern has syntax errors.
///
/// Port of `RegExpExtractor#extract`. Fails with [`StackOverflow`] beyond the parser's nesting
/// guards, standing in for Java's `StackOverflowError`, which the caller reports as an internal
/// error for the file.
pub fn extract(
    tw: &mut TrapWriter,
    lm: &mut LocationManager,
    src: &[u16],
    source_map: &SourceMap,
    parent: Label,
    is_speculative_parsing: bool,
    flags: &str,
) -> Result<(), StackOverflow> {
    let res = parse_utf16(src, flags)?;
    if is_speculative_parsing && !res.errors.is_empty() {
        return Ok(());
    }

    let mut out = Emitter {
        tw,
        lm,
        src,
        source_map,
    };
    let root = out.visit(&res.ast, parent);
    for err in &res.errors {
        let lbl = out.tw.fresh_label();
        let msg = ERROR_MESSAGES[err.code as usize];
        out.tw.add_tuple(
            "regexp_parse_errors",
            &[lbl.into(), root.into(), msg.into()],
        );
        out.emit_location(err.loc, lbl);
    }
    Ok(())
}

struct Emitter<'a> {
    tw: &'a mut TrapWriter,
    lm: &'a mut LocationManager,
    src: &'a [u16],
    source_map: &'a SourceMap,
}

impl Emitter<'_> {
    /// Port of `RegExpExtractor#emitLocation`.
    fn emit_location(&mut self, loc: Location, lbl: Label) {
        let start = self.source_map.get_start(loc.start as i32);
        let end = self.source_map.get_start(loc.end as i32);
        // Convert the end to an inclusive column.
        self.lm.emit_snippet_location(
            self.tw,
            lbl,
            start.line,
            start.column,
            end.line,
            end.column - 1,
        );
    }

    /// Port of `RegExpExtractor#extractTerm`.
    fn extract_term(&mut self, term: &RegExpTerm, parent: Label, idx: usize) -> Label {
        let lbl = self.tw.fresh_label();
        let srctext = term.loc.source(self.src);
        self.tw.add_tuple(
            "regexpterm",
            &[
                lbl.into(),
                term_kind(&term.kind).into(),
                parent.into(),
                idx.into(),
                srctext.as_str().into(),
            ],
        );
        self.emit_location(term.loc, lbl);
        lbl
    }

    fn add(&mut self, table: &str, values: &[Value<'_>]) {
        self.tw.add_tuple(table, values);
    }

    /// Extracts `root` and its subterms in preorder and returns the label of `root`.
    ///
    /// Port of `RegExpExtractor.V`, with an explicit stack instead of recursion.
    fn visit(&mut self, root: &RegExpTerm, parent: Label) -> Label {
        let root_label = self.extract_term(root, parent, 0);
        let mut pending = Vec::new();
        self.add_details(root, root_label, &mut pending);
        while let Some((term, parent, idx)) = pending.pop() {
            let lbl = self.extract_term(term, parent, idx);
            self.add_details(term, lbl, &mut pending);
        }
        root_label
    }

    /// Writes the kind-specific tuples of `term` and pushes its children, with their parent label
    /// and index, onto `pending`, the first child last.
    #[allow(clippy::too_many_lines)]
    fn add_details<'t>(
        &mut self,
        term: &'t RegExpTerm,
        lbl: Label,
        pending: &mut Vec<(&'t RegExpTerm, Label, usize)>,
    ) {
        let in_range = |l: i64| (0..=i64::from(i32::MAX)).contains(&l);
        let children: &'t [RegExpTerm] = match &term.kind {
            TermKind::BackReference(value) => {
                if in_range(*value) {
                    self.add("backref", &[lbl.into(), (*value).into()]);
                }
                &[]
            }
            TermKind::NamedBackReference(name) => {
                self.add("named_backref", &[lbl.into(), name.as_str().into()]);
                &[]
            }
            TermKind::Group(g) => {
                if g.capture {
                    self.add("is_capture", &[lbl.into(), g.number.into()]);
                }
                if let Some(name) = &g.name {
                    self.add("is_named_capture", &[lbl.into(), name.as_str().into()]);
                }
                std::slice::from_ref(&*g.operand)
            }
            TermKind::ZeroWidthPositiveLookahead(operand)
            | TermKind::ZeroWidthNegativeLookahead(operand)
            | TermKind::ZeroWidthPositiveLookbehind(operand)
            | TermKind::ZeroWidthNegativeLookbehind(operand)
            | TermKind::CharacterClassQuotedString(operand) => std::slice::from_ref(&**operand),
            TermKind::Star(q) | TermKind::Plus(q) | TermKind::Opt(q) => {
                if q.greedy {
                    self.add("is_greedy", &[lbl.into()]);
                }
                std::slice::from_ref(&*q.operand)
            }
            TermKind::Range(r) => {
                if r.greedy {
                    self.add("is_greedy", &[lbl.into()]);
                }
                if in_range(r.lower_bound) {
                    self.add(
                        "range_quantifier_lower_bound",
                        &[lbl.into(), r.lower_bound.into()],
                    );
                }
                if let Some(hi) = r.upper_bound
                    && in_range(hi)
                {
                    self.add("range_quantifier_upper_bound", &[lbl.into(), hi.into()]);
                }
                std::slice::from_ref(&*r.operand)
            }
            TermKind::Sequence(terms)
            | TermKind::Disjunction(terms)
            | TermKind::CharacterClassIntersection(terms)
            | TermKind::CharacterClassSubtraction(terms) => terms,
            TermKind::CharacterClassEscape(class) => {
                self.add("char_class_escape", &[lbl.into(), class.as_str().into()]);
                &[]
            }
            TermKind::UnicodePropertyEscape(u) => {
                self.add(
                    "unicode_property_escapename",
                    &[lbl.into(), u.name.as_str().into()],
                );
                if let Some(value) = &u.value {
                    self.add(
                        "unicode_property_escapevalue",
                        &[lbl.into(), value.as_str().into()],
                    );
                }
                &[]
            }
            TermKind::Constant(value)
            | TermKind::HexEscapeSequence(value)
            | TermKind::UnicodeEscapeSequence(value)
            | TermKind::DecimalEscape(value)
            | TermKind::OctalEscape(value)
            | TermKind::ControlEscape(value)
            | TermKind::ControlLetter(value)
            | TermKind::IdentityEscape(value) => {
                self.add("regexp_const_value", &[lbl.into(), value.as_str().into()]);
                &[]
            }
            TermKind::CharacterClass(c) => {
                if c.inverted {
                    self.add("is_inverted", &[lbl.into()]);
                }
                &c.elements
            }
            TermKind::CharacterClassRange(r) => {
                pending.push((&r.right, lbl, 1));
                pending.push((&r.left, lbl, 0));
                &[]
            }
            TermKind::Caret
            | TermKind::Dollar
            | TermKind::WordBoundary
            | TermKind::NonWordBoundary
            | TermKind::Dot => &[],
        };
        pending.extend(
            children
                .iter()
                .enumerate()
                .rev()
                .map(|(idx, child)| (child, lbl, idx)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::source_map::{Position, make_string_literal_offsets};
    use super::{SourceMap, extract};
    use codeql_js_parser::regexp::{MAX_DEPTH, StackOverflow};
    use codeql_js_trap::{LocationManager, PathTransformer, TrapWriter};
    use std::path::PathBuf;
    use std::sync::Arc;

    /// Extracts `pattern` with `map` (speculatively, as for JSX text), by default the source map of
    /// a regular expression literal (not speculatively), and returns the TRAP text.
    fn extract_trap(pattern: &str, map: Option<SourceMap>) -> Result<String, StackOverflow> {
        let mut tw = TrapWriter::in_memory(Arc::new(PathTransformer::new(None, false)));
        let file = tw.fresh_label();
        let mut lm = LocationManager::new(PathBuf::from("a.js"), file);
        let parent = tw.fresh_label();
        let src: Vec<u16> = pattern.encode_utf16().collect();
        let speculative = map.is_some();
        let map = map.unwrap_or_else(|| SourceMap::from_text(&src));
        extract(&mut tw, &mut lm, &src, &map, parent, speculative, "")?;
        Ok(String::from_utf8(tw.finish().unwrap()).unwrap())
    }

    /// The regular expression facts of the JSX text in the `ts/tsx.tsx` golden TRAP, which the
    /// extractor does not produce (see `trap_goldens.rs`). JSX text is a string literal with an
    /// empty raw text, which `ASTExtractor` still parses speculatively as a regular expression,
    /// using the source map of the raw text from the literal's start.
    #[test]
    fn jsx_text() {
        for (value, (line, column), location) in [
            ("\n  ", (2, 3), "2,4,2,6"),
            ("\n  ", (3, 3), "3,4,3,6"),
            ("\n", (4, 1), "4,2,4,2"),
        ] {
            let map = SourceMap::from_text(&[])
                .offset_by(0, make_string_literal_offsets(&[]))
                .with_start_pos(Position::new(line, column, 0));
            assert_eq!(
                extract_trap(value, Some(map)).unwrap(),
                format!(
                    "#10000=*\n#10001=*\n#10002=*\nregexpterm(#10002,14,#10001,0,\"{value}\")\n\
                     #10003=@\"loc,{{#10000}},{location}\"\nlocations_default(#10003,#10000,{location})\n\
                     hasLocation(#10002,#10003)\nregexp_const_value(#10002,\"{value}\")\n"
                )
            );
        }
    }

    #[test]
    fn deep_nesting_needs_no_call_stack() {
        let run = || {
            let depth = 5_000;
            let trap = extract_trap(&("(".repeat(depth) + &")".repeat(depth)), None).unwrap();
            // The groups and the empty sequence in the innermost one.
            assert_eq!(trap.matches("regexpterm(").count(), depth + 1);
            let too_deep = "(".repeat(MAX_DEPTH + 1) + &")".repeat(MAX_DEPTH + 1);
            assert_eq!(extract_trap(&too_deep, None), Err(StackOverflow));
        };
        // A small stack shows that parsing, extraction and dropping the terms don't recurse.
        std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(run)
            .unwrap()
            .join()
            .unwrap();
    }
}
