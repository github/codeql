//! Differential fixtures for the regular expression parser: each line of `regexp/*.jsonl` holds a
//! pattern, its flags and the syntax tree and errors that the Java `RegExpParser` produces for it,
//! as dumped by a test-only Java harness. The test dumps the Rust parse result in the same format
//! and compares the lines. `curated.jsonl` holds hand-written cases; `generated.jsonl` holds random
//! patterns from a small grammar, mutations of them and random strings of metacharacters, chosen
//! to cover every term kind, parent/child pair and error code per flag set.

use codeql_js_ast::regexp::{Error, Location, RegExpTerm, TermKind};
use codeql_js_parser::regexp;
use std::fmt::Write as _;

/// Appends UTF-16 code units (which may include unpaired surrogates) as a JSON string, escaping
/// everything outside printable ASCII as `\uXXXX`.
fn write_units(out: &mut String, units: impl IntoIterator<Item = u16>) {
    out.push('"');
    for unit in units {
        match char::from_u32(u32::from(unit)) {
            Some('"') => out.push_str("\\\""),
            Some('\\') => out.push_str("\\\\"),
            Some(c @ ' '..='~') => out.push(c),
            _ => write!(out, "\\u{unit:04x}").unwrap(),
        }
    }
    out.push('"');
}

fn write_str(out: &mut String, s: &str) {
    write_units(out, s.encode_utf16());
}

fn write_opt_str(out: &mut String, s: Option<&str>) {
    match s {
        Some(s) => write_str(out, s),
        None => out.push_str("null"),
    }
}

fn write_loc(out: &mut String, src: &[u16], loc: &Location) {
    write!(
        out,
        "\"start\":{},\"end\":{},\"source\":",
        loc.start, loc.end
    )
    .unwrap();
    write_str(out, &loc.source(src));
}

fn write_elements(out: &mut String, src: &[u16], terms: &[RegExpTerm]) {
    out.push_str(",\"elements\":[");
    for (i, term) in terms.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_term(out, src, term);
    }
    out.push(']');
}

fn write_child(out: &mut String, src: &[u16], key: &str, term: &RegExpTerm) {
    write!(out, ",\"{key}\":").unwrap();
    write_term(out, src, term);
}

fn write_term(out: &mut String, src: &[u16], term: &RegExpTerm) {
    write!(out, "{{\"type\":\"{}\",", term.kind.type_name()).unwrap();
    write_loc(out, src, &term.loc);
    match &term.kind {
        TermKind::Disjunction(elements)
        | TermKind::Sequence(elements)
        | TermKind::CharacterClassIntersection(elements)
        | TermKind::CharacterClassSubtraction(elements) => write_elements(out, src, elements),
        TermKind::ZeroWidthPositiveLookahead(operand)
        | TermKind::ZeroWidthNegativeLookahead(operand)
        | TermKind::ZeroWidthPositiveLookbehind(operand)
        | TermKind::ZeroWidthNegativeLookbehind(operand)
        | TermKind::CharacterClassQuotedString(operand) => {
            write_child(out, src, "operand", operand);
        }
        TermKind::Range(r) => {
            write!(
                out,
                ",\"greedy\":{},\"lo\":{},\"hi\":",
                r.greedy, r.lower_bound
            )
            .unwrap();
            match r.upper_bound {
                Some(hi) => write!(out, "{hi}").unwrap(),
                None => out.push_str("null"),
            }
            write_child(out, src, "operand", &r.operand);
        }
        TermKind::Star(q) | TermKind::Plus(q) | TermKind::Opt(q) => {
            write!(out, ",\"greedy\":{}", q.greedy).unwrap();
            write_child(out, src, "operand", &q.operand);
        }
        TermKind::Group(g) => {
            write!(
                out,
                ",\"capture\":{},\"number\":{},\"name\":",
                g.capture, g.number
            )
            .unwrap();
            write_opt_str(out, g.name.as_deref());
            write_child(out, src, "operand", &g.operand);
        }
        TermKind::HexEscapeSequence(e)
        | TermKind::UnicodeEscapeSequence(e)
        | TermKind::DecimalEscape(e)
        | TermKind::OctalEscape(e)
        | TermKind::ControlEscape(e)
        | TermKind::ControlLetter(e)
        | TermKind::IdentityEscape(e) => {
            out.push_str(",\"value\":");
            write_str(out, &e.value);
            write!(out, ",\"codepoint\":{},\"raw\":", e.codepoint).unwrap();
            write_str(out, &e.raw);
        }
        TermKind::Constant(value) => {
            out.push_str(",\"value\":");
            write_str(out, value);
        }
        TermKind::CharacterClassEscape(e) => {
            out.push_str(",\"class\":");
            write_str(out, &e.class_identifier);
            out.push_str(",\"raw\":");
            write_str(out, &e.raw);
        }
        TermKind::BackReference(b) => {
            write!(out, ",\"value\":{},\"raw\":", b.value).unwrap();
            write_str(out, &b.raw);
        }
        TermKind::NamedBackReference(b) => {
            out.push_str(",\"name\":");
            write_str(out, &b.name);
            out.push_str(",\"raw\":");
            write_str(out, &b.raw);
        }
        TermKind::CharacterClass(c) => {
            write!(out, ",\"inverted\":{}", c.inverted).unwrap();
            write_elements(out, src, &c.elements);
        }
        TermKind::CharacterClassRange(r) => {
            write_child(out, src, "left", &r.left);
            write_child(out, src, "right", &r.right);
        }
        TermKind::UnicodePropertyEscape(u) => {
            out.push_str(",\"name\":");
            write_str(out, &u.name);
            out.push_str(",\"value\":");
            write_opt_str(out, u.value.as_deref());
            out.push_str(",\"raw\":");
            write_str(out, &u.raw);
        }
        TermKind::Caret
        | TermKind::Dollar
        | TermKind::WordBoundary
        | TermKind::NonWordBoundary
        | TermKind::Dot => {}
    }
    out.push('}');
}

