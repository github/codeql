//! `JSDoc` comment model: a port of `com.semmle.js.ast.jsdoc`, itself a Java version of the
//! [Doctrine](https://github.com/Constellation/doctrine) AST format.
//!
//! Unlike the Java model, locations have no character offset or covered source text, which
//! `JSDocExtractor` never reads, and a [`JSDocComment`] does not hold its underlying comment,
//! which the caller owns.

/// A position in a `JSDoc` comment, as computed by the Java `JSDocParser`.
///
/// Port of `com.semmle.js.ast.Position` without the offset. Lines are 1-based and columns 0-based,
/// counted in UTF-16 code units. Both are signed because the Java parser can produce negative
/// columns (and line 0 for some synthesised nodes), which end up in the TRAP unchanged.
// TODO: unify with the `ast` crate's general location types once they exist.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Position {
    pub line: i32,
    pub column: i32,
}

impl Position {
    pub fn new(line: i32, column: i32) -> Self {
        Self { line, column }
    }
}

/// Port of `com.semmle.js.ast.SourceLocation` (start and exclusive end) without the source text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SourceLocation {
    pub start: Position,
    pub end: Position,
}

impl SourceLocation {
    pub fn new(start: Position, end: Position) -> Self {
        Self { start, end }
    }
}

/// Port of `com.semmle.js.ast.jsdoc.JSDocComment`: a parsed `/** ... */` comment.
#[derive(Default)]
pub struct JSDocComment {
    /// The free-text description before the first block tag.
    pub description: String,
    /// The block tags, in source order.
    pub tags: Vec<JSDocTag>,
}

/// Port of `com.semmle.js.ast.jsdoc.JSDocTag`: a block tag such as `@param {T} x desc`.
pub struct JSDocTag {
    pub loc: SourceLocation,
    /// The tag name without `@`, e.g. `param`.
    pub title: String,
    pub description: Option<String>,
    pub name: Option<String>,
    pub type_: Option<JSDocTypeExpression>,
    /// Errors encountered while parsing this tag.
    pub errors: Vec<String>,
}

/// Port of `com.semmle.js.ast.jsdoc.JSDocTypeExpression` and its subclasses.
///
/// Type expressions can nest very deeply, so the tree is dropped and pretty-printed iteratively,
/// and it has no recursive `Clone`, `PartialEq` or `Debug` implementations.
pub struct JSDocTypeExpression {
    pub loc: SourceLocation,
    pub kind: TypeExprKind,
}

/// The kinds of type expressions: one variant per subclass of `JSDocTypeExpression` except
/// `FieldType`, which only occurs in [`TypeExprKind::RecordType`].
pub enum TypeExprKind {
    /// `*`
    AllLiteral,
    /// `null`
    NullLiteral,
    /// `undefined`
    UndefinedLiteral,
    /// `?` on its own.
    NullableLiteral,
    /// `void` as a function result type.
    VoidLiteral,
    Identifier {
        name: String,
    },
    /// `base.name`; `name` is always an [`TypeExprKind::Identifier`].
    QualifiedNameExpression {
        base: Box<JSDocTypeExpression>,
        name: Box<JSDocTypeExpression>,
    },
    /// `expression.<applications>`, `expression<applications>` or `expression[]`.
    TypeApplication {
        expression: Box<JSDocTypeExpression>,
        applications: Vec<JSDocTypeExpression>,
    },
    /// `?expression` (prefix) or `expression?`.
    NullableType {
        expression: Box<JSDocTypeExpression>,
        prefix: bool,
    },
    /// `!expression` (prefix) or `expression!`.
    NonNullableType {
        expression: Box<JSDocTypeExpression>,
        prefix: bool,
    },
    /// `expression=`
    OptionalType {
        expression: Box<JSDocTypeExpression>,
    },
    /// `...expression`
    RestType {
        expression: Box<JSDocTypeExpression>,
    },
    /// `{key: value, ...}`
    RecordType {
        fields: Vec<FieldType>,
    },
    /// `[elements]`
    ArrayType {
        elements: Vec<JSDocTypeExpression>,
    },
    /// `(a|b)` or `a|b`
    UnionType {
        elements: Vec<JSDocTypeExpression>,
    },
    /// `function(this: T, params): result` or `function(new: T, ...)`.
    FunctionType {
        this: Option<Box<JSDocTypeExpression>>,
        is_new: bool,
        params: Vec<JSDocTypeExpression>,
        result: Option<Box<JSDocTypeExpression>>,
    },
    /// A named function parameter `name: expression`.
    ParameterType {
        name: String,
        expression: Box<JSDocTypeExpression>,
    },
}

