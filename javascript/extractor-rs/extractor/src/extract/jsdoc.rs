//! `JSDoc` comment facts. Port of `com.semmle.js.extractor.JSDocExtractor`.
//!
//! The comments are parsed with [`codeql_js_parser::jsdoc`]; the resulting tags and type
//! expressions become `jsdoc`, `jsdoc_tags`, `jsdoc_type_exprs` and related tuples.

use codeql_js_ast::jsdoc::{
    self as model, JSDocTag, JSDocTypeExpression, SourceLocation, TypeExprKind,
};
use codeql_js_parser::jsdoc::{self, Error};
use codeql_js_trap::{Label, LocationManager, TrapWriter, Value};

use super::lexical::LexicalExtractor;
use super::textual::sanitise_to_string;

/// Extracts the documentation comments of the parse result that `lex` extracts.
///
/// An error is a Java exception that escapes `JSDocExtractor`, which ends the extraction of the
/// whole file; the tuples of earlier comments have been written by then, as in Java.
///
/// The visit itself needs no native stack per nesting level, but parsing does: call this on a
/// thread with the stack [`jsdoc::parse`] requires.
///
/// Port of `com.semmle.js.extractor.JSDocExtractor#extract`.
pub fn extract(lex: &mut LexicalExtractor<'_, '_>) -> Result<(), Error> {
    let (ast, comments) = (lex.ast(), lex.comments());
    for (i, comment) in comments.iter().enumerate() {
        if !comment.is_doc_comment(ast) {
            continue;
        }
        let start = model::Position::new(comment.loc.start.line, comment.loc.start.column);
        let doc = jsdoc::parse(ast.text(comment.text), start)?;
        // Port of JSDocExtractor.V#visit(JSDocComment)
        let comment_label = lex.comment_label(i);
        let tx = lex.textual();
        let jsdoc_label = tx.tw.fresh_label();
        tx.tw.add_tuple(
            "jsdoc",
            &[
                jsdoc_label.into(),
                Value::Str(&doc.description),
                comment_label.into(),
            ],
        );
        tx.emit_node_location(jsdoc_label, &comment.loc);
        let mut v = Visitor {
            tw: tx.tw,
            lm: tx.lm,
            tasks: Vec::new(),
        };
        for (idx, tag) in doc.tags.iter().enumerate() {
            v.visit_tag(tag, jsdoc_label, idx as i32);
        }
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

/// Pending work of [`Visitor::visit_type`]; `idx` is the child index under `parent`.
enum Task<'d> {
    Type {
        ty: &'d JSDocTypeExpression,
        parent: Label,
        idx: i32,
    },
    /// A record field (Java visits `FieldType` like a type expression).
    Field {
        key: &'d str,
        value: Option<&'d JSDocTypeExpression>,
        parent: Label,
        idx: i32,
    },
    /// A one-column tuple for `label`, written after its children.
    Flag(&'static str, Label),
}

// Port of JSDocExtractor.V
struct Visitor<'w, 'd> {
    tw: &'w mut TrapWriter,
    lm: &'w mut LocationManager,
    tasks: Vec<Task<'d>>,
}

impl<'d> Visitor<'_, 'd> {
    fn emit_location(&mut self, label: Label, loc: SourceLocation) {
        self.lm.emit_node_location(
            self.tw,
            label,
            (loc.start.line, loc.start.column),
            (loc.end.line, loc.end.column),
        );
    }

    // Port of JSDocExtractor.V#visit(JSDocTag)
    fn visit_tag(&mut self, tag: &'d JSDocTag, parent: Label, idx: i32) {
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
        if let Some(ty) = &tag.type_ {
            self.visit_type(ty, label, 0);
        }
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

    /// Visits a type expression and its descendants.
    ///
    /// Java's visitor recurses into nested type expressions; this keeps pending work on an
    /// explicit stack instead, in the same order, so that the visit needs no native stack per
    /// nesting level.
    fn visit_type(&mut self, ty: &'d JSDocTypeExpression, parent: Label, idx: i32) {
        self.tasks.push(Task::Type { ty, parent, idx });
        while let Some(task) = self.tasks.pop() {
            match task {
                Task::Type { ty, parent, idx } => self.visit_type_node(ty, parent, idx),
                // Port of JSDocExtractor.V#visit(FieldType)
                Task::Field {
                    key,
                    value,
                    parent,
                    idx,
                } => {
                    self.tw.add_tuple(
                        "jsdoc_record_field_name",
                        &[parent.into(), idx.into(), Value::Str(key)],
                    );
                    if let Some(ty) = value {
                        self.tasks.push(Task::Type { ty, parent, idx });
                    }
                }
                Task::Flag(table, label) => self.tw.add_tuple(table, &[label.into()]),
            }
        }
    }

    // Port of JSDocExtractor.V#visit(JSDocTypeExpression) and the visit methods of its subclasses.
    fn visit_type_node(&mut self, ty: &'d JSDocTypeExpression, parent: Label, idx: i32) {
        let Some(kind) = kind(&ty.kind) else {
            // Port of JSDocExtractor.V#visit(ParameterType): only the parameter's type is
            // extracted, in the parameter's place.
            if let TypeExprKind::ParameterType { expression, .. } = &ty.kind {
                self.tasks.push(Task::Type {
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
        let tasks = &mut self.tasks;
        let child = |ty: &'d JSDocTypeExpression, idx| Task::Type {
            ty,
            parent: label,
            idx,
        };
        // Port of JSDocExtractor.V#visit(Label, List): elements are children 0, 1, ...
        let push_list = |tasks: &mut Vec<Task<'d>>, elements: &'d [JSDocTypeExpression]| {
            for (idx, ty) in elements.iter().enumerate().rev() {
                tasks.push(child(ty, idx as i32));
            }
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
                push_list(tasks, applications);
                tasks.push(child(expression, -1));
            }
            // Port of JSDocExtractor.V#visit(UnaryTypeConstructor)
            TypeExprKind::NullableType { expression, prefix }
            | TypeExprKind::NonNullableType { expression, prefix } => {
                if *prefix {
                    tasks.push(Task::Flag("jsdoc_prefix_qualifier", label));
                }
                tasks.push(child(expression, 0));
            }
            // OptionalType is never prefix; RestType is, but gets no qualifier.
            TypeExprKind::OptionalType { expression } | TypeExprKind::RestType { expression } => {
                tasks.push(child(expression, 0));
            }
            TypeExprKind::RecordType { fields } => {
                for (idx, field) in fields.iter().enumerate().rev() {
                    tasks.push(Task::Field {
                        key: &field.key,
                        value: field.value.as_ref(),
                        parent: label,
                        idx: idx as i32,
                    });
                }
            }
            TypeExprKind::ArrayType { elements } | TypeExprKind::UnionType { elements } => {
                push_list(tasks, elements);
            }
            TypeExprKind::FunctionType {
                this,
                is_new,
                params,
                result,
            } => {
                if *is_new {
                    tasks.push(Task::Flag("jsdoc_has_new_parameter", label));
                }
                if let Some(this) = this {
                    tasks.push(child(this, -2));
                }
                if let Some(result) = result {
                    tasks.push(child(result, -1));
                }
                push_list(tasks, params);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::metrics::ExtractionMetrics;
    use crate::extract::textual::TextualExtractor;
    use codeql_js_ast::{Ast, Comment, CommentKind, Position, Text};
    use std::path::Path;
    use std::sync::Arc;

    /// A block comment spanning `source[start..end]`, all on line 1.
    fn block_comment(start: usize, end: usize) -> Comment {
        let pos = |offset: usize| Position::new(1, offset as i32, offset as i32);
        Comment {
            loc: codeql_js_ast::SourceLocation::new(
                Text::in_source(start, end),
                pos(start),
                pos(end),
            ),
            text: Text::in_source(start + 2, end - 2),
            kind: CommentKind::Block,
        }
    }

    #[test]
    fn deep_type_expressions_need_no_stack() {
        // Qualified names are parsed without recursion, so on this small stack the visitor, `pp`
        // and dropping the tree must not recurse per nesting level either.
        let links = 3_000;
        let doc = format!("/** @type {{a{}}} */", ".a".repeat(links));
        let source = format!("{doc}/* not a doc comment */");
        let small_stack = std::thread::Builder::new().stack_size(256 << 10);
        let trap = small_stack
            .spawn(move || {
                let ast = Ast::new(Arc::from(source.as_str()));
                let comments = [
                    block_comment(0, doc.len()),
                    block_comment(doc.len(), source.len()),
                ];
                let mut tw = TrapWriter::in_memory(Arc::default());
                let file = tw.fresh_label();
                let mut lm = LocationManager::new("/a.js".into(), file);
                let mut metrics = ExtractionMetrics::new();
                let path = Path::new("/a.js");
                let mut tx =
                    TextualExtractor::new(&mut tw, &mut lm, &source, false, &mut metrics, path);
                let mut lex = LexicalExtractor::new(&mut tx, &ast, &[], &comments);
                extract(&mut lex).unwrap();
                String::from_utf8(tw.finish().unwrap()).unwrap()
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(trap.matches("\njsdoc(").count(), 1);
        assert_eq!(trap.matches("\njsdoc_type_exprs(").count(), 2 * links + 1);
    }
}