fn write_error(out: &mut String, src: &[u16], error: &Error) {
    write!(out, "{{\"code\":{},", error.code as i32).unwrap();
    write_loc(out, src, &error.loc);
    out.push('}');
}

/// Dumps the parse of `src` in the format of the Java harness.
pub fn dump(src: &[u16], flags: &str) -> String {
    let result = regexp::parse_utf16(src, flags).expect("fixtures are not nested deeply");
    let mut out = String::from("{\"src\":");
    write_units(&mut out, src.iter().copied());
    out.push_str(",\"flags\":");
    write_str(&mut out, flags);
    out.push_str(",\"ast\":");
    write_term(&mut out, src, &result.ast);
    out.push_str(",\"errors\":[");
    for (i, error) in result.errors.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_error(&mut out, src, error);
    }
    out.push_str("]}");
    out
}

/// Reads the JSON string at the start of `s` as UTF-16 code units (which may include unpaired
/// surrogates) and returns them with the rest of `s`.
pub fn read_str(s: &str) -> Option<(Vec<u16>, &str)> {
    let mut chars = s.strip_prefix('"')?.char_indices();
    let mut res = Vec::new();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((res, &s[i + 2..])),
            '\\' => {
                let unit = match chars.next()?.1 {
                    'u' => {
                        let hex: String = chars.by_ref().take(4).map(|(_, c)| c).collect();
                        u16::from_str_radix(&hex, 16).ok()?
                    }
                    'n' => 0xA,
                    'r' => 0xD,
                    't' => 0x9,
                    'b' => 0x8,
                    'f' => 0xC,
                    c => u16::try_from(u32::from(c)).ok()?,
                };
                res.push(unit);
            }
            c => res.extend_from_slice(c.encode_utf16(&mut [0; 2])),
        }
    }
    None
}

/// Extracts the `src` and `flags` fields from the start of a fixture line.
pub fn read_input(line: &str) -> Option<(Vec<u16>, String)> {
    let (src, rest) = read_str(line.strip_prefix("{\"src\":")?)?;
    let (flags, _) = read_str(rest.strip_prefix(",\"flags\":")?)?;
    Some((src, String::from_utf16(&flags).ok()?))
}

#[cfg(test)]
mod tests {
    use super::{dump, read_input};
    use std::fmt::Write as _;
    use std::path::Path;

    fn check_fixture(name: &str) {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/regexp")
            .join(name);
        let text = std::fs::read_to_string(&path).unwrap();
        let mut failures = String::new();
        let mut count = 0;
        for (n, line) in text.lines().enumerate() {
            let (src, flags) = read_input(line).unwrap_or_else(|| panic!("bad line {}", n + 1));
            let actual = dump(&src, &flags);
            if actual != line {
                writeln!(
                    failures,
                    "line {}:\n  java: {line}\n  rust: {actual}",
                    n + 1
                )
                .unwrap();
            }
            count += 1;
        }
        assert!(count > 0, "no cases in {name}");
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
}
