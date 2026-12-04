use std::mem;

use codeql_extractor::extractor::desugaring;
use std::cell::RefCell;
use std::rc::Rc;
use yeast::{DesugaringConfig, Rule};

yeast::tree_schema! {
    swift_tree,
    "ast_types.yml",
}

use swift_tree::{tree, trees};

yeast::query_match_schema! {
    swift_output_query,
    "ast_types.yml",
}

use swift_output_query::query_match as output_query_match;

yeast::query_match_schema! {
    swift_input_query,
    "swift_node_types.yml",
}

use swift_input_query::query_match as input_query_match;

const STRING_VALUE_TABLE: &str = "unified_string_literal_interpreted";

/// User context propagated from outer rules down to the inner rules that
/// emit the corresponding output declarations, so that each emitted node
/// is born with the outer information (name, type, modifiers, etc.)
/// already set — no schema-invalid intermediate state requiring
/// post-hoc mutation.
#[derive(Clone, Default)]
struct SwiftContext {
    /// Name node for the property name. Set by the accessor-bearing
    /// `variableDecl` rule before translating the accessor block; read by the
    /// inner `accessorDecl` rules to name each `accessor_declaration`.
    property_name_node: Option<yeast::OutputId>,
    /// Translated type node for the property type. Set by the
    /// accessor-bearing `variableDecl` rule; read by the inner `accessorDecl`
    /// rules for both the getter return type and its `newValue`/`oldValue`
    /// parameter type, when available.
    property_type: Option<yeast::OutputId>,
    /// Translated outer modifiers to attach to each child of a flattening
    /// outer rule — e.g. the `let`/`var` binding modifier, attributes and
    /// modifiers (`static`, `public`, …) on each `patternBinding` of a
    /// `variableDecl`, or on each accessor of a property.
    outer_modifiers: Vec<yeast::OutputId>,
    /// True when the current child of a flattening outer rule is not
    /// the first one — its inner rule should emit a
    /// `chained_declaration` modifier so the original grouping can be
    /// recovered downstream.
    is_chained: bool,
    /// True while translating the parameters of a `functionType`. swift-syntax
    /// models a function type's parameters with the same `tupleTypeElement`
    /// kind as a tuple type's elements, so the shared `tupleTypeElement` rule
    /// reads this to emit a `parameter` (function-type parameter) rather than
    /// an `argument` (tuple element). The `tupleType` / `functionType` rules
    /// each set it for their direct children, so nested types are translated
    /// in the correct context.
    in_function_type: bool,
    /// True while translating a pattern. Optional chaining in this context is
    /// represented as an `Optional.some` call rather than being unwrapped.
    in_pattern: bool,
    /// True when a conditional compilation block should be translated into an
    /// if expression.
    conditional_compilation_as_expr: bool,
    /// When iterating over the clauses of a conditional compilation block, this
    /// holds the tail of the clauses that have already been translated.
    conditional_compilation_tail: Option<yeast::OutputId>,
    /// True when translating the `ifConfigDecl` / `ifConfigClause`s of a
    /// postfix conditional compilation expression.
    in_postfix_conditional_compilation: bool,
    /// When translating the body of a postfix conditional compilation clause,
    /// holds the leading baseless `memberAccessExpr` that should receive
    /// `#base` as its receiver.
    postfix_conditional_leading_expr: Option<yeast::Id>,
    /// The enclosing `subscriptDecl`, set while translating its accessor
    /// block so the inner `accessorDecl` rule emits `subscript` methods
    /// rather than property accessors, and while translating its parameters,
    /// since unlike function parameters, a subscript parameter with a single
    /// name has no argument label. It is cleared when translating accessor
    /// bodies.
    subscript: Option<SubscriptContext>,
    /// Number of `#` delimiters of the enclosing raw string literal, set by
    /// the string literal rules before translating their segments so that
    /// escape sequences (`\#n`) are recognised correctly.
    string_pounds: usize,
    /// Interpreted values keyed by their output string literal.
    interpreted_strings: Rc<RefCell<Vec<(yeast::OutputId, String)>>>,
}

/// The parts of a `subscriptDecl` shared by its getter and setter. These are
/// kept untranslated so that each emitted method gets its own copy.
#[derive(Clone)]
struct SubscriptContext {
    keyword: yeast::Id,
    modifiers: Vec<yeast::Id>,
    type_params: Vec<yeast::Id>,
    params: Vec<yeast::Id>,
    return_type: yeast::Id,
}

impl SwiftContext {
    /// Clear the context fields that must not propagate into an
    /// expression / statement / body subtree.
    ///
    /// Mirrors `Default::default()` for `SwiftContext` today, but is a
    /// named method so future context fields can opt in or out of
    /// clearing here per-field.
    ///
    /// Called before recursively translating a body / initializer
    /// slot. Most rules mutate `ctx` in place — the framework invokes
    /// each rule with a private clone of the user context, so
    /// mutations are discarded on rule exit anyway. Output-template
    /// interpolations additionally restore the context after evaluation,
    /// preventing mutations from leaking into sibling fields.
    fn reset(&mut self) {
        let interpreted_strings = Rc::clone(&self.interpreted_strings);
        *self = SwiftContext::default();
        self.interpreted_strings = interpreted_strings;
    }
}

/// Creates a `string_literal` located at `location` whose interpreted value is
/// the concatenation of the interpreted `segments` (`stringSegment` nodes).
fn make_string_literal(
    ctx: &mut yeast::build::BuildCtx<'_, SwiftContext>,
    location: yeast::Id,
    segments: &[yeast::Id],
    pounds: usize,
) -> yeast::OutputId {
    let interpreted: String = segments
        .iter()
        .map(|&segment| interpret_string_segment(&ctx.source_text(segment), pounds))
        .collect();
    let literal = tree!((string_literal #{location}));
    ctx.interpreted_strings
        .borrow_mut()
        .push((literal, interpreted));
    literal
}

/// Gets the number of `#` characters in a raw string delimiter.
fn pound_count(ctx: &yeast::build::BuildCtx<'_, SwiftContext>, pounds: Option<yeast::Id>) -> usize {
    pounds.map_or(0, |p| {
        ctx.source_text(p).chars().filter(|&c| c == '#').count()
    })
}

/// Holds if every node in `nodes` is a `stringSegment` (no interpolations).
fn all_string_segments(ast: &yeast::Ast, nodes: &[yeast::Id]) -> bool {
    nodes.iter().all(|&n| {
        ast.get_node(n)
            .is_some_and(|node| node.kind_name() == "stringSegment")
    })
}

/// Interprets the text of a string literal segment: resolves escape sequences
/// (whose delimiter is a backslash followed by `pounds` `#` characters, for raw
/// strings) and normalises line endings to `\n`.
///
/// swift-syntax already excludes the quotes, the indentation of multi-line
/// literals, and escaped newlines (line continuations) from segment text.
/// Malformed escape sequences are kept verbatim.
fn interpret_string_segment(raw: &str, pounds: usize) -> String {
    let delimiter = format!("\\{}", "#".repeat(pounds));
    let mut result = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        if let Some(escape) = rest.strip_prefix(delimiter.as_str())
            && let Some((value, len)) = interpret_escape(escape)
        {
            result.push_str(&value);
            rest = &escape[len..];
            continue;
        } else if c == '\r' {
            result.push('\n');
            let after = &rest[1..];
            rest = after.strip_prefix('\n').unwrap_or(after);
            continue;
        }
        result.push(c);
        rest = &rest[c.len_utf8()..];
    }
    result
}

/// Interprets the escape sequence at the start of `text` (just after the escape
/// delimiter), returning its value and the number of bytes consumed.
fn interpret_escape(text: &str) -> Option<(String, usize)> {
    let simple = match text.chars().next()? {
        '0' => '\0',
        '\\' => '\\',
        't' => '\t',
        'n' => '\n',
        'r' => '\r',
        '"' => '"',
        '\'' => '\'',
        'u' => {
            let body = text.strip_prefix("u{")?;
            let end = body.as_bytes().iter().take(9).position(|&b| b == b'}')?;
            let digits = &body[..end];
            if digits.is_empty()
                || digits.len() > 8
                || !digits.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                return None;
            }
            let value = char::from_u32(u32::from_str_radix(digits, 16).ok()?)?;
            return Some((value.to_string(), "u{".len() + end + 1));
        }
        _ => return None,
    };
    Some((simple.to_string(), 1))
}

fn implicit_parameterless_initializer(
    ctx: &mut yeast::build::BuildCtx<'_, SwiftContext>,
    members: &[yeast::OutputId],
) -> Option<yeast::OutputId> {
    let has_explicit_initializer = members.iter().copied().any(|member| {
        output_query_match!(
            member,
            (constructor_declaration) => { true },
            _ => { false },
        )
    });
    (!has_explicit_initializer).then(|| {
        tree!((constructor_declaration
            modifier: (modifier "generated")
            name_node: (identifier "init")
            body: (block)))
    })
}

/// Combine a list of boolean sub-conditions into a single expression by
/// left-folding with the infix `&&` operator. Used by control-flow
/// rules (`if`, `guard`, `while`, `repeat-while`), which carry one or
/// more comma-separated conditions that the target
/// AST represents as a single `condition:` field. Panics on an empty
/// input because every caller's grammar guarantees at least one
/// condition.
fn and_chain(
    ctx: &mut yeast::build::BuildCtx<'_, SwiftContext>,
    conds: Vec<yeast::Id>,
) -> yeast::OutputId {
    ctx.translate(conds)
        .into_iter()
        .reduce(|acc, elem| {
            let operator_range = ctx.empty_source_range_between(acc, elem);
            let operator = ctx.literal_with_source_range("infix_operator", "&&", operator_range);
            tree!((binary_expr operator: {operator} left: {acc} right: {elem}))
        })
        .expect("control-flow statement must have at least one condition")
}

/// Return the only pattern unchanged when there is exactly one, otherwise
/// wrap the list in an `or_pattern`.
fn make_or_pattern(
    ctx: &mut yeast::build::BuildCtx<'_, SwiftContext>,
    items: Vec<yeast::Id>,
) -> yeast::OutputId {
    let items = ctx.translate(items);
    if items.len() == 1 {
        items[0]
    } else {
        tree!((or_pattern pattern: {items}))
    }
}

