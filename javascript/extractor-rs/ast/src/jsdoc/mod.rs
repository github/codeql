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
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JSDocComment {
    /// The free-text description before the first block tag.
    pub description: String,
    /// The block tags, in source order.
    pub tags: Vec<JSDocTag>,
}

/// Port of `com.semmle.js.ast.jsdoc.JSDocTag`: a block tag such as `@param {T} x desc`.
#[derive(Clone, Debug, PartialEq)]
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
#[derive(Clone, Debug, PartialEq)]
pub struct JSDocTypeExpression {
    pub loc: SourceLocation,
    pub kind: TypeExprKind,
}

/// The kinds of type expressions: one variant per subclass of `JSDocTypeExpression` except
/// `FieldType`, which only occurs in [`TypeExprKind::RecordType`].
#[derive(Clone, Debug, PartialEq)]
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
#[derive(Clone, Debug, PartialEq)]
pub struct FieldType {
    pub loc: SourceLocation,
    pub key: String,
    pub value: Option<JSDocTypeExpression>,
}

impl FieldType {
    /// Port of `com.semmle.js.ast.jsdoc.FieldType#pp`.
    pub fn pp(&self) -> String {
        let mut out = String::new();
        self.pp_into(&mut out);
        out
    }

    fn pp_into(&self, out: &mut String) {
        out.push_str(&self.key);
        if let Some(value) = &self.value {
            out.push_str(": ");
            value.pp_into(out);
        }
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
        self.pp_into(&mut out);
        out
    }

    fn pp_into(&self, out: &mut String) {
        match &self.kind {
            TypeExprKind::AllLiteral => out.push('*'),
            TypeExprKind::NullLiteral => out.push_str("null"),
            TypeExprKind::UndefinedLiteral => out.push_str("undefined"),
            TypeExprKind::NullableLiteral => out.push('?'),
            TypeExprKind::VoidLiteral => out.push_str("void"),
            TypeExprKind::Identifier { name } => out.push_str(name),
            TypeExprKind::QualifiedNameExpression { base, name } => {
                base.pp_into(out);
                out.push('.');
                name.pp_into(out);
            }
            // Port of com.semmle.js.ast.jsdoc.TypeApplication#pp
            TypeExprKind::TypeApplication {
                expression,
                applications,
            } => {
                expression.pp_into(out);
                out.push_str(".<");
                for (i, application) in applications.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    application.pp_into(out);
                }
                out.push('>');
            }
            TypeExprKind::NullableType { expression, prefix } => {
                pp_unary("?", expression, *prefix, out);
            }
            TypeExprKind::NonNullableType { expression, prefix } => {
                pp_unary("!", expression, *prefix, out);
            }
            TypeExprKind::OptionalType { expression } => pp_unary("=", expression, false, out),
            TypeExprKind::RestType { expression } => pp_unary("...", expression, true, out),
            // Port of com.semmle.js.ast.jsdoc.RecordType#pp
            TypeExprKind::RecordType { fields } => {
                out.push('{');
                for (i, field) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    field.pp_into(out);
                }
                out.push('}');
            }
            TypeExprKind::ArrayType { elements } => {
                out.push('[');
                pp_compound(elements, ", ", out);
                out.push(']');
            }
            TypeExprKind::UnionType { elements } => {
                out.push('(');
                pp_compound(elements, "|", out);
                out.push(')');
            }
            // Port of com.semmle.js.ast.jsdoc.FunctionType#pp
            TypeExprKind::FunctionType {
                this,
                is_new,
                params,
                result,
            } => {
                out.push_str("function (");
                let params_start = out.len();
                if let Some(this) = this {
                    out.push_str(if *is_new { "new: " } else { "this: " });
                    this.pp_into(out);
                }
                for param in params {
                    // Java adds the separator once anything follows "function (".
                    if out.len() > params_start {
                        out.push_str(", ");
                    }
                    param.pp_into(out);
                }
                out.push(')');
                if let Some(result) = result {
                    out.push_str(": ");
                    result.pp_into(out);
                }
            }
            TypeExprKind::ParameterType { name, expression } => {
                out.push_str(name);
                out.push_str(": ");
                expression.pp_into(out);
            }
        }
    }
}

// Port of com.semmle.js.ast.jsdoc.CompoundType#pp(String): the separator is only added once the
// output is non-empty.
fn pp_compound(elements: &[JSDocTypeExpression], sep: &str, out: &mut String) {
    let start = out.len();
    for element in elements {
        if out.len() > start {
            out.push_str(sep);
        }
        element.pp_into(out);
    }
}

// Port of com.semmle.js.ast.jsdoc.UnaryTypeConstructor#pp
fn pp_unary(operator: &str, expression: &JSDocTypeExpression, prefix: bool, out: &mut String) {
    if prefix {
        out.push_str(operator);
        expression.pp_into(out);
    } else {
        expression.pp_into(out);
        out.push_str(operator);
    }
}
