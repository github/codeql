//! A textual dump of a parse, in the format of the black-box parse oracle used to characterise
//! the Java extractor's HTML parser (task M0), for differential testing.

use std::fmt::Write;

use super::parser::{Document, Quote};
use crate::extract::source_map::LineTable;

/// Dumps the parse of `text` (UTF-16) as `#source <path> length=… allElements=…` followed by the
/// element tree and the elements outside it.
pub fn dump(path: &str, text: &[u16], doc: &Document) -> String {
    let lines = LineTable::new(text);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "#source {path} length={} allElements={}",
        text.len(),
        doc.elements.len()
    );
    let mut visited = vec![false; doc.elements.len()];
    let rc = |pos: usize| {
        let p = lines.position_from_offset(pos as i32);
        format!("{}:{}", p.line, p.column)
    };
    let emit = |out: &mut String, visited: &mut [bool], root: usize| {
        let mut stack = vec![(root, 0usize)];
        while let Some((i, depth)) = stack.pop() {
            visited[i] = true;
            let e = &doc.elements[i];
            let ind = "    ".repeat(depth);
            let content = e.content();
            let end_tag = e
                .end_tag
                .map_or_else(|| "-".to_owned(), |(b, e)| format!("[{b},{e})"));
            let last = if e.end > e.begin {
                rc(e.end - 1)
            } else {
                "empty".to_owned()
            };
            let _ = writeln!(
                out,
                "{ind}E{i} [{},{}) {} name={} start=[{},{}) end={end_tag} content=[{},{}) tagContent={} lines={}-{last}",
                e.begin,
                e.end,
                json(&e.kind.description().encode_utf16().collect::<Vec<_>>()),
                json(&e.name.encode_utf16().collect::<Vec<_>>()),
                e.begin,
                e.start_tag_end,
                content.0,
                content.1,
                json(&text[e.tag_content.0..e.tag_content.1]),
                rc(e.begin),
            );
            match &e.attributes {
                None => {
                    let _ = writeln!(out, "{ind}  A=null");
                }
                Some(attributes) => {
                    for (k, a) in attributes.iter().enumerate() {
                        let (value, seg) = a.value.as_ref().map_or_else(
                            || ("null".to_owned(), "-".to_owned()),
                            |v| {
                                let (b, e) = v.segment;
                                (json(&v.decoded), format!("[{b},{e})"))
                            },
                        );
                        let quote = match a.quote {
                            Quote::None => "-",
                            Quote::Single => "'",
                            Quote::Double => "\"",
                        };
                        let _ = writeln!(
                            out,
                            "{ind}  A{k} [{},{}) name={} value={value} valueSeg={seg} quote={quote}",
                            a.begin,
                            a.end,
                            json(&text[a.name.0..a.name.1]),
                        );
                    }
                }
            }
            for &c in e.children.iter().rev() {
                stack.push((c, depth + 1));
            }
        }
    };
    for &r in &doc.roots {
        emit(&mut out, &mut visited, r);
    }
    for i in 0..doc.elements.len() {
        if !visited[i] {
            out.push_str("#not-in-tree:\n");
            emit(&mut out, &mut visited, i);
        }
    }
    out
}

/// A JSON string literal, escaping control characters, U+007F–U+009F, U+2028/9 and surrogates.
fn json(s: &[u16]) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for &c in s {
        match char::from_u32(u32::from(c)) {
            Some(ch @ ('"' | '\\')) => {
                out.push('\\');
                out.push(ch);
            }
            Some(ch)
                if !(c < 0x20
                    || c == 0x7F
                    || (0x80..0xA0).contains(&c)
                    || c == 0x2028
                    || c == 0x2029) =>
            {
                out.push(ch);
            }
            _ => {
                let _ = write!(out, "\\u{c:04x}");
            }
        }
    }
    out.push('"');
    out
}