fn parameter_pattern(
    ctx: &mut yeast::build::BuildCtx<'_, SwiftContext>,
    name: yeast::Id,
) -> yeast::OutputId {
    if ctx.source_text(name) == "_" {
        tree!((ignore_pattern #{name}))
    } else {
        tree!((identifier #{name}))
    }
}

/// Translate a multi-part identifier (for example `Foo.Bar.Baz`) into a
/// `member_access_expr` chain rooted at a `name_node` for the first
/// part. Panics on an empty input because the grammar's `_+` quantifier
/// guarantees at least one part.
fn member_chain(
    ctx: &mut yeast::build::BuildCtx<'_, SwiftContext>,
    parts: Vec<yeast::Id>,
) -> yeast::OutputId {
    let mut iter = parts.into_iter();
    let first = iter
        .next()
        .expect("identifier with `part:` must have at least one part");
    let init = tree!((identifier #{first}));
    iter.fold(
        init,
        |acc, elem| tree!((member_access_expr base: {acc} member_name_node: (identifier #{elem}))),
    )
}

/// The accessor-specific parts of a subscript getter or setter.
struct SubscriptAccessor {
    /// Modifiers written on the accessor itself, such as `nonmutating`.
    modifiers: Vec<yeast::Id>,
    /// For a setter, the explicit name of its new-value parameter (the `v` in
    /// `set(v) { ... }`), if any, and the token at which to locate an implicit
    /// `newValue`.
    new_value_param: Option<(Option<yeast::Id>, yeast::Id)>,
    /// The raw accessor body, if any.
    body: Option<yeast::Id>,
}

/// Emit a `function_declaration` named `subscript` for one accessor of a
/// subscript. The shared parts of the subscript (modifiers, generic and value
/// parameters and the element type) are translated afresh for each accessor,
/// so a getter/setter pair each get their own copy. A setter takes the new
/// value as an extra trailing parameter named `#newValue` and has no return
/// type.
fn subscript_method(
    ctx: &mut yeast::build::BuildCtx<'_, SwiftContext>,
    sub: SubscriptContext,
    accessor: SubscriptAccessor,
) -> yeast::OutputId {
    let is_chained = ctx.is_chained;
    let sub_ctx = sub.clone();
    let SubscriptAccessor {
        modifiers,
        new_value_param,
        body,
    } = accessor;
    let accessor_modifiers = trees!({ modifiers });
    ctx.reset();
    let SubscriptContext {
        keyword: kw,
        modifiers,
        type_params,
        params,
        return_type,
    } = sub;
    if let Some((param_name, spec)) = new_value_param {
        let implicit_param_name = param_name.is_none().then_some("newValue");
        tree!((function_declaration
        modifier: {modifiers}
        modifier: {accessor_modifiers}
        modifier: [(modifier "chained_declaration") if { is_chained }]
        name_node: (identifier #{kw})
        type_parameter: {type_params}
        parameter: {ctx.subscript = Some(sub_ctx); params}
        // The new value is passed as a named parameter with the reserved
        // external name `#newValue`, so it can't clash with the index
        // parameters (including omitted defaults).
        parameter: [
            (parameter
                external_name_node: (identifier "#newValue" location: {spec})
                pattern: (identifier #{param_name})
                type: {return_type}
                location: {param_name})
            (parameter
                modifier: (modifier "generated")
                external_name_node: (identifier "#newValue" location: {spec})
                pattern: (identifier #{implicit_param_name} location: {spec})
                type: {return_type}
                location: {spec})
        ]
        body: [
            {ctx.translate_one(body.unwrap())} if { body.is_some() }
            (block)
        ]))
    } else {
        tree!((function_declaration
        modifier: {modifiers}
        modifier: {accessor_modifiers}
        modifier: [(modifier "chained_declaration") if { is_chained }]
        name_node: (identifier #{kw})
        type_parameter: {type_params}
        parameter: {ctx.subscript = Some(sub_ctx); params}
        return_type: {return_type}
        body: [
            {ctx.translate_one(body.unwrap())} if { body.is_some() }
            (block)
        ]))
    }
}

/// Get the first input child in `field` of `node`, or `None` if the field is
/// absent or empty.
fn input_child(
    ctx: &yeast::build::BuildCtx<'_, SwiftContext>,
    node: yeast::Id,
    field: &str,
) -> Option<yeast::Id> {
    let field = ctx.ast().field_id_for_name(field)?;
    ctx.ast()
        .get_node(node)?
        .field_children(field)
        .first()
        .copied()
}

/// Find the leading baseless `memberAccessExpr` (`.member`) in a postfix
/// conditional compilation clause body. Returns `None` if the clause starts
/// with a baseless `postfixIfConfigExpr` instead.
fn find_leading_member_access(
    ctx: &yeast::build::BuildCtx<'_, SwiftContext>,
    mut node: yeast::Id,
) -> Option<yeast::Id> {
    loop {
        let kind = ctx.ast().get_node(node).expect("postfix node").kind_name();
        // Since a postfix `#if` body starts with `.` or `#if`, walking the
        // postfix spine reaches the leading `.member` or baseless `#if`.
        let field = match kind {
            "memberAccessExpr" | "postfixIfConfigExpr" => "base",
            "functionCallExpr" | "subscriptCallExpr" => "calledExpression",
            _ => "expression",
        };
        let Some(child) = input_child(ctx, node, field) else {
            return (kind == "memberAccessExpr").then_some(node);
        };
        node = child;
    }
}

/// Translate a conditional compilation clause body into a `block`.
fn conditional_compilation_body(
    ctx: &mut yeast::build::BuildCtx<'_, SwiftContext>,
    is_postfix: bool,
    items: Vec<yeast::Id>,
) -> yeast::OutputId {
    if !is_postfix {
        tree!((block stmt: {items}))
    } else if let Some(&suffix) = items.first() {
        ctx.postfix_conditional_leading_expr = find_leading_member_access(ctx, suffix);
        let statements = ctx.translate(items);
        ctx.postfix_conditional_leading_expr = None;
        tree!((block stmt: {statements}))
    } else {
        // An empty clause in a postfix `#if` evaluates to `#base`.
        let end = ctx.source_range.map(yeast::Range::empty_at_end);
        tree!((block stmt: (identifier "#base" location: {end}) location: {end}))
    }
}

#[allow(clippy::too_many_lines)]
fn translation_rules() -> Vec<Rule<SwiftContext>> {
    yeast::rules! {
        input: "swift_node_types.yml",
        output: "ast_types.yml",
        [
        // ---- Top-level ----
        // These rules translate the swift-syntax AST (camelCase kind names),
        // produced by the sibling `adapter` module from swift-syntax JSON.
        // Known kinds without dedicated rules become `unsupported_node`;
        // genuinely unknown kinds become `unhandled_node`.
        //
        // `sourceFile` holds its top-level statements in an (elided)
        // `statements` collection; each element is a `codeBlockItem` wrapping
        // the real node.
        rule!(
            (sourceFile statements: _* @items)
            =>
            (top_level body: (block stmt: {items}))
        ),
        // `codeBlockItem` wraps a top-level statement. It is a simple unwrapper,
        // but a single wrapped `variableDecl` can translate to *several*
        // declarations (`let x = 1, y = 2`), so the wrapped node is captured with
        // `_*` and the result annotated `stmt*` to splice all of them.
        rule!(
            (codeBlockItem item: (ifConfigDecl) @item)
            =>
            stmt* {
                ctx.conditional_compilation_as_expr = true;
                ctx.translate(item)
            }
        ),
        rule!((codeBlockItem item: _* @item) => stmt* { item }),
        // ---- Literals ----
        // swift-syntax does not distinguish the lexical integer/string forms
        // (hex/binary/octal, single- vs multi-line, raw): each is a single
        // `*LiteralExpr` kind, so one rule per literal type suffices.
        rule!((integerLiteralExpr) @node => expr {
            tree!((int_literal #{node}))
        }),
        rule!((floatLiteralExpr) @node => expr {
            tree!((float_literal #{node}))
        }),
        rule!((booleanLiteralExpr) @node => expr {
            tree!((boolean_literal #{node}))
        }),
        rule!((nilLiteralExpr) @node => expr {
            tree!((builtin_expr #{node}))
        }),
        rule!((simpleStringLiteralExpr segments: _* @segments) @node => expr {
            make_string_literal(&mut ctx, node, &segments, 0)
        }),
        // A string literal without interpolations (including multi-line and
        // raw literals, whose content swift-syntax may split into several
        // segments) becomes a single string literal.
        rule!(
            (stringLiteralExpr openingPounds: _? @pounds segments: _* @segments) @node
            where all_string_segments(ast, &segments)
            =>
            expr {
                let pounds = pound_count(&ctx, pounds);
                make_string_literal(&mut ctx, node, &segments, pounds)
            }
        ),
        rule!(
            (stringLiteralExpr openingPounds: _? @pounds segments: _* @segments)
            =>
            (string_interpolation_expr element: {
                ctx.string_pounds = pound_count(&ctx, pounds);
                segments
            })
        ),
        rule!((stringSegment) @segment => expr {
            let pounds = ctx.string_pounds;
            make_string_literal(&mut ctx, segment, &[segment], pounds)
        }),
        rule!(
            (expressionSegment expressions: _* @expressions)
            =>
            (call_expr
                callee: (builtin_expr "interpolation")
                argument: {expressions})
        ),
        rule!((regexLiteralExpr) @node => expr {
            tree!((regex_literal #{node}))
        }),
        // ---- Names ----
        // A function reference spelled with argument labels (`f(x:y:z:)`) is a
        // `declReferenceExpr` carrying `argumentNames`. Mark it unsupported for
        // now (rather than let the bare-name rule below treat it as a plain
        // reference), so downstream QL isn't handed a malformed reference. In
        // the future this should become a lambda expression. Matched before the
        // bare-name rule.
        rule!(
            (declReferenceExpr argumentNames: (declNameArguments))
            =>
            (unsupported_node)
        ),
        rule!((declReferenceExpr baseName: (identifier) @name) => expr {
            tree!((identifier #{name}))
        }),
        // A bare name reference (`x`), and an operator used as a value (`+` in
        // `reduce(0, +)`), are both `declReferenceExpr`; its `baseName` is the
        // referenced identifier / operator symbol.
        rule!((declReferenceExpr baseName: @name) => (identifier #{name})),
        // A discard `_` used as an expression — e.g. the target of a discarding
        // assignment `_ = x`. swift-syntax models it as a `discardAssignmentExpr`.
        rule!((discardAssignmentExpr wildcard: @w) => (ignore_pattern #{w})),
        // A generic specialization in expression position (`C<Foo>`,
        // `Array<Int>`) is represented by swift-syntax as a
        // `genericSpecializationExpr`. When used as a call target
        // (`C<Foo>()`), this should become a `call_expr` whose callee is a
        // `generic_type_expr`, so we map it directly to that shape.
        rule!(
            (genericSpecializationExpr
                expression: (declReferenceExpr baseName: @name)
                genericArgumentClause: (genericArgumentClause arguments: (genericArgument argument: @args)*))
            =>
            (generic_type_expr
                base: (identifier #{name})
                type_argument: {args})
        ),
        // ---- Operators ----
        // The parser front-end folds operator chains into nested
        // `infixOperatorExpr`s by precedence (see swift-syntax-rs), so
        // `1 + 2 * 3` arrives here already structured.
        //
        // A `binaryOperatorExpr` wraps the operator token; unwrap it to the
        // operator leaf. Used by `infixOperatorExpr` (folded) and `sequenceExpr`
        // (unresolved).
        rule!((binaryOperatorExpr operator: @op) => (infix_operator #{op})),
        // A `binaryOperator`-based `infixOperatorExpr` represents both ordinary
        // binary applications (`a + b`) and compound assignments (`x += y`).
        // Both have the same target AST shape; the QL library distinguishes
        // assignments by the operator spelling.
        rule!(
            (infixOperatorExpr leftOperand: @l operator: (binaryOperatorExpr) @op rightOperand: @r)
            =>
            (binary_expr left: {l} operator: (infix_operator #{op}) right: {r})
        ),
        // Plain assignment (`x = y`). In a folded chain the `=` is represented
        // by an `assignmentExpr` node rather than a `binaryOperatorExpr`.
        rule!(
            (infixOperatorExpr leftOperand: @l operator: (assignmentExpr) @op rightOperand: @r)
            =>
            (binary_expr left: {l} operator: (infix_operator #{op}) right: {r})
        ),
        // In an unresolved `sequenceExpr` (below) the operator positions are not
        // only `binaryOperatorExpr`s: a plain assignment (`=`), an `as`/`is` cast
        // and the ternary `?:` can also appear unfolded. Map each to an
        // `infix_operator` (keeping its spelling) so the sequence stays a clean
        // alternation of operands and operators instead of dropping the operator
        // to an opaque `unsupported_node`. These bare nodes only occur inside an
        // unresolved sequence — folded forms are handled by the dedicated rules
        // above (assignment) and below (`ternaryExpr`).
        rule!((assignmentExpr) @op => (infix_operator #{op})),
        rule!((unresolvedAsExpr) @op => (infix_operator #{op})),
        rule!((unresolvedIsExpr) @op => (infix_operator #{op})),
        // The ternary is a three-part operator (`? thenExpr :`) that *wraps* a
        // nested expression. Splice it into `?`, the then-expression, `:` so the
        // then-expression survives as a real (traversable) operand rather than
        // being buried in an opaque token.
        rule!(
            (unresolvedTernaryExpr questionMark: @q thenExpression: @then colon: @c)
            =>
            expr_or_operator* {
                trees!((infix_operator #{q}) {then} (infix_operator #{c}))
            }
        ),
        // Escape hatch: an operator chain the front-end could not resolve
        // (because it uses an operator of unknown precedence, e.g. imported from
        // another module) stays a flat `sequenceExpr`. Preserve it as an
        // `unresolved_operator_sequence` whose elements alternate operands and
        // infix operators, rather than guessing a structure.
        rule!((sequenceExpr elements: _* @els) => (unresolved_operator_sequence element: {els})),
        // Prefix unary operators (`!a`, `-x`).
        rule!((prefixOperatorExpr operator: @op expression: @operand) => (unary_expr operator: (prefix_operator #{op}) operand: {operand})),
        // Postfix unary operators (e.g., `x!`, `x...`, `x++`).
        rule!(
            (postfixOperatorExpr expression: @operand operator: @op)
            =>
            (unary_expr operator: (postfix_operator #{op}) operand: {operand})
        ),
        // In-out expressions, `&x`, are translated to unary expressions.
        rule!(
            (inOutExpr ampersand: @amp expression: @operand)
            =>
            (unary_expr operator: (prefix_operator #{amp}) operand: {operand})
        ),
        // A parenthesised expression has a single tuple element; elide the
        // grouping and preserve the expression itself. Actual tuple literals
        // retain their translated labeled elements as `argument` children.
        rule!((tupleExpr
            elements: (labeledExpr label: _? @lbl expression: @element)
            elements: _* @rest)
            where rest.is_empty() && lbl.is_none() => expr { element }),
        rule!((tupleExpr elements: _* @elements) => (tuple_expr element: {elements})),
        // A code block contains its statements directly.
        rule!((codeBlock statements: _* @stmts) => (block stmt: {stmts})),
        rule!((accessorBlock accessors: (codeBlockItem)* @stmts) => (block stmt: {stmts})),
        // ---- Properties with accessors ----
        // A computed property with an implicit getter (`var a: T { <stmts> }`)
        // becomes a single `accessor_declaration` of kind `get`. This form is
        // self-contained (no context threading). It must precede the plain
        // `variableDecl` rules, which would otherwise match and drop the accessor
        // block.
        rule!(
            (variableDecl
                attributes: _* @attrs
                modifiers: _* @mods
                bindingSpecifier: @spec
                bindings: (patternBinding
                    pattern: (identifierPattern identifier: @name)
                    typeAnnotation: (typeAnnotation type: @ty)
                    accessorBlock: (accessorBlock accessors: (codeBlockItem)+) @body))
            =>
            (accessor_declaration
                modifier: (modifier #{spec})
                modifier: {attrs}
                modifier: {mods}
                name_node: (identifier #{name})
                return_type: {ty}
                accessor_kind: {ctx.literal_at_start_of("accessor_kind", "get", body)}
                body: {body})
        ),
        // A property with an explicit accessor block. swift-syntax makes both
        // shapes plain `accessorDecl`s, so they are told apart by the presence
        // of an initializer:
        //
        //  * With an initializer (`var x: T = e { willSet {…} didSet {…} }`) it is
        //    a *stored* property with observers: emit the backing
        //    `variable_declaration` first, then one `accessor_declaration` per
        //    observer.
        //  * Without an initializer (`var v: T { get set }`, incl. protocol
        //    requirements) it is a *computed* property: no backing variable.
        //
        // In both cases the type is published so every accessor carries it, and
        // the first emitted declaration is unchained and every
        // subsequent one is tagged `chained_declaration` (the `!result.is_empty()`
        // test). Must precede the plain `variableDecl` rules.
        rule!(
            (variableDecl
                attributes: _* @attrs
                modifiers: _* @mods
                bindingSpecifier: @spec
                bindings: (patternBinding
                    pattern: (identifierPattern identifier: @name)
                    typeAnnotation: (typeAnnotation type: @ty)
                    initializer: (initializerClause value: @val)?
                    accessorBlock: (accessorBlock accessors: (accessorDecl)+ @accessors)))
            =>
            member* {
                let ty = ctx.translate_one(ty);
                // The binding (`let`/`var`) leads, then attributes then modifiers,
                // matching the plain `variableDecl` rule.
                ctx.outer_modifiers = trees!((modifier #{spec}) {attrs} {mods});
                ctx.property_name_node = Some(tree!((identifier #{name})));
                ctx.property_type = Some(ty);
                let mut result = Vec::new();
                if let Some(val) = val {
                    // Stored property with observers: the initializer is not part
                    // of the binding, so translate it in a reset interpolation.
                    result.push(tree!(
                        (variable_declaration
                            modifier: {ctx.outer_modifiers.clone()}
                            pattern: (identifier #{name})
                            type: {ty}
                            value: {ctx.reset(); val})
                    ));
                }
                for acc in accessors {
                    ctx.is_chained = !result.is_empty();
                    result.extend(ctx.translate(acc));
                }
                result
            }
        ),
        // ---- Subscripts ----
        // A subscript declaration becomes a `function_declaration` named
        // `subscript` for its getter and, if it has a setter, another one for
        // the setter, which is identified by its `#newValue` parameter.
        // A subscript with an explicit accessor block publishes its shared parts
        // in `ctx` and lets the `accessorDecl` rule below emit one method per
        // accessor; each one after the first is tagged `chained_declaration`.
        rule!(
            (subscriptDecl
                modifiers: _* @mods
                subscriptKeyword: @kw
                genericParameterClause: (genericParameterClause parameters: _* @type_params)?
                parameterClause: (functionParameterClause parameters: _* @params)
                returnClause: (returnClause type: @ret)
                accessorBlock: (accessorBlock accessors: (accessorDecl)+ @accessors))
            =>
            member* {
                ctx.subscript = Some(SubscriptContext {
                    keyword: kw,
                    modifiers: mods,
                    type_params,
                    params,
                    return_type: ret,
                });
                accessors
                    .into_iter()
                    .enumerate()
                    .flat_map(|(i, acc)| {
                        ctx.is_chained = i > 0;
                        ctx.translate(acc)
                    })
                    .collect::<Vec<_>>()
            }
        ),
        // A subscript with a getter-only body (`subscript(i: Int) -> T { … }`).
        rule!(
            (subscriptDecl
                modifiers: _* @mods
                subscriptKeyword: @kw
                genericParameterClause: (genericParameterClause parameters: _* @type_params)?
                parameterClause: (functionParameterClause parameters: _* @params)
                returnClause: (returnClause type: @ret)
                accessorBlock: _? @body)
            =>
            function_declaration {
                let sub = SubscriptContext {
                    keyword: kw,
                    modifiers: mods,
                    type_params,
                    params,
                    return_type: ret,
                };
                ctx.is_chained = false;
                subscript_method(&mut ctx, sub, SubscriptAccessor {
                    modifiers: Vec::new(),
                    new_value_param: None,
                    body,
                })
            }
        ),
        // An accessor of a subscript (see above). Accessor kinds other than
        // `get` and `set` (such as `_modify`) are not supported.
        rule!(
            (accessorDecl
                modifiers: _* @acc_mods
                accessorSpecifier: @spec
                parameters: (accessorParameters name: @param_name)?
                body: _? @body)
            where ctx.subscript.is_some()
            =>
            member {
                let sub = ctx.subscript.clone().expect("checked by guard");
                let spec_text = ctx.source_text(spec);
                if spec_text == "get" || spec_text == "set" {
                    let new_value_param = (spec_text == "set").then_some((param_name, spec));
                    subscript_method(&mut ctx, sub, SubscriptAccessor {
                        modifiers: acc_mods,
                        new_value_param,
                        body,
                    })
                } else {
                    tree!((unsupported_node ""))
                }
            }
        ),
        // Each `accessorDecl` becomes an `accessor_declaration`, reading the
        // property name/type and the modifiers from `ctx`. The
        // accessor kind comes straight from the specifier keyword
        // (`get`/`set`/`willSet`/`didSet`). The body is optional: a body-bearing
        // accessor (a computed getter/setter, or a `willSet`/`didSet` observer)
        // has a translated body, whereas a bodyless one (a protocol requirement)
        // has none. The property context is
        // read out *before* translating the body, which resets `ctx` so the
        // accessor's context does not leak into the body subtree.
        //
        // `set` and `willSet` accessors get a parameter holding the incoming
        // value, and `didSet` gets one holding the previous value. It is named
        // explicitly (`set(v)`) or else implicitly `newValue`/`oldValue`.
        rule!(
            (accessorDecl
                accessorSpecifier: @spec
                parameters: (accessorParameters name: @param_name)?
                body: _? @body)
            =>
            accessor_declaration {
                let spec_text = ctx.source_text(spec);
                let implicit_param_name = match spec_text.as_str() {
                    "set" | "willSet" => Some("newValue"),
                    "didSet" => Some("oldValue"),
                    _ => None,
                };
                let param_ty = ctx.property_type;
                let modifiers = ctx.outer_modifiers.clone();
                let name = ctx
                    .property_name_node
                    .expect("accessor outside property context");
                let return_ty = if spec_text == "get" {
                    ctx.property_type
                } else {
                    None
                };
                let body = match body {
                    Some(block) => ctx.scoped(|ctx| {
                        ctx.reset();
                        ctx.translate(block)
                    }).into_iter().next(),
                    None => None,
                };
                tree!((accessor_declaration
                    modifier: {modifiers}
                    modifier: [(modifier "chained_declaration") if { ctx.is_chained }]
                    name_node: {name}
                    return_type: {return_ty}
                    accessor_kind: (accessor_kind #{spec})
                    parameter: [
                        (parameter
                            pattern: (identifier #{param_name})
                            type: {param_ty})
                        (parameter
                            modifier: (modifier "generated")
                            pattern: (identifier #{implicit_param_name} location: {spec})
                            type: {param_ty}
                            location: {spec})
                    ]
                    body: {body}
                    location: {spec}
                    location: {body}))
            }
        ),
        // ---- Variables ----
        // The individual bindings of a `variableDecl`. The binding modifier and
        // chained tag come from `ctx` (set by the `variableDecl` rule below). The
        // type annotation and initializer are both optional (one combined rule
        // covers `let x`, `let x = e`, `let x: T`, and `let x: T = e`); the
        // initializer value is translated in a reset scope so it is not treated
        // as a binding.
        rule!(
            (patternBinding
                pattern: @pattern
                typeAnnotation: (typeAnnotation type: @ty)?
                initializer: (initializerClause value: @val)?)
            =>
            (variable_declaration
                modifier: {ctx.outer_modifiers.clone()}
                modifier: [(modifier "chained_declaration") if { ctx.is_chained }]
                pattern: {pattern}
                type: {ty}
                value: {ctx.reset(); val})
        ),
        // A `let`/`var` declaration binds one or more comma-separated patterns
        // (`let x = 1, y = 2`). The `bindingSpecifier` (`let`/`var`) is published
        // as the binding modifier, followed by any attributes and modifiers
        // (`@objc`, `public`, `static`, …); each `patternBinding` becomes its own
        // `variable_declaration`, with non-first ones tagged `chained_declaration`.
        // Accessor/observer forms are handled by the earlier rules.
        rule!(
            (variableDecl
                attributes: _* @attrs
                modifiers: _* @mods
                bindingSpecifier: @spec
                bindings: _* @bindings)
            =>
            stmt* {
                // The binding (`let`/`var`) leads, then attributes then modifiers
                // in source order (Swift writes attributes before modifiers).
                ctx.outer_modifiers = trees!((modifier #{spec}) {attrs} {mods});
                let mut result = Vec::new();
                for (i, b) in bindings.into_iter().enumerate() {
                    ctx.is_chained = i > 0;
                    result.extend(ctx.translate(b));
                }
                result
            }
        ),
        // ---- Enums ----
        // An enum-case payload parameter (`radius: Double`, or just `Double`).
        // The label (`firstName`) is optional.
        rule!(
            (enumCaseParameter firstName: _? @name type: @ty)
            =>
            (parameter
                external_name_node: [(identifier #{name})]
                pattern: [(identifier #{name})]
                type: {ty})
        ),
        // An enum element with associated values (`case circle(radius: Double)`)
        // becomes a nested `class_like_declaration` whose constructor carries the
        // payload parameters; an element with a raw value (`case a = 1`) or a
        // plain element (`case north`) becomes a `variable_declaration`. All
        // carry the shared case modifiers / chained tag from `ctx` (set by the
        // `enumCaseDecl` rule below) and are tagged `enum_case`, after any
        // `chained_declaration` tag.
        rule!(
            (enumCaseElement
                name: @name
                parameterClause: (enumCaseParameterClause parameters: _* @params) @clause)
            =>
            class_like_declaration {
                let constructor = tree!((constructor_declaration
                    parameter: {params}
                    body: (block)
                    location: {name}
                    location: {clause}));
                tree!((class_like_declaration
                    modifier: {ctx.outer_modifiers.clone()}
                    modifier: [(modifier "chained_declaration") if { ctx.is_chained }]
                    modifier: (modifier "enum_case")
                    name_node: (identifier #{name})
                    member: {constructor}))
            }
        ),
        rule!(
            (enumCaseElement name: @name rawValue: (initializerClause value: @val))
            =>
            (variable_declaration
                modifier: {ctx.outer_modifiers.clone()}
                modifier: [(modifier "chained_declaration") if { ctx.is_chained }]
                modifier: (modifier "enum_case")
                pattern: (identifier #{name})
                value: {val})
        ),
        rule!(
            (enumCaseElement name: @name)
            =>
            (variable_declaration
                modifier: {ctx.outer_modifiers.clone()}
                modifier: [(modifier "chained_declaration") if { ctx.is_chained }]
                modifier: (modifier "enum_case")
                pattern: (identifier #{name}))
        ),
        // Enum cases. A single `case` declaration may carry modifiers
        // (e.g. `indirect`) and list several comma-separated elements; each
        // becomes its own declaration carrying those shared modifiers, and
        // non-first ones are tagged `chained_declaration`. The modifiers are
        // published into `ctx`
        // for the element rules above, which build the actual declaration.
        rule!(
            (enumCaseDecl modifiers: _* @mods elements: _* @cases)
            =>
            member* {
                ctx.outer_modifiers = trees!({mods});

                let mut result = Vec::new();
                for (i, case) in cases.into_iter().enumerate() {
                    ctx.is_chained = i > 0;
                    result.extend(ctx.translate(case));
                }
                result
            }
        ),
        // `identifierPattern` wraps a single identifier token.
        rule!(
            (identifierPattern identifier: @name)
            =>
            (identifier #{name})
        ),
        rule!(
            (patternExpr pattern: @p)
            =>
            expr { p }
        ),
        // A `let`/`var` value-binding pattern (`let x`) inside a case or `if case`
        // preserves the binding specifier around its inner pattern.
        rule!(
            (valueBindingPattern bindingSpecifier: @spec pattern: @p)
            =>
            (expr_pattern modifier: (modifier #{spec}) expr: {p})
        ),
        // A tuple destructuring pattern (`let (a, b) = …`). A labelled element
        // (`let (x: a) = …`) carries its label through as the `argument` name;
        // unlabelled elements have no name.
        rule!((tuplePattern elements: _* @els) => (tuple_expr element: {els})),
        rule!(
            (tuplePatternElement label: _? @label pattern: @p)
            =>
            (argument name_node: [(identifier #{label})] value: {p})
        ),
        // A type-casting pattern (`case is T`). Not yet supported, so it is
        // mapped to `unsupported_node` — an explicit reminder that this needs
        // handling in the future. (Redundant with the catch-all fallback, but
        // kept as a signpost.) Its explicit empty content preserves the
        // existing representation instead of inheriting the matched source.
        rule!((isTypePattern) => (unsupported_node "")),
        // A wildcard *binding* pattern (`let _ = x`, `for _ in xs`). swift-syntax
        // models this as a `wildcardPattern`, distinct from the `_` match form
        // handled by the context-aware `discardAssignmentExpr` rule.
        rule!((wildcardPattern) @wildcard => (ignore_pattern #{wildcard})),
        // An expression pattern only establishes pattern context; its child
        // determines the concrete pattern shape.
        rule!((expressionPattern expression: @e) => expr {
            ctx.in_pattern = true;
            e
        }),
        // ---- Functions ----
        // A function declaration (parameters/return type/body optional). The
        // parameters and return type nest under `signature`; the body is a
        // `codeBlock`. A bodyless function (a protocol requirement) still emits
        // an empty `block`.
        rule!(
            (functionDecl
                modifiers: _* @mods
                name: @name
                genericParameterClause: (genericParameterClause parameters: _* @type_params)?
                signature: (functionSignature
                    parameterClause: (functionParameterClause parameters: _* @params)
                    returnClause: (returnClause type: @ret)?)
                body: (codeBlock) @body)
            =>
            (function_declaration
                modifier: {mods}
                name_node: (identifier #{name})
                type_parameter: {type_params}
                parameter: {params}
                return_type: {ret}
                body: {body})
        ),
        rule!(
            (functionDecl
                modifiers: _* @mods
                name: @name
                genericParameterClause: (genericParameterClause parameters: _* @type_params)?
                signature: (functionSignature
                    parameterClause: (functionParameterClause parameters: _* @params)
                    returnClause: (returnClause type: @ret)?))
            =>
            (function_declaration
                modifier: {mods}
                name_node: (identifier #{name})
                type_parameter: {type_params}
                parameter: {params}
                return_type: {ret}
                body: (block))
        ),
        // A subscript parameter with a single name has no argument label
        // (`subscript(i: Int)` is called as `x[0]`). It is translated in a reset
        // context so its type and default value are not affected.
        rule!(
            (functionParameter
                firstName: @first
                secondName: _? @second
                type: @ty
                defaultValue: (initializerClause value: @val)?)
            where ctx.subscript.is_some() && second.is_none()
            =>
            parameter {
                ctx.reset();
                tree!((parameter
                    pattern: {parameter_pattern(&mut ctx, first)}
                    type: {ty}
                    default: {val}))
            }
        ),
        // A function parameter. With two names (`firstName`+`secondName`) the
        // first is the external argument label and the second the internal name;
        // with one name it is both the external and internal name.
        rule!(
            (functionParameter
                firstName: @first
                secondName: @second
                type: @ty
                defaultValue: (initializerClause value: @val)?)
            =>
            (parameter
                external_name_node: (identifier #{first})
                pattern: {parameter_pattern(&mut ctx, second)}
                type: {ty}
                default: {val})
        ),
        rule!(
            (functionParameter
                firstName: @first
                type: @ty
                defaultValue: (initializerClause value: @val)?)
            =>
            (parameter
                external_name_node: (identifier #{first}) // duplicate the parameter name
                pattern: {parameter_pattern(&mut ctx, first)}
                type: {ty}
                default: {val})
        ),
        // Swift's `[T](...)` array-type constructor syntax is parsed as a call
        // whose callee is an `arrayExpr` containing `T`. For a generic `T`,
        // translating that callee as an array literal would place a type
        // expression in an expression-only element field. Normalize it to an
        // `Array<T>` generic type constructor instead.
        rule!(
            (functionCallExpr
                calledExpression: (arrayExpr
                    elements: (arrayElement expression: (genericSpecializationExpr) @element)) @array
                arguments: _* @args
                trailingClosure: @tc
                additionalTrailingClosures: _* @additional)
            =>
            call_expr {
                let callee = tree!((generic_type_expr
                    base: (identifier "Array")
                    type_argument: {element}
                    location: {array}));
                tree!((call_expr
                    callee: {callee}
                    argument: {args}
                    argument: (argument value: {tc})
                    argument: {additional}))
            }
        ),
        rule!(
            (functionCallExpr
                calledExpression: (arrayExpr
                    elements: (arrayElement expression: (genericSpecializationExpr) @element)) @array
                arguments: _* @args)
            =>
            call_expr {
                let callee = tree!((generic_type_expr
                    base: (identifier "Array")
                    type_argument: {element}
                    location: {array}));
                tree!((call_expr callee: {callee} argument: {args}))
            }
        ),
        // A function/method call (`foo(1, 2)`). `calledExpression` is the callee
        // and `arguments` is an (elided) list of `labeledExpr`, each translated
        // to an `argument` below. A trailing closure (`xs.map { … }`) becomes
        // a final unlabelled argument, followed by any additional labeled
        // trailing closures.
        rule!(
            (functionCallExpr
                calledExpression: @raw_callee
                arguments: _* @args
                trailingClosure: _? @trailing
                additionalTrailingClosures: _* @additional)
            =>
            (call_expr
                callee: {ctx.in_pattern = false; raw_callee}
                argument: {args}
                argument: {trailing.map(|trailing| tree!((argument value: {trailing})))}
                argument: {additional})
        ),
        // A call or enum-case pattern argument.
        rule!(
            (labeledExpr label: _? @lbl expression: @val)
            =>
            (argument name_node: [(identifier #{lbl})] value: {val})
        ),
        // An additional labeled trailing closure, such as the `c: { ... }` in
        // `foo { 42 } c: { ... }`, is turned into an argument to the function.
        rule!(
            (multipleTrailingClosureElement label: @label closure: @closure)
            =>
            (argument name_node: (identifier #{label}) value: {closure})
        ),
        rule!(
            (macroExpansionExpr
                macroName: @name
                genericArgumentClause: (genericArgumentClause arguments: (genericArgument argument: @type_args)*)?
                arguments: _* @args
                trailingClosure: _? @trailing
                additionalTrailingClosures: _* @additional)
            =>
        (macro_call_expr
            macro_name_node: (identifier #{name})
            type_argument: {type_args}
            argument: {args}
            argument: {trailing.map(|trailing| tree!((argument value: {trailing})))}
            argument: {additional})
        ),
        // Member access (`list.append`). The `declName` is itself a
        // `declReferenceExpr`; pull its `baseName` out as the member identifier.
        // A leading-dot access (`.foo`) has no explicit base — the base is an
        // `inferred_type_expr`. The base-ful form is matched first.
        // A bracketed generic array type used as a metatype or static-member
        // base (`[T].self`) is parsed as an `arrayExpr`; preserve its type
        // meaning as `Array<T>` rather than an array literal.
        rule!(
            (memberAccessExpr
                base: (arrayExpr
                    elements: (arrayElement expression: (genericSpecializationExpr) @element)) @array
                declName: (declReferenceExpr baseName: @member))
            =>
            member_access_expr {
                let base = tree!((generic_type_expr
                    base: (identifier "Array")
                    type_argument: {element}
                    location: {array}));
                tree!((member_access_expr
                    base: {base}
                    member_name_node: (identifier #{member})))
            }
        ),
        rule!(
            (memberAccessExpr base: @base declName: (declReferenceExpr baseName: @member))
            =>
            (member_access_expr base: {base} member_name_node: (identifier #{member}))
        ),
        // A member access without a base: `.member`. These can occur in two
        // contexts:
        // - Inside a postfix `#if` expression, `base #if COND .member() #endif`,
        //   it denotes conditional acces on the `#if`'s base.
        // - Otherwise, it denotes a member access with an inferred base type.
        rule!(
            (memberAccessExpr period: @dot declName: (declReferenceExpr baseName: @member)) @node
            =>
            (member_access_expr
                base: [
                    (identifier "#base") if { ctx.postfix_conditional_leading_expr == Some(node) }
                    (inferred_type_expr #{dot})
                ]
                member_name_node: (identifier #{member}))
        ),
        // Control transfer, one rule per keyword. `return` carries an optional
        // value; `break` / `continue` an optional target label; `throw` its
        // thrown expression.
        rule!((returnStmt expression: _? @val) => (return_expr value: {val})),
        rule!((breakStmt label: _? @lbl) => (break_expr label_name_node: [(identifier #{lbl})])),
        rule!((continueStmt label: _? @lbl) => (continue_expr label_name_node: [(identifier #{lbl})])),
        rule!((fallThroughStmt) => (fallthrough_stmt)),
        rule!((throwStmt expression: @val) => (throw_expr value: {val})),
        // ---- Closures ----
        // A closure (`{ (x: Int) -> Int in … }`) becomes a `function_expr`. The
        // whole signature is optional, as are its capture list, parameter
        // clause, and return clause, so one rule covers everything from a bare
        // `{ … }` to `{ [weak self] (x) -> T in … }`. Shorthand `$0` closures
        // have no signature and their `$0` references are ordinary name
        // expressions.
        rule!(
            (closureExpr
                signature: (closureSignature
                    attributes: _* @attrs
                    capture: (closureCaptureClause items: _* @captures)?
                    parameterClause: _* @params
                    returnClause: (returnClause type: @ret)?)?
                statements: _* @body)
            =>
            (function_expr
                modifier: {attrs}
                capture_declaration: {captures}
                parameter: {params}
                return_type: {ret}
                body: (block stmt: {body}))
        ),
        // A closure capture (`[weak self]`, `[x]`, `[y = expr]`).
        // Normalize so there is always an explicit initializer, expanding `[x]` into `[x = x]`.
        rule!(
            (closureCapture
                specifier: (closureCaptureSpecifier specifier: @spec)?
                name: @name
                initializer: (initializerClause value: @val)?)
            =>
            (variable_declaration
                modifier: [(modifier #{spec})]
                pattern: (identifier #{name})
                value: {
                    // Expand [x] into [x = x]
                    if let Some(val) = val {
                        ctx.translate_one(val)
                    } else {
                        tree!((identifier #{name}))
                    }
                })
        ),
        // A closure parameter clause (`(x: Int, y)`) unwraps to its parameters.
        rule!((closureParameterClause parameters: _* @params) => parameter* { params }),
        // A closure parameter (`x: Int`, or just `x`). Unlike a function
        // parameter it has no external label; the type is optional.
        rule!(
            (closureParameter firstName: @name type: _? @ty)
            =>
            (parameter pattern: {parameter_pattern(&mut ctx, name)} type: {ty})
        ),
        // A shorthand closure parameter (`x` in `{ x, y in … }`): a bare name
        // with no parentheses and no type.
        rule!(
            (closureShorthandParameter name: @name)
            =>
            (parameter pattern: {parameter_pattern(&mut ctx, name)})
        ),
        // ---- Conditional compilation blocks ----
        // Conditional compilation blocks (`#if … #elseif … #else … #endif`) are
        // represented with a `ifConfigDecl` node for the entire block and an
        // `ifConfigClause` for each branch.

        // When a conditional compilation block is not in a context where it
        // should be translated into an if expression (e.g., switch cases,
        // members, or attributes) the elements of all branches are inserted
        // directly into the parent.
        rule!(
            (ifConfigDecl clauses: _* @clauses)
            where !ctx.conditional_compilation_as_expr
            =>
            _* {
                clauses
                    .into_iter()
                    .flat_map(|clause| {
                        input_query_match!(
                            clause,
                            (ifConfigClause elements: _* @elements) => { elements },
                        )
                    })
                    .collect::<Vec<_>>()
            }
        ),
        // A conditional compilation block is translated into `if_expr` nodes
        // with branches occurring nested within the else branch.
        rule!(
            (ifConfigDecl clauses: _* @clauses) @declaration
            =>
            expr {
                // Revert `conditional_compilation_as_expr` before processing
                // clauses. Note that if a clause contains a nested conditional
                // compilation block, then that block will be wrapped in another
                // `codeBlockItem` which will flip this back to `true`.
                ctx.conditional_compilation_as_expr = false;
                ctx.conditional_compilation_tail = None;
                if ctx.in_postfix_conditional_compilation
                    && let Some(clause) = clauses.last()
                    && input_child(&ctx, *clause, "condition").is_some()
                {
                    // In a postfix `#if` without an `#else` clause, synthesize
                    // an `else { #base }` branch so the expression evaluates to
                    // `#base` when no condition matches.
                    let else_location =
                        ctx.source_range(*clause).map(yeast::Range::empty_at_end);
                    ctx.conditional_compilation_tail = Some(tree!((block
                        stmt: (identifier "#base" location: {else_location})
                        location: {else_location})));
                }
                for clause in clauses.into_iter().rev() {
                    ctx.conditional_compilation_tail = ctx.translate(clause).into_iter().next();
                }
                let result = ctx.conditional_compilation_tail.expect("conditional compilation has no clauses");
                ctx.set_node_source_range(result, ctx.source_range(declaration))
            }
        ),
        // A single clause is mapped to an if expression with the tail of
        // already processed clauses (stored in `conditional_compilation_tail`)
        // inserted into the else branch.
        rule!(
            (ifConfigClause condition: @condition elements: _* @items)
            =>
            if_expr {
                let is_postfix = mem::take(&mut ctx.in_postfix_conditional_compilation);
                let condition = ctx.translate(condition);
                let then_block = conditional_compilation_body(&mut ctx, is_postfix, items);
                tree!((if_expr
                    // Mark this `if_expr` as coming from conditional compilation.
                    modifier: (modifier "conditional_compilation")
                    condition: {condition}
                    then: {then_block}
                    else: {ctx.conditional_compilation_tail}))
            }
        ),
        // A conditional compilation clause without a condition (a final `#else`
        // block).
        rule!(
            (ifConfigClause elements: _* @items)
            =>
            block {
                let is_postfix = mem::take(&mut ctx.in_postfix_conditional_compilation);
                if is_postfix && items.is_empty() {
                    let end = ctx.source_range.map(yeast::Range::empty_at_end);
                    tree!((block stmt: (identifier "#base" location: {end})))
                } else {
                    conditional_compilation_body(&mut ctx, is_postfix, items)
                }
            }
        ),
        // A postfix conditional compilation expression. Desugar into a
        // let-expression block `{ let #base = <base>; if COND { #base.foo() } ... }`
        // so the base expression is evaluated once rather than cloned into
        // every branch. When `base` is absent (nested directly inside another
        // postfix `#if` clause), `#base` from the enclosing scope is reused.
        rule!(
            (postfixIfConfigExpr base: _? @base config: @config)
            =>
            expr {
                let base = base.map(|base| ctx.translate_one(base));
                ctx.in_postfix_conditional_compilation = true;
                ctx.conditional_compilation_as_expr = true;
                let if_expr = ctx.translate(config)[0];
                if let Some(base) = base {
                    let base_start = ctx.source_range(base).map(yeast::Range::empty_at_start);
                    let let_decl = tree!((variable_declaration
                        modifier: (modifier "let" location: {base_start})
                        pattern: (identifier "#base" location: {base_start})
                        value: {base}));
                    tree!((block stmt: {let_decl} stmt: {if_expr}))
                } else {
                    if_expr
                }
            }
        ),
        // ---- Control flow ----
        // An `if`/`else` expression. Conditions are joined via `and_chain`; the
        // then-body and optional else-body (another block, or an `ifExpr` for an
        // else-if chain) are translated recursively.
        rule!(
            (ifExpr conditions: _* @cond body: @then_body elseBody: _? @else_stmts)
            =>
            (if_expr
                condition: {and_chain(&mut ctx, cond)}
                then: {then_body}
                else: {else_stmts})
        ),
        // A `guard … else { }` statement. The `body` is the else block.
        rule!(
            (guardStmt conditions: _* @cond body: @else_stmts)
            =>
            (guard_if_stmt
                condition: {and_chain(&mut ctx, cond)}
                else: {else_stmts})
        ),
        // Ternary (`c ? a : b`) desugars to an `if_expr`.
        rule!(
            (ternaryExpr condition: @cond thenExpression: @then_val elseExpression: @else_val)
            =>
            (if_expr condition: {cond} then: {then_val} else: {else_val})
        ),
        // A `switch` statement. Each `switchCase` becomes a `switch_case` with a
        // pattern (or an `or_pattern` for comma-separated `case a, b:`) and a
        // body; a `default:` case has a body but no pattern. The Rust block
        // translates the case items to pick the pattern shape by arity (the
        // query engine can't branch on list length); the body is translated
        // when structurally consumed.
        rule!(
            (switchExpr subject: @val cases: _* @cases)
            =>
            (switch_expr value: {val} case: {cases})
        ),
        rule!(
            (switchCase label: (switchCaseLabel caseItems: _* @items) statements: _* @body)
            =>
            (switch_case
                pattern: {make_or_pattern(&mut ctx, items)}
                body: (block stmt: {body}))
        ),
        rule!(
            (switchCase label: (switchDefaultLabel) statements: _* @body)
            =>
            (switch_case body: (block stmt: {body}))
        ),
        // A single case item unwraps to its pattern, possibly boxed in conditional_pattern
        rule!(
            (switchCaseItem
                pattern: @p
                whereClause: (whereClause condition: @cond))
            =>
            (conditional_pattern pattern: {p} condition: {cond})
        ),
        rule!((switchCaseItem pattern: @p) => pattern { p }),
        // A pattern-matching condition (`if case let x = e`, `if case .foo(let x)
        // = e`) becomes a `pattern_guard_expr`: the matched pattern and the
        // scrutinee value are translated recursively.
        rule!(
            (matchingPatternCondition pattern: @pat initializer: (initializerClause value: @val))
            =>
            (pattern_guard_expr pattern: {pat} value: {val})
        ),
        // Optional binding conditions with an initializer (the `let p = y` in
        // `if let p = y { ... }`). We translate this to a `pattern_guard_expr`
        // matching `Optional.some(p)`.
        rule!(
            (optionalBindingCondition
                bindingSpecifier: @spec
                pattern: @pattern
                initializer: (initializerClause value: @val))
            =>
            (pattern_guard_expr
                value: {val}
                pattern: (call_expr
                    callee: (member_access_expr base: (identifier "Optional") member_name_node: (identifier "some"))
                    argument: (argument value: (expr_pattern
                        modifier: (modifier #{spec})
                        expr: {pattern}))))
        ),
        // Optional binding conditions in shorthand form, that is, _without_ an
        // initializer (the `let p` in `if let p { ... }`). In this case the
        // pattern is always an identifier.
        rule!(
            (optionalBindingCondition
                bindingSpecifier: @spec
                pattern: (identifierPattern identifier: @name))
            =>
            (pattern_guard_expr
                value: (identifier #{name})
                pattern: (call_expr
                    callee: (member_access_expr base: (identifier "Optional") member_name_node: (identifier "some"))
                    argument: (argument value: (expr_pattern
                        modifier: (modifier #{spec})
                        expr: (identifier #{name})))))
        ),
        // A single condition in an `if`/`while`/`guard` condition list unwraps to
        // its inner expression; `and_chain` joins multiple with `&&`.
        rule!((conditionElement condition: @c) => expr { c }),
        // `if`/`switch`/`do` are expressions in Swift; when used as a statement
        // swift-syntax wraps them in an `expressionStmt`. Unwrap to the inner
        // expression (a plain expression statement, e.g. a call, is not wrapped).
        rule!((expressionStmt expression: @e) => expr { e }),
        // ---- Loops ----
        // A `for`-`in` loop. The optional `where` clause becomes the `guard`.
        rule!(
            (forStmt
                pattern: @pat
                sequence: @iter
                whereClause: (whereClause condition: @guard)?
                body: @body)
            =>
            (for_each_stmt
                pattern: {pat}
                iterable: {iter}
                guard: {guard}
                body: {body})
        ),
        // A `while` loop.
        rule!(
            (whileStmt conditions: _* @cond body: @body)
            =>
            (while_stmt
                condition: {and_chain(&mut ctx, cond)}
                body: {body})
        ),
        // A `repeat { } while c` loop desugars to a `do_while_stmt`.
        rule!(
            (repeatStmt body: @body condition: @cond)
            =>
            (do_while_stmt condition: {cond} body: {body})
        ),
        // A `defer` statement
        rule!((deferStmt body: @body) => (defer_stmt body: {body})),
        // A labeled statement (`outer: for … { }`). swift-syntax stores the
        // label and colon as separate tokens, so the label token is already the
        // bare name (no trailing `:` to strip).
        rule!(
            (labeledStmt label: @lbl statement: @stmt)
            =>
            (labeled_stmt label_name_node: (identifier #{lbl}) stmt: {stmt})
        ),
        // ---- Collections ----
        // An array literal (`[1, 2, 3]`). Each `arrayElement` unwraps to its
        // contained expression.
        rule!(
            (arrayExpr elements: _* @els)
            =>
            (array_literal element: {els})
        ),
        rule!((arrayElement expression: @e) => expr { e }),
        // An empty dictionary literal, `[:]`.
        rule!((dictionaryExpr content: ":") => (map_literal)),
        // A non-empty dictionary literal, `[key: value]`.
        rule!(
            (dictionaryExpr content: (dictionaryElement)* @els)
            =>
            (map_literal element: {els})
        ),
        // A key-value pair, `key: value`.
        rule!(
            (dictionaryElement key: @key value: @value)
            =>
            (key_value_pair key: {key} value: {value})
        ),
        // A subscript access (`xs[0]`) is modelled as a call to a member named
        // `subscript` on the subscripted value, i.e. `xs.subscript(0)`. This
        // matches the `subscript` methods emitted for `subscriptDecl`s.
        rule!(
            (subscriptCallExpr
                calledExpression: @callee
                leftSquare: @left_square
                arguments: _* @args
                trailingClosure: _? @trailing
                additionalTrailingClosures: _* @additional)
            =>
            call_expr {
                let member = tree!((member_access_expr
                    base: {callee}
                    member_name_node: (identifier "subscript" location: {left_square})
                    location: {callee}
                    location: {left_square}));
                tree!((call_expr
                    callee: {member}
                    argument: {args}
                    argument: {trailing.map(|trailing| tree!((argument value: {trailing})))}
                    argument: {additional}))
            }
        ),
        // ---- Optionals and errors ----
        // Optional chaining — unwrap the marker
        rule!((optionalChainingExpr expression: @inner) => expr {
            let inner = ctx
                .translate(inner)
                .into_iter()
                .next()
                .expect("optional chaining expression has no child");
            if ctx.in_pattern {
                tree!((call_expr
                    callee: (member_access_expr
                        base: (identifier "Optional")
                        member_name_node: (identifier "some"))
                    argument: (argument value: {inner})))
            } else {
                inner
            }
        }),
        // try/try?/try! expr → unary_expr with operator "try", "try?" or "try!"
        rule!(
            (tryExpr
                tryKeyword: @keyword
                questionOrExclamationMark: _? @m
                expression: @e)
            =>
            expr {
                let op = format!("try{}", m.map_or_default(|m| ctx.source_text(m)));
                let operator = tree!((prefix_operator #{op}
                    location: {keyword}
                    location: {m}));
                tree!((unary_expr operator: {operator} operand: {e}))
            }
        ),
        // Do-catch → try_expr
        rule!(
            (doStmt body: @body catchClauses: _* @catches)
            =>
            (try_expr
                body: {body}
                catch_clause: {catches})
        ),
        rule!(
            (catchItem
                pattern: @pattern
                whereClause: (whereClause condition: @guard))
            =>
            (conditional_pattern pattern: {pattern} condition: {guard})
        ),
        rule!(
            (catchItem pattern: @pattern)
            =>
            pattern {pattern}
        ),
        // Catch block with one or more patterns.
        rule!(
            (catchClause
                catchItems: _+ @patterns
                body: @body)
            =>
            (catch_clause
                pattern: {make_or_pattern(&mut ctx, patterns)}
                body: {body})
        ),
        // Catch block without error binding
        rule!((catchClause body: @body) => (catch_clause body: {body})),
        // As expression (type cast) — as?, as!
        rule!((asExpr expression: @val asKeyword: @keyword questionOrExclamationMark: _? @mark type: @ty) => type_cast_expr {
            let op = format!("as{}", mark.map_or_default(|m| ctx.source_text(m)));
            let operator = tree!((infix_operator #{op}
                location: {keyword}
                location: {mark}));
            tree!((type_cast_expr expr: {val} operator: {operator} type: {ty}))
        }),
        // Check expression (`x is T`) → type_test_expr
        rule!((isExpr expression: @val isKeyword: @keyword type: @ty) => (type_test_expr
            expr: {val}
            operator: (infix_operator "is" location: {keyword})
            type: {ty})),
        // Await expression → unary_expr with operator "await"
        rule!((awaitExpr awaitKeyword: @keyword expression: @val) => (unary_expr
            operator: (prefix_operator "await" location: {keyword})
            operand: {val})),
        rule!((borrowExpr borrowKeyword: @keyword expression: @val) => (unary_expr
            operator: (prefix_operator #{keyword})
            operand: {val})),
        rule!((consumeExpr consumeKeyword: @keyword expression: @val) => (unary_expr
            operator: (prefix_operator #{keyword})
            operand: {val})),
        rule!((copyExpr copyKeyword: @keyword expression: @val) => (unary_expr
            operator: (prefix_operator #{keyword})
            operand: {val})),
        rule!((unsafeExpr unsafeKeyword: @keyword expression: @val) => (unary_expr
            operator: (prefix_operator #{keyword})
            operand: {val})),
        // Force-unwrap (`x!`) → postfix unary_expr, via swift-syntax's dedicated
        // `forceUnwrapExpr` node.
        rule!((forceUnwrapExpr expression: @e exclamationMark: @mark) => (unary_expr
            operator: (postfix_operator "!" location: {mark})
            operand: {e})),
        // ---- Imports ----
        // An import declaration. The dotted path (a list of
        // `importPathComponent`s) becomes a `name_node`/`member_access_expr`
        // chain (via `member_chain`). A scoped import (`import struct Foo.Bar`)
        // has an `importKindSpecifier` and binds the last path component as a
        // raw name node; a plain import (`import Foundation`) has none and uses
        // a `bulk_importing_pattern` spanning the whole declaration. Any leading
        // attributes (`@_exported`) and access modifiers (`public`) become
        // `modifier`s.
        rule!(
            (importDecl
                attributes: _* @attrs
                modifiers: _* @mods
                importKindSpecifier: _? @kind
                path: (importPathComponent name: @parts)*) @decl
            =>
            import_declaration {
                let last = *parts.last().expect("import has no path");
                tree!((import_declaration
                    modifier: [(modifier #{kind})]
                    modifier: {attrs}
                    modifier: {mods}
                    pattern: [
                        (identifier #{last}) if { kind.is_some() }
                        (named_pattern
                            name_node: (identifier #{last})
                            sub_pattern: (bulk_importing_pattern location: {decl}))
                    ]
                    imported_expr: {member_chain(&mut ctx, parts)}))
            }
        ),
        // ---- Types and declarations ----
        // A leading attribute (`@objc`) or access/function/member/mutation/
        // ownership modifier (swift-syntax models each as a single `declModifier`)
        // becomes a `modifier`; its source text is the modifier spelling.
        rule!((attribute) @m => (modifier #{m})),
        rule!((declModifier) @m => (modifier #{m})),
        // Type specifiers (`inout`, `sending`, ...) are mapped to modifiers.
        rule!((simpleTypeSpecifier) @m => (modifier #{m})),
        rule!((lifetimeTypeSpecifier) @m => (modifier #{m})),
        rule!((nonisolatedTypeSpecifier) @m => (modifier #{m})),
        // An attributed type is mapped to a modified type of its base type.
        rule!(
            (attributedType
                specifiers: _* @specs
                attributes: _* @attrs
                lateSpecifiers: _* @late
                baseType: @base)
            =>
            (modified_type_expr
                modifier: {specs}
                modifier: {attrs}
                modifier: {late}
                type: {base})
        ),
        rule!(
            (someOrAnyType someOrAnySpecifier: @spec constraint: @constraint)
            =>
            (modified_type_expr
                modifier: (modifier #{spec})
                type: {constraint})
        ),
        // Preserve the `super` keyword as a dedicated expression, normally used
        // as the base of a member access (`super.foo`).
        rule!((superExpr) => (super_expr)),
        // Type expressions. A generic type applied with explicit arguments
        // (`Set<Int>`) becomes a `generic_type_expr` whose `base` is the type
        // name and whose `type_argument`s are the (structured) arguments — the
        // same shape the sugared `?`/`[]`/`[:]` types desugar to. Matched before
        // the plain `identifierType` rule, which would otherwise drop the
        // arguments.
        rule!(
            (identifierType
                name: @name
                genericArgumentClause: (genericArgumentClause arguments: (genericArgument argument: @args)*))
            =>
            (generic_type_expr
                base: (identifier #{name})
                type_argument: {args})
        ),
        // A type in expression position (e.g. the `Int` in an unresolved
        // `a as Int .& b`). Types are already expressions in the unified AST,
        // so the wrapper is dropped in favour of the translated type.
        rule!((typeExpr type: @t) => expr { t }),
        // A named type (`Int`). `identifierType.name` is the type-name token.
        rule!((identifierType name: @n) => (identifier #{n})),
        // A qualified type (`Outer.Inner`, `NSString.CompareOptions`). swift-syntax
        // nests these as `memberType` nodes; preserve the nesting as ordinary
        // member access, wrapped in a generic type when it has type arguments.
        rule!(
            (memberType
                baseType: @base
                name: @name
                genericArgumentClause: (genericArgumentClause arguments: (genericArgument argument: @args)*))
            =>
            (generic_type_expr
                base: (member_access_expr base: {base} member_name_node: (identifier #{name}))
                type_argument: {args})
        ),
        rule!(
            (memberType baseType: @base name: @name)
            =>
            (member_access_expr base: {base} member_name_node: (identifier #{name}))
        ),
        // Sugared types desugar to `generic_type_expr`: `T?` -> Optional<T>,
        // `[T]` -> Array<T>, `[K: V]` -> Dictionary<K, V>.
        rule!(
            (optionalType wrappedType: @w)
            =>
            (generic_type_expr base: (identifier "Optional") type_argument: {w})
        ),
        rule!(
            (arrayType element: @e)
            =>
            (generic_type_expr base: (identifier "Array") type_argument: {e})
        ),
        rule!(
            (dictionaryType key: @k value: @v)
            =>
            (generic_type_expr base: (identifier "Dictionary") type_argument: {k} type_argument: {v})
        ),
        // A tuple type (`(Int, String)`) or function type (`(Int) -> Bool`).
        // Both hold their contents as `tupleTypeElement`s, but a tuple element
        // maps to `argument` while a function parameter maps to `parameter`.
        // Each container sets `ctx.in_function_type` before returning its raw
        // children, so structural interpolation translates them in the right
        // context. The shared `tupleTypeElement` rule below reads it. An
        // element's label (`firstName`) is optional.
        rule!(
            (tupleType elements: _* @elems)
            =>
            (tuple_expr element: {ctx.in_function_type = false; elems})
        ),
        rule!(
            (functionType parameters: _* @params returnClause: (returnClause type: @ret))
            =>
            (function_expr
                parameter: {ctx.in_function_type = true; params}
                return_type: {ret})
        ),
        rule!(
            (tupleTypeElement
                firstName: _? @name
                type: @ty)
            =>
            [
                (parameter external_name_node: [(identifier #{name})] type: {ty})
                    if { ctx.in_function_type }
                (argument name_node: [(identifier #{name})] value: {ty})
            ]
        ),
        // A nominal type's `inheritanceClause` (`: Base, Proto`) becomes a list
        // of `base_type`s, one per inherited type. Each declaration keyword
        // gets its own rule; the bodies are identical but for the keyword.
        rule!(
            (genericParameter
                attributes: _* @attrs
                specifier: _? @spec
                name: @name
                inheritedType: _? @bound)
            =>
            (type_parameter
                modifier: {attrs}
                modifier: [(modifier #{spec})]
                name_node: (identifier #{name})
                bound: {bound})
        ),
        rule!(
            (genericRequirement
                requirement: (conformanceRequirement leftType: @ty rightType: @bound))
            =>
            (bound_type_constraint type: {ty} bound: {bound})
        ),
        rule!(
            (genericRequirement
                requirement: (sameTypeRequirement leftType: @left rightType: @right))
            =>
            (equality_type_constraint left: {left} right: {right})
        ),
        // Class declaration with body containing members. If the class has no
        // explicit initializer, add a (possibly dead) implicit `init`. The implicit
        // `init` is dead when the class inherits a constructor from its base class,
        // which we cannot check in the extractor.
        rule!(
            (classDecl
                classKeyword: @kind
                modifiers: _* @mods
                name: @name
                genericParameterClause: (genericParameterClause
                    parameters: _* @params
                    genericWhereClause: (genericWhereClause requirements: _* @parameter_constraints)?)?
                inheritanceClause: (inheritanceClause inheritedTypes: (inheritedType type: @bases)*)?
                genericWhereClause: (genericWhereClause requirements: _* @declaration_constraints)?
                memberBlock: (memberBlock members: _* @members))
            =>
            class_like_declaration {
                let members = ctx.translate(members);
                let implicit_initializer = implicit_parameterless_initializer(&mut ctx, &members);
                tree!((class_like_declaration
                    modifier: (modifier #{kind})
                    modifier: {mods}
                    name_node: (identifier #{name})
                    type_parameter: {params}
                    type_constraint: {parameter_constraints}
                    type_constraint: {declaration_constraints}
                    base_type: {bases.into_iter().map(|ty| tree!((base_type type: {ty})))}
                    member: {members}
                    member: {implicit_initializer}))
            }
        ),
        // Actors are syntactically like classes, but they begin with the
        // `actor` keyword. We extract them just like classes, but with the
        // `actor` keyword as a modifier.
        rule!(
            (actorDecl
                actorKeyword: @kind
                modifiers: _* @mods
                name: @name
                genericParameterClause: (genericParameterClause
                    parameters: _* @params
                    genericWhereClause: (genericWhereClause requirements: _* @parameter_constraints)?)?
                inheritanceClause: (inheritanceClause inheritedTypes: (inheritedType type: @bases)*)?
                genericWhereClause: (genericWhereClause requirements: _* @declaration_constraints)?
                memberBlock: (memberBlock members: _* @members))
            =>
            class_like_declaration {
                let members = ctx.translate(members);
                let implicit_initializer = implicit_parameterless_initializer(&mut ctx, &members);
                tree!((class_like_declaration
                    modifier: (modifier #{kind})
                    modifier: {mods}
                    name_node: (identifier #{name})
                    type_parameter: {params}
                    type_constraint: {parameter_constraints}
                    type_constraint: {declaration_constraints}
                    base_type: {bases.into_iter().map(|ty| tree!((base_type type: {ty})))}
                    member: {members}
                    member: {implicit_initializer}))
            }
        ),
        // Enum class declaration: same as a regular class but with an enum body.
        rule!(
            (enumDecl
                enumKeyword: @kind
                modifiers: _* @mods
                name: @name
                genericParameterClause: (genericParameterClause
                    parameters: _* @params
                    genericWhereClause: (genericWhereClause requirements: _* @parameter_constraints)?)?
                inheritanceClause: (inheritanceClause inheritedTypes: (inheritedType type: @bases)*)?
                genericWhereClause: (genericWhereClause requirements: _* @declaration_constraints)?
                memberBlock: (memberBlock members: _* @members))
            =>
            (class_like_declaration
                modifier: (modifier #{kind})
                modifier: {mods}
                name_node: (identifier #{name})
                type_parameter: {params}
                type_constraint: {parameter_constraints}
                type_constraint: {declaration_constraints}
                base_type: {bases.into_iter().map(|ty| tree!((base_type type: {ty})))}
                member: {members})
        ),
        // A `struct` declaration, including an implicit parameter-less `init`
        // when no explicit initializer is present.
        rule!(
            (structDecl
                structKeyword: @kind
                modifiers: _* @mods
                name: @name
                genericParameterClause: (genericParameterClause
                    parameters: _* @params
                    genericWhereClause: (genericWhereClause requirements: _* @parameter_constraints)?)?
                inheritanceClause: (inheritanceClause inheritedTypes: (inheritedType type: @bases)*)?
                genericWhereClause: (genericWhereClause requirements: _* @declaration_constraints)?
                memberBlock: (memberBlock members: _* @members))
            =>
            class_like_declaration {
                let members = ctx.translate(members);
                let implicit_initializer = implicit_parameterless_initializer(&mut ctx, &members);
                tree!((class_like_declaration
                    modifier: (modifier #{kind})
                    modifier: {mods}
                    name_node: (identifier #{name})
                    type_parameter: {params}
                    type_constraint: {parameter_constraints}
                    type_constraint: {declaration_constraints}
                    base_type: {bases.into_iter().map(|ty| tree!((base_type type: {ty})))}
                    member: {members}
                    member: {implicit_initializer}))
            }
        ),
        // Protocol declaration
        rule!(
            (protocolDecl
                protocolKeyword: @kind
                modifiers: _* @mods
                name: @name
                genericParameterClause: (genericParameterClause parameters: _* @params)?
                inheritanceClause: (inheritanceClause inheritedTypes: (inheritedType type: @bases)*)?
                genericWhereClause: (genericWhereClause requirements: _* @declaration_constraints)?
                memberBlock: (memberBlock members: _* @members))
            =>
            (class_like_declaration
                modifier: (modifier #{kind})
                modifier: {mods}
                name_node: (identifier #{name})
                type_parameter: {params}
                type_constraint: {declaration_constraints}
                base_type: {bases.into_iter().map(|ty| tree!((base_type type: {ty})))}
                member: {members})
        ),
        // An `extension Foo.Bar { … }` is likewise a `class_like_declaration`.
        rule!(
            (extensionDecl
                extensionKeyword: @kind
                modifiers: _* @mods
                extendedType: @extended_type
                inheritanceClause: (inheritanceClause inheritedTypes: (inheritedType type: @bases)*)?
                memberBlock: (memberBlock members: _* @members))
            =>
            (class_like_declaration
                modifier: (modifier #{kind})
                modifier: {mods}
                extension_target: {extended_type}
                base_type: {bases.into_iter().map(|ty| tree!((base_type type: {ty})))}
                member: {members})
        ),
        // A member of a type declaration unwraps to the contained declaration.
        rule!((memberBlockItem decl: _* @d) => member* { d }),
        // Init declaration → constructor_declaration. Body statements optional;
        // body itself is also optional (protocol requirement). The parameters
        // nest under `signature` (as for `functionDecl`).
        rule!(
            (initializerDecl
                initKeyword: @init_k
                modifiers: _* @mods
                signature: (functionSignature
                    parameterClause: (functionParameterClause parameters: _* @params))
                body: (codeBlock) @body)
            =>
            (constructor_declaration
                modifier: {mods}
                name_node: (identifier #{init_k})
                parameter: {params}
                body: {body})
        ),
        rule!(
            (initializerDecl
                initKeyword: @init_k
                modifiers: _* @mods
                signature: (functionSignature
                    parameterClause: (functionParameterClause parameters: _* @params)))
            =>
            (constructor_declaration
                modifier: {mods}
                name_node: (identifier #{init_k})
                parameter: {params}
                body: (block))
        ),
        // Deinit declaration → destructor_declaration. Body statements optional.
        rule!(
            (deinitializerDecl
                modifiers: _* @mods
                body: (codeBlock) @body)
            =>
            (destructor_declaration
                modifier: {mods}
                body: {body})
        ),
        // Typealias declaration
        rule!(
            (typeAliasDecl
                modifiers: _* @mods
                name: @name
                genericParameterClause: (genericParameterClause parameters: _* @type_params)?
                initializer: (typeInitializerClause value: @val))
            =>
            (type_alias_declaration
                modifier: {mods}
                name_node: (identifier #{name})
                type_parameter: {type_params}
                r#type: {val})
        ),
        // Associated type declaration (with optional bound)
        rule!(
            (associatedTypeDecl
                modifiers: _* @mods
                name: @name
                inheritanceClause: (inheritanceClause inheritedTypes: (inheritedType type: @bound))?)
            =>
            (associated_type_declaration
                modifier: {mods}
                name_node: (identifier #{name})
                bound: {bound})
        ),
        // ---- Explicitly unsupported roots ----
        // These kinds can reach translation independently, but we do not
        // currently map them to the unified AST. Syntax nested inside one of
        // these roots is discarded with its parent and needs no separate rule.
        // Explicit empty content preserves their existing representation
        // instead of inheriting the matched source text.
        rule!((classRestrictionType) => (unsupported_node "")),
        rule!((compositionType) => (unsupported_node "")),
        rule!((discardStmt) => (unsupported_node "")),
        rule!((implicitlyUnwrappedOptionalType) => (unsupported_node "")),
        rule!((inlineArrayType) => (unsupported_node "")),
        rule!((keyPathExpr) => (unsupported_node "")),
        rule!((macroDecl) => (unsupported_node "")),
        rule!((metatypeType) => (unsupported_node "")),
        rule!((namedOpaqueReturnType) => (unsupported_node "")),
        rule!((operatorDecl) => (unsupported_node "")),
        rule!((packElementExpr) => (unsupported_node "")),
        rule!((packElementType) => (unsupported_node "")),
        rule!((packExpansionExpr) => (unsupported_node "")),
        rule!((packExpansionType) => (unsupported_node "")),
        rule!((poundSourceLocation) => (unsupported_node "")),
        rule!((precedenceGroupDecl) => (unsupported_node "")),
        rule!((suppressedType) => (unsupported_node "")),
        rule!((yieldStmt) => (unsupported_node "")),
        // Anything reaching this final generic handler has neither a
        // dedicated rule nor an explicit unsupported entry.
        rule!(
            _ @node
            =>
            unhandled_node {
                let input = ctx
                    .ast()
                    .get_node(node)
                    .expect("matched node must exist");
                tracing::error!(
                    target: "unified_extractor",
                    node_kind = input.kind_name(),
                    source_range = ?input.source_range(),
                    "Unhandled Swift syntax node reached translation"
                );
                tree!((unhandled_node))
            }
        ),
        ]
    }
}

pub fn language_spec(desugared_ast_schema: &'static str) -> desugaring::LanguageSpec {
    let config = DesugaringConfig::<SwiftContext>::new()
        .with_ignored_location_fields(["trailingComma"])
        .add_phase("translate", translation_rules())
        .with_output_node_types_yaml(desugared_ast_schema);
    desugaring::LanguageSpecBuilder {
        prefix: "swift",
        parser: Box::new(super::swift_parse::parse),
        desugaring: config,
        file_globs: vec!["*.swift".into(), "*.swiftinterface".into()],
        post_extract: Some(Box::new(
            |context: &SwiftContext,
             labels: &desugaring::OutputLabels,
             trap_writer: &mut extractor_common::trap::Writer| {
                for (node, value) in context.interpreted_strings.borrow().iter() {
                    let node_labels = labels.get(node).ok_or_else(|| {
                        format!(
                            "interpreted string references unreachable output node {}",
                            node.0
                        )
                    })?;
                    for label in node_labels {
                        trap_writer.add_tuple(
                            STRING_VALUE_TABLE,
                            vec![(*label).into(), value.clone().into()],
                        );
                    }
                }
                Ok(())
            },
        )),
    }
    .build()
    .expect("failed to build Swift desugarer")
}

#[cfg(test)]
mod tests {
    use super::interpret_string_segment;

    #[test]
    fn interprets_escape_sequences() {
        assert_eq!(
            interpret_string_segment(r#"a\tb\n\r\"\'\\\0\u{41}\u{1F600}"#, 0),
            "a\tb\n\r\"'\\\0A\u{1F600}"
        );
    }

    #[test]
    fn keeps_malformed_escapes() {
        assert_eq!(
            interpret_string_segment(r"\q\u{}\u{+41}\u{110000}\u{41", 0),
            r"\q\u{}\u{+41}\u{110000}\u{41"
        );
    }

    #[test]
    fn handles_many_unclosed_unicode_escapes() {
        let malformed = r"\u{".repeat(10_000);
        assert_eq!(interpret_string_segment(&malformed, 0), malformed);
    }

    #[test]
    fn interprets_raw_string_escapes() {
        assert_eq!(
            interpret_string_segment(r"\n \#n \#t \##n \#u{41}", 1),
            "\\n \n \t \\##n A"
        );
        assert_eq!(interpret_string_segment(r"\#n \##n", 2), "\\#n \n");
    }

    #[test]
    fn normalises_line_endings() {
        assert_eq!(interpret_string_segment("a\r\nb\rc\n", 0), "a\nb\nc\n");
    }
}
