//! `JSDoc` comment facts. Port of `com.semmle.js.extractor.JSDocExtractor`.
//!
//! The comments are parsed with [`codeql_js_parser::jsdoc`]; the resulting tags and type
//! expressions become `jsdoc`, `jsdoc_tags`, `jsdoc_type_exprs` and related tuples.

use std::fmt::Write as _;

use codeql_js_ast::jsdoc::{
    FieldType, JSDocTag, JSDocTypeExpression, Position, SourceLocation, TypeExprKind,
};
use codeql_js_parser::jsdoc::{self, Error};
use codeql_js_trap::{Label, LocationManager, TrapWriter, Value};

/// A documentation comment: a block comment whose text starts with `*` (Java's
/// `Comment#isDocComment`).
#[derive(Clone, Copy, Debug)]
pub struct DocComment<'a> {
    /// The comment text without the `/*` and `*/` delimiters.
    pub text: &'a str,
    /// The position of the opening `/`: 1-based line and 0-based UTF-16 column.
    pub start: (i32, i32),
    /// The exclusive end position, in the same coordinates.
    pub end: (i32, i32),
    /// The comment's label, as assigned by the lexical extractor.
    pub label: Label,
}

/// Extracts the given documentation comments, in order.
///
/// An error is a Java exception that escapes `JSDocExtractor`, which ends the extraction of the
/// whole file; the tuples of earlier comments have been written by then, as in Java.
///
/// The parser and this extractor need deep native stacks for deeply nested type expressions; see
/// [`jsdoc::MAX_TYPE_NESTING`].
///
/// Port of `com.semmle.js.extractor.JSDocExtractor#extract`.
pub fn extract<'a>(
    tw: &mut TrapWriter,
    lm: &mut LocationManager,
    comments: impl IntoIterator<Item = DocComment<'a>>,
) -> Result<(), Error> {
    for comment in comments {
        let (line, column) = comment.start;
        let doc = jsdoc::parse(comment.text, Position::new(line, column))?;
        let mut v = Visitor { tw, lm };
        // Port of JSDocExtractor.V#visit(JSDocComment)
        let jsdoc_label = v.tw.fresh_label();
        v.tw.add_tuple(
            "jsdoc",
            &[
                jsdoc_label.into(),
                Value::Str(&doc.description),
                comment.label.into(),
            ],
        );
        v.lm.emit_node_location(v.tw, jsdoc_label, comment.start, comment.end);
        v.visit(&doc.tags, jsdoc_label);
    }
    Ok(())
}

/// The `jsdoc_type_exprs` kind of a type expression; `None` for `ParameterType`, which has no
/// tuple of its own. Port of `JSDocExtractor#jsdocTypeExprKinds`.
fn kind(kind: &TypeExprKind) -> Option<i32> {
    Some(match kind {
        TypeExprKind::AllLiteral => 0,
        TypeExprKind::NullLiteral => 1,
        TypeExprKind::UndefinedLiteral => 2,
        TypeExprKind::NullableLiteral => 3,
        TypeExprKind::VoidLiteral => 4,
        TypeExprKind::Identifier { .. } => 5,
        TypeExprKind::TypeApplication { .. } => 6,
        TypeExprKind::NullableType { .. } => 7,
        TypeExprKind::NonNullableType { .. } => 8,
        TypeExprKind::RecordType { .. } => 9,
        TypeExprKind::ArrayType { .. } => 10,
        TypeExprKind::UnionType { .. } => 11,
        TypeExprKind::FunctionType { .. } => 12,
        TypeExprKind::OptionalType { .. } => 13,
        TypeExprKind::RestType { .. } => 14,
        TypeExprKind::QualifiedNameExpression { .. } => 15,
        TypeExprKind::ParameterType { .. } => return None,
    })
}

/// Pending work of [`Visitor::visit`]; `idx` is the child index under `parent`.
enum Task<'d> {
    Tag {
        tag: &'d JSDocTag,
        parent: Label,
        idx: i32,
    },
    TagErrors {
        tag: &'d JSDocTag,
        label: Label,
    },
    Type {
        ty: &'d JSDocTypeExpression,
        parent: Label,
        idx: i32,
    },
    Field {
        field: &'d FieldType,
        parent: Label,
        idx: i32,
    },
    HasNewParameter(Label),
    PrefixQualifier(Label),
}

// Port of JSDocExtractor.V
struct Visitor<'w> {
    tw: &'w mut TrapWriter,
    lm: &'w mut LocationManager,
}

