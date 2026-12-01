use std::cell::RefCell;

use crate::dump::to_json;
use crate::load::load;
use crate::visitor::{Visitor, accept, super_literal};
use crate::*;

/// `x = {a}` as jcorn builds it: the shorthand property gets the same node as key and raw value.
pub(crate) fn shorthand_program(share_key: bool) -> ParseResult {
    let mut ast = Ast::new("x = {a}".into());
    let pos = |c| Position::new(1, c, c);
    let loc = |ast: &mut Ast, s, e| {
        ast.alloc_loc(SourceLocation::new(
            Text::in_source(s, e),
            pos(s as i32),
            pos(e as i32),
        ))
    };
    let ident = |ast: &mut Ast, s: usize| {
        let l = loc(ast, s, s + 1);
        ast.alloc(
            l,
            NodeKind::Identifier(Identifier {
                name: Text::in_source(s, s + 1).into(),
            }),
        )
    };
    let x = ident(&mut ast, 0);
    let key = ident(&mut ast, 5);
    let raw_value = if share_key { key } else { ident(&mut ast, 5) };
    let prop = ast.make_property(Some(key), Some(raw_value), PropertyKind::Init, false, false);
    let prop_loc = loc(&mut ast, 5, 6);
    let prop = ast.alloc(prop_loc, NodeKind::Property(Box::new(prop)));
    let obj_loc = loc(&mut ast, 4, 7);
    let obj = ast.alloc(
        obj_loc,
        NodeKind::ObjectExpression(ObjectExpression {
            properties: vec![prop],
        }),
    );
    let op = ast.alloc_text("=");
    let assign_loc = loc(&mut ast, 0, 7);
    let assign = ast.alloc(
        assign_loc,
        NodeKind::AssignmentExpression(ABinaryExpression {
            operator: op,
            left: x,
            right: obj,
        }),
    );
    let stmt_loc = loc(&mut ast, 0, 7);
    let stmt = ast.alloc(
        stmt_loc,
        NodeKind::ExpressionStatement(ExpressionStatement {
            expression: Some(assign),
        }),
    );
    let script = ast.alloc_text("script");
    let program_loc = loc(&mut ast, 0, 7);
    let root = ast.alloc(
        program_loc,
        NodeKind::Program(Box::new(Program {
            body: vec![stmt],
            source_type: Some(script),
        })),
    );
    ParseResult {
        ast,
        root: Some(root),
        tokens: Vec::new(),
        comments: Vec::new(),
        errors: Vec::new(),
    }
}

fn ident(ast: &mut Ast) -> NodeId {
    let name = ast.alloc_text("p");
    ast.alloc_at(
        SourceLocation::default(),
        NodeKind::Identifier(Identifier { name: name.into() }),
    )
}

#[test]
fn node_size_stays_small() {
    // Every node pays for the largest unboxed variant; box rare large classes to keep it so.
    assert!(size_of::<Node>() <= 48, "{}", size_of::<Node>());
}

#[test]
fn shorthand_property_copies_shared_key() {
    let result = shorthand_program(true);
    let ast = &result.ast;
    let prop = ast
        .node_ids()
        .find(|&id| ast.node_type(id) == NodeType::Property)
        .unwrap();
    let p = ast.get::<Property>(prop).unwrap();
    // Java: key == rawValue, but value is a NodeCopier copy with an equal, separate location.
    assert_eq!(p.key, p.raw_value);
    assert_ne!(p.key, p.value);
    let (key, value) = (p.key.unwrap(), p.value.unwrap());
    assert_ne!(ast.node(key).loc, ast.node(value).loc);
    assert_eq!(ast.node_loc(key), ast.node_loc(value));
    assert!(p.is_shorthand(ast));
    assert_eq!(
        ast.js_str(ast.get::<Identifier>(value).unwrap().name),
        ast.js_str(ast.get::<Identifier>(key).unwrap().name)
    );

    // The TypeScript converter converts the name twice: nothing is copied.
    let result = shorthand_program(false);
    let ast = &result.ast;
    let prop = ast
        .node_ids()
        .find(|&id| ast.node_type(id) == NodeType::Property)
        .unwrap();
    let p = ast.get::<Property>(prop).unwrap();
    assert_ne!(p.key, p.raw_value);
    assert_eq!(p.value, p.raw_value);
}

