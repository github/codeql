//! JSON dump of a parse result in the schema of `../DUMP_SCHEMA.md`, for differential tests against
//! the Java extractor's AST. Not used by the extractor itself.

use std::collections::HashMap;
use std::fmt::Write as _;

use crate::literal::{LiteralKind, LiteralValue};
use crate::location::{Position, SourceLocation};
use crate::nodes::{AClass, AFunction};
use crate::parse::ParseResult;
use crate::token::{Comment, Token};
use crate::{Ast, JavaString, JsStr, NodeId, Text};

/// The value of a Java field, as seen by the dump.
#[derive(Clone, Copy)]
pub enum Value<'a> {
    Node(Option<NodeId>),
    Nodes(&'a [NodeId]),
    OptNodes(&'a [Option<NodeId>]),
    Bool(bool),
    Int(i32),
    Ints(&'a [i32]),
    Text(Option<Text>),
    Str(JsStr),
    /// A string-or-null field of static type `Object`, rendered as a tagged value.
    TaggedStr(Option<JsStr>),
    Literal(LiteralValue),
    /// A Java enum constant name or a jcorn token type label.
    Label(&'static str),
    /// A non-node object (`AFunction`, `AClass`) with its simple class name.
    Object(&'static str, &'a dyn Fields),
}

/// The Java fields of a node data struct or non-node object, as `(Java field name, value)` pairs.
pub trait Fields {
    fn fields(&self) -> Vec<(&'static str, Value<'_>)>;
}

impl<T: Fields + ?Sized> Fields for Box<T> {
    fn fields(&self) -> Vec<(&'static str, Value<'_>)> {
        (**self).fields()
    }
}

macro_rules! value_from {
    ($($ty:ty => |$v:ident| $e:expr;)*) => {
        $(impl<'a> From<&'a $ty> for Value<'a> {
            fn from($v: &'a $ty) -> Self {
                $e
            }
        })*
    };
}

value_from! {
    NodeId => |v| Value::Node(Some(*v));
    Option<NodeId> => |v| Value::Node(*v);
    Vec<NodeId> => |v| Value::Nodes(v);
    Vec<Option<NodeId>> => |v| Value::OptNodes(v);
    bool => |v| Value::Bool(*v);
    i32 => |v| Value::Int(*v);
    Vec<i32> => |v| Value::Ints(v);
    Text => |v| Value::Text(Some(*v));
    Option<Text> => |v| Value::Text(*v);
    JsStr => |v| Value::Str(*v);
    LiteralValue => |v| Value::Literal(*v);
    LiteralKind => |v| Value::Label(v.label());
    AFunction => |v| Value::Object("AFunction", v);
    AClass => |v| Value::Object("AClass", v);
}

/// Renders a field of static type `Object` holding a string or `null`.
#[allow(clippy::ref_option)]
pub(crate) fn tagged_str(v: &Option<JsStr>) -> Value<'_> {
    Value::TaggedStr(*v)
}

/// Renders a parse result as a JSON document (see `DUMP_SCHEMA.md`).
pub fn to_json(result: &ParseResult) -> String {
    let mut d = Dumper::new(&result.ast);
    if let Some(root) = result.root {
        d.count_refs(root);
    }
    d.out.push_str("{\"source\":");
    d.string_units(result.ast.source().encode_utf16());
    d.out.push_str(",\"ast\":");
    d.write(Value::Node(result.root));
    d.out.push_str(",\"tokens\":[");
    for (i, token) in result.tokens.iter().enumerate() {
        d.sep(i);
        d.token(token);
    }
    d.out.push_str("],\"comments\":[");
    for (i, comment) in result.comments.iter().enumerate() {
        d.sep(i);
        d.comment(comment);
    }
    d.out.push_str("],\"errors\":[");
    for (i, error) in result.errors.iter().enumerate() {
        d.sep(i);
        d.out.push_str("{\"message\":");
        d.string_units(error.message.utf16_units().into_iter());
        d.out.push_str(",\"position\":");
        d.position(error.position);
        d.out.push('}');
    }
    d.out.push_str("]}");
    d.out
}

/// Pending output of [`Dumper::write`].
enum Work<'a> {
    Str(&'static str),
    /// `,"name":`
    Key(&'static str),
    Value(Value<'a>),
}

/// Schedules the fields of an object, sorted by name.
fn push_fields<'a>(mut fields: Vec<(&'static str, Value<'a>)>, stack: &mut Vec<Work<'a>>) {
    fields.sort_by_key(|(name, _)| *name);
    for (name, value) in fields.into_iter().rev() {
        stack.push(Work::Value(value));
        stack.push(Work::Key(name));
    }
}

/// Writes `[` and schedules the elements of a node list and the closing `]`.
fn push_list(
    nodes: impl DoubleEndedIterator<Item = Option<NodeId>> + ExactSizeIterator,
    out: &mut String,
    stack: &mut Vec<Work<'_>>,
) {
    out.push('[');
    stack.push(Work::Str("]"));
    for (i, n) in nodes.enumerate().rev() {
        stack.push(Work::Value(Value::Node(n)));
        if i > 0 {
            stack.push(Work::Str(","));
        }
    }
}

struct Dumper<'a> {
    ast: &'a Ast,
    out: String,
    /// Number of references to each node reachable from the root.
    refs: HashMap<NodeId, u32>,
    /// `$id`s of the shared nodes rendered so far.
    ids: HashMap<NodeId, usize>,
}

impl<'a> Dumper<'a> {
    fn new(ast: &'a Ast) -> Self {
        Dumper {
            ast,
            out: String::new(),
            refs: HashMap::new(),
            ids: HashMap::new(),
        }
    }

    fn count_refs(&mut self, root: NodeId) {
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let count = self.refs.entry(id).or_insert(0);
            *count += 1;
            if *count > 1 {
                continue;
            }
            let push_value = |v: &Value<'_>, stack: &mut Vec<NodeId>| match *v {
                Value::Node(n) => stack.extend(n),
                Value::Nodes(ns) => stack.extend(ns),
                Value::OptNodes(ns) => stack.extend(ns.iter().flatten()),
                Value::Object(_, obj) => {
                    for (_, v) in obj.fields() {
                        match v {
                            Value::Node(n) => stack.extend(n),
                            Value::Nodes(ns) => stack.extend(ns),
                            Value::OptNodes(ns) => stack.extend(ns.iter().flatten()),
                            _ => {}
                        }
                    }
                }
                _ => {}
            };
            for (_, v) in self.ast.kind(id).fields() {
                push_value(&v, &mut stack);
            }
        }
    }

    fn sep(&mut self, i: usize) {
        if i > 0 {
            self.out.push(',');
        }
    }

    /// Writes a value. Nested values are rendered from an explicit stack, so deep trees do not
    /// overflow the native stack.
    fn write(&mut self, value: Value<'a>) {
        let mut stack = vec![Work::Value(value)];
        while let Some(work) = stack.pop() {
            match work {
                Work::Str(s) => self.out.push_str(s),
                Work::Key(name) => {
                    let _ = write!(self.out, ",\"{name}\":");
                }
                Work::Value(value) => self.value(value, &mut stack),
            }
        }
    }

    fn node(&mut self, id: Option<NodeId>, stack: &mut Vec<Work<'a>>) {
        let Some(id) = id else {
            self.out.push_str("null");
            return;
        };
        if let Some(n) = self.ids.get(&id) {
            let _ = write!(self.out, "{{\"$ref\":{n}}}");
            return;
        }
        let ast = self.ast;
        let ty = ast.node_type(id);
        let _ = write!(
            self.out,
            "{{\"$class\":\"{}\",\"$type\":\"{}\"",
            ty.class_name(),
            ty.java_type()
        );
        if self.refs.get(&id).copied().unwrap_or(0) > 1 {
            let n = self.ids.len();
            self.ids.insert(id, n);
            let _ = write!(self.out, ",\"$id\":{n}");
        }
        self.out.push_str(",\"loc\":");
        self.loc(ast.node_loc(id));
        stack.push(Work::Str("}"));
        push_fields(ast.kind(id).fields(), stack);
    }

    fn value(&mut self, value: Value<'a>, stack: &mut Vec<Work<'a>>) {
        match value {
            Value::Node(n) => self.node(n, stack),
            Value::Nodes(ns) => push_list(ns.iter().map(|n| Some(*n)), &mut self.out, stack),
            Value::OptNodes(ns) => push_list(ns.iter().copied(), &mut self.out, stack),
            Value::Bool(b) => {
                let _ = write!(self.out, "{b}");
            }
            Value::Int(i) => {
                let _ = write!(self.out, "{i}");
            }
            Value::Ints(is) => {
                self.out.push('[');
                for (i, v) in is.iter().enumerate() {
                    self.sep(i);
                    let _ = write!(self.out, "{v}");
                }
                self.out.push(']');
            }
            Value::Text(t) => self.text(t),
            Value::Str(s) => self.js_str(s),
            Value::TaggedStr(None) | Value::Literal(LiteralValue::Null) => {
                self.out.push_str("null");
            }
            Value::TaggedStr(Some(s)) | Value::Literal(LiteralValue::String(s)) => {
                self.out.push_str("{\"String\":");
                self.js_str(s);
                self.out.push('}');
            }
            Value::Literal(LiteralValue::Boolean(b)) => {
                let _ = write!(self.out, "{{\"Boolean\":{b}}}");
            }
            Value::Literal(LiteralValue::Long(l)) => {
                let _ = write!(self.out, "{{\"Long\":\"{l}\"}}");
            }
            Value::Literal(LiteralValue::Double(d)) => {
                // Java's Double.doubleToLongBits, which canonicalises NaN.
                let bits = if d.is_nan() {
                    0x7ff8_0000_0000_0000
                } else {
                    d.to_bits()
                };
                let _ = write!(self.out, "{{\"Double\":\"{bits:016x}\"}}");
            }
            Value::Label(l) => {
                let _ = write!(self.out, "\"{l}\"");
            }
            Value::Object(class, obj) => {
                let _ = write!(self.out, "{{\"$class\":\"{class}\"");
                stack.push(Work::Str("}"));
                push_fields(obj.fields(), stack);
            }
        }
    }

    fn position(&mut self, p: Position) {
        let _ = write!(self.out, "[{},{},{}]", p.line, p.column, p.offset);
    }

    fn loc(&mut self, loc: &SourceLocation) {
        self.out.push_str("{\"start\":");
        self.position(loc.start);
        self.out.push_str(",\"end\":");
        match loc.end {
            Some(end) => self.position(end),
            None => self.out.push_str("null"),
        }
        self.out.push_str(",\"source\":");
        self.text(loc.source);
        self.out.push('}');
    }

    fn token(&mut self, token: &Token) {
        self.out.push_str("{\"loc\":");
        self.loc(&token.loc);
        let _ = write!(
            self.out,
            ",\"type\":\"{}\",\"value\":",
            token.kind.java_name()
        );
        self.text(token.loc.source);
        self.out.push('}');
    }

    fn comment(&mut self, comment: &Comment) {
        self.out.push_str("{\"loc\":");
        self.loc(&comment.loc);
        let _ = write!(
            self.out,
            ",\"kind\":\"{}\",\"text\":",
            comment.kind.java_name()
        );
        self.text(Some(comment.text));
        self.out.push('}');
    }

    fn text(&mut self, t: Option<Text>) {
        match t {
            Some(t) => self.string_units(self.ast.text(t).encode_utf16()),
            None => self.out.push_str("null"),
        }
    }

    fn js_str(&mut self, s: JsStr) {
        match self.ast.js_str(s) {
            JavaString::Str(s) => self.string_units(s.encode_utf16()),
            JavaString::Utf16(units) => self.string_units(units.iter().copied()),
        }
    }

    fn string_units(&mut self, units: impl Iterator<Item = u16>) {
        self.out.push('"');
        for u in units {
            match u {
                0x22 => self.out.push_str("\\\""),
                0x5c => self.out.push_str("\\\\"),
                0x20..=0x7e => self.out.push(char::from(u as u8)),
                _ => {
                    let _ = write!(self.out, "\\u{u:04x}");
                }
            }
        }
        self.out.push('"');
    }
}