/// Port of `com.semmle.js.ast.jsdoc.FieldType`: a field of a record type.
pub struct FieldType {
    pub loc: SourceLocation,
    pub key: String,
    pub value: Option<JSDocTypeExpression>,
}

impl FieldType {
    /// Port of `com.semmle.js.ast.jsdoc.FieldType#pp`.
    pub fn pp(&self) -> String {
        let mut out = String::new();
        pp(vec![Pp::Field(self)], &mut out);
        out
    }
}

impl JSDocTypeExpression {
    pub fn new(loc: SourceLocation, kind: TypeExprKind) -> Self {
        Self { loc, kind }
    }

    /// The Java class name of this node (`JSDocTypeExpression#getType`), e.g. `"UnionType"`.
    pub fn type_name(&self) -> &'static str {
        match self.kind {
            TypeExprKind::AllLiteral => "AllLiteral",
            TypeExprKind::NullLiteral => "NullLiteral",
            TypeExprKind::UndefinedLiteral => "UndefinedLiteral",
            TypeExprKind::NullableLiteral => "NullableLiteral",
            TypeExprKind::VoidLiteral => "VoidLiteral",
            TypeExprKind::Identifier { .. } => "Identifier",
            TypeExprKind::QualifiedNameExpression { .. } => "QualifiedNameExpression",
            TypeExprKind::TypeApplication { .. } => "TypeApplication",
            TypeExprKind::NullableType { .. } => "NullableType",
            TypeExprKind::NonNullableType { .. } => "NonNullableType",
            TypeExprKind::OptionalType { .. } => "OptionalType",
            TypeExprKind::RestType { .. } => "RestType",
            TypeExprKind::RecordType { .. } => "RecordType",
            TypeExprKind::ArrayType { .. } => "ArrayType",
            TypeExprKind::UnionType { .. } => "UnionType",
            TypeExprKind::FunctionType { .. } => "FunctionType",
            TypeExprKind::ParameterType { .. } => "ParameterType",
        }
    }

    /// A pretty-printed representation of the type.
    ///
    /// Port of `com.semmle.js.ast.jsdoc.JSDocTypeExpression#pp` and its overrides.
    pub fn pp(&self) -> String {
        let mut out = String::new();
        pp(vec![Pp::Type(self)], &mut out);
        out
    }

    /// Moves the direct children out of this expression, leaving a leaf behind.
    fn take_children(&mut self, children: &mut Vec<JSDocTypeExpression>) {
        match std::mem::replace(&mut self.kind, TypeExprKind::AllLiteral) {
            TypeExprKind::AllLiteral
            | TypeExprKind::NullLiteral
            | TypeExprKind::UndefinedLiteral
            | TypeExprKind::NullableLiteral
            | TypeExprKind::VoidLiteral
            | TypeExprKind::Identifier { .. } => {}
            TypeExprKind::QualifiedNameExpression { base, name } => {
                children.push(*base);
                children.push(*name);
            }
            TypeExprKind::TypeApplication {
                expression,
                applications,
            } => {
                children.push(*expression);
                children.extend(applications);
            }
            TypeExprKind::NullableType { expression, .. }
            | TypeExprKind::NonNullableType { expression, .. }
            | TypeExprKind::OptionalType { expression }
            | TypeExprKind::RestType { expression }
            | TypeExprKind::ParameterType { expression, .. } => children.push(*expression),
            TypeExprKind::RecordType { fields } => {
                children.extend(fields.into_iter().filter_map(|f| f.value));
            }
            TypeExprKind::ArrayType { elements } | TypeExprKind::UnionType { elements } => {
                children.extend(elements);
            }
            TypeExprKind::FunctionType {
                this,
                params,
                result,
                ..
            } => {
                children.extend(this.map(|t| *t));
                children.extend(params);
                children.extend(result.map(|t| *t));
            }
        }
    }
}