#[test]
fn property_with_default_copies_shared_key() {
    // `{a = 1}` in a pattern: the raw value is `a = 1`, whose left operand is the key itself.
    let mut ast = Ast::new("({a = 1} = o)".into());
    let key = ident(&mut ast);
    let one_loc = ast.alloc_loc(SourceLocation::at(Position::new(1, 6, 6)));
    let one = ast.make_literal(one_loc, LiteralKind::Num, LiteralValue::Double(1.0));
    let one = ast.alloc(one_loc, NodeKind::Literal(one));
    let eq = ast.alloc_text("=");
    let ap_loc = ast.alloc_loc(SourceLocation::at(Position::new(1, 2, 2)));
    let ap = ast.alloc(
        ap_loc,
        NodeKind::AssignmentPattern(ABinaryExpression {
            operator: eq,
            left: key,
            right: one,
        }),
    );
    let p = ast.make_property(Some(key), Some(ap), PropertyKind::Init, false, false);
    let raw = p.raw_value.unwrap();
    assert_ne!(
        raw, ap,
        "a new AssignmentPattern replaces the one sharing the key"
    );
    assert_eq!(ast.node(raw).loc, ap_loc, "and shares its location object");
    let new_ap = ast.get::<ABinaryExpression>(raw).unwrap();
    assert_eq!(p.value, Some(new_ap.left));
    assert_ne!(new_ap.left, key);
    assert_eq!(p.default_value, Some(one));
    assert!(matches!(
        ast.get::<Literal>(one).unwrap().value,
        LiteralValue::Long(1)
    ));
}

#[test]
fn shared_location_objects_change_together() {
    // jcorn finishes `"x" as y`'s imported name and the specifier through one location object.
    let mut ast = Ast::new("import { \"x\" as y } from \"m\"".into());
    let loc = ast.alloc_loc(SourceLocation::at(Position::new(1, 9, 9)));
    let name = ast.alloc_text("x");
    let imported = ast.alloc(loc, NodeKind::Identifier(Identifier { name: name.into() }));
    let spec = ast.make_import_specifier(Some(imported), None, false);
    let spec = ast.alloc(loc, NodeKind::ImportSpecifier(spec));
    ast.node_loc_mut(spec).end = Some(Position::new(1, 17, 17));
    ast.node_loc_mut(spec).source = Some(Text::in_source(9, 17));
    assert_eq!(
        ast.text(ast.node_loc(imported).source.unwrap()),
        "\"x\" as y"
    );
}

#[test]
fn specifiers_copy_shared_names() {
    let mut ast = Ast::new("import { a } from 'm'".into());
    let a = ident(&mut ast);
    let spec = ast.make_import_specifier(Some(a), Some(a), false);
    assert_eq!(spec.imported, Some(a));
    assert!(spec.local.is_some() && spec.local != Some(a));
    let spec = ast.make_export_specifier(Some(a), Some(a));
    assert_eq!(spec.local, Some(a));
    assert!(spec.exported.is_some() && spec.exported != Some(a));
    let spec = ImportSpecifier {
        imported: None,
        local: Some(a),
        is_type_only: false,
    };
    let id = ast.alloc_at(
        SourceLocation::default(),
        NodeKind::ImportDefaultSpecifier(spec),
    );
    // Data shared by a class family is readable from every class of the family.
    assert_eq!(ast.get::<ImportSpecifier>(id).unwrap().local, Some(a));
    assert!(ast.get::<ExportSpecifier>(id).is_none());
    assert!(ast.node_type(id).is(NodeClass::ImportSpecifier));
    assert!(ast.node_type(id).is(NodeClass::Expression));
}

