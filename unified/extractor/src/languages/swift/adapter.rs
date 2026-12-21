//! Decode swift-syntax layout nodes, tokens and trivia into the Swift arena.

use super::{InputAst, syntax};
use serde::Deserialize;
use serde_json::Value;
use yeast::{Id, Point, Range};

/// A comment or unexpected text recovered from trivia, outside the AST.
pub struct ExtraToken {
    /// Written verbatim into the `unified_trivia_tokeninfo` table.
    pub kind: usize,
    pub range: Range,
    pub text: String,
}

pub struct AdaptedTree {
    pub ast: InputAst,
    pub extras: Vec<ExtraToken>,
}

/// Keys of a node object that carry metadata rather than a structural child.
fn is_metadata_key(key: &str) -> bool {
    matches!(
        key,
        "kind"
            | "$pos"
            | "$end"
            | "$lineStarts"
            | "$literalValue"
            | "tokenKind"
            | "text"
            | "leadingTrivia"
            | "trailingTrivia"
    )
}

/// Converts compact UTF-8 byte offsets into line and column positions.
struct LocationTable {
    line_starts: Vec<usize>,
}

impl LocationTable {
    fn from_root(root: &Value) -> Result<Self, String> {
        let values = root
            .get("$lineStarts")
            .and_then(Value::as_array)
            .ok_or("root node is missing an array `$lineStarts`")?;
        let mut line_starts = Vec::with_capacity(values.len());
        for (index, value) in values.iter().enumerate() {
            let offset = value
                .as_u64()
                .and_then(|offset| usize::try_from(offset).ok())
                .ok_or_else(|| format!("`$lineStarts[{index}]` is not a valid byte offset"))?;
            line_starts.push(offset);
        }
        if line_starts.first() != Some(&0) {
            return Err("`$lineStarts` must start with offset 0".to_string());
        }
        if line_starts.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err("`$lineStarts` offsets must be strictly increasing".to_string());
        }
        Ok(Self { line_starts })
    }

    fn point(&self, offset: usize) -> Point {
        let row = self
            .line_starts
            .partition_point(|line_start| *line_start <= offset)
            - 1;
        Point::new(row, offset - self.line_starts[row])
    }

    /// Parse a node's half-open UTF-8 byte range into a [`yeast::Range`].
    fn range(&self, node: &Value) -> Option<Range> {
        let offset = |key: &str| {
            node.get(key)?
                .as_u64()
                .and_then(|offset| usize::try_from(offset).ok())
        };
        let start_byte = offset("$pos")?;
        let end_byte = offset("$end")?;
        Some(Range {
            start_byte,
            end_byte,
            start_point: self.point(start_byte),
            end_point: self.point(end_byte),
        })
    }
}

fn build(
    node: &Value,
    locations: &LocationTable,
    ast: &mut InputAst,
    extras: &mut Vec<ExtraToken>,
) -> Result<Id, String> {
    let kind = node["kind"]
        .as_str()
        .ok_or("node is missing a string `kind`")?;
    let mut range = locations.range(node);
    let (data, value) = if kind == "token" {
        collect_extras(node, locations, extras);
        let token = node["tokenKind"]
            .as_str()
            .ok_or("token is missing `tokenKind`")?;
        let case = token.split('(').next().unwrap();
        let data =
            syntax::Node::parse(case, |_| None).unwrap_or(syntax::Node::Token(syntax::Token {}));
        (data, node["text"].as_str())
    } else {
        // Visit even recovery children that are not part of the regular
        // layout, so that their trivia and source extents are preserved.
        let mut fields = Vec::new();
        for (key, value) in node.as_object().unwrap() {
            if is_metadata_key(key) {
                continue;
            }
            let mut ids = Vec::new();
            for child in children_of(value) {
                let id = build(child, locations, ast, extras)?;
                if let Some(child) = ast[id].source_range() {
                    range = Some(range.map_or(child, |r| r.union(child)));
                }
                ids.push(id);
            }
            fields.push((key, ids));
        }
        let data = syntax::Node::parse(kind, |key| {
            fields
                .iter_mut()
                .find(|(k, _)| *k == key)
                .map(|(_, ids)| std::mem::take(ids))
        })
        .ok_or_else(|| format!("unknown Swift syntax kind `{kind}`"))?;
        (data, node["$literalValue"].as_str())
    };
    Ok(ast.insert(data, range, value.map(str::to_owned)))
}

/// The child node objects held by a field value.
///
/// Collection nodes are elided by the Swift serializer, so nested collections
/// can produce nested arrays (notably inside `UnexpectedNodesSyntax`). Flatten
/// arrays recursively to preserve the intended collection elision.
fn children_of(value: &Value) -> Vec<&Value> {
    fn collect<'a>(value: &'a Value, children: &mut Vec<&'a Value>) {
        if let Value::Array(items) = value {
            for item in items {
                collect(item, children);
            }
        } else {
            children.push(value);
        }
    }

    let mut children = Vec::new();
    collect(value, &mut children);
    children
}