impl Drop for JSDocTypeExpression {
    fn drop(&mut self) {
        let mut pending = Vec::new();
        self.take_children(&mut pending);
        while let Some(mut node) = pending.pop() {
            node.take_children(&mut pending);
        }
    }
}

/// Pending work of [`pp`].
#[derive(Clone, Copy)]
enum Pp<'a> {
    Type(&'a JSDocTypeExpression),
    Field(&'a FieldType),
    Str(&'a str),
    /// Port of the separator logic of `CompoundType#pp(String)` and `FunctionType#pp`: `sep` is
    /// only written if the output has grown beyond `start`.
    SepIfGrown {
        start: usize,
        sep: &'static str,
    },
}

/// Appends the pretty-printed `items` to `out`, without recursion.
fn pp(mut items: Vec<Pp<'_>>, out: &mut String) {
    items.reverse();
    // Pending items are popped in output order, so they are pushed in reverse.
    while let Some(item) = items.pop() {
        match item {
            Pp::Str(s) => out.push_str(s),
            Pp::SepIfGrown { start, sep } => {
                if out.len() > start {
                    out.push_str(sep);
                }
            }
            // Port of com.semmle.js.ast.jsdoc.FieldType#pp
            Pp::Field(field) => {
                out.push_str(&field.key);
                if let Some(value) = &field.value {
                    out.push_str(": ");
                    items.push(Pp::Type(value));
                }
            }
            Pp::Type(ty) => match &ty.kind {
                TypeExprKind::AllLiteral => out.push('*'),
                TypeExprKind::NullLiteral => out.push_str("null"),
                TypeExprKind::UndefinedLiteral => out.push_str("undefined"),
                TypeExprKind::NullableLiteral => out.push('?'),
                TypeExprKind::VoidLiteral => out.push_str("void"),
                TypeExprKind::Identifier { name } => out.push_str(name),
                TypeExprKind::QualifiedNameExpression { base, name } => {
                    items.extend([Pp::Type(name), Pp::Str("."), Pp::Type(base)]);
                }
                // Port of com.semmle.js.ast.jsdoc.TypeApplication#pp
                TypeExprKind::TypeApplication {
                    expression,
                    applications,
                } => {
                    items.push(Pp::Str(">"));
                    push_separated(&mut items, applications.iter().map(Pp::Type), Pp::Str(", "));
                    items.extend([Pp::Str(".<"), Pp::Type(expression)]);
                }
                // Port of com.semmle.js.ast.jsdoc.UnaryTypeConstructor#pp
                TypeExprKind::NullableType { expression, prefix } => {
                    push_unary(&mut items, "?", expression, *prefix);
                }
                TypeExprKind::NonNullableType { expression, prefix } => {
                    push_unary(&mut items, "!", expression, *prefix);
                }
                TypeExprKind::OptionalType { expression } => {
                    push_unary(&mut items, "=", expression, false);
                }
                TypeExprKind::RestType { expression } => {
                    push_unary(&mut items, "...", expression, true);
                }
                // Port of com.semmle.js.ast.jsdoc.RecordType#pp
                TypeExprKind::RecordType { fields } => {
                    out.push('{');
                    items.push(Pp::Str("}"));
                    push_separated(&mut items, fields.iter().map(Pp::Field), Pp::Str(", "));
                }
                // Port of com.semmle.js.ast.jsdoc.ArrayType#pp and CompoundType#pp(String)
                TypeExprKind::ArrayType { elements } => {
                    out.push('[');
                    items.push(Pp::Str("]"));
                    push_compound(&mut items, elements, out.len(), ", ");
                }
                // Port of com.semmle.js.ast.jsdoc.UnionType#pp and CompoundType#pp(String)
                TypeExprKind::UnionType { elements } => {
                    out.push('(');
                    items.push(Pp::Str(")"));
                    push_compound(&mut items, elements, out.len(), "|");
                }
                // Port of com.semmle.js.ast.jsdoc.FunctionType#pp
                TypeExprKind::FunctionType {
                    this,
                    is_new,
                    params,
                    result,
                } => {
                    out.push_str("function (");
                    if let Some(result) = result {
                        items.extend([Pp::Type(result), Pp::Str(": ")]);
                    }
                    items.push(Pp::Str(")"));
                    // Java separates parameters once anything follows "function (".
                    let sep = Pp::SepIfGrown {
                        start: out.len(),
                        sep: ", ",
                    };
                    for param in params.iter().rev() {
                        items.extend([Pp::Type(param), sep]);
                    }
                    if let Some(this) = this {
                        items.extend([
                            Pp::Type(this),
                            Pp::Str(if *is_new { "new: " } else { "this: " }),
                        ]);
                    }
                }
                TypeExprKind::ParameterType { name, expression } => {
                    out.push_str(name);
                    out.push_str(": ");
                    items.push(Pp::Type(expression));
                }
            },
        }
    }
}

/// Schedules `elements` with `sep` between them.
fn push_separated<'a>(
    items: &mut Vec<Pp<'a>>,
    elements: impl DoubleEndedIterator<Item = Pp<'a>> + ExactSizeIterator,
    sep: Pp<'a>,
) {
    for (i, element) in elements.enumerate().rev() {
        items.push(element);
        if i > 0 {
            items.push(sep);
        }
    }
}

/// Schedules the elements of a compound type that starts at output length `start`: Java's
/// `CompoundType#pp(String)` adds the separator before each element once the output is non-empty.
fn push_compound<'a>(
    items: &mut Vec<Pp<'a>>,
    elements: &'a [JSDocTypeExpression],
    start: usize,
    sep: &'static str,
) {
    for element in elements.iter().rev() {
        items.extend([Pp::Type(element), Pp::SepIfGrown { start, sep }]);
    }
}