#[test]
fn function_parameters_are_split() {
    let mut ast = Ast::new("function f(a, ((b)), c = 1, ...d) {}".into());
    let (a, b, c, d) = (
        ident(&mut ast),
        ident(&mut ast),
        ident(&mut ast),
        ident(&mut ast),
    );
    let paren = |ast: &mut Ast, e| {
        ast.alloc_at(
            SourceLocation::default(),
            NodeKind::ParenthesizedExpression(ParenthesizedExpression {
                expression: Some(e),
            }),
        )
    };
    let paren_b = paren(&mut ast, b);
    let paren_paren_b = paren(&mut ast, paren_b);
    let one_loc = ast.alloc_loc(SourceLocation::default());
    let one = ast.make_literal(one_loc, LiteralKind::Num, LiteralValue::Double(1.0));
    let one = ast.alloc(one_loc, NodeKind::Literal(one));
    let eq = ast.alloc_text("=");
    let c_default = ast.alloc_at(
        SourceLocation::default(),
        NodeKind::AssignmentPattern(ABinaryExpression {
            operator: eq,
            left: c,
            right: one,
        }),
    );
    let rest = ast.alloc_at(
        SourceLocation::default(),
        NodeKind::RestElement(RestElement { argument: Some(d) }),
    );
    let func = ast.make_function(vec![a, paren_paren_b, c_default, rest]);
    assert_eq!(func.params, vec![a, b, c]);
    assert_eq!(func.defaults, vec![None, None, Some(one)]);
    assert_eq!(func.rest, Some(d));
    assert_eq!(func.all_params, vec![a, b, c, d]);
    assert_eq!(func.raw_params, vec![a, paren_paren_b, c_default, rest]);
    assert_eq!(func.default(2), Some(one));
    assert_eq!(func.default(7), None);
}

#[test]
fn patterns_split_rest_and_defaults() {
    let mut ast = Ast::new("".into());
    let (a, b, r) = (ident(&mut ast), ident(&mut ast), ident(&mut ast));
    let eq = ast.alloc_text("=");
    let b_default = ast.alloc_at(
        SourceLocation::default(),
        NodeKind::AssignmentPattern(ABinaryExpression {
            operator: eq,
            left: b,
            right: a,
        }),
    );
    let rest = ast.alloc_at(
        SourceLocation::default(),
        NodeKind::RestElement(RestElement { argument: Some(r) }),
    );
    let pattern = ast.make_array_pattern(vec![Some(a), None, Some(b_default), Some(rest)]);
    assert_eq!(pattern.elements, vec![Some(a), None, Some(b)]);
    assert_eq!(pattern.defaults, vec![None, None, Some(a)]);
    assert_eq!(pattern.rest_pattern, Some(r));

    let prop = ast.make_property(Some(a), Some(b), PropertyKind::Init, false, false);
    let prop = ast.alloc_at(
        SourceLocation::default(),
        NodeKind::Property(Box::new(prop)),
    );
    let rest_prop = ast.make_property(None, Some(rest), PropertyKind::Init, false, false);
    let rest_prop = ast.alloc_at(
        SourceLocation::default(),
        NodeKind::Property(Box::new(rest_prop)),
    );
    let pattern = ast.make_object_pattern(vec![prop, rest_prop]);
    assert_eq!(pattern.properties, vec![prop]);
    assert_eq!(pattern.raw_properties, vec![prop, rest_prop]);
    assert_eq!(pattern.rest_pattern, Some(r));

    let for_in = ast.make_enhanced_for(Some(b_default), Some(a), None);
    assert_eq!((for_in.left, for_in.default_value), (Some(b), Some(a)));
}

#[test]
fn template_children_skip_empty_quasis() {
    // `${a}x${b}`: the quasis are "", "x" and "".
    let mut ast = Ast::new("`${a}x${b}`".into());
    let at = |ast: &mut Ast, col: i32, kind: NodeKind| {
        ast.alloc_at(SourceLocation::at(Position::new(1, col, col)), kind)
    };
    let quasi = |ast: &mut Ast, raw: &str| {
        let raw = ast.alloc_text(raw);
        NodeKind::TemplateElement(TemplateElement {
            cooked: Some(raw.into()),
            raw,
            tail: false,
        })
    };
    let q0 = quasi(&mut ast, "");
    let q0 = at(&mut ast, 1, q0);
    let a = at(&mut ast, 3, NodeKind::Super(Super));
    let q1 = quasi(&mut ast, "x");
    let q1 = at(&mut ast, 5, q1);
    let b = at(&mut ast, 8, NodeKind::Super(Super));
    let q2 = quasi(&mut ast, "");
    let q2 = at(&mut ast, 10, q2);
    let t = ast.make_template_literal(vec![a, b], vec![q0, q1, q2]);
    assert_eq!(t.children, vec![a, q1, b]);
    let t = ast.make_try_statement(None, Some(q0), vec![q1, q2], None);
    assert_eq!(t.all_handlers, vec![q1, q2, q0]);
}