impl Visitor<'_> {
    fn emit_location(&mut self, label: Label, loc: SourceLocation) {
        self.lm.emit_node_location(
            self.tw,
            label,
            (loc.start.line, loc.start.column),
            (loc.end.line, loc.end.column),
        );
    }

    /// Visits the tags of a comment.
    ///
    /// Java's visitor recurses into nested type expressions; this keeps pending work on an
    /// explicit stack instead, in the same order, so that the visit needs no native stack per
    /// nesting level.
    fn visit(&mut self, tags: &[JSDocTag], parent: Label) {
        let mut tasks: Vec<Task<'_>> = Vec::new();
        push_list(&mut tasks, tags, parent, |tag, parent, idx| Task::Tag {
            tag,
            parent,
            idx,
        });
        while let Some(task) = tasks.pop() {
            match task {
                Task::Tag { tag, parent, idx } => self.visit_tag(tag, parent, idx, &mut tasks),
                Task::TagErrors { tag, label } => {
                    for msg in &tag.errors {
                        let error = self.tw.fresh_label();
                        let sanitised = sanitise_to_string(msg);
                        self.tw.add_tuple(
                            "jsdoc_errors",
                            &[
                                error.into(),
                                label.into(),
                                Value::Str(msg),
                                Value::Str(&sanitised),
                            ],
                        );
                    }
                }
                Task::Type { ty, parent, idx } => self.visit_type(ty, parent, idx, &mut tasks),
                // Port of JSDocExtractor.V#visit(FieldType)
                Task::Field { field, parent, idx } => {
                    self.tw.add_tuple(
                        "jsdoc_record_field_name",
                        &[parent.into(), idx.into(), Value::Str(&field.key)],
                    );
                    if let Some(value) = &field.value {
                        tasks.push(Task::Type {
                            ty: value,
                            parent,
                            idx,
                        });
                    }
                }
                Task::HasNewParameter(label) => {
                    self.tw
                        .add_tuple("jsdoc_has_new_parameter", &[label.into()]);
                }
                Task::PrefixQualifier(label) => {
                    self.tw.add_tuple("jsdoc_prefix_qualifier", &[label.into()]);
                }
            }
        }
    }

    // Port of JSDocExtractor.V#visit(JSDocTag)
    fn visit_tag<'d>(
        &mut self,
        tag: &'d JSDocTag,
        parent: Label,
        idx: i32,
        tasks: &mut Vec<Task<'d>>,
    ) {
        let label = self.tw.fresh_label();
        let at_title = format!("@{}", tag.title);
        self.tw.add_tuple(
            "jsdoc_tags",
            &[
                label.into(),
                Value::Str(&tag.title),
                parent.into(),
                idx.into(),
                Value::Str(&at_title),
            ],
        );
        self.emit_location(label, tag.loc);
        if let Some(description) = tag.description.as_deref().filter(|d| !d.is_empty()) {
            self.tw.add_tuple(
                "jsdoc_tag_descriptions",
                &[label.into(), Value::Str(description)],
            );
        }
        if let Some(name) = &tag.name {
            self.tw
                .add_tuple("jsdoc_tag_names", &[label.into(), Value::Str(name)]);
        }
        // The errors follow everything the type expression produces.
        tasks.push(Task::TagErrors { tag, label });
        if let Some(ty) = &tag.type_ {
            tasks.push(Task::Type {
                ty,
                parent: label,
                idx: 0,
            });
        }
    }

    // Port of JSDocExtractor.V#visit(JSDocTypeExpression) and the visit methods of its subclasses.
    fn visit_type<'d>(
        &mut self,
        ty: &'d JSDocTypeExpression,
        parent: Label,
        idx: i32,
        tasks: &mut Vec<Task<'d>>,
    ) {
        let Some(kind) = kind(&ty.kind) else {
            // Port of JSDocExtractor.V#visit(ParameterType): only the parameter's type is
            // extracted, in the parameter's place.
            if let TypeExprKind::ParameterType { expression, .. } = &ty.kind {
                tasks.push(Task::Type {
                    ty: expression,
                    parent,
                    idx,
                });
            }
            return;
        };
        let label = self.tw.fresh_label();
        let pp = ty.pp();
        self.tw.add_tuple(
            "jsdoc_type_exprs",
            &[
                label.into(),
                kind.into(),
                parent.into(),
                idx.into(),
                Value::Str(&pp),
            ],
        );
        self.emit_location(label, ty.loc);

        // Children are pushed in reverse order of their visit.
        let child = |ty: &'d JSDocTypeExpression, idx| Task::Type {
            ty,
            parent: label,
            idx,
        };
        match &ty.kind {
            TypeExprKind::AllLiteral
            | TypeExprKind::NullLiteral
            | TypeExprKind::UndefinedLiteral
            | TypeExprKind::NullableLiteral
            | TypeExprKind::VoidLiteral
            | TypeExprKind::Identifier { .. }
            | TypeExprKind::ParameterType { .. } => {}
            TypeExprKind::QualifiedNameExpression { base, name } => {
                tasks.push(child(name, 1));
                tasks.push(child(base, 0));
            }
            TypeExprKind::TypeApplication {
                expression,
                applications,
            } => {
                push_list(tasks, applications, label, |ty, parent, idx| Task::Type {
                    ty,
                    parent,
                    idx,
                });
                tasks.push(child(expression, -1));
            }
            // Port of JSDocExtractor.V#visit(UnaryTypeConstructor)
            TypeExprKind::NullableType { expression, prefix }
            | TypeExprKind::NonNullableType { expression, prefix } => {
                if *prefix {
                    tasks.push(Task::PrefixQualifier(label));
                }
                tasks.push(child(expression, 0));
            }
            // OptionalType is never prefix; RestType is, but gets no qualifier.
            TypeExprKind::OptionalType { expression } | TypeExprKind::RestType { expression } => {
                tasks.push(child(expression, 0));
            }
            TypeExprKind::RecordType { fields } => {
                push_list(tasks, fields, label, |field, parent, idx| Task::Field {
                    field,
                    parent,
                    idx,
                });
            }
            TypeExprKind::ArrayType { elements } | TypeExprKind::UnionType { elements } => {
                push_list(tasks, elements, label, |ty, parent, idx| Task::Type {
                    ty,
                    parent,
                    idx,
                });
            }
            TypeExprKind::FunctionType {
                this,
                is_new,
                params,
                result,
            } => {
                if *is_new {
                    tasks.push(Task::HasNewParameter(label));
                }
                if let Some(this) = this {
                    tasks.push(child(this, -2));
                }
                if let Some(result) = result {
                    tasks.push(child(result, -1));
                }
                push_list(tasks, params, label, |ty, parent, idx| Task::Type {
                    ty,
                    parent,
                    idx,
                });
            }
        }
    }
}