/// Harvest a token's `leadingTrivia`/`trailingTrivia` pieces (each already
/// filtered to comments/`unexpectedText` upstream) into `out` as
/// [`ExtraToken`]s. Non-token nodes have no trivia keys, so this is a no-op for
/// them.
fn collect_extras(node: &Value, locations: &LocationTable, out: &mut Vec<ExtraToken>) {
    for key in ["leadingTrivia", "trailingTrivia"] {
        let Some(Value::Array(pieces)) = node.get(key) else {
            continue;
        };
        for piece in pieces {
            let (Some(kind), Some(range)) = (
                piece.get("kind").and_then(Value::as_str),
                locations.range(piece),
            ) else {
                continue;
            };
            let text = piece
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            out.push(ExtraToken {
                kind: trivia_kind_id(kind),
                text,
                range,
            });
        }
    }
}

/// Map a swift-syntax trivia kind name to the stable integer id stored in an
/// [`ExtraToken`]'s `kind` (and written to the `unified_trivia_tokeninfo`
/// table). The value is opaque to the QL library (which reads only the text),
/// but is kept stable and meaningful.
fn trivia_kind_id(kind: &str) -> usize {
    match kind {
        "lineComment" => 1,
        "blockComment" => 2,
        "docLineComment" => 3,
        "docBlockComment" => 4,
        "unexpectedText" => 5,
        _ => 0,
    }
}