#[test]
fn literal_values_follow_java() {
    let mut ast = Ast::new("x".into());
    let loc = ast.alloc_loc(SourceLocation::new(
        Text::in_source(0, 1),
        Position::default(),
        Position::default(),
    ));
    let lit = |ast: &Ast, kind, value| ast.make_literal(loc, kind, value);
    let cases = [
        (LiteralValue::Double(1e-4), "1.0E-4", true),
        (LiteralValue::Double(0.5), "0.5", true),
        (LiteralValue::Double(f64::NAN), "NaN", true),
        // Outside the long range, so it stays a double; `intValue()` saturates.
        (LiteralValue::Double(1e20), "1.0E20", false),
        (LiteralValue::Double(4_294_967_296.0), "4294967296", true),
        (LiteralValue::Double(1.0), "1", false),
        (LiteralValue::Null, "null", true),
        (LiteralValue::Boolean(false), "false", true),
        (LiteralValue::Boolean(true), "true", false),
    ];
    for (value, string, falsy) in cases {
        let l = lit(&ast, LiteralKind::Num, value);
        assert_eq!(l.string_value(&ast).unwrap(), string, "{value:?}");
        assert_eq!(l.is_falsy(&ast), falsy, "{value:?}");
    }
    let empty = ast.alloc_text("");
    assert!(
        lit(
            &ast,
            LiteralKind::String,
            LiteralValue::String(empty.into())
        )
        .is_falsy(&ast)
    );
    let lone = ast.alloc_utf16(&[0xD800]);
    let l = lit(&ast, LiteralKind::String, LiteralValue::String(lone));
    assert_eq!(l.string_value(&ast).unwrap().utf16_units(), [0xD800]);
    assert_eq!(ast.text(l.raw.unwrap()), "x");
    let re = lit(
        &ast,
        LiteralKind::Regexp,
        LiteralValue::String(empty.into()),
    );
    assert_eq!(re.string_value(&ast).unwrap(), "x");
    assert!(!re.is_falsy(&ast));
}

#[test]
fn jsx_classes_report_superclass_type() {
    assert_eq!(NodeType::JSXIdentifier.java_type(), "Identifier");
    assert_eq!(NodeType::JSXIdentifier.class_name(), "JSXIdentifier");
    assert_eq!(NodeType::JSXThisExpr.java_type(), "ThisExpression");
    assert!(NodeType::JSXIdentifier.is(NodeClass::Identifier));
    assert!(NodeType::JSXIdentifier.is(NodeClass::IJSXName));
    assert!(!NodeType::Identifier.is(NodeClass::IJSXName));
    assert!(NodeType::ForOfStatement.is(NodeClass::Loop));
    assert!(!NodeType::Property.is(NodeClass::Expression));
}

/// Records the `visit_*` methods called, in order.
struct Recorder {
    calls: RefCell<Vec<&'static str>>,
    override_literal: bool,
}

impl Recorder {
    fn run(ast: &Ast, id: NodeId, override_literal: bool) -> Vec<&'static str> {
        let mut r = Recorder {
            calls: RefCell::new(Vec::new()),
            override_literal,
        };
        accept(&mut r, ast, id, ());
        r.calls.into_inner()
    }

    fn record(&self, call: &'static str) {
        self.calls.borrow_mut().push(call);
    }
}

impl<'a> Visitor<'a, (), ()> for Recorder {
    fn visit_node(&mut self, _: &'a Ast, _: NodeId, (): ()) {
        self.record("node");
    }