/// Schedules visits of `items` as children `0..` of `parent`, in order.
///
/// Port of `JSDocExtractor.V#visit(Label, List)`.
fn push_list<'d, T>(
    tasks: &mut Vec<Task<'d>>,
    items: &'d [T],
    parent: Label,
    task: impl Fn(&'d T, Label, i32) -> Task<'d>,
) {
    for (idx, item) in items.iter().enumerate().rev() {
        tasks.push(task(item, parent, idx as i32));
    }
}

/// A short, printable version of `s`: at most 7 + 5 + 7 UTF-16 code units, with control and
/// non-ASCII characters escaped.
///
/// Port of `com.semmle.js.extractor.TextualExtractor#sanitiseToString`, including its quirks:
/// shortening can split a surrogate pair, and a supplementary character is escaped with all its
/// hex digits followed by an escape of its low surrogate.
// TODO: move to the textual extractor module once that is ported.
pub fn sanitise_to_string(s: &str) -> String {
    let mut units: Vec<u16> = s.encode_utf16().collect();
    if units.len() > 20 {
        let tail = units.split_off(units.len() - 7);
        units.truncate(7);
        units.extend(" ... ".encode_utf16());
        units.extend(tail);
    }
    let mut res = String::new();
    for i in 0..units.len() {
        let c = code_point_at(&units, i);
        match c {
            0x0A => res.push_str("\\n"),
            0x0D => res.push_str("\\r"),
            0x09 => res.push_str("\\t"),
            0x20..=0x7E => res.push(char::from(c as u8)),
            _ => {
                let _ = write!(res, "\\u{c:04x}");
            }
        }
    }
    res
}

/// Java's `String#codePointAt`.
fn code_point_at(units: &[u16], i: usize) -> u32 {
    let c = units[i];
    if (0xD800..0xDC00).contains(&c)
        && let Some(&d) = units.get(i + 1)
        && (0xDC00..0xE000).contains(&d)
    {
        return 0x10000 + ((u32::from(c) - 0xD800) << 10) + (u32::from(d) - 0xDC00);
    }
    u32::from(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn deep_type_expressions_need_no_stack() {
        // Qualified names are parsed without recursion, so this exercises the visitor, `pp` and
        // dropping the tree on the default test thread stack.
        let links = 3_000;
        let text = format!("* @type {{a{}}}", ".a".repeat(links));
        let mut tw = TrapWriter::in_memory(Arc::default());
        let file = tw.fresh_label();
        let mut lm = LocationManager::new("/a.js".into(), file);
        let label = tw.fresh_label();
        let comment = DocComment {
            text: &text,
            start: (1, 0),
            end: (1, text.len() as i32 + 4),
            label,
        };
        extract(&mut tw, &mut lm, [comment]).unwrap();
        let trap = String::from_utf8(tw.finish().unwrap()).unwrap();
        let exprs = trap.matches("\njsdoc_type_exprs(").count();
        assert_eq!(exprs, 2 * links + 1);
    }

    #[test]
    fn sanitise_to_string_matches_java() {
        assert_eq!(
            sanitise_to_string("Unknown content 'x'"),
            "Unknown content 'x'"
        );
        assert_eq!(
            sanitise_to_string("a\nb\tc\rd\u{1}"),
            "a\\nb\\tc\\rd\\u0001"
        );
        assert_eq!(
            sanitise_to_string("Invalid kind name 'foo'"),
            "Invalid ... e 'foo'"
        );
        assert_eq!(
            sanitise_to_string("\u{e9}\u{1F600}"),
            "\\u00e9\\u1f600\\ude00"
        );
        // Shortening splits the surrogate pair.
        assert_eq!(
            sanitise_to_string("abcdef\u{1F600}xxxxxxxxxxxxxxx"),
            "abcdef\\ud83d ... xxxxxxx"
        );
    }
}
