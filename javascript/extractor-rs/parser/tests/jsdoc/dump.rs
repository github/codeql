//! JSON dump of parsed `JSDoc` comments in the format of the Java differential harness.

use codeql_js_ast::Span;
use codeql_js_ast::jsdoc::{JSDocComment, JSDocTypeExpression, TypeExprKind};
use codeql_js_parser::jsdoc::Error;
use serde_json::{Value, json};

pub fn dump(result: &Result<JSDocComment, Error>) -> Value {
    let doc = match result {
        Err(e) => return json!({"crash": e.to_string()}),
        Ok(doc) => doc,
    };
    let tags: Vec<_> = doc
        .tags
        .iter()
        .map(|t| {
            json!({
                "title": t.title,
                "loc": loc(t.loc),
                "description": t.description,
                "name": t.name,
                "errors": t.errors,
                "type": t.type_.as_ref().map(ty),
            })
        })
        .collect();
    json!({"description": doc.description, "tags": tags})
}

fn loc(l: Span) -> Value {
    json!([l.start.line, l.start.column, l.end.line, l.end.column])
}

fn list(l: &[JSDocTypeExpression]) -> Vec<Value> {
    l.iter().map(ty).collect()
}

fn ty(t: &JSDocTypeExpression) -> Value {
    let mut v = match &t.kind {
        TypeExprKind::AllLiteral
        | TypeExprKind::NullLiteral
        | TypeExprKind::UndefinedLiteral
        | TypeExprKind::NullableLiteral
        | TypeExprKind::VoidLiteral => json!({}),
        TypeExprKind::Identifier { name } => json!({"name": name}),
        TypeExprKind::QualifiedNameExpression { base, name } => {
            json!({"base": ty(base), "nameNode": ty(name)})
        }
        TypeExprKind::TypeApplication {
            expression,
            applications,
        } => json!({"expression": ty(expression), "applications": list(applications)}),
        TypeExprKind::NullableType { expression, prefix }
        | TypeExprKind::NonNullableType { expression, prefix } => {
            json!({"prefix": prefix, "expression": ty(expression)})
        }
        TypeExprKind::OptionalType { expression } => {
            json!({"prefix": false, "expression": ty(expression)})
        }
        TypeExprKind::RestType { expression } => {
            json!({"prefix": true, "expression": ty(expression)})
        }
        TypeExprKind::RecordType { fields } => {
            let fields: Vec<_> = fields
                .iter()
                .map(|f| {
                    json!({
                        "key": f.key,
                        "loc": loc(f.loc),
                        "pp": f.pp(),
                        "value": f.value.as_ref().map(ty),
                    })
                })
                .collect();
            json!({"fields": fields})
        }
        TypeExprKind::ArrayType { elements } | TypeExprKind::UnionType { elements } => {
            json!({"elements": list(elements)})
        }
        TypeExprKind::FunctionType {
            this,
            is_new,
            params,
            result,
        } => json!({
            "this": this.as_deref().map(ty),
            "new": is_new,
            "params": list(params),
            "result": result.as_deref().map(ty),
        }),
        TypeExprKind::ParameterType { name, expression } => {
            json!({"name": name, "expression": ty(expression)})
        }
    };
    v["kind"] = t.kind.type_name().into();
    v["loc"] = loc(t.loc);
    v["pp"] = t.pp().into();
    v
}
