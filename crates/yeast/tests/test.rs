#![cfg(test)]

use std::collections::BTreeMap;

use yeast::dump::{dump_ast, dump_ast_with_type_errors};
use yeast::*;

const OUTPUT_SCHEMA_YAML: &str = include_str!("node-types.yml");

yeast::tree_schema! {
    test_tree,
    "tests/node-types.yml",
}

use test_tree::{tree, tree_with_context, trees, trees_with_context};

macro_rules! build_tree_with_kind {
    ($kind:ident, $context:expr) => {{
        let mut ctx = $context;
        tree_with_context!(ctx, ($kind "x"))
    }};
}

macro_rules! build_trees_with_kind {
    ($kind:ident, $context:expr) => {{
        let mut ctx = $context;
        trees_with_context!(ctx, ($kind "x"))
    }};
}

macro_rules! build_tree_from_template {
    ($template:tt, $context:expr) => {{
        let mut ctx = $context;
        tree_with_context!(ctx, $template)
    }};
}

yeast::query_match_schema! {
    test_input,
    "tests/input-types.yml",
}

yeast::query_match_schema! {
    test_output,
    "tests/node-types.yml",
}

use test_input::query_match as schema_query_match;
use test_input::query_match_with_context as schema_query_match_with_context;
use test_output::query_match as schema_output_query_match;

/// The first child of `id`, in `Ast::children` order.
fn first_child<Id: TreeId>(ast: &Ast<Id>, id: Id) -> Id {
    ast.children(id).next().expect("node has no children").1
}

macro_rules! match_forwarded_input_node {
    ($node:ident, $context:expr) => {{
        let builder = $context;
        schema_query_match_with_context!(
            builder,
            $node,
            (program child: (assignment) @assignment)
            where *ctx && ast.get_node(assignment).is_some()
            => {
                assignment
            },
        )
    }};
}

macro_rules! match_forwarded_block {
    ($node:ident, $context:expr, $body:block) => {{
        let ctx = $context;
        schema_query_match_with_context!(ctx, $node, (program) => $body)
    }};
}

macro_rules! match_forwarded_block_expr {
    ($node:ident, $context:expr, $body:expr) => {{
        let ctx = $context;
        schema_query_match_with_context!(ctx, $node, (program) => $body)
    }};
}

/// Helper: parse Ruby source with no rules, return dump.
fn parse_and_dump(input: &str) -> String {
    let ast = parse_input(input);
    dump_ast(&ast, ast.get_root(), input)
}

fn parse_input(input: &str) -> Ast {
    let language: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).unwrap();
    let tree = parser.parse(input, None).unwrap();
    Ast::from_tree_with_schema_and_source(
        yeast::schema::from_language(&language),
        &tree,
        &language,
        input.as_bytes().to_vec(),
    )
}

#[test]
fn match_borrowed_schema_views_across_arena_edges() {
    yeast::node_views!(ruby, "tests/input-types.yml");
    use ruby::Node::{Assignment, Identifier, Integer, Program};

    let ast = parse_input("x = 42");
    let view = |id| ruby::view(&ast, id);
    let child_view = |id| (id, view(id));
    let Program(program) = view(ast.get_root()).map(child_view) else {
        panic!("expected a program");
    };
    let [(assignment, Assignment(_))] = program.child.as_slice() else {
        panic!("expected one assignment");
    };
    let Assignment(ruby::Assignment {
        left: Some((left, Identifier(_))),
        right: Some((right, Integer(_))),
    }) = view(*assignment).map(child_view)
    else {
        panic!("expected an identifier assigned an integer");
    };
    assert_eq!(
        (ast.source_text(left), ast.source_text(right)),
        ("x".into(), "42".into())
    );
}

fn empty_output_ast(input: &str) -> OutputAst {
    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let schema =
        yeast::node_types_yaml::schema_from_yaml_with_language(OUTPUT_SCHEMA_YAML, &lang).unwrap();
    let mut ast = OutputAst::with_schema(schema);
    ast.set_source(input.as_bytes().to_vec());
    ast
}

#[test]
fn build_generated_structs_from_input_ids() {
    yeast::node_structs!(out, "tests/node-types.yml");
    yeast::node_views!(view, "tests/node-types.yml");
    use yeast::build::{BuildCtx, BuildNode};

    let input = parse_input("x = 42");
    let mut output = empty_output_ast("x = 42");
    let mut user = ();
    let mut ctx = BuildCtx::new(&input, &mut output, &mut user);
    let assignment = first_child(&input, input.get_root());
    let left = first_child(&input, assignment);
    let parent = out::Program {
        stmt: vec![left, left],
    }
    .map(|id| out::Identifier(ctx.leaf(id)).build(&mut ctx))
    .build(&mut ctx);

    let view::Node::Program(view::Program {
        stmt: [first, second],
    }) = view::view(&output, parent)
    else {
        panic!("expected both mapped children");
    };
    assert_ne!(first, second);
    assert_eq!(output.source_text(*first), "x");
    assert_eq!(
        output.get_node(*second).unwrap().source_range(),
        input.get_node(left).unwrap().source_range()
    );
}

#[test]
fn translate_nested_nodes_splices_children_and_preserves_output_ids() {
    yeast::node_structs!(out, "tests/node-types.yml");
    yeast::node_views!(view, "tests/node-types.yml");
    let rule = Rule::<()>::otherwise(|ctx, id| {
        let ast = ctx.ast();
        if id == ast.get_root() {
            let child = first_child(ast, id);
            let left = out::LeftAssignmentList { item: vec![child] }.into();
            let right = out::Integer("42".into()).into();
            ctx.translate(out::Assignment::<out::UnifiedNode<Id>> { left, right })
        } else {
            let name = ctx.token(out::Identifier, id);
            ctx.translate([name, name])
        }
    });
    let ast = run_ast_with_rules(parse_input("x"), vec![rule]);
    let view::Node::Assignment(view::Assignment {
        left: Some(left),
        right: Some(right),
    }) = view::view(&ast, ast.get_root())
    else {
        panic!("expected an assignment");
    };
    let view::Node::LeftAssignmentList(view::LeftAssignmentList { item: [a, b] }) =
        view::view(&ast, left)
    else {
        panic!("expected the child to expand to two IDs");
    };
    assert_eq!(a, b);
    assert_eq!(ast.source_text(*a), "x");
    assert_eq!(ast.source_text(right), "42");
}

#[test]
fn translate_generated_nodes_checks_single_child_cardinality() {
    yeast::node_structs!(out, "tests/node-types.yml");
    let config = DesugaringConfig::<()>::from_fn(|ctx, id| {
        let name = ctx.token(out::Identifier, "f");
        let many = vec![name, name];
        match ctx.source_text(id).as_str() {
            "required" => ctx.translate(out::Assignment {
                left: many,
                right: vec![name],
            }),
            _ => ctx.translate(out::Call {
                receiver: vec![name],
                method: vec![name],
                arguments: Some(many),
                block: None,
            }),
        }
    })
    .with_output_node_types_yaml(OUTPUT_SCHEMA_YAML);
    let runner = ConcreteDesugarer::without_language(config).unwrap();
    for (input, message) in [
        (
            "required",
            "expected translation to produce one node, got 2",
        ),
        (
            "optional",
            "expected translation to produce at most one node, got 2",
        ),
    ] {
        let error = runner
            .run_from_ast_with_ctx(parse_input(input), &())
            .unwrap_err();
        assert!(error.contains(message), "{error}");
    }
}