    fn visit_expression(&mut self, ast: &'a Ast, id: NodeId, (): ()) {
        self.record("expression");
        visitor::super_expression(self, ast, id, ());
    }

    fn visit_statement(&mut self, ast: &'a Ast, id: NodeId, (): ()) {
        self.record("statement");
        visitor::super_statement(self, ast, id, ());
    }

    fn visit_loop(&mut self, ast: &'a Ast, id: NodeId, (): ()) {
        self.record("loop");
        visitor::super_loop(self, ast, id, ());
    }

    fn visit_function(&mut self, ast: &'a Ast, id: NodeId, (): ()) {
        self.record("function");
        visitor::super_function(self, ast, id, ());
    }

    fn visit_ijsx_name(&mut self, ast: &'a Ast, id: NodeId, (): ()) {
        self.record("ijsx_name");
        visitor::super_ijsx_name(self, ast, id, ());
    }

    fn visit_literal(&mut self, ast: &'a Ast, id: NodeId, nd: &'a Literal, (): ()) {
        self.record("literal");
        if !self.override_literal {
            super_literal(self, ast, id, nd, ());
        }
    }
}

#[test]
fn visitor_dispatch_follows_default_visitor() {
    let mut ast = Ast::new("".into());
    let at = |ast: &mut Ast, kind| ast.alloc_at(SourceLocation::default(), kind);
    let name = ast.alloc_text("x");
    let x = at(
        &mut ast,
        NodeKind::Identifier(Identifier { name: name.into() }),
    );
    let jsx = at(
        &mut ast,
        NodeKind::JSXIdentifier(Identifier { name: name.into() }),
    );
    let lit = ast.make_literal(ast.node(x).loc, LiteralKind::Null, LiteralValue::Null);
    let lit = at(&mut ast, NodeKind::Literal(lit));
    let eq = ast.alloc_text("=");
    let pattern = at(
        &mut ast,
        NodeKind::AssignmentPattern(ABinaryExpression {
            operator: eq,
            left: lit,
            right: x,
        }),
    );
    let for_of = ast.make_enhanced_for(None, None, None);
    let for_of = at(
        &mut ast,
        NodeKind::ForOfStatement(ForOfStatement {
            base: for_of,
            is_await: false,
        }),
    );
    let f = ast.make_function(Vec::new());
    let decl = FunctionDeclaration {
        function: f.clone(),
        has_declare_keyword: false,
    };
    let decl = at(&mut ast, NodeKind::FunctionDeclaration(Box::new(decl)));
    let arrow = AFunctionExpression { function: f };
    let arrow = at(&mut ast, NodeKind::ArrowFunctionExpression(Box::new(arrow)));

    assert_eq!(Recorder::run(&ast, x, false), ["expression", "node"]);
    // JSXIdentifier goes through IJSXName, not Identifier.
    assert_eq!(
        Recorder::run(&ast, jsx, false),
        ["ijsx_name", "expression", "node"]
    );
    assert_eq!(
        Recorder::run(&ast, lit, false),
        ["literal", "expression", "node"]
    );
    assert_eq!(Recorder::run(&ast, lit, true), ["literal"]);
    // AssignmentPattern visits its left operand with the expression overload, without dispatch.
    assert_eq!(Recorder::run(&ast, pattern, true), ["expression", "node"]);
    assert_eq!(
        Recorder::run(&ast, for_of, false),
        ["loop", "statement", "node"]
    );
    assert_eq!(
        Recorder::run(&ast, decl, false),
        ["function", "statement", "node"]
    );
    assert_eq!(
        Recorder::run(&ast, arrow, false),
        ["function", "expression", "node"]
    );
}

#[test]
#[should_panic(expected = "Rest elements should not appear in the AST.")]
fn visitor_rejects_rest_elements_like_java() {
    let mut ast = Ast::new("".into());
    let rest = ast.alloc_at(
        SourceLocation::default(),
        NodeKind::RestElement(RestElement { argument: None }),
    );
    Recorder::run(&ast, rest, false);
}

