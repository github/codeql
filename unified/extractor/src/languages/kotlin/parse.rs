use std::{cell::RefCell, collections::BTreeMap, ops};

use codeql_extractor::extractor::{ExtraToken, ParsedTree};
use kotlin_parser::SyntaxSink;
use yeast::{Ast, CHILD_FIELD, Id, NodeContent, Point, Range, schema::Schema};

// LightTree kinds are interned by YEAST. Reuse the vocabulary across files
// instead of interning the same names again for each file.
thread_local! {
    static SCHEMA: RefCell<Schema> = RefCell::new(Schema::new());
}

struct Sink<'a> {
    ast: Ast,
    source: &'a str,
    starts: Vec<usize>,
    extras: Vec<ExtraToken>,
    schema: &'a mut Schema,
}

impl Sink<'_> {
    fn point(&self, byte: usize) -> Point {
        let line = self.starts.partition_point(|&start| start <= byte) - 1;
        Point::new(line, byte - self.starts[line])
    }
}

impl SyntaxSink for Sink<'_> {
    type Node = Id;

    fn node(&mut self, kind: &str, range: ops::Range<usize>, children: Vec<Id>) -> Id {
        let location = Range {
            start_byte: range.start,
            end_byte: range.end,
            start_point: self.point(range.start),
            end_point: self.point(range.end),
        };
        let comment = match kind {
            "EOL_COMMENT" | "SHEBANG_COMMENT" => Some(1),
            "BLOCK_COMMENT" => Some(2),
            "KDoc" => Some(4),
            _ => None,
        };
        if let Some(kind) = comment {
            self.extras.push(ExtraToken {
                kind,
                text: self.source[range].to_owned(),
                range: location,
            });
        }
        let kind_id = self.ast.id_for_node_kind(kind).unwrap_or_else(|| {
            self.schema.register_kind(kind);
            self.ast.register_kind(kind)
        });
        let (fields, content) = if children.is_empty() {
            (BTreeMap::new(), NodeContent::Range(location))
        } else {
            (
                BTreeMap::from([(CHILD_FIELD, children)]),
                NodeContent::DynamicString(String::new()),
            )
        };
        let node = self
            .ast
            .create_node_with_range(kind_id, content, fields, true, Some(location));
        if kind == "ERROR_ELEMENT" {
            self.ast.set_node_flags(node, false, true);
        }
        node
    }
}

pub(super) fn parse(bytes: &[u8], is_script: bool) -> Result<ParsedTree, String> {
    let source = std::str::from_utf8(bytes)
        .map_err(|error| format!("Kotlin source is not valid UTF-8: {error}"))?;
    let mut starts = vec![0];
    for (i, &byte) in bytes.iter().enumerate() {
        if byte == b'\n' || (byte == b'\r' && bytes.get(i + 1) != Some(&b'\n')) {
            starts.push(i + 1);
        }
    }
    Ok(SCHEMA.with_borrow_mut(|schema| {
        let mut ast = Ast::with_schema(schema.clone());
        ast.set_source(bytes.to_vec());
        let mut sink = Sink {
            ast,
            schema,
            source,
            starts,
            extras: Vec::new(),
        };
        let root = kotlin_parser::parse(source, is_script, &mut sink);
        sink.ast.set_root(root);
        // The parser builds nodes in postorder; trivia attached to an outer
        // declaration can arrive after comments inside that declaration.
        sink.extras
            .sort_unstable_by_key(|token| token.range.start_byte);
        ParsedTree {
            ast: sink.ast,
            extras: sink.extras,
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_comment_kinds_and_utf8_columns() {
        let text = "#!/usr/bin/env kotlin\r\n/** π */\r\nval x = \"π\" // note";
        let parsed = parse(text.as_bytes(), true).unwrap();
        let comments = &parsed.extras;
        assert_eq!(
            comments.iter().map(|t| t.kind).collect::<Vec<_>>(),
            [1, 4, 1]
        );
        assert_eq!(comments[1].text, "/** π */");
        assert_eq!(comments[1].range.start_point, Point::new(1, 0));
        assert_eq!(
            comments[2].range.start_point,
            Point::new(2, "val x = \"π\" ".len())
        );
        for token in comments {
            assert_eq!(
                text[token.range.start_byte..token.range.end_byte],
                token.text
            );
        }
    }

    #[test]
    fn rejects_non_utf8() {
        assert!(parse(&[0xFF], false).is_err());
    }
}
