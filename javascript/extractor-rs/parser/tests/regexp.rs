//! Differential fixtures for the regular expression parser: each line of `regexp/*.jsonl` holds a
//! pattern, its flags and the syntax tree and errors that the Java `RegExpParser` produces for it,
//! as dumped by a test-only Java harness. The test builds the same JSON from the Rust parse result
//! and compares it with the line (see `without_raw`). `curated.jsonl` holds hand-written cases;
//! `generated.jsonl` holds random patterns from a small grammar, mutations of them and random
//! strings of metacharacters, chosen to cover every term kind, parent/child pair and error code per
//! flag set.

mod common;

use codeql_js_ast::regexp::{Location, RegExpTerm, TermKind};
use codeql_js_parser::regexp;
use common::read_str;
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::path::Path;

fn with_loc(mut v: Value, src: &[u16], loc: &Location) -> Value {
    v["start"] = loc.start.into();
    v["end"] = loc.end.into();
    v["source"] = loc.source(src).into();
    v
}

/// A term in the format of the Java harness.
fn term(src: &[u16], t: &RegExpTerm) -> Value {
    let terms = |ts: &[RegExpTerm]| ts.iter().map(|t| term(src, t)).collect::<Vec<_>>();
    let mut v = match &t.kind {
        TermKind::Disjunction(elements)
        | TermKind::Sequence(elements)
        | TermKind::CharacterClassIntersection(elements)
        | TermKind::CharacterClassSubtraction(elements) => json!({"elements": terms(elements)}),
        TermKind::ZeroWidthPositiveLookahead(operand)
        | TermKind::ZeroWidthNegativeLookahead(operand)
        | TermKind::ZeroWidthPositiveLookbehind(operand)
        | TermKind::ZeroWidthNegativeLookbehind(operand)
        | TermKind::CharacterClassQuotedString(operand) => json!({"operand": term(src, operand)}),
        TermKind::Range(r) => json!({
            "greedy": r.greedy, "lo": r.lower_bound, "hi": r.upper_bound,
            "operand": term(src, &r.operand),
        }),
        TermKind::Star(q) | TermKind::Plus(q) | TermKind::Opt(q) => {
            json!({"greedy": q.greedy, "operand": term(src, &q.operand)})
        }
        TermKind::Group(g) => json!({
            "capture": g.capture, "number": g.number, "name": g.name,
            "operand": term(src, &g.operand),
        }),
        TermKind::Constant(value)
        | TermKind::HexEscapeSequence(value)
        | TermKind::UnicodeEscapeSequence(value)
        | TermKind::DecimalEscape(value)
        | TermKind::OctalEscape(value)
        | TermKind::ControlEscape(value)
        | TermKind::ControlLetter(value)
        | TermKind::IdentityEscape(value) => json!({"value": value}),
        TermKind::CharacterClassEscape(class) => json!({"class": class}),
        TermKind::BackReference(value) => json!({"value": value}),
        TermKind::NamedBackReference(name) => json!({"name": name}),
        TermKind::CharacterClass(c) => {
            json!({"inverted": c.inverted, "elements": terms(&c.elements)})
        }
        TermKind::CharacterClassRange(r) => {
            json!({"left": term(src, &r.left), "right": term(src, &r.right)})
        }
        TermKind::UnicodePropertyEscape(u) => json!({"name": u.name, "value": u.value}),
        TermKind::Caret
        | TermKind::Dollar
        | TermKind::WordBoundary
        | TermKind::NonWordBoundary
        | TermKind::Dot => json!({}),
    };
    v["type"] = t.kind.type_name().into();
    with_loc(v, src, &t.loc)
}

/// Drops the `codepoint` and `raw` fields of escapes, which the parser does not keep as the
/// extractor does not use them.
fn without_raw(v: &mut Value) {
    match v {
        Value::Object(fields) => {
            fields.remove("raw");
            fields.remove("codepoint");
            fields.values_mut().for_each(without_raw);
        }
        Value::Array(elements) => elements.iter_mut().for_each(without_raw),
        _ => {}
    }
}

fn check_fixture(name: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/regexp")
        .join(name);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.is_empty(), "no cases in {name}");
    let mut failures = String::new();
    for (n, line) in text.lines().enumerate() {
        // `src` may hold unpaired surrogates, which serde_json rejects; the other fields do not.
        let (src, rest) = line
            .strip_prefix("{\"src\":")
            .and_then(read_str)
            .and_then(|(src, rest)| Some((src, rest.strip_prefix(',')?)))
            .unwrap_or_else(|| panic!("bad line {}", n + 1));
        let mut java: Value = serde_json::from_str(&format!("{{{rest}")).unwrap();
        without_raw(&mut java);
        let flags = java["flags"].as_str().unwrap();
        let result = regexp::parse_utf16(&src, flags).expect("fixtures are not nested deeply");
        let errors: Vec<_> = result
            .errors
            .iter()
            .map(|e| with_loc(json!({"code": e.code as i32}), &src, &e.loc))
            .collect();
        let actual = json!({"flags": flags, "ast": term(&src, &result.ast), "errors": errors});
        if actual != java {
            writeln!(
                failures,
                "line {}:\n  java: {java}\n  rust: {actual}",
                n + 1
            )
            .unwrap();
        }
    }
    assert!(failures.is_empty(), "{name}: mismatches\n{failures}");
}

#[test]
fn curated() {
    check_fixture("curated.jsonl");
}

#[test]
fn generated() {
    check_fixture("generated.jsonl");
}