fn with_passthrough_rules<C: Clone + 'static>(mut rules: Vec<Rule<C>>) -> Vec<Rule<C>> {
    let program_rule = Rule::new(
        yeast::query!((program (_)* @children)),
        Box::new(
            |ast, output, captures, source_range, user_ctx, translator| {
                let mut children = Vec::new();
                for child in captures.get_all("children") {
                    children.extend(translator.translate(ast, output, user_ctx, child));
                }
                let kind = output
                    .id_for_node_kind("program")
                    .expect("program kind is not registered");
                let fields = BTreeMap::from([(CHILD_FIELD, children)]);
                let program = output.create_node_with_range(
                    kind,
                    NodeContent::DynamicString(String::new()),
                    fields,
                    true,
                    source_range,
                );
                vec![program]
            },
        ),
    );
    let left_assignment_list_rule: Rule<C> = yeast::rule!(
        (left_assignment_list (identifier)* @items)
        =>
        (left_assignment_list item: {items})
    );
    let assignment_rule: Rule<C> = yeast::rule!(
        (assignment left: (_) @left right: (_) @right)
        =>
        (assignment left: {left} right: {right})
    );
    let identifier_rule: Rule<C> = yeast::rule!(
        (identifier) @node
        =>
        (identifier #{node})
    );
    let integer_rule: Rule<C> = yeast::rule!(
        (integer) @node
        =>
        (integer #{node})
    );
    rules.extend([
        program_rule,
        left_assignment_list_rule,
        assignment_rule,
        identifier_rule,
        integer_rule,
    ]);
    rules
}

/// Helper: translate Ruby source with a custom output schema and rules, then
/// return its dump. The appended pass-through rules make the small input
/// subset used by these tests exhaustive.
fn run_and_dump(input: &str, rules: Vec<Rule>) -> String {
    run_phased_and_dump(input, &[Phase::new("test", with_passthrough_rules(rules))])
}

/// Helper: translate Ruby source with custom rules and return the transformed AST.
fn run_and_ast(input: &str, rules: Vec<Rule>) -> OutputAst {
    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let schema =
        yeast::node_types_yaml::schema_from_yaml_with_language(OUTPUT_SCHEMA_YAML, &lang).unwrap();
    let phases = vec![Phase::new("test", with_passthrough_rules(rules))];
    let runner: Runner = Runner::with_schema(lang, &schema, &phases);
    runner.run(input).unwrap()
}

fn run_ast_with_rules(ast: Ast, rules: Vec<Rule>) -> OutputAst {
    let schema = yeast::node_types_yaml::schema_from_yaml(OUTPUT_SCHEMA_YAML).unwrap();
    let phases = [Phase::new("test", rules)];
    let runner: Runner = Runner::with_schema_no_language(&schema, &phases);
    runner.run_from_ast(ast).unwrap()
}

fn synthetic_integer_ast(content: &str) -> Ast {
    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let mut ast = Ast::with_schema(yeast::schema::from_language(&lang));
    let root = ast.create_named_token("integer", content.to_owned());
    ast.set_root(root);
    ast
}

/// Helper: translate Ruby source with multiple rule phases and return its dump.
fn run_phased_and_dump(input: &str, phases: &[Phase]) -> String {
    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let schema =
        yeast::node_types_yaml::schema_from_yaml_with_language(OUTPUT_SCHEMA_YAML, &lang).unwrap();
    let runner: Runner = Runner::with_schema(lang, &schema, phases);
    let ast = runner.run(input).unwrap();
    dump_ast(&ast, ast.get_root(), input)
}

/// Helper: parse Ruby source with no rules and dump with schema type errors.
fn parse_and_dump_typed(input: &str, schema_yaml: &str) -> String {
    let ast = parse_input(input);
    let schema = yeast::node_types_yaml::schema_from_yaml(schema_yaml).unwrap();
    dump_ast_with_type_errors(&ast, ast.get_root(), input, &schema)
}

/// Helper: parse Ruby source with no rules and dump with schema type errors,
/// building schema with language IDs so field checks align with parser fields.
fn parse_and_dump_typed_with_language(input: &str, schema_yaml: &str) -> String {
    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let ast = parse_input(input);
    let schema =
        yeast::node_types_yaml::schema_from_yaml_with_language(schema_yaml, &lang).unwrap();
    dump_ast_with_type_errors(&ast, ast.get_root(), input, &schema)
}

/// Helper: translate Ruby source with custom rules and dump with schema type errors.
fn run_and_dump_typed(input: &str, rules: Vec<Rule>, schema_yaml: &str) -> String {
    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let runner_schema =
        yeast::node_types_yaml::schema_from_yaml_with_language(schema_yaml, &lang).unwrap();
    let validation_schema = yeast::node_types_yaml::schema_from_yaml(schema_yaml).unwrap();
    let phases = vec![Phase::new("test", with_passthrough_rules(rules))];
    let runner: Runner = Runner::with_schema(lang, &runner_schema, &phases);
    let ast = runner.run(input).unwrap();
    dump_ast_with_type_errors(&ast, ast.get_root(), input, &validation_schema)
}

/// Assert that a dump equals the expected string, treating the expected
/// string as an indented multiline literal: leading/trailing blank lines
/// are stripped, and the common leading indentation is removed from every
/// line. This lets test assertions place the first line at the same
/// indentation as the rest of the body.
#[track_caller]
fn assert_dump_eq(actual: &str, expected: &str) {
    let min_indent = expected
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    let dedented: String = expected
        .lines()
        .map(|l| {
            if l.len() >= min_indent {
                &l[min_indent..]
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(actual.trim(), dedented.trim());
}

// ---- Parsing tests ----

#[test]
fn test_parse_assignment() {
    let dump = parse_and_dump("x = 1");
    assert_dump_eq(
        &dump,
        r#"
        program
          assignment
            left: identifier "x"
            right: integer "1"
    "#,
    );
}

#[test]
fn test_parse_multiple_assignment() {
    let dump = parse_and_dump("x, y = foo()");
    assert_dump_eq(
        &dump,
        r#"
        program
          assignment
            left:
              left_assignment_list
                identifier "x"
                identifier "y"
            right:
              call
                arguments:
                  argument_list
                method: identifier "foo"
    "#,
    );
}

#[test]
fn test_parse_for_loop() {
    let dump = parse_and_dump("for x in list do\n  y\nend");
    assert_dump_eq(
        &dump,
        r#"
        program
          for
            body:
              do
                identifier "y"
            pattern: identifier "x"
            value:
              in
                identifier "list"
    "#,
    );
}

#[test]
fn test_dump_highlights_type_errors_inline() {
    let schema_yaml = r"
named:
    program:
        $children*: assignment
    assignment:
        left: identifier
        right: identifier
    identifier:
";

    let dump = parse_and_dump_typed("x = 1", schema_yaml);
    assert!(dump.contains("integer \"1\" <-- ERROR:"));
}

#[test]
fn test_dump_reports_preserved_unknown_kind_after_transformation() {
    let schema_yaml = r"
named:
    program:
        $children*: assignment
    assignment:
        left: identifier
        right: identifier
    identifier:
";

    // This rewrite runs and preserves the RHS node kind via capture.
    // With schema above, preserving `integer` should be reported inline.
    let rules: Vec<Rule> = vec![yeast::rule!(
            (assignment left: (_) @left right: (_) @right)
            =>
            (assignment
                    left: {left}
                    right: {right}
            )
    )];

    let dump = run_and_dump_typed("x = 1", rules, schema_yaml);
    assert!(dump.contains("integer \"1\" <-- ERROR:"));
    assert!(dump.contains("node kind 'integer' not in schema"));
}

#[test]
fn test_dump_reports_undeclared_field_on_node() {
    let schema_yaml = r"
named:
    program:
        $children*: assignment
    assignment:
        left: identifier
    identifier:
";

    let dump = parse_and_dump_typed_with_language("x = y", schema_yaml);
    assert!(dump.contains("right: identifier \"y\" <-- ERROR:"));
    assert!(dump.contains("the node 'assignment' has no field 'right'"));
}

#[test]
fn test_dump_reports_disallowed_kind_in_field_type() {
    let schema_yaml = r"
named:
    program:
        $children*: assignment
    assignment:
        left: identifier
        right: identifier
    identifier:
    integer:
";

    let dump = parse_and_dump_typed_with_language("x = 1", schema_yaml);
    assert!(dump.contains("right: integer \"1\" <-- ERROR:"));
    assert!(dump.contains("should contain"));
    assert!(dump.contains("but got integer"));
}

// ---- Query tests ----

#[test]
fn test_query_match() {
    let ast = parse_input("x = 1");

    let query = yeast::query!(
        (program
            child: (assignment
                left: (_) @left
                right: (_) @right
            )
        )
    );

    let mut captures = yeast::captures::Captures::new();
    let matched = query.do_match(&ast, ast.get_root(), &mut captures);
    assert!(matched);
    assert!(captures.get_var("left").is_ok());
    assert!(captures.get_var("right").is_ok());
}

#[test]
fn test_query_match_binds_raw_captures() {
    let ast = parse_input("x = 1");
    let mut output = empty_output_ast("x = 1");
    let mut user_ctx = ();
    let ctx = yeast::build::BuildCtx::new(&ast, &mut output, &mut user_ctx);

    let assignment = schema_query_match!(
        ast.get_root(),
        (program child: (assignment) @assignment)
        => {
            assignment
        }
    );

    let (left, right) = schema_query_match!(
        assignment,
        (assignment
            left: (_) @left
            right: (_) @right)
        => {
            (left, right)
        }
    );
    assert_eq!(ast.get_node(left).unwrap().kind_name(), "identifier");
    assert_eq!(ast.get_node(right).unwrap().kind_name(), "integer");

    let call = schema_query_match!(
        ast.get_root(),
        (program child: (call)? @call)
        => {
            call
        }
    );
    assert!(call.is_none());

    let children = schema_query_match!(
        ast.get_root(),
        (program child: (_)* @children)
        => {
            children
        }
    );
    assert_eq!(children, vec![assignment]);
}

#[test]
#[deny(unused_braces)]
fn test_query_match_tries_arms_in_order() {
    let ast = parse_input("x = 1");
    let mut output = empty_output_ast("x = 1");
    let mut user_ctx = ();
    let ctx = yeast::build::BuildCtx::new(&ast, &mut output, &mut user_ctx);
    let assignment = schema_query_match!(
        ast.get_root(),
        (program child: (assignment) @assignment) => {
            assignment
        },
    );

    let mut attempted_call = false;
    let mut second_assignment_ran = false;
    let left = schema_query_match!(
        assignment,
        (call) => {
            attempted_call = true;
            assignment
        },
        (assignment left: (_) @left) => {
            left
        },
        (assignment) => {
            second_assignment_ran = true;
            assignment
        },
    );
    assert!(!attempted_call);
    assert!(!second_assignment_ran);
    assert_eq!(ast.get_node(left).unwrap().kind_name(), "identifier");

    let mut unmatched_body_ran = false;
    let result = schema_query_match!(
        assignment,
        (call) => {
            unmatched_body_ran = true;
            Some(())
        },
        _ => {
            None
        },
    );
    assert!(result.is_none());
    assert!(!unmatched_body_ran);
}

#[test]
fn test_query_match_guards() {
    let ast = parse_input("x = 1");
    let mut output = empty_output_ast("x = 1");
    let mut enabled = true;
    let ctx = yeast::build::BuildCtx::new(&ast, &mut output, &mut enabled);

    let children = schema_query_match!(
        ast.get_root(),
        (program child: (_)* @children)
        where children
            .into_iter()
            .all(|child| ast.get_node(child).unwrap().is_named())
        => {
            children
        },
    );
    let assignment = children[0];

    let mut guarded_body_ran = false;
    let right = schema_query_match!(
        assignment,
        (assignment left: (_) @left)
        where false
        => {
            guarded_body_ran = true;
            left
        },
        (assignment right: (_) @right)
        where ast.get_node(right).is_some()
        => {
            right
        },
    );
    assert!(!guarded_body_ran);

    let left = schema_query_match!(
        assignment,
        (assignment left: (_) @left)
        where *ctx
        => {
            left
        },
    );
    assert_eq!(ast.get_node(left).unwrap().kind_name(), "identifier");
    assert_eq!(ast.get_node(right).unwrap().kind_name(), "integer");
}

#[test]
fn test_query_match_allows_return_from_body() {
    #[allow(clippy::needless_return)]
    fn matched_left(ast: &Ast, assignment: Id) -> Id {
        let mut output = empty_output_ast("x = 1");
        let mut user_ctx = ();
        let ctx = yeast::build::BuildCtx::new(ast, &mut output, &mut user_ctx);
        schema_query_match!(
            assignment,
            (assignment left: (_) @left)
            => {
                return left;
            }
        );
    }

    let ast = parse_input("x = 1");
    let mut output = empty_output_ast("x = 1");
    let mut user_ctx = ();
    let ctx = yeast::build::BuildCtx::new(&ast, &mut output, &mut user_ctx);
    let assignment = schema_query_match!(
        ast.get_root(),
        (program child: (assignment) @assignment) => {
            assignment
        },
    );
    assert_eq!(
        ast.get_node(matched_left(&ast, assignment))
            .unwrap()
            .kind_name(),
        "identifier"
    );
}

#[test]
#[allow(clippy::needless_continue)]
fn test_query_match_allows_continue_from_body() {
    let ast = parse_input("x = 1");
    let mut output = empty_output_ast("x = 1");
    let mut user_ctx = ();
    let ctx = yeast::build::BuildCtx::new(&ast, &mut output, &mut user_ctx);
    let assignment = schema_query_match!(
        ast.get_root(),
        (program child: (assignment) @assignment) => {
            assignment
        },
    );

    let mut continued = false;
    for node in [assignment] {
        schema_query_match!(
            node,
            (assignment)
            => {
                continued = true;
                continue;
            }
        );
    }
    assert!(continued);
}

#[test]
#[should_panic(expected = "no query arm matched node of kind `program`")]
fn test_query_match_panics_when_no_arm_matches() {
    let ast = parse_input("x = 1");
    let mut output = empty_output_ast("x = 1");
    let mut user_ctx = ();
    let ctx = yeast::build::BuildCtx::new(&ast, &mut output, &mut user_ctx);

    schema_query_match!(
        ast.get_root(),
        (call) => {}
    );
}

#[test]
fn test_query_match_binds_output_captures_and_releases_borrow() {
    let ast = parse_input("x = 1");
    let mut output = empty_output_ast("x = 1");
    let mut user_ctx = ();
    let mut ctx = yeast::build::BuildCtx::new(&ast, &mut output, &mut user_ctx);
    let assignment = tree!((assignment
        left: (identifier "x")
        right: (integer "1")));

    let (left, right, call) = schema_output_query_match!(
        assignment,
        (assignment
            left: (identifier) @left
            right: (integer) @right)
        where ast.get_node(left).unwrap().kind_name() == "identifier"
        => {
            let call = tree!((call method: {left}));
            (left, right, call)
        },
    );

    assert_eq!(ctx.output.get_node(left).unwrap().kind_name(), "identifier");
    assert_eq!(ctx.output.get_node(right).unwrap().kind_name(), "integer");
    assert_eq!(ctx.output.get_node(call).unwrap().kind_name(), "call");
}

#[test]
fn test_explicit_context_uses_selected_user_context() {
    let input_ast = parse_input("x = 1");
    let mut output = empty_output_ast("x = 1");
    let mut enabled = true;
    let root = input_ast.get_root();
    let ctx = &false;

    let assignment = match_forwarded_input_node!(
        root,
        yeast::build::BuildCtx::new(&input_ast, &mut output, &mut enabled)
    );

    assert_eq!(
        input_ast.get_node(assignment).unwrap().kind_name(),
        "assignment"
    );
    assert!(!*ctx);
}

#[test]
fn test_explicit_context_accepts_ast_identifier() {
    let input_ast = parse_input("x = 1");
    let mut output = empty_output_ast("x = 1");
    let mut enabled = true;
    let root = input_ast.get_root();
    let ast = yeast::build::BuildCtx::new(&input_ast, &mut output, &mut enabled);

    let assignment = schema_query_match_with_context!(
        ast,
        root,
        (program child: (assignment) @assignment)
        where *ctx && ast.get_node(assignment).is_some()
        => {
            assignment
        },
    );

    assert_eq!(
        input_ast.get_node(assignment).unwrap().kind_name(),
        "assignment"
    );
}

#[test]
fn test_explicit_context_accepts_ctx_identifier() {
    let input_ast = parse_input("x = 1");
    let mut output = empty_output_ast("x = 1");
    let mut enabled = true;
    let root = input_ast.get_root();
    let ctx = yeast::build::BuildCtx::new(&input_ast, &mut output, &mut enabled);

    assert!(schema_query_match_with_context!(
        ctx,
        root,
        (program)
        where *ctx
        => {
            true
        },
    ));
}

#[test]
fn test_explicit_context_accepts_forwarded_bodies() {
    let input_ast = parse_input("x = 1");

    let mut output = empty_output_ast("x = 1");
    let mut user_ctx = ();
    let root = input_ast.get_root();
    let value = match_forwarded_block!(
        root,
        yeast::build::BuildCtx::new(&input_ast, &mut output, &mut user_ctx),
        { 41 }
    );
    assert_eq!(value, 41);

    let mut output = empty_output_ast("x = 1");
    let mut user_ctx = ();
    let value = match_forwarded_block_expr!(
        root,
        yeast::build::BuildCtx::new(&input_ast, &mut output, &mut user_ctx),
        { 42 }
    );
    assert_eq!(value, 42);
}

#[test]
fn test_run_from_ast_desugars_hand_built_tree() {
    // Output schema for the desugared tree. Its kind/field names must become
    // resolvable in the hand-built AST's schema for the rule to build them.
    let schema_yaml = r"
named:
    assignment:
        left: leaf
    leaf:
";

    // A rule over an *input* kind (`wrapper`) that is not in the output schema,
    // rewriting to an output `assignment` node.
    let rules: Vec<Rule> = vec![yeast::rule!(
        (wrapper)
        =>
        (assignment left: (leaf "lit"))
    )];

    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let config = DesugaringConfig::<()>::new()
        .add_phase("test", rules)
        .with_output_node_types_yaml(schema_yaml);
    let desugarer = ConcreteDesugarer::new(lang, config).unwrap();

    // Build the input AST by hand, as an external parser adapter would. The
    // schema starts empty and gains the `wrapper` input kind on the fly.
    let mut ast = Ast::with_schema(yeast::schema::Schema::new());
    let wrapper_kind = ast.register_kind("wrapper");
    let root = ast.create_node_with_range(
        wrapper_kind,
        NodeContent::DynamicString(String::new()),
        BTreeMap::new(),
        true,
        None,
    );
    ast.set_root(root);

    // Desugaring the hand-built AST applies the rule, producing `assignment`
    // even though the AST was built against a schema with no output kinds.
    let out = desugarer
        .run_from_ast(ast)
        .expect("run_from_ast should succeed");
    let out_root = out.get_node(out.get_root()).expect("root exists");
    assert_eq!(out_root.kind_name(), "assignment");
    let dump = dump_ast(&out, out.get_root(), "");
    assert!(dump.contains("assignment"), "unexpected dump: {dump}");
    assert!(dump.contains("left"), "unexpected dump: {dump}");
    assert!(dump.contains("leaf"), "unexpected dump: {dump}");
}

#[test]
fn test_query_no_match() {
    let ast = parse_input("x = 1");

    let query = yeast::query!(
        (program
            child: (call
                method: (_) @m
            )
        )
    );

    let mut captures = yeast::captures::Captures::new();
    let matched = query.do_match(&ast, ast.get_root(), &mut captures);
    assert!(!matched);
}

#[test]
fn test_query_skips_extras_in_positional_match() {
    // Regression test: positional wildcards `(_)` must not bind to
    // tree-sitter `extras` (e.g. comments) during forward-scan; extras
    // are conceptually invisible between siblings, matching tree-sitter
    // query semantics. Without this, a later rule that translates a
    // captured comment to nothing (a common idiom, e.g.
    // `(comment) => ()` in Swift) leaves the capture's match-list empty
    // and causes the transform to fail with "Variable X has 0 matches".
    let ast = parse_input("[1, # comment\n2]");

    // Navigate to the `array` node: program -> array.
    let array_id = first_child(&ast, ast.get_root());
    assert_eq!(ast.get_node(array_id).unwrap().kind_name(), "array");

    // Two positional wildcards should bind to the two integers, skipping
    // the comment that sits between them.
    let query = yeast::query!((array (_) @a (_) @b));
    let mut captures = yeast::captures::Captures::new();
    let matched = query.do_match(&ast, array_id, &mut captures);
    assert!(matched);
    assert_eq!(
        ast.get_node(captures.get_var("a").unwrap())
            .unwrap()
            .kind_name(),
        "integer"
    );
    assert_eq!(
        ast.get_node(captures.get_var("b").unwrap())
            .unwrap()
            .kind_name(),
        "integer"
    );
}

#[test]
fn test_output_arena_contains_only_constructed_nodes() {
    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let schema =
        yeast::node_types_yaml::schema_from_yaml_with_language(OUTPUT_SCHEMA_YAML, &lang).unwrap();
    let phases: Vec<Phase> = vec![Phase::new(
        "test",
        with_passthrough_rules(vec![yeast::rule!((integer) => (identifier "replaced"))]),
    )];
    let runner: Runner = Runner::with_schema(lang, &schema, &phases);

    let input = "x = 1";
    let ast = runner.run(input).unwrap();
    let reachable_ids = ast.reachable_node_ids();

    assert_eq!(ast.nodes().len(), reachable_ids.len());

    let dump = dump_ast(&ast, ast.get_root(), input);
    assert!(dump.contains("identifier \"replaced\""));
    assert!(!dump.contains("integer \"1\""));
}

#[test]
fn test_query_repeated_capture() {
    let ast = parse_input("x, y, z = 1");

    let query = yeast::query!(
        (assignment
            left: (left_assignment_list
                (identifier)* @names
            )
        )
    );

    // Match against the assignment node (first named child of program)
    let assignment_id = first_child(&ast, ast.get_root());

    let mut captures = yeast::captures::Captures::new();
    let matched = query.do_match(&ast, assignment_id, &mut captures);
    assert!(matched);
    assert_eq!(captures.get_all("names").len(), 3);
}

#[test]
fn test_capture_unnamed_node_parenthesized() {
    // `("=") @op` captures the unnamed `=` token between left and right.
    let ast = parse_input("x = 1");

    let query = yeast::query!(
        (assignment
            left: (_) @lhs
            ("=") @op
            right: (_) @rhs
        )
    );

    let assignment_id = first_child(&ast, ast.get_root());

    let mut captures = yeast::captures::Captures::new();
    let matched = query.do_match(&ast, assignment_id, &mut captures);
    assert!(matched);
    let op_id = captures.get_var("op").unwrap();
    let op_node = ast.get_node(op_id).unwrap();
    assert_eq!(op_node.kind_name(), "=");
    assert!(!op_node.is_named());
}

#[test]
fn test_capture_bare_underscore_repeated() {
    // `_` matches named and unnamed nodes in bare-child position. On this
    // assignment shape, bare children correspond to unnamed tokens (the `=`).
    let ast = parse_input("x = 1");

    let query = yeast::query!((assignment _* @all));

    let assignment_id = first_child(&ast, ast.get_root());

    let mut captures = yeast::captures::Captures::new();
    let matched = query.do_match(&ast, assignment_id, &mut captures);
    assert!(matched);

    let all = captures.get_all("all");
    assert_eq!(all.len(), 1);
    assert_eq!(ast.get_node(all[0]).unwrap().kind_name(), "=");
    assert!(!ast.get_node(all[0]).unwrap().is_named());
}

#[test]
fn test_capture_unnamed_node_bare_literal() {
    // `"=" @op` (without surrounding parens) is the same as `("=") @op`.
    let ast = parse_input("x = 1");

    let query = yeast::query!(
        (assignment
            left: (_) @lhs
            "=" @op
            right: (_) @rhs
        )
    );

    let assignment_id = first_child(&ast, ast.get_root());

    let mut captures = yeast::captures::Captures::new();
    let matched = query.do_match(&ast, assignment_id, &mut captures);
    assert!(matched);
    let op_id = captures.get_var("op").unwrap();
    let op_node = ast.get_node(op_id).unwrap();
    assert_eq!(op_node.kind_name(), "=");
    assert!(!op_node.is_named());
}

#[test]
fn test_bare_underscore_matches_unnamed() {
    // Bare `_` matches any node, including unnamed tokens, while `(_)`
    // matches only named nodes. Demonstrate by matching the unnamed `=`
    // token in the implicit `child` field of an `assignment`.
    let ast = parse_input("x = 1");

    let assignment_id = first_child(&ast, ast.get_root());

    // `(_)` skips unnamed children, so a query containing a single `(_)`
    // bare pattern fails to match the assignment (whose only unfielded
    // child is the unnamed `=`).
    let query_named = yeast::query!((assignment (_) @any));
    let mut captures = yeast::captures::Captures::new();
    let matched = query_named.do_match(&ast, assignment_id, &mut captures);
    assert!(
        !matched,
        "(_) should skip the unnamed `=` and fail to match"
    );

    // Bare `_` accepts the next child whatever it is, so it matches the
    // unnamed `=` token.
    let query_any = yeast::query!((assignment _ @any));
    let mut captures = yeast::captures::Captures::new();
    let matched = query_any.do_match(&ast, assignment_id, &mut captures);
    assert!(matched, "_ should match the unnamed `=`");
    let any_node = ast.get_node(captures.get_var("any").unwrap()).unwrap();
    assert_eq!(any_node.kind_name(), "=");
    assert!(!any_node.is_named());
}

#[test]
fn test_bare_forms_in_field_position() {
    // The bare `_` and bare-literal forms should be accepted as a
    // field's value, not just in the bare-children position. This is
    // syntactic sugar for `(_)` / `("…")` and goes through the same
    // code paths.
    let ast = parse_input("x = 1");

    let assignment_id = first_child(&ast, ast.get_root());

    // Bare `_` in field position. Captures the named `identifier "x"`
    // child of the `left` field — bare `_` admits unnamed too, but the
    // first child of `left` happens to be named.
    let query = yeast::query!((assignment left: _ @lhs));
    let mut captures = yeast::captures::Captures::new();
    let matched = query.do_match(&ast, assignment_id, &mut captures);
    assert!(matched);
    assert_eq!(
        ast.get_node(captures.get_var("lhs").unwrap())
            .unwrap()
            .kind_name(),
        "identifier"
    );

    // Bare literal in field position. Equivalent to `("=") @op`.
    let query = yeast::query!((assignment child: "=" @op));
    let mut captures = yeast::captures::Captures::new();
    let matched = query.do_match(&ast, assignment_id, &mut captures);
    assert!(matched);
    let op = ast.get_node(captures.get_var("op").unwrap()).unwrap();
    assert_eq!(op.kind_name(), "=");
    assert!(!op.is_named());
}

#[test]
fn test_forward_scan_finds_unnamed_token_late() {
    // The `do` named-wrapper node has three children in its implicit
    // `child` field, in source order: `do` (unnamed kw), the body
    // identifier, and `end` (unnamed kw). Forward-scan semantics let a
    // query for `("end")` skip past the first two and match the third.
    // Without forward-scan, the matcher took the first child unconditionally
    // and failed.
    let ast = parse_input("for x in list do\n  y\nend");

    // Navigate: program > for > do (the body wrapper).
    let for_id = first_child(&ast, ast.get_root());
    let (_, do_id) = ast
        .children(for_id)
        .find(|&(_, id)| {
            let node = ast.get_node(id).unwrap();
            node.kind_name() == "do" && node.is_named()
        })
        .expect("expected to find named `do`");

    let query = yeast::query!((do ("end") @kw));
    let mut captures = yeast::captures::Captures::new();
    let matched = query.do_match(&ast, do_id, &mut captures);
    assert!(matched, "forward-scan should find the `end` keyword");
    let kw = ast.get_node(captures.get_var("kw").unwrap()).unwrap();
    assert_eq!(kw.kind_name(), "end");
    assert!(!kw.is_named());
}

#[test]
fn test_forward_scan_preserves_order() {
    // Bare patterns are scanned left-to-right and consume positions in
    // order. A query for ("end") then ("do") should fail because `do`
    // appears before `end` in the source order; once forward-scan has
    // consumed `end`, the iterator is exhausted.
    let ast = parse_input("for x in list do\n  y\nend");

    let for_id = first_child(&ast, ast.get_root());
    let (_, do_id) = ast
        .children(for_id)
        .find(|&(_, id)| {
            let node = ast.get_node(id).unwrap();
            node.kind_name() == "do" && node.is_named()
        })
        .expect("expected to find named `do`");

    let query = yeast::query!((do ("end") @first ("do") @second));
    let mut captures = yeast::captures::Captures::new();
    let matched = query.do_match(&ast, do_id, &mut captures);
    assert!(!matched, "scan must not go backwards");
}

// ---- Tree builder tests ----

#[test]
fn test_bare_leaf_rule_result_inherits_parsed_source_text() {
    let rules: Vec<Rule> = yeast::rules! {
        input: "tests/input-types.yml",
        output: "tests/node-types.yml",
        [
            (integer) => (identifier),
        ]
    };
    let ast = run_and_ast("x = 1", rules);
    let dump = dump_ast(&ast, ast.get_root(), "x = 1");

    assert_dump_eq(
        &dump,
        r#"
        program
          assignment
            left: identifier "x"
            right: identifier "1"
    "#,
    );
    assert!(ast.reachable_node_ids().into_iter().any(|id| {
        let node = ast.get_node(id).unwrap();
        node.kind_name() == "identifier" && node.opt_string_content().as_deref() == Some("1")
    }));
}

#[test]
fn test_bare_leaf_rule_result_inherits_synthetic_content() {
    let ast = run_ast_with_rules(
        synthetic_integer_ast("synthetic"),
        yeast::rules! {
            input: "tests/input-types.yml",
            output: "tests/node-types.yml",
            [
                rule!((integer) => (identifier)),
            ]
        },
    );
    let dump = dump_ast(&ast, ast.get_root(), "");

    assert_dump_eq(
        &dump,
        r#"
        identifier "synthetic"
    "#,
    );
}

#[test]
fn test_bare_leaf_rule_result_inherits_empty_content() {
    let ast = run_ast_with_rules(
        synthetic_integer_ast(""),
        yeast::rules! {
            input: "tests/input-types.yml",
            output: "tests/node-types.yml",
            [
                (integer) => (identifier),
            ]
        },
    );

    assert!(ast.reachable_node_ids().into_iter().any(|id| {
        let node = ast.get_node(id).unwrap();
        node.kind_name() == "identifier" && node.opt_string_content().as_deref() == Some("")
    }));
}

#[test]
fn test_tree_builder() {
    let input = "x = 1";
    let input_ast = parse_input(input);
    let mut ast = empty_output_ast(input);

    // Swap left and right
    let mut user_ctx = ();
    let mut ctx = yeast::build::BuildCtx::new(&input_ast, &mut ast, &mut user_ctx);
    let left = tree!((identifier "x"));
    let right = tree!((integer "1"));
    let new_id = tree!(
        (program
            child: (assignment
                left: {right}
                right: {left}
            )
        )
    );

    let dump = dump_ast(ctx.output, new_id, input);
    assert_dump_eq(
        &dump,
        r#"
        program
          assignment
            left: integer "1"
            right: identifier "x"
    "#,
    );
}

#[test]
fn test_tree_schema_namespace() {
    assert_eq!(test_tree::SCHEMA, OUTPUT_SCHEMA_YAML);

    let input_ast = parse_input("x = 1");
    let mut output = empty_output_ast("x = 1");
    let mut user_ctx = ();
    let mut ctx = yeast::build::BuildCtx::new(&input_ast, &mut output, &mut user_ctx);
    let assignment = tree!((assignment
        left: (identifier "x")
        right: (integer "1")));
    assert_eq!(
        ctx.output.get_node(assignment).unwrap().kind_name(),
        "assignment"
    );

    let nodes = trees!((identifier "x") (integer "1"));
    assert_eq!(nodes.len(), 2);

    let bare_leaf = tree!((identifier));
    assert_eq!(
        ctx.output.get_node(bare_leaf).unwrap().kind_name(),
        "identifier"
    );
}

#[test]
fn test_query_match_schema_namespace() {
    assert_eq!(test_input::SCHEMA, include_str!("input-types.yml"));
    assert_eq!(test_output::SCHEMA, OUTPUT_SCHEMA_YAML);
}

#[test]
fn test_explicit_context_builders_support_forwarded_templates() {
    let input_ast = parse_input("x = 1");

    let mut output = empty_output_ast("x = 1");
    let mut user_ctx = ();
    let node = build_tree_with_kind!(
        identifier,
        yeast::build::BuildCtx::new(&input_ast, &mut output, &mut user_ctx)
    );
    assert_eq!(output.get_node(node).unwrap().kind_name(), "identifier");

    let mut output = empty_output_ast("x = 1");
    let mut user_ctx = ();
    let nodes = build_trees_with_kind!(
        identifier,
        yeast::build::BuildCtx::new(&input_ast, &mut output, &mut user_ctx)
    );
    assert_eq!(nodes.len(), 1);
    assert_eq!(output.get_node(nodes[0]).unwrap().kind_name(), "identifier");

    let mut output = empty_output_ast("x = 1");
    let mut user_ctx = ();
    let node = build_tree_from_template!(
        (identifier "x"),
        yeast::build::BuildCtx::new(&input_ast, &mut output, &mut user_ctx)
    );
    assert_eq!(output.get_node(node).unwrap().kind_name(), "identifier");
}

/// Builds `(assignment left: … right: [(integer #{value})])`, where a `None`
/// `value` leaves `right` unset rather than producing an `integer` with no
/// content.
fn build_choice_right(
    input_ast: &Ast,
    ast: &mut OutputAst,
    value: Option<yeast::Id>,
) -> (yeast::OutputId, yeast::OutputId) {
    let mut user_ctx = ();
    let mut ctx = yeast::build::BuildCtx::new(input_ast, ast, &mut user_ctx);
    let left = tree!((identifier "x"));
    let root = tree!(
        (assignment
            left: {left}
            right: [(integer #{value})]
        )
    );
    (root, left)
}

#[test]
fn test_choice_is_set_when_the_value_is_present() {
    let input = "x = 1";
    let input_ast = parse_input(input);
    let mut ast = empty_output_ast(input);

    // Any node will do as the interpolated value; `#{…}` renders its source text.
    let some = first_child(&input_ast, input_ast.get_root());

    let (root, _) = build_choice_right(&input_ast, &mut ast, Some(some));
    assert_dump_eq(
        &dump_ast(&ast, root, input),
        r#"
        assignment
          left: identifier "x"
          right: integer "x = 1"
    "#,
    );
}

#[test]
fn test_choice_is_unset_when_the_value_is_absent() {
    let input = "x = 1";
    let input_ast = parse_input(input);
    let mut ast = empty_output_ast(input);

    let (root, _) = build_choice_right(&input_ast, &mut ast, None);
    assert_dump_eq(
        &dump_ast(&ast, root, input),
        r#"
        assignment
          left: identifier "x"
    "#,
    );
}

#[test]
fn test_choice_uses_first_constructible_alternative() {
    let input = "x = 1";
    let input_ast = parse_input(input);
    let mut ast = empty_output_ast(input);

    let mut user_ctx = ();
    let mut ctx = yeast::build::BuildCtx::new(&input_ast, &mut ast, &mut user_ctx);
    let absent: Option<yeast::Id> = None;
    let root = tree!(
        (assignment
            left: [
                (identifier #{absent})
                (identifier "fallback")
            ]
        )
    );

    assert_dump_eq(
        &dump_ast(ctx.output, root, input),
        r#"
        assignment
          left: identifier "fallback"
    "#,
    );
}

#[test]
fn test_choice_guard_skips_an_alternative() {
    let input = "x = 1";
    let input_ast = parse_input(input);
    let mut ast = empty_output_ast(input);

    let mut user_ctx = ();
    let mut ctx = yeast::build::BuildCtx::new(&input_ast, &mut ast, &mut user_ctx);
    let use_first = false;
    let root = tree!(
        (assignment
            left: [
                (identifier "first") if { use_first }
                (identifier "fallback")
            ]
        )
    );

    assert_dump_eq(
        &dump_ast(ctx.output, root, input),
        r#"
        assignment
          left: identifier "fallback"
    "#,
    );
}

#[test]
fn test_choice_fallback_can_reuse_consumed_splice() {
    let input = "x = 1";
    let input_ast = parse_input(input);
    let mut ast = empty_output_ast(input);

    let mut user_ctx = ();
    let mut ctx = yeast::build::BuildCtx::new(&input_ast, &mut ast, &mut user_ctx);
    let items = vec![tree!((identifier "x")), tree!((identifier "y"))];
    let use_first = false;
    let root = tree!(
        (assignment
            left: [
                (left_assignment_list
                    child: {items}
                    child: (identifier "first")) if { use_first }
                (left_assignment_list
                    child: {items}
                    child: (identifier "fallback"))
            ]
        )
    );

    assert_dump_eq(
        &dump_ast(ctx.output, root, input),
        r#"
        assignment
          left:
            left_assignment_list
              identifier "x"
              identifier "y"
              identifier "fallback"
    "#,
    );
}

#[derive(Clone, Default)]
struct InterpolationContext {
    counter: u64,
}

#[test]
fn test_output_template_interpolations_clone_user_context() {
    let input = "x = 1";
    let input_ast = parse_input(input);
    let mut ast = empty_output_ast(input);
    let mut user_ctx = InterpolationContext::default();
    let mut ctx = yeast::build::BuildCtx::new(&input_ast, &mut ast, &mut user_ctx);
    let source = tree!((identifier "source"));

    let nodes = trees!(
        (call
            location: {
                ctx.counter += 1;
                source
            }
            method: {
                ctx.counter += 1;
                let value = ctx.counter.to_string();
                ctx.literal("identifier", &value)
            }
            receiver: (identifier #{
                ctx.counter += 1;
                ctx.counter
            })
        )
        {
            ctx.counter += 1;
            let value = ctx.counter.to_string();
            [ctx.literal("identifier", &value)]
        }
    );

    assert_eq!(ctx.counter, 0);
    assert_eq!(nodes.len(), 2);
    assert_dump_eq(
        &dump_ast(ctx.output, nodes[0], input),
        r#"
        call
          method: identifier "1"
          receiver: identifier "1"
    "#,
    );
    assert_dump_eq(
        &dump_ast(ctx.output, nodes[1], input),
        r#"
        identifier "1"
    "#,
    );
}

#[test]
fn test_interpolation_preserves_build_ctx_method_borrowing() {
    let input = "x = 1";
    let input_ast = parse_input(input);
    let mut ast = empty_output_ast(input);
    let mut user_ctx = InterpolationContext::default();
    let mut ctx = yeast::build::BuildCtx::new(&input_ast, &mut ast, &mut user_ctx);
    let source = tree!((identifier "source"));

    let node = tree!((call
        method: {
            ctx.literal("identifier", &ctx.source_text(source))
        }
    ));

    assert_dump_eq(
        &dump_ast(ctx.output, node, input),
        r#"
        call
          method: identifier "source"
    "#,
    );
}

#[test]
fn test_interpolation_preserves_user_context_assignment() {
    let input = "x = 1";
    let input_ast = parse_input(input);
    let mut ast = empty_output_ast(input);
    let mut user_ctx = InterpolationContext::default();
    let mut ctx = yeast::build::BuildCtx::new(&input_ast, &mut ast, &mut user_ctx);

    let node = tree!((identifier #{
        *ctx = InterpolationContext { counter: 1 };
        ctx.counter
    }));

    assert_eq!(ctx.counter, 0);
    assert_dump_eq(
        &dump_ast(ctx.output, node, input),
        r#"
        identifier "1"
    "#,
    );
}

#[test]
fn test_interpolation_accepts_borrowed_build_ctx() {
    fn build_identifier(
        ctx: &mut yeast::build::BuildCtx<'_, InterpolationContext>,
    ) -> yeast::OutputId {
        tree!((identifier #{
            ctx.counter += 1;
            ctx.counter
        }))
    }

    let input = "x = 1";
    let input_ast = parse_input(input);
    let mut ast = empty_output_ast(input);
    let mut user_ctx = InterpolationContext::default();
    let mut ctx = yeast::build::BuildCtx::new(&input_ast, &mut ast, &mut user_ctx);

    let node = build_identifier(&mut ctx);
    assert_eq!(ctx.counter, 0);
    assert_dump_eq(
        &dump_ast(ctx.output, node, input),
        r#"
        identifier "1"
    "#,
    );
}

#[derive(Clone, Default)]
struct BorrowedInterpolationContext {
    locations: Vec<yeast::OutputId>,
}

#[test]
fn test_interpolation_accepts_value_borrowed_from_context() {
    let input = "x = 1";
    let input_ast = parse_input(input);
    let mut ast = empty_output_ast(input);
    let mut user_ctx = BorrowedInterpolationContext::default();
    let mut ctx = yeast::build::BuildCtx::new(&input_ast, &mut ast, &mut user_ctx);
    let location = tree!((identifier "location"));
    ctx.locations.push(location);
    let locations = ctx.locations.iter();

    tree!((call location: {locations}));
}

#[test]
fn test_location_interpolation_materializes_context_iterator() {
    let input = "x = 1";
    let input_ast = parse_input(input);
    let mut ast = empty_output_ast(input);
    let mut user_ctx = BorrowedInterpolationContext::default();
    let mut ctx = yeast::build::BuildCtx::new(&input_ast, &mut ast, &mut user_ctx);
    let location = tree!((identifier "location" location: {input_ast.get_root()}));
    ctx.locations.push(location);

    let call = tree!((call location: {ctx.locations.drain(..)}));

    assert_eq!(ctx.locations, vec![location]);
    assert_eq!(ctx.output.get_node(call).unwrap().byte_range(), 0..5);
}

#[test]
fn test_root_choice_returns_an_optional_node() {
    let input = "x = 1";
    let input_ast = parse_input(input);
    let mut ast = empty_output_ast(input);
    let node_count = ast.nodes().len();

    let mut user_ctx = ();
    let mut ctx = yeast::build::BuildCtx::new(&input_ast, &mut ast, &mut user_ctx);
    let absent: Option<yeast::Id> = None;
    let missing = tree!([(identifier #{absent})]);
    assert_eq!(missing, None);
    assert_eq!(ctx.output.nodes().len(), node_count);

    let root = tree!([
        (identifier #{absent})
        (identifier "fallback")
    ])
    .unwrap();
    assert_dump_eq(
        &dump_ast(ctx.output, root, input),
        r#"
        identifier "fallback"
    "#,
    );

    let source = ctx.ast().get_root();
    let located = tree!([
        (identifier #{absent})
        (identifier "located fallback" location: {source})
    ])
    .unwrap();
    assert_eq!(
        ctx.output.get_node(located).unwrap().source_range(),
        ctx.ast().get_node(source).unwrap().source_range()
    );
}

#[test]
fn test_choice_preflights_dependencies_before_constructing() {
    let input = "x = 1";
    let input_ast = parse_input(input);
    let mut ast = empty_output_ast(input);
    let node_count = ast.nodes().len();

    let mut user_ctx = ();
    let mut ctx = yeast::build::BuildCtx::new(&input_ast, &mut ast, &mut user_ctx);
    let absent: Option<yeast::Id> = None;
    let root = tree!(
        (assignment
            left: [
                (left_assignment_list
                    child: (identifier "would-be-orphan")
                    child: (identifier #{absent}))
                (identifier "fallback")
            ]
        )
    );

    assert_eq!(ctx.output.nodes().len(), node_count + 2);
    assert_dump_eq(
        &dump_ast(ctx.output, root, input),
        r#"
        assignment
          left: identifier "fallback"
    "#,
    );
}

#[test]
fn test_choice_propagates_through_nested_nodes() {
    let input = "x = 1";
    let input_ast = parse_input(input);
    let mut ast = empty_output_ast(input);

    let mut user_ctx = ();
    let mut ctx = yeast::build::BuildCtx::new(&input_ast, &mut ast, &mut user_ctx);

    // The absent value sits two levels below the choice, so the whole
    // `left_assignment_list` subtree is abandoned along with it.
    let absent: Option<yeast::Id> = None;
    let right = tree!((integer "1"));
    let root = tree!(
        (assignment
            left: [(left_assignment_list child: (identifier #{absent}))]
            right: {right}
        )
    );

    assert_dump_eq(
        &dump_ast(ctx.output, root, input),
        r#"
        assignment
          right: integer "1"
    "#,
    );
}

#[test]
fn test_innermost_choice_catches_first() {
    let input = "x = 1";
    let input_ast = parse_input(input);
    let mut ast = empty_output_ast(input);

    let mut user_ctx = ();
    let mut ctx = yeast::build::BuildCtx::new(&input_ast, &mut ast, &mut user_ctx);

    // The inner choice catches, so only `child` is dropped; `left` survives.
    let absent: Option<yeast::Id> = None;
    let root = tree!(
        (assignment
            left: [
                (left_assignment_list child: [(identifier #{absent})])
            ]
        )
    );

    assert_dump_eq(
        &dump_ast(ctx.output, root, input),
        r"
        assignment
          left: left_assignment_list
    ",
    );
}

// ---- Rule tests ----

// These rules use field names from node-types.yml, which extends the
// tree-sitter-ruby grammar with named fields for nodes that only have
// unnamed children in tree-sitter (e.g. block_body.stmt, block_parameters.parameter).
fn ruby_rules() -> Vec<Rule> {
    let assign_rule: Rule = yeast::rule!(
        (assignment
            left: (left_assignment_list
                (identifier)* @left
            )
            right: (_) @right
        )
        =>
        (assignment
            left: (identifier "assignment_tmp")
            right: {right}
        )
        {left.iter().enumerate().map(|(i, &lhs)|
            tree!(
                (assignment
                    left: {lhs}
                    right: (element_reference
                        object: (identifier "assignment_tmp")
                        index: (integer #{i})
                    )
                )
            )
        )}
    );

    let for_rule: Rule = yeast::rule!(
        (for
            pattern: (_) @pat
            value: (in (_) @val)
            body: (do (_)* @body)
        )
        =>
        (call
            receiver: {val}
            method: (identifier "each")
            block: (block
                parameters: (block_parameters
                    parameter: (identifier "loop_tmp")
                )
                body: (block_body
                    stmt: (assignment
                        left: {pat}
                        right: (identifier "loop_tmp")
                    )
                    stmt: {body}
                )
            )
        )
    );

    vec![assign_rule, for_rule]
}

#[test]
fn test_desugar_multiple_assignment() {
    let dump = run_and_dump("x, y = e", ruby_rules());
    assert_dump_eq(
        &dump,
        r#"
        program
          assignment
            left: identifier "assignment_tmp"
            right: identifier "e"
          assignment
            left: identifier "x"
            right:
              element_reference
                object: identifier "assignment_tmp"
                index: integer "0"
          assignment
            left: identifier "y"
            right:
              element_reference
                object: identifier "assignment_tmp"
                index: integer "1"
    "#,
    );
}

#[test]
fn test_desugar_for_loop() {
    let dump = run_and_dump("for x in list do\n  y\nend", ruby_rules());
    assert_dump_eq(
        &dump,
        r#"
        program
          call
            block:
              block
                body:
                  block_body
                    stmt:
                      assignment
                        left: identifier "x"
                        right: identifier "loop_tmp"
                      identifier "y"
                parameters:
                  block_parameters
                    parameter: identifier "loop_tmp"
            method: identifier "each"
            receiver: identifier "list"
    "#,
    );
}

#[derive(Clone, Default)]
struct GuardTestContext {
    enabled: bool,
}

fn guarded_integer_rules() -> Vec<Rule<GuardTestContext>> {
    vec![
        yeast::rule!(
            (integer) @raw
            where ctx.enabled && ast.source_text(raw) == "1"
            =>
            identifier {
                assert!(ctx.enabled);
                tree!((identifier "guarded"))
            }
        ),
        yeast::rule!((integer) => (identifier "fallback")),
    ]
}

#[test]
fn test_rule_guard_reads_raw_capture_and_user_context() {
    fn run(input: &str, enabled: bool) -> String {
        let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
        let schema =
            yeast::node_types_yaml::schema_from_yaml_with_language(OUTPUT_SCHEMA_YAML, &lang)
                .unwrap();
        let phases = vec![Phase::new(
            "test",
            with_passthrough_rules(guarded_integer_rules()),
        )];
        let runner = Runner::with_schema(lang, &schema, &phases);
        let user_ctx = GuardTestContext { enabled };
        let ast = runner.run_with_ctx(input, &user_ctx).unwrap();
        dump_ast(&ast, ast.get_root(), input)
    }

    assert_dump_eq(
        &run("1", true),
        r#"
        program
          identifier "guarded"
    "#,
    );
    assert_dump_eq(
        &run("2", true),
        r#"
        program
          identifier "fallback"
    "#,
    );
    assert_dump_eq(
        &run("1", false),
        r#"
        program
          identifier "fallback"
    "#,
    );
}

#[test]
fn test_rule_guard_binds_optional_and_repeated_raw_captures() {
    fn rules() -> Vec<Rule> {
        vec![
            yeast::rule!(
                (array (_)? @first (_)* @rest)
                where first.is_some() && rest.is_empty()
                =>
                (identifier "single")
            ),
            yeast::rule!((array) => (identifier "multiple")),
        ]
    }

    assert_dump_eq(
        &run_and_dump("[1]", rules()),
        r#"
        program
          identifier "single"
    "#,
    );
    assert_dump_eq(
        &run_and_dump("[1, 2]", rules()),
        r#"
        program
          identifier "multiple"
    "#,
    );
}

#[test]
fn test_multiple_translation_phases_are_rejected() {
    let assignment_to_first: Rule = yeast::rule!(
        (assignment
            left: (_) @left
            right: (_) @right
        )
        => (first_node left: {left} right: {right})
    );
    let first_to_second: Rule = yeast::rule!(
        (first_node
            left: (_) @left
            right: (_) @right
        )
        => (second_node left: {left} right: {right})
    );

    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let schema =
        yeast::node_types_yaml::schema_from_yaml_with_language(OUTPUT_SCHEMA_YAML, &lang).unwrap();
    let phases = vec![
        Phase::new("first", with_passthrough_rules(vec![assignment_to_first])),
        Phase::new("second", with_passthrough_rules(vec![first_to_second])),
    ];
    let runner: Runner = Runner::with_schema(lang, &schema, &phases);
    let error = runner.run("x = 1").unwrap_err();
    assert!(error.contains("requires exactly one translation phase"));
}

fn swap_assignment_rule() -> Rule {
    yeast::rule!(
        (assignment
            left: (_) @left
            right: (_) @right
        )
        =>
        (assignment
            left: {right}
            right: {left}
        )
    )
}

#[test]
fn test_rule_output_is_not_reprocessed() {
    // Translation applies a rule once to an input node and does not match
    // rules against the output node.
    let dump = run_and_dump("x = 1", vec![swap_assignment_rule()]);
    assert_dump_eq(
        &dump,
        r#"
        program
          assignment
            left: integer "1"
            right: identifier "x"
    "#,
    );
}

/// Helper: an exhaustive set of rules covering every node reachable via
/// captures when translating `"x = 1"`.
fn translation_xeq1_rules() -> Vec<Rule> {
    vec![
        yeast::rule!(
            (program (_)* @stmts)
            =>
            (program stmt: {stmts})
        ),
        yeast::rule!(
            (assignment left: (_) @left right: (_) @right)
            =>
            (first_node left: {left} right: {right})
        ),
        yeast::rule!((identifier) => (identifier "ID")),
        yeast::rule!((integer) => (integer "INT")),
    ]
}

#[test]
fn test_translation_phase() {
    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let schema =
        yeast::node_types_yaml::schema_from_yaml_with_language(OUTPUT_SCHEMA_YAML, &lang).unwrap();
    let phases = vec![Phase::new("translate", translation_xeq1_rules())];
    let runner: Runner = Runner::with_schema(lang, &schema, &phases);

    let input = "x = 1";
    let ast = runner.run(input).unwrap();
    let dump = dump_ast(&ast, ast.get_root(), input);
    assert_dump_eq(
        &dump,
        r#"
        program
          stmt:
            first_node
              left: identifier "ID"
              right: integer "INT"
    "#,
    );
}

#[test]
fn test_translation_phase_errors_when_no_rule_matches() {
    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let schema =
        yeast::node_types_yaml::schema_from_yaml_with_language(OUTPUT_SCHEMA_YAML, &lang).unwrap();
    // Drop the `integer` rule so the recursion has no rule for `integer`.
    let mut rules = translation_xeq1_rules();
    rules.pop();
    let phases = vec![Phase::new("translate", rules)];
    let runner: Runner = Runner::with_schema(lang, &schema, &phases);

    let err = runner
        .run("x = 1")
        .expect_err("expected translation to error on unmatched node");
    assert_eq!(err, "no rule matched node of kind 'integer'");
}

#[test]
fn test_translation_phase_catches_panics() {
    fn panic_during_translation() -> Vec<yeast::OutputId> {
        panic!("deliberate translation panic")
    }

    let schema = yeast::node_types_yaml::schema_from_yaml(OUTPUT_SCHEMA_YAML).unwrap();
    let rules: Vec<Rule> = vec![yeast::rule!(
        (integer)
        =>
        integer {
            panic_during_translation()
        }
    )];
    let phases = [Phase::new("translate", rules)];
    let runner: Runner = Runner::with_schema_no_language(&schema, &phases);

    let err = runner
        .run_from_ast(synthetic_integer_ast("1"))
        .expect_err("expected translation panic to become an error");
    assert_eq!(
        err,
        "YEAST translation panicked: deliberate translation panic"
    );
}

#[test]
fn test_guard_runs_before_capture_translation() {
    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let schema =
        yeast::node_types_yaml::schema_from_yaml_with_language(OUTPUT_SCHEMA_YAML, &lang).unwrap();
    let rules: Vec<Rule> = vec![
        yeast::rule!(
            (program (_)* @stmts)
            =>
            (program stmt: {stmts})
        ),
        // There is deliberately no rule for `identifier`. If this
        // rule translated `@left` before binding it raw in the guard, the run
        // would fail instead of evaluating the guard and falling through to
        // the next assignment rule.
        yeast::rule!(
            (assignment left: (_) @left)
            where ast.source_text(left) == "not-x"
            =>
            (first_node left: {left})
        ),
        yeast::rule!((assignment) => (identifier "fallback")),
    ];
    let phases = vec![Phase::new("translate", rules)];
    let runner: Runner = Runner::with_schema(lang, &schema, &phases);

    let input = "x = 1";
    let ast = runner.run(input).unwrap();
    let dump = dump_ast(&ast, ast.get_root(), input);
    assert_dump_eq(
        &dump,
        r#"
        program
          stmt: identifier "fallback"
    "#,
    );
}

#[test]
fn test_interpolation_context_propagates_to_nested_guard_without_mutating_caller() {
    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let schema =
        yeast::node_types_yaml::schema_from_yaml_with_language(OUTPUT_SCHEMA_YAML, &lang).unwrap();
    let rules: Vec<Rule<GuardTestContext>> = vec![
        yeast::rule!(
            (program (_) @stmt)
            =>
            (program stmt: {ctx.enabled = true; stmt})
        ),
        yeast::rule!(
            (integer)
            where ctx.enabled
            =>
            (identifier "guarded")
        ),
    ];
    let phases = vec![Phase::new("translate", rules)];
    let runner = Runner::with_schema(lang, &schema, &phases);
    let user_ctx = GuardTestContext { enabled: false };

    let input = "1";
    let ast = runner.run_with_ctx(input, &user_ctx).unwrap();
    assert!(!user_ctx.enabled);
    let dump = dump_ast(&ast, ast.get_root(), input);
    assert_dump_eq(
        &dump,
        r#"
        program
          stmt: identifier "guarded"
    "#,
    );
}

/// Translation must apply rules to *captured* nodes, even if the rule
/// returns a captured child verbatim. A buggy implementation that only
/// recurses into the children of the rule's output (rather than into the
/// captures) would leave the returned capture untransformed.
#[test]
fn test_translation_recurses_into_returned_capture() {
    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let schema =
        yeast::node_types_yaml::schema_from_yaml_with_language(OUTPUT_SCHEMA_YAML, &lang).unwrap();
    let rules: Vec<Rule> = vec![
        yeast::rule!(
            (program (_)* @stmts)
            =>
            (program stmt: {stmts})
        ),
        // Returns the captured `left` verbatim, discarding `right`.
        yeast::rule!(
            (assignment left: (_) @left right: (_) @right)
            =>
            identifier { left }
        ),
        yeast::rule!((identifier) => (identifier "ID")),
        yeast::rule!((integer) => (integer "INT")),
    ];
    let phases = vec![Phase::new("translate", rules)];
    let runner: Runner = Runner::with_schema(lang, &schema, &phases);

    let input = "x = 1";
    let ast = runner.run(input).unwrap();
    let dump = dump_ast(&ast, ast.get_root(), input);
    // `left` is an `identifier`; translation must apply the identifier rule to
    // it before the assignment transform returns it verbatim.
    assert_dump_eq(
        &dump,
        r#"
        program
          stmt: identifier "ID"
    "#,
    );
}

/// Translation must NOT descend into the children of the rule's output.
/// A rule may legitimately wrap a captured node in fresh output-schema nodes
/// that have no matching rule of their own (since rule patterns target the
/// input schema). Recursing into the output would erroneously try to find
/// rules for those wrapper kinds and fail.
#[test]
fn test_translation_does_not_recurse_into_wrapper_output() {
    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let schema =
        yeast::node_types_yaml::schema_from_yaml_with_language(OUTPUT_SCHEMA_YAML, &lang).unwrap();
    let rules: Vec<Rule> = vec![
        yeast::rule!(
            (program (_)* @stmts)
            =>
            (program stmt: {stmts})
        ),
        // Wraps `left` in nested `first_node`/`second_node` output kinds.
        // Neither wrapper kind has a matching rule, so a buggy implementation
        // that recurses into the wrapper's children would error.
        yeast::rule!(
            (assignment left: (_) @left right: (_) @right)
            =>
            (first_node
                left: (second_node left: {left} right: {right})
                right: {left}
            )
        ),
        yeast::rule!((identifier) => (identifier "ID")),
        yeast::rule!((integer) => (integer "INT")),
    ];
    let phases = vec![Phase::new("translate", rules)];
    let runner: Runner = Runner::with_schema(lang, &schema, &phases);

    let input = "x = 1";
    let ast = runner.run(input).unwrap();
    let dump = dump_ast(&ast, ast.get_root(), input);
    assert_dump_eq(
        &dump,
        r#"
        program
          stmt:
            first_node
              left:
                second_node
                  left: identifier "ID"
                  right: integer "INT"
              right: identifier "ID"
    "#,
    );
}

/// Captures remain raw until they are consumed by a structural interpolation.
#[test]
fn test_capture_is_translated_when_interpolated() {
    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let schema =
        yeast::node_types_yaml::schema_from_yaml_with_language(OUTPUT_SCHEMA_YAML, &lang).unwrap();
    let rules: Vec<Rule> = vec![
        yeast::rule!(
            (program (_)* @stmts)
            =>
            (program stmt: {stmts})
        ),
        yeast::rule!(
            (assignment left: (_) @raw_lhs right: (_) @rhs)
            =>
            call {
                let text = ctx.source_text(raw_lhs);
                tree!((call
                    method: (identifier #{text.as_str()})
                    receiver: {rhs}))
            }
        ),
        yeast::rule!((identifier) => (identifier "ID")),
        yeast::rule!((integer) => (integer "INT")),
    ];
    let phases = vec![Phase::new("translate", rules)];
    let runner: Runner = Runner::with_schema(lang, &schema, &phases);

    let input = "x = 1";
    let ast = runner.run(input).unwrap();
    let dump = dump_ast(&ast, ast.get_root(), input);
    assert_dump_eq(
        &dump,
        r#"
        program
          stmt:
            call
              method: identifier "x"
              receiver: integer "INT"
    "#,
    );
}

/// Calling `ctx.translate(...)` explicitly translates a capture before it is
/// consumed by an output template.
#[test]
fn test_capture_can_be_translated_explicitly() {
    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let schema =
        yeast::node_types_yaml::schema_from_yaml_with_language(OUTPUT_SCHEMA_YAML, &lang).unwrap();
    let rules: Vec<Rule> = vec![
        yeast::rule!(
            (program (_)* @stmts)
            =>
            (program stmt: {stmts})
        ),
        yeast::rule!(
            (assignment left: (_) @raw_lhs right: (_) @rhs)
            =>
            call {
                let translated_lhs = ctx.translate(raw_lhs);
                tree!((call
                    method: {translated_lhs}
                    receiver: {rhs}))
            }
        ),
        yeast::rule!((identifier) => (identifier "ID")),
        yeast::rule!((integer) => (integer "INT")),
    ];
    let phases = vec![Phase::new("translate", rules)];
    let runner: Runner = Runner::with_schema(lang, &schema, &phases);

    let input = "x = 1";
    let ast = runner.run(input).unwrap();
    let dump = dump_ast(&ast, ast.get_root(), input);
    assert_dump_eq(
        &dump,
        r#"
        program
          stmt:
            call
              method: identifier "ID"
              receiver: integer "INT"
    "#,
    );
}

// ---- Children tests ----

#[test]
fn test_children_yields_field_names() {
    let ast = parse_input("x = 1");
    let program = ast.get_root();

    let program_children: Vec<_> = ast.children(program).collect();
    assert_eq!(program_children.len(), 1);
    let (field, assignment) = program_children[0];
    assert_eq!(field, None);
    assert_eq!(ast.get_node(assignment).unwrap().kind_name(), "assignment");

    let fields: Vec<_> = ast
        .children(assignment)
        .filter(|&(_, id)| ast.get_node(id).unwrap().is_named())
        .map(|(field, _)| field)
        .collect();
    assert_eq!(fields, [Some("left"), Some("right")]);
}

/// Regression test: `#{capture}` in a template must render the *source text*
/// of the captured node, not its arena `OutputId`. Captures are bound as `OutputId`,
/// whose `YeastDisplay` impl resolves to the captured node's source text.
#[test]
fn test_hash_brace_renders_capture_source_text() {
    let rule: Rule = rule!(
        (call
            method: (identifier) @name
            receiver: (identifier) @recv
        )
        =>
        (call
            method: (identifier #{name})
            receiver: (identifier #{recv})
            arguments: (argument_list)
        )
    );
    let dump = run_and_dump("foo.bar()", vec![rule]);
    assert_dump_eq(
        &dump,
        r#"
        program
          call
            arguments: argument_list
            method: identifier "bar"
            receiver: identifier "foo"
    "#,
    );
}

#[test]
fn test_choice_accepts_optional_translated_capture() {
    let rule: Rule = rule!(
        (call method: (identifier) @name)
        =>
        (call
            method: [(identifier #{Some(name)})]
            arguments: (argument_list)
        )
    );
    let dump = run_and_dump("foo()", vec![rule]);
    assert_dump_eq(
        &dump,
        r#"
        program
          call
            arguments: argument_list
            method: identifier "foo"
    "#,
    );
}

/// Regression test: non-`OutputId` values in `#{expr}` still render via their
/// `Display` impl (covered by `YeastDisplay`'s blanket impls for primitives).
#[test]
fn test_hash_brace_renders_integer_expression() {
    let rule: Rule = rule!(
        (identifier) @_
        =>
        (identifier #{1 + 2})
    );
    let dump = run_and_dump("foo", vec![rule]);
    assert_dump_eq(
        &dump,
        r#"
        program
          identifier "3"
    "#,
    );
}

/// Regression test: `(kind #{capture})` should inherit the captured node's
/// source location, not the full source range of the matched rule root.
#[test]
fn test_hash_brace_uses_capture_location_for_leaf() {
    let rule: Rule = rule!(
        (call
            method: (identifier) @name
            receiver: (identifier) @recv
        )
        =>
        (call
            method: (identifier #{name})
            receiver: (identifier #{recv})
            arguments: (argument_list)
        )
    );

    let ast = run_and_ast("foo.bar()", vec![rule]);

    let mut bar_ids: Vec<yeast::OutputId> = Vec::new();
    for id in ast.reachable_node_ids() {
        let Some(node) = ast.get_node(id) else {
            continue;
        };
        if node.kind_name() == "identifier" && ast.source_text(id) == "bar" {
            bar_ids.push(id);
        }
    }

    assert_eq!(bar_ids.len(), 1, "expected exactly one identifier 'bar'");
    let bar = ast.get_node(bar_ids[0]).unwrap();

    assert_eq!(bar.start_byte(), 4);
    assert_eq!(bar.end_byte(), 7);
}

/// Regression test: tokens matched by a rule but elided from the output still
/// contribute to the source location of the synthesized replacement node.
#[test]
fn test_elided_tokens_contribute_to_replacement_location() {
    let rule: Rule = rule!(
        (call
            method: (identifier) @name
            receiver: (identifier) @recv
        )
        =>
        (call
            method: {name}
        )
    );

    let ast = run_and_ast("foo.bar()", vec![rule]);
    let call_ids: Vec<yeast::OutputId> = ast
        .reachable_node_ids()
        .into_iter()
        .filter(|&id| {
            ast.get_node(id)
                .is_some_and(|node| node.kind_name() == "call")
        })
        .collect();

    assert_eq!(call_ids.len(), 1, "expected exactly one reachable call");
    let call_id = call_ids[0];
    let call = ast.get_node(call_id).unwrap();

    assert_eq!(call.start_byte(), 0);
    assert_eq!(call.end_byte(), 9);
}

/// Nested nodes constructed by a rule derive their location from their own
/// children rather than inheriting the range of the rule's matched root.
#[test]
fn test_nested_synthetic_node_uses_child_location() {
    let rule: Rule = rule!(
        (call
            method: (identifier) @name
            receiver: (identifier) @recv
        )
        =>
        (call
            method: {name}
            receiver: {recv}
            arguments: (argument_list argument: {recv})
        )
    );

    let ast = run_and_ast("foo.bar()", vec![rule]);
    let call = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| ast.get_node(id))
        .find(|node| node.kind_name() == "call")
        .expect("call exists");
    assert_eq!(call.byte_range(), 0..9);

    let arguments = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| ast.get_node(id))
        .find(|node| node.kind_name() == "argument_list")
        .expect("argument list exists");
    assert_eq!(arguments.byte_range(), 0..3);
}

/// A nested node with no explicit range or located children gets an empty
/// location at the start of the rule's matched node.
#[test]
fn test_source_less_nested_node_uses_empty_match_start() {
    let rule: Rule = rule!(
        (call
            method: (identifier) @name
            receiver: (identifier) @recv
        )
        =>
        (call
            method: {name}
            receiver: {recv}
            arguments: (argument_list)
        )
    );

    let ast = run_and_ast("foo.bar()", vec![rule]);
    let arguments = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| ast.get_node(id))
        .find(|node| node.kind_name() == "argument_list")
        .expect("argument list exists");
    let range = arguments.source_range().unwrap();
    assert_eq!(range.start_byte..range.end_byte, 0..0);
}

/// An explicit empty range at byte zero is a real location, not the sentinel
/// for an absent location, and therefore contributes to parent ranges.
#[test]
fn test_empty_range_at_file_start_contributes_to_parent() {
    use std::collections::BTreeMap;

    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let schema =
        yeast::node_types_yaml::schema_from_yaml_with_language(OUTPUT_SCHEMA_YAML, &lang).unwrap();
    let mut ast = OutputAst::with_schema(schema);
    let empty = Range {
        start_byte: 0,
        end_byte: 0,
        start_point: Point::new(0, 0),
        end_point: Point::new(0, 0),
    };
    let child =
        ast.create_named_token_with_range("identifier", "synthetic".to_owned(), Some(empty));
    let fields = BTreeMap::from([(ast.field_id_for_name("method").unwrap(), vec![child])]);
    let parent = ast.create_node_with_range(
        ast.id_for_node_kind("call").unwrap(),
        NodeContent::DynamicString(String::new()),
        fields,
        true,
        None,
    );

    assert_eq!(ast.get_node(parent).unwrap().source_range(), Some(empty));
}

/// A rule that only unwraps and returns a translated capture must not widen
/// that capture to the wrapper's source range.
#[test]
fn test_returned_capture_keeps_its_location() {
    let rule: Rule = rule!(
        (call method: (identifier) @name)
        =>
        identifier { name }
    );

    let ast = run_and_ast("foo.bar()", vec![rule]);
    let identifier = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| ast.get_node(id))
        .find(|node| node.kind_name() == "identifier")
        .expect("identifier exists");
    assert_eq!(identifier.byte_range(), 4..7);
}

#[test]
fn test_location_field_overrides_derived_location() {
    let rule: Rule = rule!(
        (assignment
            left: (identifier) @left
            right: (integer) @right)
        =>
        (call
            method: {left}
            location: {right})
    );

    let ast = run_and_ast("x = 1", vec![rule]);
    let call = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| ast.get_node(id))
        .find(|node| node.kind_name() == "call")
        .expect("call exists");

    assert_eq!(call.byte_range(), 4..5);
}

#[test]
fn test_location_none_makes_result_root_locationless() {
    let rule: Rule = rule!(
        (call method: (identifier) @method)
        =>
        (call method: {method} location: none)
    );

    let ast = run_and_ast("foo.bar()", vec![rule]);
    let call = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| ast.get_node(id))
        .find(|node| node.kind_name() == "call")
        .expect("call exists");
    assert_eq!(call.source_range(), None);
}

/// A nested `location: none` node stays locationless and does not widen its
/// parent's derived range with an empty range at the match start.
#[test]
fn test_location_none_nested_node_does_not_widen_parent() {
    let rule: Rule = rule!(
        (call method: (identifier) @method)
        =>
        (call
            method: (identifier "outer")
            receiver: (call
                method: {method}
                arguments: (argument_list location: none)))
    );

    let ast = run_and_ast("foo.bar()", vec![rule]);
    let nodes: Vec<_> = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| ast.get_node(id))
        .collect();
    let arguments = nodes
        .iter()
        .find(|node| node.kind_name() == "argument_list")
        .expect("argument list exists");
    assert_eq!(arguments.source_range(), None);

    let mut call_ranges: Vec<_> = nodes
        .iter()
        .filter(|node| node.kind_name() == "call")
        .map(|node| node.byte_range())
        .collect();
    call_ranges.sort_by_key(|range| (range.start, range.end));
    // Without `location: none`, the inner call would be widened to 0..7.
    assert_eq!(call_ranges, [0..9, 4..7]);
}

#[test]
fn test_multiple_location_fields_combine_iterable_locations() {
    let rule: Rule = rule!(
        (assignment
            left: (identifier) @left
            right: (integer) @right)
        =>
        (call
            method: {left}
            arguments: (argument_list
                location: {[left]}
                location: {[right, left]}))
    );

    let ast = run_and_ast("x = 1", vec![rule]);
    let arguments = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| ast.get_node(id))
        .find(|node| node.kind_name() == "argument_list")
        .expect("argument list exists");

    assert_eq!(arguments.byte_range(), 0..5);
}

#[test]
fn test_location_and_named_fields_are_evaluated_left_to_right() {
    let rule: Rule = rule!(
        (assignment
            left: (identifier) @left
            right: (integer) @right)
        =>
        call {
            let mut order = Vec::new();
            let call = tree!((call
                location: {order.push("first location"); left}
                method: {order.push("method"); left}
                location: {order.push("second location"); right}
                arguments: {order.push("arguments"); right}));
            assert_eq!(
                order,
                ["first location", "method", "second location", "arguments"]
            );
            call
        }
    );

    run_and_ast("x = 1", vec![rule]);
}

#[test]
fn test_location_field_is_available_on_literal_nodes() {
    let rule: Rule = rule!(
        (assignment
            left: (identifier) @left
            right: (integer) @right)
        =>
        (identifier "synthetic" location: {right})
    );

    let ast = run_and_ast("x = 1", vec![rule]);
    let identifier = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| ast.get_node(id))
        .find(|node| node.kind_name() == "identifier")
        .expect("identifier exists");

    assert_eq!(identifier.byte_range(), 4..5);
}

#[test]
fn test_location_field_accepts_ranges() {
    let rule: Rule = rule!(
        (assignment
            left: (identifier) @left
            right: (integer) @right)
        =>
        (identifier "synthetic"
            location: {ctx.source_range(right).unwrap().empty_at_end()})
    );

    let ast = run_and_ast("x = 1", vec![rule]);
    let identifier = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| ast.get_node(id))
        .find(|node| node.kind_name() == "identifier")
        .expect("identifier exists");

    assert_eq!(identifier.byte_range(), 5..5);
}

#[test]
fn test_location_field_accepts_optional_ranges() {
    let rule: Rule = rule!(
        (assignment
            left: (identifier) @left
            right: (integer) @right)
        =>
        (identifier "synthetic"
            location: {ctx.source_range(right).map(|range| range.empty_at_end())})
    );

    let ast = run_and_ast("x = 1", vec![rule]);
    let identifier = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| ast.get_node(id))
        .find(|node| node.kind_name() == "identifier")
        .expect("identifier exists");

    assert_eq!(identifier.byte_range(), 5..5);
}

#[test]
fn test_ignored_location_field_is_excluded_from_rule_result_location() {
    let rule: Rule = rule!(
        (assignment
            left: (identifier) @left)
        =>
        (call method: {left})
    );

    let language: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let config = DesugaringConfig::new()
        .with_ignored_location_fields(["right"])
        .add_phase("test", with_passthrough_rules(vec![rule]))
        .with_output_node_types_yaml(OUTPUT_SCHEMA_YAML);
    let runner: Runner = Runner::from_config(language, &config).unwrap();
    let ast = runner.run("x = 1").unwrap();
    let call = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| ast.get_node(id))
        .find(|node| node.kind_name() == "call")
        .expect("call exists");
    assert_eq!(call.byte_range(), 0..4);
}

/// Nodes allocated by an explicit recursive translation belong to that nested
/// rule invocation, even when the outer rule returns one directly.
#[test]
fn test_explicit_recursive_translation_keeps_nested_rule_location() {
    let program: Rule = rule!(
        (program (_)* @stmts)
        =>
        (program stmt: {stmts})
    );
    let unwrap: Rule = rule!(
        (call method: (identifier) @name)
        =>
        identifier {
            ctx.translate(name)
                .into_iter()
                .next()
                .expect("identifier translation produced no result")
        }
    );
    let translate_identifier: Rule = rule!((identifier) @identifier => (identifier #{identifier}));

    let lang: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let schema =
        yeast::node_types_yaml::schema_from_yaml_with_language(OUTPUT_SCHEMA_YAML, &lang).unwrap();
    let phases = vec![Phase::new(
        "translate",
        vec![program, unwrap, translate_identifier],
    )];
    let runner: Runner = Runner::with_schema(lang, &schema, &phases);
    let ast = runner.run("foo.bar()").unwrap();
    let identifier = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| ast.get_node(id))
        .find(|node| node.kind_name() == "identifier")
        .expect("identifier exists");
    assert_eq!(identifier.byte_range(), 4..7);
}

/// A `location` field assigns the captured node's range only to its node.
#[test]
fn test_location_field_assigns_capture_range_to_node_only() {
    let rule: Rule = rule!(
        (call
            method: (identifier) @name
            receiver: (identifier) @recv
        ) @source
        =>
        call {
            let arguments = tree!((argument_list
                argument: (integer "0")
                location: {source}));
            tree!((call method: {name} receiver: {recv} arguments: {arguments}))
        }
    );

    let ast = run_and_ast("foo.bar()", vec![rule]);
    let arguments = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| ast.get_node(id))
        .find(|node| node.kind_name() == "argument_list")
        .expect("argument list exists");
    assert_eq!(arguments.byte_range(), 0..9);

    let integer = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| ast.get_node(id))
        .find(|node| node.kind_name() == "integer")
        .expect("integer exists");
    assert_eq!(integer.byte_range(), 0..0);
}

/// Multiple `location` fields assign their union only to their node.
#[test]
fn test_multiple_location_fields_assign_union_to_node_only() {
    let rule: Rule = rule!(
        (call
            method: (identifier) @name
            receiver: (identifier) @recv
        )
        =>
        call {
            let arguments = tree!((argument_list
                argument: (integer "0")
                location: {recv}
                location: {name}));
            tree!((call method: {name} receiver: {recv} arguments: {arguments}))
        }
    );

    let ast = run_and_ast("foo.bar()", vec![rule]);
    let arguments = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| ast.get_node(id))
        .find(|node| node.kind_name() == "argument_list")
        .expect("argument list exists");
    assert_eq!(arguments.byte_range(), 0..7);

    let integer = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| ast.get_node(id))
        .find(|node| node.kind_name() == "integer")
        .expect("integer exists");
    assert_eq!(integer.byte_range(), 0..0);
}

/// Explicit ranges on multiple results must not be widened to the range of the
/// input node matched by the rule.
#[test]
fn test_explicitly_located_multiple_results_keep_their_ranges() {
    let rule: Rule = rule!(
        (assignment
            left: (identifier) @left
            right: (integer) @right)
        =>
        identifier* {
            let left_text = ctx.source_text(left);
            let right_text = ctx.source_text(right);
            let left_range = ctx.source_range(left);
            let right_range = ctx.source_range(right);
            vec![
                ctx.literal_with_source_range("identifier", &left_text, left_range),
                ctx.literal_with_source_range("identifier", &right_text, right_range),
            ]
        }
    );

    let ast = run_and_ast("x = 1", vec![rule]);
    let mut ranges: Vec<_> = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| {
            let node = ast.get_node(id)?;
            (node.kind_name() == "identifier").then(|| (ast.source_text(id), node.byte_range()))
        })
        .collect();
    ranges.sort_by_key(|(_, range)| range.start);

    assert_eq!(
        ranges,
        vec![("x".to_string(), 0..1), ("1".to_string(), 4..5)]
    );
}

/// A range-backed node already carries an exact parsed range and must not be
/// finalized as a synthetic result.
#[test]
fn test_range_backed_result_keeps_its_range() {
    use std::collections::BTreeMap;

    let rule: Rule = rule!(
        (assignment left: (identifier) @left)
        =>
        identifier {
            let range = ctx.source_range(left).unwrap();
            let kind = ctx.output.id_for_node_kind("identifier").unwrap();
            ctx.create_node_with_range(
                kind,
                NodeContent::Range(range),
                BTreeMap::new(),
                true,
                None,
            )
        }
    );

    let ast = run_and_ast("x = 1", vec![rule]);
    let identifiers: Vec<_> = ast
        .reachable_node_ids()
        .into_iter()
        .filter_map(|id| {
            let node = ast.get_node(id)?;
            (node.kind_name() == "identifier").then(|| (ast.source_text(id), node.byte_range()))
        })
        .collect();

    assert_eq!(identifiers, vec![("x".to_string(), 0..1)]);
}

// ---- `rules!` macro tests (compile-time type-checking) ----

/// `rules!` should accept well-typed rules using the bare-rule-body
/// syntax (no inner `rule!` invocations) and produce a `Vec<Rule>` that
/// behaves identically to a plain `vec![rule!(...)]` list.
#[test]
fn test_rules_macro_accepts_bare_rule_body() {
    let rules: Vec<Rule> = yeast::rules! {
        input: "tests/input-types.yml",
        output: "tests/node-types.yml",
        [
            (assignment
                left: (_) @left
                right: (_) @right
            )
            =>
            (assignment
                left: {right}
                right: {left}
            ),
        ]
    };

    let dump = run_and_dump("x = 1", rules);
    assert_dump_eq(
        &dump,
        r#"
        program
          assignment
            left: integer "1"
            right: identifier "x"
    "#,
    );
}

#[test]
fn test_rules_macro_accepts_bare_guarded_rule() {
    let rules: Vec<Rule> = yeast::rules! {
        input: "tests/input-types.yml",
        output: "tests/node-types.yml",
        [
            (integer) @raw
            where ast.source_text(raw) == "1"
            =>
            (identifier "guarded"),

            (integer) => (identifier "fallback"),
        ]
    };

    let dump = run_and_dump("1", rules);
    assert_dump_eq(
        &dump,
        r#"
        program
          identifier "guarded"
    "#,
    );
}

/// Backwards-compat: explicit `rule!(...)` invocations inside `rules!`
/// should still type-check and behave the same as the bare form.
#[test]
fn test_rules_macro_accepts_explicit_rule_macro() {
    let rules: Vec<Rule> = yeast::rules! {
        input: "tests/input-types.yml",
        output: "tests/node-types.yml",
        [
            rule!(
                (assignment
                    left: (_) @left
                    right: (_) @right
                )
                =>
                (assignment
                    left: {right}
                    right: {left}
                )
            ),
        ]
    };
    assert_eq!(rules.len(), 1);
}

/// `rules!` should pass through items that aren't bare rule bodies or
/// `rule!(...)` calls (e.g. helper-function calls returning a `Rule`),
/// without type-checking them. Bare and explicit rules in the same list
/// still get checked.
#[test]
fn test_rules_macro_allows_non_rule_items() {
    fn extra() -> yeast::Rule {
        rule!((identifier) => (identifier "extra"))
    }
    let rules: Vec<Rule> = yeast::rules! {
        input: "tests/input-types.yml",
        output: "tests/node-types.yml",
        [
            (integer) => (integer "checked"),
            extra(),
        ]
    };
    assert_eq!(rules.len(), 2);
}

/// `rules!` should accept lists that mix bare-rule and explicit-rule items.
#[test]
fn test_rules_macro_mixes_bare_and_explicit_forms() {
    let rules: Vec<Rule> = yeast::rules! {
        input: "tests/input-types.yml",
        output: "tests/node-types.yml",
        [
            (integer) => (integer "I"),
            rule!((identifier) => (identifier "S")),
        ]
    };
    assert_eq!(rules.len(), 2);
}

// ---- Rule-body return-type annotation tests ----
//
// The annotation form `=> kind [? | *] { rust_body }` is the future
// interface for Rust-bodied rules: the schema-vocabulary annotation
// declares the rule's output kind for static analysis. Today's codegen
// does NOT yet consume the annotation (it just adapts the returned
// value to `Vec<OutputId>` via `IntoFieldIds`); these tests only exercise
// the parser + the runtime-equivalence property.

/// Annotation form with `*` (repeated): the rule body returns a
/// `Vec<OutputId>` and the annotation says the outputs are `assignment`s.
#[test]
fn test_rule_annotation_repeated() {
    // Behaviourally equivalent to a two-node splice template.
    let r: Rule = rule!(
        (assignment left: (_) @l right: (_) @r)
        =>
        assignment* {
            let a1 = tree!((assignment left: {l} right: {r}));
            let a2 = tree!((assignment left: {r} right: {l}));
            vec![a1, a2]
        }
    );
    let ast = run_and_ast("x = 1", vec![r]);
    // Just verify the run completes without a schema error; two
    // top-level `assignment` nodes should appear as siblings.
    let mut count = 0usize;
    for id in ast.reachable_node_ids() {
        if let Some(n) = ast.get_node(id)
            && n.kind_name() == "assignment"
        {
            count += 1;
        }
    }
    assert!(
        count >= 2,
        "expected at least two assignment nodes, got {count}"
    );
}

/// Annotation form with `?` (optional): the rule body returns
/// `Option<OutputId>`. This uses `None` so the rule effectively deletes the
/// node.
#[test]
fn test_rule_annotation_optional_none() {
    // Delete every `integer` (returning None yields no output nodes).
    let r: Rule = rule!(
        (integer) @lit
        =>
        integer? {
            let _ = lit;
            None::<yeast::OutputId>
        }
    );
    let ast = run_and_ast("42", vec![r]);
    // No integer node should survive.
    for id in ast.reachable_node_ids() {
        if let Some(n) = ast.get_node(id) {
            assert_ne!(n.kind_name(), "integer", "integer should have been deleted");
        }
    }
}

/// Annotation form (single): the rule body returns a bare `OutputId`.
#[test]
fn test_rule_annotation_single() {
    // Identity on assignment nodes, expressed with the annotation form.
    let r: Rule = rule!(
        (assignment left: (_) @l right: (_) @r)
        =>
        assignment {
            tree!((assignment left: {l} right: {r}))
        }
    );
    let ast = run_and_ast("x = 1", vec![r]);
    let mut has_assignment = false;
    for id in ast.reachable_node_ids() {
        if let Some(n) = ast.get_node(id)
            && n.kind_name() == "assignment"
        {
            has_assignment = true;
        }
    }
    assert!(has_assignment, "expected an assignment node");
}