#[test]
fn dump_matches_schema() {
    let mut result = shorthand_program(true);
    let comment_loc = SourceLocation::new(
        Text::in_source(0, 1),
        Position::new(1, 0, 0),
        Position::new(1, 1, 1),
    );
    let text = result.ast.alloc_text("é");
    result
        .comments
        .push(Comment::new(&result.ast, comment_loc, text));
    result.tokens.push(Token {
        loc: comment_loc,
        kind: TokenKind::Name,
    });
    result.errors.push(ParseError::new(
        "Unexpected token (1:2)",
        Position::new(1, 2, 2),
    ));
    let loc = |s: usize, e: usize, src: &str| {
        format!("{{\"start\":[1,{s},{s}],\"end\":[1,{e},{e}],\"source\":\"{src}\"}}")
    };
    let a = loc(5, 6, "a");
    let all = loc(0, 7, "x = {a}");
    let expected = [
        r#"{"source":"x = {a}","ast":{"$class":"Program","$type":"Program","loc":"#,
        &all,
        r#","body":[{"$class":"ExpressionStatement","$type":"ExpressionStatement","loc":"#,
        &all,
        r#","expression":{"$class":"AssignmentExpression","$type":"AssignmentExpression","loc":"#,
        &all,
        r#","left":{"$class":"Identifier","$type":"Identifier","loc":"#,
        &loc(0, 1, "x"),
        r#","name":"x"},"operator":"=","right":{"$class":"ObjectExpression","$type":"ObjectExpression","loc":"#,
        &loc(4, 7, "{a}"),
        r#","properties":[{"$class":"Property","$type":"Property","loc":"#,
        &a,
        r#","computed":false,"decorators":[],"defaultValue":null,"key":{"$class":"Identifier","$type":"Identifier","$id":0,"loc":"#,
        &a,
        r#","name":"a"},"kind":"INIT","method":false,"rawValue":{"$ref":0},"value":{"$class":"Identifier","$type":"Identifier","loc":"#,
        &a,
        r#","name":"a"}}]}}}],"sourceType":"script"},"tokens":[{"loc":"#,
        &loc(0, 1, "x"),
        r#","type":"NAME","value":"x"}],"comments":[{"loc":"#,
        &loc(0, 1, "x"),
        r#","kind":"HTML_END","text":"\u00e9"}],"errors":[{"message":"Unexpected token","position":[1,2,2]}]}"#,
    ]
    .concat();
    assert_eq!(to_json(&result), expected);
    assert_eq!(to_json(&load(&expected).unwrap()), expected);
}

#[test]
fn dump_renders_values_exactly() {
    let mut ast = Ast::new("".into());
    let mut values = vec![
        LiteralValue::Double(1.5),
        LiteralValue::Double(f64::NAN),
        LiteralValue::Long(-3),
        LiteralValue::Boolean(true),
        LiteralValue::Null,
    ];
    values.push(LiteralValue::String(
        ast.alloc_utf16(&[0x22, 0x5c, 0x0a, 0xD800, 0xD83D, 0xDE00]),
    ));
    let elements: Vec<_> = values
        .into_iter()
        .map(|value| {
            let loc = ast.alloc_loc(SourceLocation::at(Position::new(1, 0, -1)));
            let lit = ast.make_literal(loc, LiteralKind::Num, value);
            Some(ast.alloc(loc, NodeKind::Literal(lit)))
        })
        .chain([None])
        .collect();
    let array = ArrayExpression { elements };
    let root = ast.alloc_at(
        SourceLocation::at(Position::default()),
        NodeKind::ArrayExpression(array),
    );
    let result = ParseResult {
        ast,
        root: Some(root),
        tokens: Vec::new(),
        comments: Vec::new(),
        errors: Vec::new(),
    };
    let json = to_json(&result);
    for part in [
        r#"{"start":[1,0,-1],"end":null,"source":null}"#,
        r#""raw":null,"tokenType":"num","value":{"Double":"3ff8000000000000"}"#,
        r#"{"Double":"7ff8000000000000"}"#,
        r#"{"Long":"-3"}"#,
        r#"{"Boolean":true}"#,
        r#""value":null"#,
        r#"{"String":"\"\\\u000a\ud800\ud83d\ude00"}"#,
        "},null]",
    ] {
        assert!(json.contains(part), "{part} not in {json}");
    }
    assert_eq!(to_json(&load(&json).unwrap()), json);
}

