//! JSON dump of parsed `JSDoc` comments in the format of the Java differential harness, and a
//! reader for the JSONL fixture inputs (`{"text":...,"line":...,"col":...}`).

use std::fmt::Write as _;

use codeql_js_ast::jsdoc::{FieldType, JSDocComment, JSDocTypeExpression, TypeExprKind};
use codeql_js_ast::{Position, Span};
use codeql_js_parser::jsdoc::Error;

pub fn dump(result: &Result<JSDocComment, Error>) -> String {
    let mut out = String::new();
    match result {
        Err(e) => {
            out.push_str("{\"crash\":");
            string(&mut out, &e.to_string());
            out.push('}');
        }
        Ok(doc) => {
            out.push_str("{\"description\":");
            string(&mut out, &doc.description);
            out.push_str(",\"tags\":[");
            for (i, t) in doc.tags.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str("{\"title\":");
                string(&mut out, &t.title);
                out.push_str(",\"loc\":");
                loc(&mut out, t.loc);
                out.push_str(",\"description\":");
                opt_string(&mut out, t.description.as_deref());
                out.push_str(",\"name\":");
                opt_string(&mut out, t.name.as_deref());
                out.push_str(",\"errors\":[");
                for (j, e) in t.errors.iter().enumerate() {
                    if j > 0 {
                        out.push(',');
                    }
                    string(&mut out, e);
                }
                out.push_str("],\"type\":");
                opt_type(&mut out, t.type_.as_ref());
                out.push('}');
            }
            out.push_str("]}");
        }
    }
    out
}

fn string(out: &mut String, s: &str) {
    out.push('"');
    for u in s.encode_utf16() {
        match u {
            0x22 => out.push_str("\\\""),
            0x5C => out.push_str("\\\\"),
            0x20..0x7F => out.push(char::from(u as u8)),
            _ => {
                let _ = write!(out, "\\u{u:04x}");
            }
        }
    }
    out.push('"');
}

fn opt_string(out: &mut String, s: Option<&str>) {
    match s {
        Some(s) => string(out, s),
        None => out.push_str("null"),
    }
}

fn pos(out: &mut String, p: Position) {
    let _ = write!(out, "{},{}", p.line, p.column);
}

fn loc(out: &mut String, l: Span) {
    out.push('[');
    pos(out, l.start);
    out.push(',');
    pos(out, l.end);
    out.push(']');
}

fn list(out: &mut String, l: &[JSDocTypeExpression]) {
    out.push('[');
    for (i, t) in l.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        ty(out, t);
    }
    out.push(']');
}

fn opt_type(out: &mut String, t: Option<&JSDocTypeExpression>) {
    match t {
        Some(t) => ty(out, t),
        None => out.push_str("null"),
    }
}

fn field(out: &mut String, f: &FieldType) {
    out.push_str("{\"key\":");
    string(out, &f.key);
    out.push_str(",\"loc\":");
    loc(out, f.loc);
    out.push_str(",\"pp\":");
    string(out, &f.pp());
    out.push_str(",\"value\":");
    opt_type(out, f.value.as_ref());
    out.push('}');
}

fn ty(out: &mut String, t: &JSDocTypeExpression) {
    out.push_str("{\"kind\":\"");
    out.push_str(t.type_name());
    out.push_str("\",\"loc\":");
    loc(out, t.loc);
    out.push_str(",\"pp\":");
    string(out, &t.pp());
    match &t.kind {
        TypeExprKind::AllLiteral
        | TypeExprKind::NullLiteral
        | TypeExprKind::UndefinedLiteral
        | TypeExprKind::NullableLiteral
        | TypeExprKind::VoidLiteral => {}
        TypeExprKind::Identifier { name } => {
            out.push_str(",\"name\":");
            string(out, name);
        }
        TypeExprKind::QualifiedNameExpression { base, name } => {
            out.push_str(",\"base\":");
            ty(out, base);
            out.push_str(",\"nameNode\":");
            ty(out, name);
        }
        TypeExprKind::TypeApplication {
            expression,
            applications,
        } => {
            out.push_str(",\"expression\":");
            ty(out, expression);
            out.push_str(",\"applications\":");
            list(out, applications);
        }
        TypeExprKind::NullableType { expression, prefix }
        | TypeExprKind::NonNullableType { expression, prefix } => unary(out, *prefix, expression),
        TypeExprKind::OptionalType { expression } => unary(out, false, expression),
        TypeExprKind::RestType { expression } => unary(out, true, expression),
        TypeExprKind::RecordType { fields } => {
            out.push_str(",\"fields\":[");
            for (i, f) in fields.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                field(out, f);
            }
            out.push(']');
        }
        TypeExprKind::ArrayType { elements } | TypeExprKind::UnionType { elements } => {
            out.push_str(",\"elements\":");
            list(out, elements);
        }
        TypeExprKind::FunctionType {
            this,
            is_new,
            params,
            result,
        } => {
            out.push_str(",\"this\":");
            opt_type(out, this.as_deref());
            let _ = write!(out, ",\"new\":{is_new},\"params\":");
            list(out, params);
            out.push_str(",\"result\":");
            opt_type(out, result.as_deref());
        }
        TypeExprKind::ParameterType { name, expression } => {
            out.push_str(",\"name\":");
            string(out, name);
            out.push_str(",\"expression\":");
            ty(out, expression);
        }
    }
    out.push('}');
}

fn unary(out: &mut String, prefix: bool, expression: &JSDocTypeExpression) {
    let _ = write!(out, ",\"prefix\":{prefix},\"expression\":");
    ty(out, expression);
}

/// A fixture input: the comment text (without `/*` and `*/`) and the position of its `/`.
pub struct Input {
    pub text: String,
    pub start: Position,
}

/// Reads a compact JSON line `{"text":"...","line":N,"col":N}`.
pub fn read_input(line: &str) -> Input {
    let rest = line.strip_prefix("{\"text\":").expect("text");
    let (text, rest) = read_string(rest);
    let rest = rest.strip_prefix(",\"line\":").expect("line");
    let (line_no, rest) = rest.split_once(",\"col\":").expect("col");
    let col = rest.strip_suffix('}').expect("end of object");
    Input {
        text,
        start: Position::new(
            line_no.parse().expect("line"),
            col.parse().expect("col"),
            -1,
        ),
    }
}

fn read_string(s: &str) -> (String, &str) {
    let s = s.strip_prefix('"').expect("string");
    let mut units: Vec<u16> = Vec::new();
    let mut chars = s.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return (String::from_utf16_lossy(&units), &s[i + 1..]),
            '\\' => {
                let (_, e) = chars.next().expect("escape");
                let u = match e {
                    'n' => 0x0A,
                    'r' => 0x0D,
                    't' => 0x09,
                    'b' => 0x08,
                    'f' => 0x0C,
                    'u' => {
                        let hex: String = (0..4).map(|_| chars.next().expect("hex").1).collect();
                        u16::from_str_radix(&hex, 16).expect("hex escape")
                    }
                    c => c as u16,
                };
                units.push(u);
            }
            c => {
                let mut buf = [0; 2];
                units.extend_from_slice(c.encode_utf16(&mut buf));
            }
        }
    }
    panic!("unterminated string");
}