// Port of com.semmle.js.ast.jsdoc.UnaryTypeConstructor#pp
fn push_unary<'a>(
    items: &mut Vec<Pp<'a>>,
    operator: &'static str,
    expression: &'a JSDocTypeExpression,
    prefix: bool,
) {
    if prefix {
        items.extend([Pp::Type(expression), Pp::Str(operator)]);
    } else {
        items.extend([Pp::Str(operator), Pp::Type(expression)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(name: &str) -> JSDocTypeExpression {
        let kind = TypeExprKind::Identifier {
            name: name.to_owned(),
        };
        JSDocTypeExpression::new(SourceLocation::default(), kind)
    }

    #[test]
    fn pp_matches_java() {
        let ty = |kind| JSDocTypeExpression::new(SourceLocation::default(), kind);
        let union = ty(TypeExprKind::UnionType {
            elements: vec![leaf("a"), leaf("b")],
        });
        let function = ty(TypeExprKind::FunctionType {
            this: Some(Box::new(leaf("T"))),
            is_new: true,
            params: vec![
                union,
                ty(TypeExprKind::RestType {
                    expression: Box::new(leaf("c")),
                }),
            ],
            result: Some(Box::new(ty(TypeExprKind::VoidLiteral))),
        });
        let record = ty(TypeExprKind::RecordType {
            fields: vec![
                FieldType {
                    loc: SourceLocation::default(),
                    key: "k".to_owned(),
                    value: Some(function),
                },
                FieldType {
                    loc: SourceLocation::default(),
                    key: "l".to_owned(),
                    value: None,
                },
            ],
        });
        let application = ty(TypeExprKind::TypeApplication {
            expression: Box::new(leaf("Array")),
            applications: vec![
                record,
                ty(TypeExprKind::NullableType {
                    expression: Box::new(leaf("x")),
                    prefix: false,
                }),
            ],
        });
        assert_eq!(
            application.pp(),
            "Array.<{k: function (new: T, (a|b), ...c): void, l}, x?>"
        );
        let empty_name = ty(TypeExprKind::ArrayType {
            elements: vec![leaf(""), leaf("y")],
        });
        // Java only separates elements once the output is non-empty.
        assert_eq!(empty_name.pp(), "[y]");
    }

    #[test]
    fn deep_trees_need_no_stack() {
        // Far deeper than any parser produces; this runs on the default test thread stack.
        let mut ty = leaf("x");
        for _ in 0..1_000_000 {
            ty = JSDocTypeExpression::new(
                SourceLocation::default(),
                TypeExprKind::NonNullableType {
                    expression: Box::new(ty),
                    prefix: true,
                },
            );
        }
        assert_eq!(ty.pp().len(), 1_000_001);
        drop(ty);
    }
}