#[test]
fn member_chains_are_type_expressions_unless_rooted_in_other_expressions() {
    let mut ast = Ast::new("".into());
    let at = |ast: &mut Ast, kind| ast.alloc_at(SourceLocation::default(), kind);
    let member = |ast: &mut Ast, object, on_optional_chain| {
        let m = MemberExpression {
            object: Some(object),
            property: None,
            computed: false,
            optional: false,
            on_optional_chain,
        };
        at(ast, NodeKind::MemberExpression(m))
    };
    let a = ident(&mut ast);
    let import = at(
        &mut ast,
        NodeKind::DynamicImport(DynamicImport {
            source: None,
            attributes: None,
        }),
    );
    let this = at(&mut ast, NodeKind::ThisExpression(ThisExpression));
    let a_b = member(&mut ast, a, false);
    let a_b_c = member(&mut ast, a_b, true);
    let import_x = member(&mut ast, import, false);
    let this_x = member(&mut ast, this, false);
    assert!(ast.is_valid_type_expression(a_b_c));
    assert!(ast.is_valid_type_expression(import_x));
    assert!(!ast.is_valid_type_expression(this_x));
    assert!(!ast.is_valid_type_expression(this));

    assert!(ast.is_on_optional_chain(true, None));
    assert!(ast.is_on_optional_chain(false, Some(a_b_c)));
    assert!(!ast.is_on_optional_chain(false, Some(a_b)));
}

#[test]
#[should_panic(
    expected = "java.lang.ClassCastException: class com.semmle.js.ast.ParenthesizedExpression \
                           cannot be cast to class com.semmle.js.ast.IPattern"
)]
fn function_parameters_must_be_patterns_like_java() {
    // `async ((a) = 1) => 0`: Java's AFunction casts the parenthesised left operand to IPattern.
    let mut ast = Ast::new("".into());
    let a = ident(&mut ast);
    let paren = ParenthesizedExpression {
        expression: Some(a),
    };
    let paren = ast.alloc_at(
        SourceLocation::default(),
        NodeKind::ParenthesizedExpression(paren),
    );
    let eq = ast.alloc_text("=");
    let ap = ABinaryExpression {
        operator: eq,
        left: paren,
        right: a,
    };
    let ap = ast.alloc_at(SourceLocation::default(), NodeKind::AssignmentPattern(ap));
    ast.make_function(vec![ap]);
}

#[test]
fn dump_handles_deep_trees_and_missing_bodies() {
    let mut ast = Ast::new("".into());
    let mut expr = ident(&mut ast);
    for _ in 0..100_000 {
        let paren = ParenthesizedExpression {
            expression: Some(expr),
        };
        expr = ast.alloc_at(
            SourceLocation::default(),
            NodeKind::ParenthesizedExpression(paren),
        );
    }
    let stmt = ExpressionStatement {
        expression: Some(expr),
    };
    let stmt = ast.alloc_at(
        SourceLocation::default(),
        NodeKind::ExpressionStatement(stmt),
    );
    let name = ident(&mut ast);
    // `declare module "m";` has a body list holding one missing statement.
    let decl = ExternalModuleDeclaration {
        name: Some(name),
        body: vec![None, Some(stmt)],
    };
    let root = ast.alloc_at(
        SourceLocation::default(),
        NodeKind::ExternalModuleDeclaration(decl),
    );
    let result = ParseResult {
        ast,
        root: Some(root),
        tokens: Vec::new(),
        comments: Vec::new(),
        errors: Vec::new(),
    };
    // Run on a small stack to show that the depth of the tree does not matter.
    let (json, reloaded) = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || {
            let json = to_json(&result);
            let reloaded = to_json(&load(&json).unwrap());
            (json, reloaded)
        })
        .unwrap()
        .join()
        .unwrap();
    assert!(json.contains(r#""body":[null,{"$class":"ExpressionStatement""#));
    assert_eq!(json.matches("ParenthesizedExpression").count(), 2 * 100_000);
    assert_eq!(reloaded, json);
}