pub fn json_to_ast(json: &str) -> Result<AdaptedTree, String> {
    let mut deserializer = serde_json::Deserializer::from_str(json);
    deserializer.disable_recursion_limit();
    let root = Value::deserialize(&mut deserializer).map_err(|e| format!("invalid JSON: {e}"))?;
    deserializer
        .end()
        .map_err(|e| format!("invalid JSON: {e}"))?;
    let locations = LocationTable::from_root(&root)?;

    let mut ast = InputAst::default();
    let mut extras = Vec::new();
    let root_id = build(&root, &locations, &mut ast, &mut extras)?;
    ast.set_root(root_id);

    // Emit extras in source order (the traversal visits nodes bottom-up).
    extras.sort_by_key(|t| t.range.start_byte);

    Ok(AdaptedTree { ast, extras })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deeply_nested_json(depth: usize) -> String {
        let mut child = r#"{"$pos":0,"$end":0,"kind":"sourceFile"}"#.to_string();
        for _ in 0..depth {
            child = format!(r#"{{"$pos":0,"$end":0,"kind":"sourceFile","child":{child}}}"#);
        }
        format!(r#"{{"$lineStarts":[0],"$pos":0,"$end":0,"kind":"sourceFile","child":{child}}}"#)
    }

    /// A hand-written JSON tree exercising layout nodes, a named (varying)
    /// token, a fixed keyword token, and an elided collection field — so the
    /// adapter is tested without needing the Swift toolchain.
    fn sample_json() -> &'static str {
        r#"{
            "$lineStarts": [0],
            "$pos": 0,
            "$end": 9,
            "kind": "sourceFile",
            "statements": [
                {
                    "$pos": 0,
                    "$end": 9,
                    "kind": "variableDecl",
                    "bindingSpecifier": {
                        "$pos": 0,
                        "$end": 3,
                        "kind": "token",
                        "tokenKind": "keyword(SwiftSyntax.Keyword.let)",
                        "text": "let"
                    },
                    "name": {
                        "$pos": 4,
                        "$end": 5,
                        "kind": "token",
                        "tokenKind": "identifier(\"x\")",
                        "text": "x"
                    }
                }
            ]
        }"#
    }

    #[test]
    fn builds_ast_from_json() {
        let ast = json_to_ast(sample_json())
            .expect("adapter should succeed")
            .ast;
        let root = ast.get_root();
        let syntax::Node::SourceFile(file) = syntax::view(&ast, root) else {
            panic!()
        };
        assert_eq!(file.statements.len(), 1);
        assert!(file.end_of_file_token.is_none());
    }

    #[test]
    fn distinguishes_fixed_and_varying_tokens() {
        let ast = json_to_ast(sample_json())
            .expect("adapter should succeed")
            .ast;
        assert!(
            ast.nodes()
                .iter()
                .any(|n| matches!(n.data, syntax::Node::Token(_)) && n.text() == Some("let"))
        );
        assert!(
            ast.nodes()
                .iter()
                .any(|n| matches!(n.data, syntax::Node::Identifier(_)) && n.text() == Some("x"))
        );
    }

    #[test]
    fn preserves_leaf_text() {
        let ast = json_to_ast(sample_json())
            .expect("adapter should succeed")
            .ast;
        let ident = ast
            .nodes()
            .iter()
            .enumerate()
            .find(|(_, n)| n.kind_name() == "identifier")
            .map(|(i, _)| Id(i))
            .expect("identifier node exists");
        assert_eq!(ast.source_text(ident), "x");
    }

    #[test]
    fn maps_source_locations() {
        let ast = json_to_ast(sample_json())
            .expect("adapter should succeed")
            .ast;
        let ident = ast
            .nodes()
            .iter()
            .find(|n| n.kind_name() == "identifier")
            .expect("identifier node exists");
        // `x` is at UTF-8 byte range 4..5 on the first line.
        let range = ident.source_range().unwrap();
        assert_eq!(range.start_byte, 4);
        assert_eq!(range.end_byte, 5);
        assert_eq!(range.start_point, Point::new(0, 4));
        assert_eq!(range.end_point, Point::new(0, 5));
    }

    #[test]
    fn maps_utf8_locations_across_swift_line_endings() {
        // The implied source prefix is `// é😀\r\nlet `: the second line begins
        // at UTF-8 byte 11 and `x` occupies bytes 15..16.
        let json = r#"{
            "$lineStarts": [0, 11, 21, 31],
            "$pos": 0,
            "$end": 31,
            "kind": "sourceFile",
            "name": {
                "$pos": 15,
                "$end": 16,
                "kind": "token",
                "tokenKind": "identifier(\"x\")",
                "text": "x"
            }
        }"#;
        let ast = json_to_ast(json).expect("adapter should succeed").ast;
        let ident = ast
            .nodes()
            .iter()
            .find(|n| n.kind_name() == "identifier")
            .expect("identifier node exists");
        let range = ident.source_range().unwrap();
        assert_eq!(range.start_byte, 15);
        assert_eq!(range.end_byte, 16);
        assert_eq!(range.start_point, Point::new(1, 4));
        assert_eq!(range.end_point, Point::new(1, 5));
    }

    #[test]
    fn flattens_nested_elided_collections() {
        let json = r#"{
            "$lineStarts": [0],
            "$pos": 0,
            "$end": 20,
            "kind": "sourceFile",
            "unexpected": [
                {
                    "$pos": 0,
                    "$end": 1,
                    "kind": "token",
                    "tokenKind": "leftBrace",
                    "text": "{"
                },
                [
                    {
                        "$pos": 2,
                        "$end": 20,
                        "kind": "precedenceGroupAssociativity"
                    }
                ]
            ]
        }"#;
        let ast = json_to_ast(json)
            .expect("adapter should flatten nested collections")
            .ast;

        assert!(
            ast.nodes()
                .iter()
                .any(|node| node.kind_name() == "precedenceGroupAssociativity")
        );
    }

    #[test]
    fn rejects_invalid_line_starts() {
        let json = r#"{"$lineStarts":[1],"$pos":0,"$end":0,"kind":"sourceFile"}"#;
        let Err(error) = json_to_ast(json) else {
            panic!("invalid line starts should fail");
        };
        assert!(error.contains("must start with offset 0"), "{error}");
    }

    #[test]
    fn accepts_deeply_nested_json() {
        let json = deeply_nested_json(256);
        json_to_ast(&json).expect("adapter should accept JSON nested beyond serde_json's default");
    }

    #[test]
    fn collects_extras_into_side_channel() {
        // A token carrying a trailing line comment in its trivia.
        let json = r#"{
            "$lineStarts": [0],
            "$pos": 0,
            "$end": 14,
            "kind": "sourceFile",
            "value": {
                "$pos": 0,
                "$end": 1,
                "kind": "token",
                "tokenKind": "integerLiteral(\"1\")",
                "text": "1",
                "trailingTrivia": [
                    {
                        "$pos": 2,
                        "$end": 6,
                        "kind": "lineComment",
                        "text": "// c"
                    }
                ]
            }
        }"#;
        let adapted = json_to_ast(json).expect("adapter should succeed");

        // The comment is in the side channel, with its text and location.
        assert_eq!(adapted.extras.len(), 1);
        let comment = &adapted.extras[0];
        // `lineComment` maps to extra kind id 1.
        assert_eq!(comment.kind, 1);
        assert_eq!(comment.text, "// c");
        assert_eq!(comment.range.start_byte, 2);
        assert_eq!(comment.range.end_byte, 6);

        // It is not embedded in the AST as a node.
        assert!(
            adapted
                .ast
                .nodes()
                .iter()
                .all(|n| n.kind_name() != "lineComment"),
            "comment should not appear as an AST node"
        );
    }
}
