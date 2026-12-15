use std::mem;

use codeql_extractor::extractor::desugaring;
use std::cell::RefCell;
use std::rc::Rc;
use yeast::DesugaringConfig;

#[path = "string_literals.rs"]
mod string_literals;

use string_literals::interpret_string_segment;

yeast::node_structs!(out, "ast_types.yml");
use yeast::build::BuildNode as _;

yeast::node_views!(unified, "ast_types.yml");
yeast::node_views!(syntax, "swift_node_types.yml");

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
    /// slot. Each recursive translation receives a private copy of the
    /// user context, so changes do not propagate back to its caller.
    fn reset(&mut self) {
        let interpreted_strings = Rc::clone(&self.interpreted_strings);
        *self = SwiftContext::default();
        self.interpreted_strings = interpreted_strings;
    }
}

/// Creates a `string_literal` located at `location` whose interpreted value is
/// the concatenation of the interpreted `segments` (`stringSegment` nodes).
fn make_string_literal(
    ctx: &mut SwiftBuildCtx<'_>,
    location: yeast::Id,
    segments: &[yeast::Id],
    pounds: usize,
) -> yeast::OutputId {
    let interpreted: String = segments
        .iter()
        .map(|&segment| interpret_string_segment(&ctx.source_text(segment), pounds))
        .collect();
    let literal = ctx.token(out::StringLiteral, location);
    ctx.interpreted_strings
        .borrow_mut()
        .push((literal, interpreted));
    literal
}

fn implicit_parameterless_initializer(
    ctx: &mut SwiftBuildCtx<'_>,
    members: &[yeast::OutputId],
) -> Option<yeast::OutputId> {
    let has_explicit_initializer = members.iter().any(|&member| {
        unified::view(ctx.output, member)
            .as_constructor_declaration()
            .is_some()
    });
    (!has_explicit_initializer).then(|| {
        out::ConstructorDeclaration {
            modifier: vec![ctx.token(out::Modifier, "generated")],
            name_node: Some(ctx.token(out::Identifier, "init")),
            body: out::Block::default().build(ctx),
            parameter: vec![],
        }
        .build(ctx)
    })
}

/// Combine a list of boolean sub-conditions into a single expression by
/// left-folding with the infix `&&` operator. Used by control-flow
/// arms (`if`, `guard`, `while`, `repeat-while`), which carry one or
/// more comma-separated conditions that the target
/// AST represents as a single `condition:` field. Panics on an empty
/// input because every caller's grammar guarantees at least one
/// condition.
fn and_chain(ctx: &mut SwiftBuildCtx<'_>, conds: &[yeast::Id]) -> yeast::OutputId {
    ctx.translate(conds)
        .into_iter()
        .reduce(|acc, elem| {
            let operator_range = ctx.empty_source_range_between(acc, elem);
            let operator = out::InfixOperator("&&".into()).build_at(operator_range, ctx);
            out::BinaryExpr {
                operator,
                left: acc,
                right: elem,
            }
            .build(ctx)
        })
        .expect("control-flow statement must have at least one condition")
}

/// Return the only pattern unchanged when there is exactly one, otherwise
/// wrap the list in an `or_pattern`.
fn make_or_pattern(
    ctx: &mut SwiftBuildCtx<'_>,
    items: impl yeast::Translatable<SwiftContext>,
) -> yeast::OutputId {
    let items = ctx.translate(items);
    if items.len() == 1 {
        items[0]
    } else {
        out::OrPattern {
            pattern: items,
            ..Default::default()
        }
        .build(ctx)
    }
}

fn parameter_pattern(ctx: &mut SwiftBuildCtx<'_>, name: yeast::Id) -> yeast::OutputId {
    if ctx.source_text(name) == "_" {
        ctx.token(out::IgnorePattern, name)
    } else {
        ctx.token(out::Identifier, name)
    }
}

fn optional_some(
    ctx: &mut SwiftBuildCtx<'_>,
    value: impl FnOnce(&mut SwiftBuildCtx<'_>) -> yeast::OutputId,
) -> yeast::OutputId {
    let callee = out::MemberAccessExpr {
        base: ctx.token(out::Identifier, "Optional"),
        member_name_node: ctx.token(out::Identifier, "some"),
    }
    .build(ctx);
    let argument = out::Argument {
        value: value(ctx),
        modifier: vec![],
        name_node: None,
    }
    .build(ctx);
    out::CallExpr {
        callee,
        argument: vec![argument],
        modifier: vec![],
    }
    .build(ctx)
}

fn call_arguments(
    ctx: &mut SwiftBuildCtx<'_>,
    arguments: impl yeast::Translatable<SwiftContext>,
    trailing: Option<yeast::Id>,
    additional: impl yeast::Translatable<SwiftContext>,
) -> Vec<yeast::OutputId> {
    let mut arguments = ctx.translate(arguments);
    if let Some(closure) = trailing {
        let start = ctx.source_range(closure).map(yeast::Range::empty_at_start);
        arguments.push(
            out::Argument {
                modifier: vec![out::Modifier("trailing_closure".into()).build_at(start, ctx)],
                value: ctx.translate_one(closure),
                name_node: None,
            }
            .build(ctx),
        );
    }
    arguments.extend(ctx.translate(additional));
    arguments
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
    ctx: &mut SwiftBuildCtx<'_>,
    sub: SubscriptContext,
    accessor: SubscriptAccessor,
) -> yeast::OutputId {
    let is_chained = ctx.is_chained;
    let accessor_modifiers = ctx.translate(accessor.modifiers);
    ctx.reset();
    let mut modifiers = ctx.translate(&sub.modifiers);
    modifiers.extend(accessor_modifiers);
    if is_chained {
        modifiers.push(ctx.token(out::Modifier, "chained_declaration"));
    }
    let name_node = ctx.token(out::Identifier, sub.keyword);
    let type_parameter = ctx.translate(&sub.type_params);
    let return_type = sub.return_type;
    let params = sub.params.clone();
    let mut parameters = ctx.scoped(|ctx| {
        ctx.subscript = Some(sub);
        ctx.translate(params)
    });
    let return_type = if let Some((name, spec)) = accessor.new_value_param {
        // The reserved external name can't clash with an index parameter.
        let spec_range = ctx.source_range(spec);
        let mut parameter = out::Parameter::default();
        if name.is_none() {
            parameter
                .modifier
                .push(ctx.token(out::Modifier, "generated"));
        }
        parameter.external_name_node =
            Some(out::Identifier("#newValue".into()).build_at(spec_range, ctx));
        let source = if let Some(name) = name {
            parameter.pattern = Some(ctx.token(out::Identifier, name));
            ctx.source_range(name)
        } else {
            parameter.pattern = Some(out::Identifier("newValue".into()).build_at(spec_range, ctx));
            spec_range
        };
        parameter.r#type = ctx.translate_optional(return_type);
        parameters.push(parameter.build_at(source, ctx));
        None
    } else {
        ctx.translate_optional(return_type)
    };
    out::FunctionDeclaration {
        modifier: modifiers,
        name_node,
        type_parameter,
        parameter: parameters,
        return_type,
        body: Some(match accessor.body {
            Some(body) => ctx.translate_one(body),
            None => out::Block::default().build(ctx),
        }),
        type_constraint: vec![],
    }
    .build(ctx)
}

/// Find the leading baseless `memberAccessExpr` (`.member`) in a postfix
/// conditional compilation clause body. Returns `None` if the clause starts
/// with a baseless `postfixIfConfigExpr` instead.
fn find_leading_member_access(ast: &yeast::Ast, mut node: yeast::Id) -> Option<yeast::Id> {
    loop {
        node = match syntax::view(ast, node) {
            MemberAccessExpr(expr) if expr.base.is_none() => return Some(node),
            MemberAccessExpr(expr) => expr.base,
            PostfixIfConfigExpr(expr) => expr.base,
            FunctionCallExpr(call) => call.called_expression,
            SubscriptCallExpr(call) => call.called_expression,
            GenericSpecializationExpr(expr) => expr.expression,
            OptionalChainingExpr(expr) => expr.expression,
            ForceUnwrapExpr(expr) => expr.expression,
            PostfixOperatorExpr(expr) => expr.expression,
            // Recovery syntax can also carry the chain in its `expression` field.
            _ => ast
                .field_id_for_name("expression")
                .and_then(|field| ast.get_node(node)?.field_children(field).first().copied()),
        }?;
    }
}

/// Translate a conditional compilation clause body into a `block`.
fn conditional_compilation_body(
    ctx: &mut SwiftBuildCtx<'_>,
    is_postfix: bool,
    items: &[yeast::Id],
) -> yeast::OutputId {
    if !is_postfix {
        out::Block {
            stmt: ctx.translate(items),
        }
        .build(ctx)
    } else if let Some(&suffix) = items.first() {
        ctx.postfix_conditional_leading_expr = find_leading_member_access(ctx.ast(), suffix);
        let statements = ctx.translate(items);
        ctx.postfix_conditional_leading_expr = None;
        out::Block { stmt: statements }.build(ctx)
    } else {
        // An empty clause in a postfix `#if` evaluates to `#base`.
        let end = ctx.source_range.map(yeast::Range::empty_at_end);
        out::Block {
            stmt: vec![out::Identifier("#base".into()).build_at(end, ctx)],
        }
        .build_at(end, ctx)
    }
}

#[allow(
    clippy::enum_glob_use,
    reason = "the match is a mapping over Swift syntax kinds"
)]
use syntax::Node::*;

type SwiftBuildCtx<'a> = yeast::build::BuildCtx<'a, SwiftContext>;

fn covering_range(
    ctx: &SwiftBuildCtx<'_>,
    first: yeast::Id,
    last: Option<impl yeast::ContextNodeId>,
) -> Option<yeast::Range> {
    [
        ctx.source_range(first),
        last.and_then(|id| ctx.source_range(id)),
    ]
    .into_iter()
    .flatten()
    .reduce(yeast::Range::union)
}

fn unary<N: yeast::build::BuildNode>(
    ctx: &mut SwiftBuildCtx<'_>,
    kind: impl FnOnce(yeast::build::Leaf) -> N,
    operator: yeast::Id,
    operand: yeast::Id,
) -> yeast::OutputId {
    out::UnaryExpr {
        operator: ctx.token(kind, operator),
        operand: ctx.translate_one(operand),
    }
    .build(ctx)
}

fn class_like_header(
    ctx: &mut SwiftBuildCtx<'_>,
    keyword: yeast::Id,
    modifiers: &[yeast::Id],
    bases: impl Iterator<Item = yeast::Id>,
    fields: impl FnOnce(&mut SwiftBuildCtx<'_>, &mut out::ClassLikeDeclaration),
) -> out::ClassLikeDeclaration {
    let mut modifier = vec![ctx.token(out::Modifier, keyword)];
    modifier.extend(ctx.translate(modifiers));
    // Translate the name or extension target and generic clauses before the base types.
    let mut header = out::ClassLikeDeclaration {
        modifier,
        ..Default::default()
    };
    fields(ctx, &mut header);
    header.base_type = bases
        .map(|ty| {
            out::BaseType {
                r#type: ctx.translate_one(ty),
                modifier: vec![],
            }
            .build(ctx)
        })
        .collect();
    header
}

fn generic_parameters(ast: &yeast::Ast, clause: Option<yeast::Id>) -> &[yeast::Id] {
    clause
        .and_then(|id| {
            Some(
                syntax::view(ast, id)
                    .as_generic_parameter_clause()?
                    .parameters,
            )
        })
        .unwrap_or_default()
}

fn signature_parts(
    ast: &yeast::Ast,
    signature: yeast::Id,
) -> Option<(&[yeast::Id], Option<yeast::Id>)> {
    let view = |id| syntax::view(ast, id);
    let signature = view(signature).as_function_signature()?;
    let clause = view(signature.parameter_clause?).as_function_parameter_clause()?;
    let return_type = signature
        .return_clause
        .and_then(|id| view(id).as_return_clause()?.r#type);
    Some((clause.parameters, return_type))
}

/// Bodyless protocol requirements still have an empty unified block.
fn body_or_empty(ctx: &mut SwiftBuildCtx<'_>, body: Option<yeast::Id>) -> yeast::OutputId {
    match body {
        Some(id) if matches!(syntax::view(ctx.ast(), id), CodeBlock(_)) => ctx.translate_one(id),
        _ => out::Block::default().build(ctx),
    }
}

fn translate_node(ctx: &mut SwiftBuildCtx<'_>, node: yeast::Id) -> Vec<yeast::OutputId> {
    translate_syntax(ctx, node).unwrap_or_else(|| vec![unhandled_node(ctx, node)])
}

/// `None` means no arm handled the node;
/// `Some(vec![])` means the node was handled and emitted nothing.
#[allow(clippy::too_many_lines)]
fn translate_syntax(ctx: &mut SwiftBuildCtx<'_>, node: yeast::Id) -> Option<Vec<yeast::OutputId>> {
    let ast = ctx.ast();
    let view = |id| syntax::view(ast, id);
    let generic_argument = |id| view(id).as_generic_argument()?.argument;
    let binding_parts = |id| {
        let binding = view(id).as_pattern_binding()?;
        let body = binding.accessor_block?;
        Some((
            view(binding.pattern?).as_identifier_pattern()?.identifier?,
            view(binding.type_annotation?)
                .as_type_annotation()?
                .r#type?,
            body,
            view(body).as_accessor_block()?.accessors,
            binding
                .initializer
                .and_then(|id| view(id).as_initializer_clause()?.value),
        ))
    };
    let property_binding = |binding| {
        let (name, ty, body, accessors, _) = binding_parts(binding)?;
        accessors
            .iter()
            .any(|&id| matches!(view(id), CodeBlockItem(_)))
            .then_some((name, ty, body))
    };
    let property_with_accessors = |binding| {
        let (name, ty, _, accessors, value) = binding_parts(binding)?;
        let accessors: Vec<_> = accessors
            .iter()
            .copied()
            .filter(|&id| matches!(view(id), AccessorDecl(_)))
            .collect();
        (!accessors.is_empty()).then_some((name, ty, value, accessors))
    };
    let array_element = |id| {
        view(id).as_array_expr()?.elements.iter().find_map(|&id| {
            let expr = view(id).as_array_element()?.expression?;
            matches!(view(expr), GenericSpecializationExpr(_)).then_some(expr)
        })
    };
    let array_type = |ctx: &mut SwiftBuildCtx<'_>, array, element: yeast::Id| {
        out::GenericTypeExpr {
            base: ctx.token(out::Identifier, "Array"),
            type_argument: ctx.translate(element),
        }
        .build_at(ctx.source_range(array), ctx)
    };
    let with_arguments =
        |ctx: &mut SwiftBuildCtx<'_>, base, clause: Option<yeast::Id>| match clause.map(view) {
            Some(GenericArgumentClause(args)) => out::GenericTypeExpr {
                base,
                type_argument: ctx
                    .translate(args.arguments.iter().copied().filter_map(generic_argument)),
            }
            .build(ctx),
            _ => base,
        };
    let constraints = |id| Some(view(id).as_generic_where_clause()?.requirements);
    let constrained_parameters = |id| {
        let clause = view(id).as_generic_parameter_clause()?;
        let requirements = clause
            .generic_where_clause
            .and_then(constraints)
            .unwrap_or_default();
        Some((clause.parameters, requirements))
    };
    let base_types = |child: Option<yeast::Id>| {
        child
            .and_then(|id| Some(view(id).as_inheritance_clause()?.inherited_types))
            .unwrap_or_default()
            .iter()
            .filter_map(|&id| view(id).as_inherited_type()?.r#type)
    };
    let input = view(node);
    let result = match input {
        // ---- Top-level ----
        SourceFile(file) => ctx.translate_one(out::TopLevel {
            body: out::Block {
                stmt: file.statements.to_vec(),
            },
        }),
        CodeBlock(block) => out::Block {
            stmt: ctx.translate(block.statements),
        }
        .build(ctx),
        // A single wrapped `variableDecl` can translate to several declarations (`let x = 1, y = 2`).
        CodeBlockItem(n) => {
            if matches!(n.item.map(view), Some(IfConfigDecl(_))) {
                ctx.conditional_compilation_as_expr = true;
            }
            return Some(ctx.translate(n.item));
        }
        // ---- Literals ----
        IntegerLiteralExpr(_) => ctx.token(out::IntLiteral, node),
        FloatLiteralExpr(_) => ctx.token(out::FloatLiteral, node),
        BooleanLiteralExpr(_) => ctx.token(out::BooleanLiteral, node),
        NilLiteralExpr(_) => ctx.token(out::BuiltinExpr, node),
        RegexLiteralExpr(_) => ctx.token(out::RegexLiteral, node),
        SimpleStringLiteralExpr(expr) => make_string_literal(ctx, node, expr.segments, 0),
        StringLiteralExpr(expr) => {
            let segments = expr.segments;
            let pounds = expr.opening_pounds.map_or(0, |p| ctx.source_text(p).len());
            if segments
                .iter()
                .all(|&id| matches!(view(id), StringSegment(_)))
            {
                make_string_literal(ctx, node, segments, pounds)
            } else {
                ctx.string_pounds = pounds;
                out::StringInterpolationExpr {
                    element: ctx.translate(segments),
                    ..Default::default()
                }
                .build(ctx)
            }
        }
        StringSegment(_) => make_string_literal(ctx, node, &[node], ctx.string_pounds),
        ExpressionSegment(n) => out::CallExpr {
            callee: ctx.token(out::BuiltinExpr, "interpolation"),
            argument: ctx.translate(n.expressions),
            modifier: vec![],
        }
        .build(ctx),
        TupleExpr(expr)
            if let &[only] = expr.elements
                && let LabeledExpr(item) = view(only)
                && item.label.is_none()
                && let Some(value) = item.expression =>
        {
            return Some(ctx.translate(value));
        }
        TupleExpr(expr) => out::TupleExpr {
            element: ctx.translate(expr.elements),
        }
        .build(ctx),
        // ---- Names ----
        // A function reference spelled with argument labels (`f(x:y:z:)`) is a
        // `declReferenceExpr` carrying `argumentNames`. Mark it unsupported for
        // now (rather than let the bare-name arm below treat it as a plain
        // reference), so downstream QL isn't handed a malformed reference. In
        // the future this should become a lambda expression. Matched before the
        // bare-name arm.
        DeclReferenceExpr(expr)
            if matches!(expr.argument_names.map(view), Some(DeclNameArguments(_))) =>
        {
            out::UnsupportedNode(ctx.inherited_leaf()).build(ctx)
        }
        // A bare name reference (`x`), and an operator used as a value (`+` in
        // `reduce(0, +)`), are both `declReferenceExpr`; its `baseName` is the
        // referenced identifier / operator symbol.
        DeclReferenceExpr(expr) => ctx.token(out::Identifier, expr.base_name?),
        // A discard `_` used as an expression — e.g. the target of a discarding
        // assignment `_ = x`. swift-syntax models it as a `discardAssignmentExpr`.
        DiscardAssignmentExpr(expr) => ctx.token(out::IgnorePattern, expr.wildcard?),
        // A generic specialization in expression position (`C<Foo>`,
        // `Array<Int>`) is represented by swift-syntax as a
        // `genericSpecializationExpr`. When used as a call target
        // (`C<Foo>()`), this should become a `call_expr` whose callee is a
        // `generic_type_expr`, so we map it directly to that shape.
        GenericSpecializationExpr(expr) => {
            let reference = view(expr.expression?).as_decl_reference_expr()?;
            let clause = view(expr.generic_argument_clause?).as_generic_argument_clause()?;
            out::GenericTypeExpr {
                base: ctx.token(out::Identifier, reference.base_name?),
                type_argument: ctx.translate(
                    clause
                        .arguments
                        .iter()
                        .copied()
                        .filter_map(generic_argument),
                ),
            }
            .build(ctx)
        }
        // ---- Operators ----
        // The parser front-end folds operator chains into nested
        // `infixOperatorExpr`s by precedence (see swift-syntax-rs), so
        // `1 + 2 * 3` arrives here already structured.
        //
        // A `binaryOperatorExpr` wraps the operator token; unwrap it to the
        // operator leaf. Used by `infixOperatorExpr` (folded) and `sequenceExpr`
        // (unresolved).
        BinaryOperatorExpr(expr) => ctx.token(out::InfixOperator, expr.operator?),
        // A `binaryOperator`-based `infixOperatorExpr` represents both ordinary
        // binary applications (`a + b`) and compound assignments (`x += y`).
        // Both have the same target AST shape; the QL library distinguishes
        // assignments by the operator spelling.
        InfixOperatorExpr(syntax::InfixOperatorExpr {
            left_operand: Some(left),
            operator: Some(operator),
            right_operand: Some(right),
            ..
        }) if matches!(view(operator), BinaryOperatorExpr(_) | AssignmentExpr(_)) => ctx
            .translate_one(out::BinaryExpr {
                left,
                operator,
                right,
            }),
        // In an unresolved `sequenceExpr` (below) the operator positions are not
        // only `binaryOperatorExpr`s: a plain assignment (`=`), an `as`/`is` cast
        // and the ternary `?:` can also appear unfolded. Map each to an
        // `infix_operator` (keeping its spelling) so the sequence stays a clean
        // alternation of operands and operators instead of dropping the operator
        // to an opaque `unsupported_node`. These bare nodes only occur inside an
        // unresolved sequence — folded forms are handled by the dedicated arms
        // above (assignment) and below (`ternaryExpr`).
        AssignmentExpr(_) | UnresolvedAsExpr(_) | UnresolvedIsExpr(_) => {
            ctx.token(out::InfixOperator, node)
        }
        // The ternary is a three-part operator (`? thenExpr :`) that *wraps* a
        // nested expression. Splice it into `?`, the then-expression, `:` so the
        // then-expression survives as a real (traversable) operand rather than
        // being buried in an opaque token.
        UnresolvedTernaryExpr(syntax::UnresolvedTernaryExpr {
            question_mark: Some(q),
            then_expression: Some(then),
            colon: Some(c),
            ..
        }) => {
            let mut nodes = vec![ctx.token(out::InfixOperator, q)];
            nodes.extend(ctx.translate(then));
            nodes.push(ctx.token(out::InfixOperator, c));
            return Some(nodes);
        }
        // Escape hatch: an operator chain the front-end could not resolve
        // (because it uses an operator of unknown precedence, e.g. imported from
        // another module) stays a flat `sequenceExpr`. Preserve it as an
        // `unresolved_operator_sequence` whose elements alternate operands and
        // infix operators, rather than guessing a structure.
        SequenceExpr(expr) => out::UnresolvedOperatorSequence {
            element: ctx.translate(expr.elements),
        }
        .build(ctx),
        // Prefix unary operators (`!a`, `-x`).
        PrefixOperatorExpr(expr) => {
            unary(ctx, out::PrefixOperator, expr.operator?, expr.expression?)
        }
        // Postfix unary operators (e.g., `x!`, `x...`, `x++`).
        PostfixOperatorExpr(expr) => {
            unary(ctx, out::PostfixOperator, expr.operator?, expr.expression?)
        }
        // In-out expressions, `&x`, are translated to unary expressions.
        InOutExpr(expr) => unary(ctx, out::PrefixOperator, expr.ampersand?, expr.expression?),
        AccessorBlock(block) => {
            let stmts = block
                .accessors
                .iter()
                .copied()
                .filter(|&id| matches!(view(id), CodeBlockItem(_)));
            out::Block {
                stmt: ctx.translate(stmts),
            }
            .build(ctx)
        }
        // ---- Properties with accessors ----
        // A computed property with an implicit getter (`var a: T { <stmts> }`)
        // becomes a single `accessor_declaration` of kind `get`. This form is
        // self-contained (no context threading). It must precede the plain
        // `variableDecl` arms, which would otherwise match and drop the accessor
        // block.
        VariableDecl(decl)
            if let Some(spec) = decl.binding_specifier
                && let Some((name, ty, body)) =
                    decl.bindings.iter().copied().find_map(property_binding) =>
        {
            out::AccessorDeclaration {
                modifier: {
                    let mut nodes = vec![ctx.token(out::Modifier, spec)];
                    nodes.extend(ctx.translate(decl.attributes));
                    nodes.extend(ctx.translate(decl.modifiers));
                    nodes
                },
                name_node: ctx.token(out::Identifier, name),
                return_type: ctx.translate_optional(ty),
                accessor_kind: out::AccessorKind("get".into()).build_at(
                    ctx.source_range(body).map(yeast::Range::empty_at_start),
                    ctx,
                ),
                body: ctx.translate_optional(body),
                parameter: vec![],
            }
            .build(ctx)
        }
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
        // test). Must precede the plain `variableDecl` arms.
        VariableDecl(decl)
            if let Some(spec) = decl.binding_specifier
                && let Some((name, ty, val, accessors)) = decl
                    .bindings
                    .iter()
                    .copied()
                    .find_map(property_with_accessors) =>
        {
            let ty = ctx.translate_one(ty);
            // The binding (`let`/`var`) leads, then attributes then modifiers,
            // matching the plain `variableDecl` arm.
            ctx.outer_modifiers = {
                let mut nodes = vec![ctx.token(out::Modifier, spec)];
                nodes.extend(ctx.translate(decl.attributes));
                nodes.extend(ctx.translate(decl.modifiers));
                nodes
            };
            ctx.property_name_node = Some(ctx.token(out::Identifier, name));
            ctx.property_type = Some(ty);
            let mut result = Vec::new();
            if let Some(val) = val {
                // Stored property with observers: the initializer is not part
                // of the binding, so translate it in a reset scope.
                result.push(
                    out::VariableDeclaration {
                        modifier: ctx.outer_modifiers.clone(),
                        pattern: ctx.token(out::Identifier, name),
                        r#type: Some(ty),
                        value: ctx.scoped(|ctx| {
                            ctx.reset();
                            ctx.translate_optional(val)
                        }),
                    }
                    .build(ctx),
                );
            }
            for acc in accessors {
                ctx.is_chained = !result.is_empty();
                result.extend(ctx.translate(acc));
            }
            return Some(result);
        }
        // ---- Subscripts ----
        // A subscript declaration becomes a `function_declaration` named
        // `subscript` for its getter and, if it has a setter, another one for
        // the setter, which is identified by its `#newValue` parameter.
        // A subscript with an explicit accessor block publishes its shared parts
        // in `ctx` and lets the `accessorDecl` arm below emit one method per
        // accessor; each one after the first is tagged `chained_declaration`.
        SubscriptDecl(syntax::SubscriptDecl {
            subscript_keyword: Some(keyword),
            parameter_clause: Some(clause),
            return_clause: Some(ret),
            accessor_block,
            modifiers,
            generic_parameter_clause,
            ..
        }) => {
            let clause = view(clause).as_function_parameter_clause()?;
            let return_type = view(ret).as_return_clause()?.r#type?;
            let sub = SubscriptContext {
                keyword,
                modifiers: modifiers.to_vec(),
                type_params: generic_parameters(ast, generic_parameter_clause).to_vec(),
                params: clause.parameters.to_vec(),
                return_type,
            };
            if let Some(AccessorBlock(block)) = accessor_block.map(view) {
                let accessors: Vec<_> = block
                    .accessors
                    .iter()
                    .copied()
                    .filter(|&id| matches!(view(id), AccessorDecl(_)))
                    .collect();
                if !accessors.is_empty() {
                    ctx.subscript = Some(sub);
                    return Some(
                        accessors
                            .into_iter()
                            .enumerate()
                            .flat_map(|(i, acc)| {
                                ctx.is_chained = i > 0;
                                ctx.translate(acc)
                            })
                            .collect(),
                    );
                }
            }
            ctx.is_chained = false;
            subscript_method(
                ctx,
                sub,
                SubscriptAccessor {
                    modifiers: vec![],
                    new_value_param: None,
                    body: accessor_block,
                },
            )
        }
        // An accessor of a subscript (see above). Accessor kinds other than
        // `get` and `set` (such as `_modify`) are not supported.
        AccessorDecl(decl)
            if let Some(spec) = decl.accessor_specifier
                && let Some(sub) = ctx.subscript.clone() =>
        {
            let body = decl.body;
            let param_name = decl
                .parameters
                .and_then(|id| view(id).as_accessor_parameters()?.name);
            let spec_text = ctx.source_text(spec);
            if spec_text == "get" || spec_text == "set" {
                let new_value_param = (spec_text == "set").then_some((param_name, spec));
                subscript_method(
                    ctx,
                    sub,
                    SubscriptAccessor {
                        modifiers: decl.modifiers.to_vec(),
                        new_value_param,
                        body,
                    },
                )
            } else {
                ctx.token(out::UnsupportedNode, "")
            }
        }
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
        AccessorDecl(decl) if let Some(spec) = decl.accessor_specifier => {
            let body = decl.body;
            let param_name = decl
                .parameters
                .and_then(|id| view(id).as_accessor_parameters()?.name);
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
                Some(block) => ctx
                    .scoped(|ctx| {
                        ctx.reset();
                        ctx.translate(block)
                    })
                    .into_iter()
                    .next(),
                None => None,
            };
            out::AccessorDeclaration {
                modifier: {
                    let mut nodes = modifiers;
                    nodes.extend(
                        ctx.is_chained
                            .then(|| ctx.token(out::Modifier, "chained_declaration")),
                    );
                    nodes
                },
                name_node: name,
                return_type: return_ty,
                accessor_kind: ctx.token(out::AccessorKind, spec),
                parameter: param_name
                    .map(|param_name| {
                        out::Parameter {
                            pattern: Some(ctx.token(out::Identifier, param_name)),
                            r#type: param_ty,
                            ..Default::default()
                        }
                        .build(ctx)
                    })
                    .or_else(|| {
                        implicit_param_name.map(|implicit_param_name| {
                            out::Parameter {
                                modifier: vec![ctx.token(out::Modifier, "generated")],
                                pattern: Some(
                                    out::Identifier(ctx.leaf(implicit_param_name))
                                        .build_at(ctx.source_range(spec), ctx),
                                ),
                                r#type: param_ty,
                                ..Default::default()
                            }
                            .build_at(ctx.source_range(spec), ctx)
                        })
                    })
                    .into_iter()
                    .collect(),
                body,
            }
            .build_at(covering_range(ctx, spec, body), ctx)
        }
        // ---- Variables ----
        // The individual bindings of a `variableDecl`. The binding modifier and
        // chained tag come from `ctx` (set by the `variableDecl` arm below). The
        // type annotation and initializer are both optional (one combined arm
        // covers `let x`, `let x = e`, `let x: T`, and `let x: T = e`); the
        // initializer value is translated in a reset scope so it is not treated
        // as a binding.
        PatternBinding(binding) if let Some(pattern) = binding.pattern => {
            let ty = binding
                .type_annotation
                .and_then(|id| view(id).as_type_annotation()?.r#type);
            let val = binding
                .initializer
                .and_then(|id| view(id).as_initializer_clause()?.value);
            out::VariableDeclaration {
                modifier: {
                    let mut nodes = ctx.outer_modifiers.clone();
                    nodes.extend(
                        ctx.is_chained
                            .then(|| ctx.token(out::Modifier, "chained_declaration")),
                    );
                    nodes
                },
                pattern: ctx.translate_one(pattern),
                r#type: ctx.translate_optional(ty),
                value: ctx.scoped(|ctx| {
                    ctx.reset();
                    ctx.translate_optional(val)
                }),
            }
            .build(ctx)
        }
        // A `let`/`var` declaration binds one or more comma-separated patterns
        // (`let x = 1, y = 2`). The `bindingSpecifier` (`let`/`var`) is published
        // as the binding modifier, followed by any attributes and modifiers
        // (`@objc`, `public`, `static`, …); each `patternBinding` becomes its own
        // `variable_declaration`, with non-first ones tagged `chained_declaration`.
        // Accessor/observer forms are handled by the earlier arms.
        VariableDecl(decl) if let Some(spec) = decl.binding_specifier => {
            // The binding (`let`/`var`) leads, then attributes then modifiers
            // in source order (Swift writes attributes before modifiers).
            ctx.outer_modifiers = {
                let mut nodes = vec![ctx.token(out::Modifier, spec)];
                nodes.extend(ctx.translate(decl.attributes));
                nodes.extend(ctx.translate(decl.modifiers));
                nodes
            };
            let mut result = Vec::new();
            for (i, b) in decl.bindings.iter().copied().enumerate() {
                ctx.is_chained = i > 0;
                result.extend(ctx.translate(b));
            }
            return Some(result);
        }
        // ---- Enums ----
        // An enum-case payload parameter (`radius: Double`, or just `Double`).
        // The label (`firstName`) is optional.
        EnumCaseParameter(param) if let Some(ty) = param.r#type => {
            let name = param.first_name;
            out::Parameter {
                external_name_node: name.map(|name| ctx.token(out::Identifier, name)),
                pattern: name.map(|name| ctx.token(out::Identifier, name)),
                r#type: ctx.translate_optional(ty),
                ..Default::default()
            }
            .build(ctx)
        }
        // An enum element with associated values (`case circle(radius: Double)`)
        // becomes a nested `class_like_declaration` whose constructor carries the
        // payload parameters; an element with a raw value (`case a = 1`) or a
        // plain element (`case north`) becomes a `variable_declaration`. All
        // carry the shared case modifiers / chained tag from `ctx` (set by the
        // `enumCaseDecl` arm below) and are tagged `enum_case`, after any
        // `chained_declaration` tag.
        EnumCaseElement(element) if let Some(name) = element.name => {
            let modifiers = |ctx: &mut SwiftBuildCtx<'_>| {
                let mut mods = ctx.outer_modifiers.clone();
                mods.extend(
                    ctx.is_chained
                        .then(|| ctx.token(out::Modifier, "chained_declaration")),
                );
                mods.push(ctx.token(out::Modifier, "enum_case"));
                mods
            };
            if let Some(clause) = element.parameter_clause
                && let EnumCaseParameterClause(params) = view(clause)
            {
                let constructor = out::ConstructorDeclaration {
                    parameter: ctx.translate(params.parameters),
                    body: out::Block::default().build(ctx),
                    modifier: vec![],
                    name_node: None,
                }
                .build_at(covering_range(ctx, name, Some(clause)), ctx);
                out::ClassLikeDeclaration {
                    modifier: modifiers(ctx),
                    name_node: Some(ctx.token(out::Identifier, name)),
                    member: vec![constructor],
                    ..Default::default()
                }
                .build(ctx)
            } else {
                let value = element
                    .raw_value
                    .and_then(|id| view(id).as_initializer_clause()?.value);
                out::VariableDeclaration {
                    modifier: modifiers(ctx),
                    pattern: ctx.token(out::Identifier, name),
                    value: ctx.translate_optional(value),
                    r#type: None,
                }
                .build(ctx)
            }
        }
        // Enum cases. A single `case` declaration may carry modifiers
        // (e.g. `indirect`) and list several comma-separated elements; each
        // becomes its own declaration carrying those shared modifiers, and
        // non-first ones are tagged `chained_declaration`. The modifiers are
        // published into `ctx`
        // for the element arms above, which build the actual declaration.
        EnumCaseDecl(decl) => {
            ctx.outer_modifiers = ctx.translate(decl.modifiers);

            let mut result = Vec::new();
            for (i, case) in decl.elements.iter().copied().enumerate() {
                ctx.is_chained = i > 0;
                result.extend(ctx.translate(case));
            }
            return Some(result);
        }
        // `identifierPattern` wraps a single identifier token.
        IdentifierPattern(pat) if let Some(name) = pat.identifier => {
            ctx.token(out::Identifier, name)
        }
        PatternExpr(expr) if let Some(p) = expr.pattern => return Some(ctx.translate(p)),
        // A `let`/`var` value-binding pattern (`let x`) inside a case or `if case`
        // preserves the binding specifier around its inner pattern.
        ValueBindingPattern(pat)
            if let (Some(spec), Some(p)) = (pat.binding_specifier, pat.pattern) =>
        {
            out::ExprPattern {
                modifier: vec![ctx.token(out::Modifier, spec)],
                expr: ctx.translate_one(p),
            }
            .build(ctx)
        }
        // A tuple destructuring pattern (`let (a, b) = …`). A labelled element
        // (`let (x: a) = …`) carries its label through as the `argument` name;
        // unlabelled elements have no name.
        TuplePattern(pat) => out::TupleExpr {
            element: ctx.translate(pat.elements),
        }
        .build(ctx),
        TuplePatternElement(element) if let Some(p) = element.pattern => {
            let label = element.label;
            out::Argument {
                name_node: label.map(|label| ctx.token(out::Identifier, label)),
                value: ctx.translate_one(p),
                modifier: vec![],
            }
            .build(ctx)
        }
        // A type-casting pattern (`case is T`). Not yet supported, so it is
        // mapped to `unsupported_node` — an explicit reminder that this needs
        // handling in the future. (Redundant with the catch-all fallback, but
        // kept as a signpost.) Its explicit empty content preserves the
        // existing representation instead of inheriting the matched source.
        IsTypePattern(_) => ctx.token(out::UnsupportedNode, ""),
        // A wildcard *binding* pattern (`let _ = x`, `for _ in xs`). swift-syntax
        // models this as a `wildcardPattern`, distinct from the `_` match form
        // handled by the `discardAssignmentExpr` arm.
        WildcardPattern(_) => ctx.token(out::IgnorePattern, node),
        // An expression pattern only establishes pattern context; its child
        // determines the concrete pattern shape.
        ExpressionPattern(pat) if let Some(e) = pat.expression => {
            ctx.in_pattern = true;
            return Some(ctx.translate(e));
        }
        // ---- Functions ----
        FunctionDecl(decl)
            if let (Some(name), Some(signature)) = (decl.name, decl.signature)
                && let Some((params, ret)) = signature_parts(ast, signature) =>
        {
            out::FunctionDeclaration {
                modifier: ctx.translate(decl.modifiers),
                name_node: ctx.token(out::Identifier, name),
                type_parameter: ctx
                    .translate(generic_parameters(ast, decl.generic_parameter_clause)),
                parameter: ctx.translate(params),
                return_type: ctx.translate_optional(ret),
                body: Some(body_or_empty(ctx, decl.body)),
                type_constraint: vec![],
            }
            .build(ctx)
        }
        FunctionParameter(param)
            if let (Some(first), Some(ty)) = (param.first_name, param.r#type) =>
        {
            let val = param
                .default_value
                .and_then(|id| view(id).as_initializer_clause()?.value);
            // Unlike a function parameter, a single-name subscript parameter has no argument label.
            let external_name_node = if ctx.subscript.is_some() && param.second_name.is_none() {
                ctx.reset();
                None
            } else {
                Some(ctx.token(out::Identifier, first))
            };
            out::Parameter {
                external_name_node,
                pattern: Some(parameter_pattern(ctx, param.second_name.unwrap_or(first))),
                r#type: ctx.translate_optional(ty),
                default: ctx.translate_optional(val),
                ..Default::default()
            }
            .build(ctx)
        }
        // ---- Calls and member access ----
        // Swift's `[T](...)` array-type constructor syntax is parsed as a call
        // whose callee is an `arrayExpr` containing `T`. For a generic `T`,
        // translating that callee as an array literal would place a type
        // expression in an expression-only element field. Normalize it to an
        // `Array<T>` generic type constructor instead.
        FunctionCallExpr(expr) if let Some(callee) = expr.called_expression => {
            let element = array_element(callee);
            let callee = match element {
                Some(element) => array_type(ctx, callee, element),
                None => ctx.scoped(|ctx| {
                    ctx.in_pattern = false;
                    ctx.translate_one(callee)
                }),
            };
            let args = expr.arguments;
            let argument = if element.is_some() && expr.trailing_closure.is_none() {
                ctx.translate(args)
            } else {
                call_arguments(
                    ctx,
                    args,
                    expr.trailing_closure,
                    expr.additional_trailing_closures,
                )
            };
            out::CallExpr {
                callee,
                argument,
                modifier: vec![],
            }
            .build(ctx)
        }
        // A call or enum-case pattern argument.
        LabeledExpr(expr) if let Some(val) = expr.expression => {
            let lbl = expr.label;
            out::Argument {
                name_node: lbl.map(|lbl| ctx.token(out::Identifier, lbl)),
                value: ctx.translate_one(val),
                modifier: vec![],
            }
            .build(ctx)
        }
        // An additional labeled trailing closure, such as the `c: { ... }` in
        // `foo { 42 } c: { ... }`, is turned into an argument to the function.
        MultipleTrailingClosureElement(element)
            if let (Some(label), Some(closure)) = (element.label, element.closure) =>
        {
            out::Argument {
                modifier: vec![ctx.token(out::Modifier, "trailing_closure")],
                name_node: Some(ctx.token(out::Identifier, label)),
                value: ctx.translate_one(closure),
            }
            .build(ctx)
        }
        MacroExpansionExpr(expr) if let Some(name) = expr.macro_name => {
            let args = expr.arguments;
            let trailing = expr.trailing_closure;
            let type_args = expr
                .generic_argument_clause
                .and_then(|id| Some(view(id).as_generic_argument_clause()?.arguments))
                .unwrap_or_default();
            out::MacroCallExpr {
                macro_name_node: ctx.token(out::Identifier, name),
                type_argument: ctx
                    .translate(type_args.iter().copied().filter_map(generic_argument)),
                argument: call_arguments(ctx, args, trailing, expr.additional_trailing_closures),
            }
            .build(ctx)
        }
        // Member access (`list.append`). The `declName` is itself a
        // `declReferenceExpr`; pull its `baseName` out as the member identifier.
        // A leading-dot access (`.foo`) has no explicit base — the base is an
        // `inferred_type_expr`. The base-ful form is matched first.
        // A bracketed generic array type used as a metatype or static-member
        // base (`[T].self`) is parsed as an `arrayExpr`; preserve its type
        // meaning as `Array<T>` rather than an array literal.
        MemberAccessExpr(expr)
            if let Some(DeclReferenceExpr(name)) = expr.decl_name.map(view)
                && let Some(member) = name.base_name =>
        {
            let base = match (expr.base, expr.period) {
                (Some(base), _) if let Some(element) = array_element(base) => {
                    array_type(ctx, base, element)
                }
                (Some(base), _) => ctx.translate_one(base),
                (None, Some(_)) if ctx.postfix_conditional_leading_expr == Some(node) => {
                    ctx.token(out::Identifier, "#base")
                }
                (None, Some(dot)) => ctx.token(out::InferredTypeExpr, dot),
                (None, None) => return None,
            };
            out::MemberAccessExpr {
                base,
                member_name_node: ctx.token(out::Identifier, member),
            }
            .build(ctx)
        }
        // ---- Closures ----
        // A closure (`{ (x: Int) -> Int in … }`) becomes a `function_expr`. The
        // whole signature is optional, as are its capture list, parameter
        // clause, and return clause, so one arm covers everything from a bare
        // `{ … }` to `{ [weak self] (x) -> T in … }`. Shorthand `$0` closures
        // have no signature and their `$0` references are ordinary name
        // expressions.
        ClosureExpr(expr) => {
            let return_type = |id| view(id).as_return_clause()?.r#type;
            let capture_items = |id| Some(view(id).as_closure_capture_clause()?.items);
            let (attrs, captures, params, ret) = match expr.signature.map(view) {
                Some(ClosureSignature(sig)) => (
                    sig.attributes,
                    sig.capture.and_then(capture_items).unwrap_or_default(),
                    sig.parameter_clause,
                    sig.return_clause.and_then(return_type),
                ),
                _ => Default::default(),
            };
            out::FunctionExpr {
                modifier: ctx.translate(attrs),
                capture_declaration: ctx.translate(captures),
                parameter: ctx.translate(params),
                return_type: ctx.translate_optional(ret),
                body: Some(
                    out::Block {
                        stmt: ctx.translate(expr.statements),
                    }
                    .build(ctx),
                ),
            }
            .build(ctx)
        }
        // A closure capture (`[weak self]`, `[x]`, `[y = expr]`).
        // Normalize so there is always an explicit initializer, expanding `[x]` into `[x = x]`.
        ClosureCapture(n) if let Some(name) = n.name => {
            let spec = n
                .specifier
                .and_then(|id| view(id).as_closure_capture_specifier()?.specifier);
            let val = n
                .initializer
                .and_then(|id| view(id).as_initializer_clause()?.value);
            out::VariableDeclaration {
                modifier: spec
                    .map(|spec| ctx.token(out::Modifier, spec))
                    .into_iter()
                    .collect(),
                pattern: ctx.token(out::Identifier, name),
                value: Some(match val {
                    Some(val) => ctx.translate_one(val),
                    None => ctx.token(out::Identifier, name),
                }),
                r#type: None,
            }
            .build(ctx)
        }
        // A closure parameter clause (`(x: Int, y)`) unwraps to its parameters.
        ClosureParameterClause(clause) => return Some(ctx.translate(clause.parameters)),
        // A closure parameter (`x: Int`, or just `x`). Unlike a function
        // parameter it has no external label; the type is optional.
        ClosureParameter(param) if let Some(name) = param.first_name => out::Parameter {
            pattern: Some(parameter_pattern(ctx, name)),
            r#type: ctx.translate_optional(param.r#type),
            ..Default::default()
        }
        .build(ctx),
        // A shorthand closure parameter (`x` in `{ x, y in … }`): a bare name
        // with no parentheses and no type.
        ClosureShorthandParameter(param) if let Some(name) = param.name => out::Parameter {
            pattern: Some(parameter_pattern(ctx, name)),
            ..Default::default()
        }
        .build(ctx),
        // ---- Conditional compilation blocks ----
        // A postfix conditional compilation expression. Desugar into a
        // let-expression block `{ let #base = <base>; if COND { #base.foo() } ... }`
        // so the base expression is evaluated once rather than cloned into
        // every branch. When `base` is absent (nested directly inside another
        // postfix `#if` clause), `#base` from the enclosing scope is reused.
        PostfixIfConfigExpr(expr) => {
            let config = expr.config?;
            let base = expr.base.map(|base| ctx.translate_one(base));
            ctx.in_postfix_conditional_compilation = true;
            ctx.conditional_compilation_as_expr = true;
            let if_expr = ctx.translate(config)[0];
            if let Some(base) = base {
                let base_start = ctx.source_range(base).map(yeast::Range::empty_at_start);
                let let_decl = out::VariableDeclaration {
                    modifier: vec![out::Modifier("let".into()).build_at(base_start, ctx)],
                    pattern: out::Identifier("#base".into()).build_at(base_start, ctx),
                    value: Some(base),
                    r#type: None,
                }
                .build(ctx);
                out::Block {
                    stmt: vec![let_decl, if_expr],
                }
                .build(ctx)
            } else {
                if_expr
            }
        }
        IfConfigDecl(decl) => {
            let clauses = decl.clauses;
            if !mem::take(&mut ctx.conditional_compilation_as_expr) {
                // In member, attribute, and switch-case lists, splice all branches.
                return Some(
                    ctx.translate(
                        clauses
                            .iter()
                            .flat_map(|id| match view(*id) {
                                IfConfigClause(clause) => clause.elements,
                                _ => std::slice::from_ref(id),
                            })
                            .copied(),
                    ),
                );
            }

            // Build the else chain backwards. A postfix #if without an #else must
            // evaluate to the incoming #base when none of its conditions hold.
            ctx.conditional_compilation_tail = None;
            if ctx.in_postfix_conditional_compilation
                && let Some(&last) = clauses.last()
                && let IfConfigClause(clause) = view(last)
                && clause.condition.is_some()
            {
                let end = ctx.source_range(last).map(yeast::Range::empty_at_end);
                ctx.conditional_compilation_tail = Some(
                    out::Block {
                        stmt: vec![out::Identifier("#base".into()).build_at(end, ctx)],
                    }
                    .build_at(end, ctx),
                );
            }
            for &clause in clauses.iter().rev() {
                ctx.conditional_compilation_tail = ctx.translate(clause).into_iter().next();
            }
            let result = ctx
                .conditional_compilation_tail
                .expect("conditional compilation has no clauses");
            ctx.set_node_source_range(result, ctx.source_range(node))
        }
        IfConfigClause(clause) => {
            let postfix = mem::take(&mut ctx.in_postfix_conditional_compilation);
            if let Some(condition) = clause.condition {
                let condition = ctx.translate_one(condition);
                let body = conditional_compilation_body(ctx, postfix, clause.elements);
                out::IfExpr {
                    modifier: vec![ctx.token(out::Modifier, "conditional_compilation")],
                    condition,
                    then: Some(body),
                    r#else: ctx.conditional_compilation_tail,
                }
                .build(ctx)
            } else if postfix && clause.elements.is_empty() {
                let end = ctx.source_range.map(yeast::Range::empty_at_end);
                out::Block {
                    stmt: vec![out::Identifier("#base".into()).build_at(end, ctx)],
                }
                .build(ctx)
            } else {
                conditional_compilation_body(ctx, postfix, clause.elements)
            }
        }
        // ---- Control flow ----
        // Control transfer, one arm per keyword. `return` carries an optional
        // value; `break` / `continue` an optional target label; `throw` its
        // thrown expression.
        ReturnStmt(stmt) => ctx.translate_one(out::ReturnExpr {
            value: stmt.expression,
        }),
        BreakStmt(stmt) => out::BreakExpr {
            label_name_node: stmt.label.map(|lbl| ctx.token(out::Identifier, lbl)),
        }
        .build(ctx),
        ContinueStmt(stmt) => out::ContinueExpr {
            label_name_node: stmt.label.map(|lbl| ctx.token(out::Identifier, lbl)),
        }
        .build(ctx),
        FallThroughStmt(_) => out::FallthroughStmt(ctx.inherited_leaf()).build(ctx),
        ThrowStmt(stmt) => ctx.translate_one(out::ThrowExpr {
            value: Some(stmt.expression?),
        }),
        // An `if`/`else` expression. Conditions are joined via `and_chain`; the
        // then-body and optional else-body (another block, or an `ifExpr` for an
        // else-if chain) are translated recursively.
        IfExpr(expr) if let Some(then_body) = expr.body => out::IfExpr {
            condition: and_chain(ctx, expr.conditions),
            then: ctx.translate_optional(then_body),
            r#else: ctx.translate_optional(expr.else_body),
            modifier: vec![],
        }
        .build(ctx),
        // A `guard … else { }` statement. The `body` is the else block.
        GuardStmt(stmt) if let Some(else_stmts) = stmt.body => out::GuardIfStmt {
            condition: and_chain(ctx, stmt.conditions),
            r#else: ctx.translate_one(else_stmts),
        }
        .build(ctx),
        // Ternary (`c ? a : b`) desugars to an `if_expr`.
        TernaryExpr(expr) => ctx.translate_one(out::IfExpr {
            condition: expr.condition?,
            then: Some(expr.then_expression?),
            r#else: Some(expr.else_expression?),
            modifier: vec![],
        }),
        // A `switch` statement. Each `switchCase` becomes a `switch_case` with a
        // pattern (or an `or_pattern` for comma-separated `case a, b:`) and a
        // body; a `default:` case has a body but no pattern.
        SwitchExpr(expr) => out::SwitchExpr {
            value: ctx.translate_one(expr.subject?),
            case: ctx.translate(expr.cases),
            modifier: vec![],
        }
        .build(ctx),
        SwitchCase(case) => {
            let pattern = match view(case.label?) {
                SwitchCaseLabel(label) => Some(make_or_pattern(ctx, label.case_items)),
                SwitchDefaultLabel(_) => None,
                _ => return None,
            };
            let body = out::Block {
                stmt: ctx.translate(case.statements),
            }
            .build(ctx);
            out::SwitchCase {
                pattern,
                body,
                modifier: vec![],
            }
            .build(ctx)
        }
        // A single case item unwraps to its pattern, possibly boxed in conditional_pattern
        SwitchCaseItem(item) => {
            let pattern = item.pattern?;
            let Some(condition) = item
                .where_clause
                .and_then(|id| view(id).as_where_clause()?.condition)
            else {
                return Some(ctx.translate(pattern));
            };
            ctx.translate_one(out::ConditionalPattern {
                pattern,
                condition,
                modifier: vec![],
            })
        }
        // A pattern-matching condition (`if case let x = e`, `if case .foo(let x)
        // = e`) becomes a `pattern_guard_expr`: the matched pattern and the
        // scrutinee value are translated recursively.
        MatchingPatternCondition(n) => ctx.translate_one(out::PatternGuardExpr {
            pattern: n.pattern?,
            value: view(n.initializer?).as_initializer_clause()?.value?,
        }),
        // Both `if let p = y` and `if let p` match `Optional.some(p)`.
        // The shorthand uses the same name for the value and the bound pattern.
        OptionalBindingCondition(n) => {
            let spec = n.binding_specifier?;
            let pat = n.pattern?;
            let (value, shorthand) = match (n.initializer.map(view), view(pat)) {
                (Some(InitializerClause(init)), _) if let Some(val) = init.value => {
                    (ctx.translate_one(val), None)
                }
                (_, IdentifierPattern(p)) if let Some(name) = p.identifier => {
                    (ctx.token(out::Identifier, name), Some(name))
                }
                _ => return None,
            };
            let pattern = optional_some(ctx, |ctx| {
                out::ExprPattern {
                    modifier: vec![ctx.token(out::Modifier, spec)],
                    expr: match shorthand {
                        Some(name) => ctx.token(out::Identifier, name),
                        None => ctx.translate_one(pat),
                    },
                }
                .build(ctx)
            });
            out::PatternGuardExpr { pattern, value }.build(ctx)
        }
        // A single condition in an `if`/`while`/`guard` condition list unwraps to
        // its inner expression; `and_chain` joins multiple with `&&`.
        ConditionElement(element) => return Some(ctx.translate(element.condition?)),
        // `if`/`switch`/`do` are expressions in Swift; when used as a statement
        // swift-syntax wraps them in an `expressionStmt`. Unwrap to the inner
        // expression (a plain expression statement, e.g. a call, is not wrapped).
        ExpressionStmt(stmt) => return Some(ctx.translate(stmt.expression?)),
        // ---- Loops ----
        // A `for`-`in` loop. The optional `where` clause becomes the `guard`.
        ForStmt(stmt) => ctx.translate_one(out::ForEachStmt {
            pattern: stmt.pattern?,
            iterable: stmt.sequence?,
            guard: stmt
                .where_clause
                .and_then(|id| view(id).as_where_clause()?.condition),
            body: Some(stmt.body?),
            modifier: vec![],
        }),
        // A `while` loop.
        WhileStmt(stmt) if let Some(body) = stmt.body => out::WhileStmt {
            condition: and_chain(ctx, stmt.conditions),
            body: ctx.translate_optional(body),
            modifier: vec![],
        }
        .build(ctx),
        // A `repeat { } while c` loop desugars to a `do_while_stmt`.
        RepeatStmt(stmt) => ctx.translate_one(out::DoWhileStmt {
            condition: stmt.condition?,
            body: Some(stmt.body?),
            modifier: vec![],
        }),
        // A `defer` statement
        DeferStmt(stmt) => ctx.translate_one(out::DeferStmt { body: stmt.body? }),
        // A labeled statement (`outer: for … { }`). swift-syntax stores the
        // label and colon as separate tokens, so the label token is already the
        // bare name (no trailing `:` to strip).
        LabeledStmt(n) if let (Some(lbl), Some(stmt)) = (n.label, n.statement) => {
            out::LabeledStmt {
                label_name_node: ctx.token(out::Identifier, lbl),
                stmt: ctx.translate_one(stmt),
            }
            .build(ctx)
        }
        // ---- Collections ----
        // An array literal (`[1, 2, 3]`). Each `arrayElement` unwraps to its
        // contained expression.
        ArrayExpr(expr) => out::ArrayLiteral {
            element: ctx.translate(expr.elements),
        }
        .build(ctx),
        ArrayElement(element) => return Some(ctx.translate(element.expression?)),
        // `[:]` contains a colon token; `[key: value]` contains dictionary elements.
        DictionaryExpr(expr) => {
            let mut elements = Vec::new();
            for &id in expr.content {
                match view(id) {
                    Other(t) if !t.is_named() && t.kind_name() == ":" => {
                        return Some(vec![out::MapLiteral::default().build(ctx)]);
                    }
                    DictionaryElement(_) => elements.push(id),
                    _ => {}
                }
            }
            out::MapLiteral {
                element: ctx.translate(elements),
            }
            .build(ctx)
        }
        // A key-value pair, `key: value`.
        DictionaryElement(element) => ctx.translate_one(out::KeyValuePair {
            key: element.key?,
            value: element.value?,
        }),
        // A subscript access (`xs[0]`) is modelled as a call to a member named
        // `subscript` on the subscripted value, i.e. `xs.subscript(0)`. This
        // matches the `subscript` methods emitted for `subscriptDecl`s.
        SubscriptCallExpr(expr) => {
            let callee = expr.called_expression?;
            let left_square = expr.left_square?;
            let member = out::MemberAccessExpr {
                base: ctx.translate_one(callee),
                member_name_node: out::Identifier("subscript".into())
                    .build_at(ctx.source_range(left_square), ctx),
            }
            .build_at(covering_range(ctx, callee, Some(left_square)), ctx);
            out::CallExpr {
                callee: member,
                argument: call_arguments(
                    ctx,
                    expr.arguments,
                    expr.trailing_closure,
                    expr.additional_trailing_closures,
                ),
                modifier: vec![],
            }
            .build(ctx)
        }
        // ---- Optionals and errors ----
        // Optional chaining — unwrap the marker
        OptionalChainingExpr(expr) => {
            let inner = ctx
                .translate(expr.expression?)
                .into_iter()
                .next()
                .expect("optional chaining expression has no child");
            if ctx.in_pattern {
                optional_some(ctx, |_| inner)
            } else {
                inner
            }
        }
        // try/try?/try! expr → unary_expr with operator "try", "try?" or "try!"
        TryExpr(expr) => {
            let keyword = expr.try_keyword?;
            let e = expr.expression?;
            let m = expr.question_or_exclamation_mark;
            let op = format!("try{}", m.map_or_default(|m| ctx.source_text(m)));
            let operator =
                out::PrefixOperator(ctx.leaf(op)).build_at(covering_range(ctx, keyword, m), ctx);
            out::UnaryExpr {
                operator,
                operand: ctx.translate_one(e),
            }
            .build(ctx)
        }
        // Do-catch → try_expr
        DoStmt(stmt) => out::TryExpr {
            body: ctx.translate_one(stmt.body?),
            catch_clause: ctx.translate(stmt.catch_clauses),
            modifier: vec![],
        }
        .build(ctx),
        CatchItem(item)
            if let (Some(pattern), Some(WhereClause(clause))) =
                (item.pattern, item.where_clause.map(view))
                && let Some(guard) = clause.condition =>
        {
            ctx.translate_one(out::ConditionalPattern {
                pattern,
                condition: guard,
                modifier: vec![],
            })
        }
        CatchItem(item) => return Some(ctx.translate(item.pattern?)),
        CatchClause(clause) => {
            let body = clause.body?;
            out::CatchClause {
                pattern: (!clause.catch_items.is_empty())
                    .then(|| make_or_pattern(ctx, clause.catch_items)),
                body: ctx.translate_one(body),
                modifier: vec![],
            }
            .build(ctx)
        }
        // As expression (type cast) — as?, as!
        AsExpr(syntax::AsExpr {
            expression: Some(val),
            as_keyword: Some(keyword),
            question_or_exclamation_mark: mark,
            r#type: Some(ty),
            ..
        }) => {
            let op = format!("as{}", mark.map_or_default(|m| ctx.source_text(m)));
            let operator =
                out::InfixOperator(ctx.leaf(op)).build_at(covering_range(ctx, keyword, mark), ctx);
            out::TypeCastExpr {
                expr: ctx.translate_one(val),
                operator,
                r#type: ctx.translate_one(ty),
            }
            .build(ctx)
        }
        // Check expression (`x is T`) → type_test_expr
        IsExpr(syntax::IsExpr {
            expression: Some(val),
            is_keyword: Some(keyword),
            r#type: Some(ty),
            ..
        }) => out::TypeTestExpr {
            expr: ctx.translate_one(val),
            operator: Some(
                out::InfixOperator("is".into()).build_at(ctx.source_range(keyword), ctx),
            ),
            r#type: ctx.translate_one(ty),
        }
        .build(ctx),
        // Await expression → unary_expr with operator "await"
        AwaitExpr(expr)
            if let (Some(keyword), Some(val)) = (expr.await_keyword, expr.expression) =>
        {
            out::UnaryExpr {
                operator: out::PrefixOperator("await".into())
                    .build_at(ctx.source_range(keyword), ctx),
                operand: ctx.translate_one(val),
            }
            .build(ctx)
        }
        BorrowExpr(expr) => unary(
            ctx,
            out::PrefixOperator,
            expr.borrow_keyword?,
            expr.expression?,
        ),
        ConsumeExpr(expr) => unary(
            ctx,
            out::PrefixOperator,
            expr.consume_keyword?,
            expr.expression?,
        ),
        CopyExpr(expr) => unary(
            ctx,
            out::PrefixOperator,
            expr.copy_keyword?,
            expr.expression?,
        ),
        UnsafeExpr(expr) => unary(
            ctx,
            out::PrefixOperator,
            expr.unsafe_keyword?,
            expr.expression?,
        ),
        // Force-unwrap (`x!`) → postfix unary_expr, via swift-syntax's dedicated
        // `forceUnwrapExpr` node.
        ForceUnwrapExpr(expr)
            if let (Some(e), Some(mark)) = (expr.expression, expr.exclamation_mark) =>
        {
            out::UnaryExpr {
                operator: out::PostfixOperator("!".into()).build_at(ctx.source_range(mark), ctx),
                operand: ctx.translate_one(e),
            }
            .build(ctx)
        }
        // ---- Imports ----
        // An import declaration. The dotted path (a list of
        // `importPathComponent`s) becomes a `name_node`/`member_access_expr`
        // chain. A scoped import (`import struct Foo.Bar`)
        // has an `importKindSpecifier` and binds the last path component as a
        // raw name node; a plain import (`import Foundation`) has none and uses
        // a `bulk_importing_pattern` spanning the whole declaration. Any leading
        // attributes (`@_exported`) and access modifiers (`public`) become
        // `modifier`s.
        ImportDecl(decl) => {
            let kind = decl.import_kind_specifier;
            let parts = decl
                .path
                .iter()
                .filter_map(|&id| view(id).as_import_path_component()?.name)
                .collect::<Vec<_>>();
            let (&first, rest) = parts.split_first().expect("import has no path");
            let last = rest.last().copied().unwrap_or(first);
            out::ImportDeclaration {
                modifier: {
                    let mut nodes: Vec<_> = kind
                        .map(|kind| ctx.token(out::Modifier, kind))
                        .into_iter()
                        .collect();
                    nodes.extend(ctx.translate(decl.attributes));
                    nodes.extend(ctx.translate(decl.modifiers));
                    nodes
                },
                pattern: Some(if kind.is_some() {
                    ctx.token(out::Identifier, last)
                } else {
                    out::NamedPattern {
                        name_node: ctx.token(out::Identifier, last),
                        sub_pattern: out::BulkImportingPattern::default()
                            .build_at(ctx.source_range(node), ctx),
                        modifier: vec![],
                    }
                    .build(ctx)
                }),
                imported_expr: rest.iter().fold(
                    ctx.token(out::Identifier, first),
                    |base, &part| {
                        out::MemberAccessExpr {
                            base,
                            member_name_node: ctx.token(out::Identifier, part),
                        }
                        .build(ctx)
                    },
                ),
            }
            .build(ctx)
        }
        // ---- Types and declarations ----
        // A leading attribute (`@objc`) or access/function/member/mutation/
        // ownership modifier (swift-syntax models each as a single `declModifier`)
        // becomes a `modifier`; its source text is the modifier spelling.
        Attribute(_) => ctx.token(out::Modifier, node),
        DeclModifier(_) => ctx.token(out::Modifier, node),
        // Type specifiers (`inout`, `sending`, ...) are mapped to modifiers.
        SimpleTypeSpecifier(_) => ctx.token(out::Modifier, node),
        LifetimeTypeSpecifier(_) => ctx.token(out::Modifier, node),
        NonisolatedTypeSpecifier(_) => ctx.token(out::Modifier, node),
        // An attributed type is mapped to a modified type of its base type.
        AttributedType(ty) if let Some(base) = ty.base_type => out::ModifiedTypeExpr {
            modifier: {
                let mut nodes = ctx.translate(ty.specifiers);
                nodes.extend(ctx.translate(ty.attributes));
                nodes.extend(ctx.translate(ty.late_specifiers));
                nodes
            },
            r#type: ctx.translate_one(base),
        }
        .build(ctx),
        SomeOrAnyType(ty)
            if let (Some(spec), Some(constraint)) = (ty.some_or_any_specifier, ty.constraint) =>
        {
            out::ModifiedTypeExpr {
                modifier: vec![ctx.token(out::Modifier, spec)],
                r#type: ctx.translate_one(constraint),
            }
            .build(ctx)
        }
        // Preserve the `super` keyword as a dedicated expression, normally used
        // as the base of a member access (`super.foo`).
        SuperExpr(_) => out::SuperExpr(ctx.inherited_leaf()).build(ctx),
        // Type expressions. A generic type applied with explicit arguments
        // (`Set<Int>`) becomes a `generic_type_expr` whose `base` is the type
        // name and whose `type_argument`s are the (structured) arguments — the
        // same shape the sugared `?`/`[]`/`[:]` types desugar to.
        IdentifierType(ty) if let Some(name) = ty.name => {
            let base = ctx.token(out::Identifier, name);
            with_arguments(ctx, base, ty.generic_argument_clause)
        }
        // A type in expression position (e.g. the `Int` in an unresolved
        // `a as Int .& b`). Types are already expressions in the unified AST,
        // so the wrapper is dropped in favour of the translated type.
        TypeExpr(expr) if let Some(t) = expr.r#type => return Some(ctx.translate(t)),
        // A qualified type (`Outer.Inner`, `NSString.CompareOptions`). swift-syntax
        // nests these as `memberType` nodes; preserve the nesting as ordinary
        // member access, wrapped in a generic type when it has type arguments.
        MemberType(ty) if let (Some(base), Some(name)) = (ty.base_type, ty.name) => {
            let base = out::MemberAccessExpr {
                base: ctx.translate_one(base),
                member_name_node: ctx.token(out::Identifier, name),
            }
            .build(ctx);
            with_arguments(ctx, base, ty.generic_argument_clause)
        }
        // Sugared types desugar to `generic_type_expr`: `T?` -> Optional<T>,
        // `[T]` -> Array<T>, `[K: V]` -> Dictionary<K, V>.
        OptionalType(ty) if let Some(w) = ty.wrapped_type => out::GenericTypeExpr {
            base: ctx.token(out::Identifier, "Optional"),
            type_argument: ctx.translate(w),
        }
        .build(ctx),
        ArrayType(ty) if let Some(e) = ty.element => out::GenericTypeExpr {
            base: ctx.token(out::Identifier, "Array"),
            type_argument: ctx.translate(e),
        }
        .build(ctx),
        DictionaryType(ty) if let (Some(k), Some(v)) = (ty.key, ty.value) => out::GenericTypeExpr {
            base: ctx.token(out::Identifier, "Dictionary"),
            type_argument: { ctx.translate([k, v]) },
        }
        .build(ctx),
        // A tuple type (`(Int, String)`) or function type (`(Int) -> Bool`).
        // Both hold their contents as `tupleTypeElement`s, but a tuple element
        // maps to `argument` while a function parameter maps to `parameter`.
        // Each container sets `ctx.in_function_type` before returning its raw
        // children, so their translation happens in the right
        // context. The shared `tupleTypeElement` arm below reads it. An
        // element's label (`firstName`) is optional.
        TupleType(ty) => out::TupleExpr {
            element: ctx.scoped(|ctx| {
                ctx.in_function_type = false;
                ctx.translate(ty.elements)
            }),
        }
        .build(ctx),
        FunctionType(ty)
            if let Some(ReturnClause(clause)) = ty.return_clause.map(view)
                && let Some(ret) = clause.r#type =>
        {
            out::FunctionExpr {
                parameter: ctx.scoped(|ctx| {
                    ctx.in_function_type = true;
                    ctx.translate(ty.parameters)
                }),
                return_type: ctx.translate_optional(ret),
                ..Default::default()
            }
            .build(ctx)
        }
        TupleTypeElement(element) if let Some(ty) = element.r#type => {
            let name = element.first_name;
            if ctx.in_function_type {
                out::Parameter {
                    external_name_node: name.map(|name| ctx.token(out::Identifier, name)),
                    r#type: ctx.translate_optional(ty),
                    ..Default::default()
                }
                .build(ctx)
            } else {
                out::Argument {
                    name_node: name.map(|name| ctx.token(out::Identifier, name)),
                    value: ctx.translate_one(ty),
                    modifier: vec![],
                }
                .build(ctx)
            }
        }
        GenericParameter(param) if let Some(name) = param.name => {
            let spec = param.specifier;
            out::TypeParameter {
                modifier: {
                    let mut nodes = ctx.translate(param.attributes);
                    nodes.extend(spec.map(|spec| ctx.token(out::Modifier, spec)));
                    nodes
                },
                name_node: ctx.token(out::Identifier, name),
                bound: ctx.translate_optional(param.inherited_type),
            }
            .build(ctx)
        }
        GenericRequirement(n) => match view(n.requirement?) {
            ConformanceRequirement(syntax::ConformanceRequirement {
                left_type: Some(ty),
                right_type: Some(bound),
                ..
            }) => ctx.translate_one(out::BoundTypeConstraint { r#type: ty, bound }),
            SameTypeRequirement(syntax::SameTypeRequirement {
                left_type: Some(left),
                right_type: Some(right),
                ..
            }) => ctx.translate_one(out::EqualityTypeConstraint { left, right }),
            _ => return None,
        },
        // ---- Type declarations ----
        // Class declaration with body containing members. If the class has no
        // explicit initializer, add a (possibly dead) implicit `init`. The implicit
        // `init` is dead when the class inherits a constructor from its base class,
        // which we cannot check in the extractor.
        ClassDecl(syntax::ClassDecl {
            class_keyword: Some(kind),
            modifiers: mods,
            name: Some(name),
            generic_parameter_clause,
            inheritance_clause,
            generic_where_clause,
            member_block: Some(block),
            ..
        })
        | ActorDecl(syntax::ActorDecl {
            actor_keyword: Some(kind),
            modifiers: mods,
            name: Some(name),
            generic_parameter_clause,
            inheritance_clause,
            generic_where_clause,
            member_block: Some(block),
            ..
        })
        | StructDecl(syntax::StructDecl {
            struct_keyword: Some(kind),
            modifiers: mods,
            name: Some(name),
            generic_parameter_clause,
            inheritance_clause,
            generic_where_clause,
            member_block: Some(block),
            ..
        })
        | EnumDecl(syntax::EnumDecl {
            enum_keyword: Some(kind),
            modifiers: mods,
            name: Some(name),
            generic_parameter_clause,
            inheritance_clause,
            generic_where_clause,
            member_block: Some(block),
            ..
        }) => {
            let block = view(block).as_member_block()?;
            let (params, parameter_constraints) = generic_parameter_clause
                .and_then(constrained_parameters)
                .unwrap_or_default();
            let declaration_constraints = generic_where_clause
                .and_then(constraints)
                .unwrap_or_default();
            let members = (!matches!(input, EnumDecl(_))).then(|| {
                let mut members = ctx.translate(block.members);
                if let Some(init) = implicit_parameterless_initializer(ctx, &members) {
                    members.push(init);
                }
                members
            });
            let header = class_like_header(
                ctx,
                kind,
                mods,
                base_types(inheritance_clause),
                |ctx, header| {
                    header.name_node = Some(ctx.token(out::Identifier, name));
                    header.type_parameter = ctx.translate(params);
                    header.type_constraint =
                        ctx.translate(parameter_constraints.iter().chain(declaration_constraints));
                },
            );
            out::ClassLikeDeclaration {
                member: members.unwrap_or_else(|| ctx.translate(block.members)),
                ..header
            }
            .build(ctx)
        }
        // Protocol declaration
        ProtocolDecl(syntax::ProtocolDecl {
            protocol_keyword: Some(kind),
            modifiers: mods,
            name: Some(name),
            inheritance_clause,
            generic_where_clause,
            member_block: Some(block),
            ..
        }) => {
            let block = view(block).as_member_block()?;
            let declaration_constraints = generic_where_clause
                .and_then(constraints)
                .unwrap_or_default();
            let header = class_like_header(
                ctx,
                kind,
                mods,
                base_types(inheritance_clause),
                |ctx, header| {
                    header.name_node = Some(ctx.token(out::Identifier, name));
                    header.type_constraint = ctx.translate(declaration_constraints);
                },
            );
            out::ClassLikeDeclaration {
                member: ctx.translate(block.members),
                ..header
            }
            .build(ctx)
        }
        // An `extension Foo.Bar { … }` is likewise a `class_like_declaration`.
        ExtensionDecl(syntax::ExtensionDecl {
            extension_keyword: Some(kind),
            modifiers: mods,
            extended_type: Some(extended_type),
            inheritance_clause,
            member_block: Some(block),
            ..
        }) => {
            let block = view(block).as_member_block()?;
            let header = class_like_header(
                ctx,
                kind,
                mods,
                base_types(inheritance_clause),
                |ctx, header| {
                    header.extension_target = ctx.translate_optional(extended_type);
                },
            );
            out::ClassLikeDeclaration {
                member: ctx.translate(block.members),
                ..header
            }
            .build(ctx)
        }
        // A member of a type declaration unwraps to the contained declaration.
        MemberBlockItem(item) => return Some(ctx.translate(item.decl)),
        // Init declaration → constructor_declaration. Body statements optional;
        // body itself is also optional (protocol requirement). The parameters
        // nest under `signature` (as for `functionDecl`).
        InitializerDecl(decl)
            if let (Some(init_k), Some(signature)) = (decl.init_keyword, decl.signature)
                && let Some((params, _)) = signature_parts(ast, signature) =>
        {
            out::ConstructorDeclaration {
                modifier: ctx.translate(decl.modifiers),
                name_node: Some(ctx.token(out::Identifier, init_k)),
                parameter: ctx.translate(params),
                body: body_or_empty(ctx, decl.body),
            }
            .build(ctx)
        }
        // Deinit declaration → destructor_declaration. Body statements optional.
        DeinitializerDecl(decl)
            if let Some(body) = decl.body
                && matches!(view(body), CodeBlock(_)) =>
        {
            out::DestructorDeclaration {
                modifier: ctx.translate(decl.modifiers),
                body: ctx.translate_one(body),
            }
            .build(ctx)
        }
        // Typealias declaration
        TypeAliasDecl(decl)
            if let (Some(name), Some(TypeInitializerClause(clause))) =
                (decl.name, decl.initializer.map(view))
                && let Some(val) = clause.value =>
        {
            out::TypeAliasDeclaration {
                modifier: ctx.translate(decl.modifiers),
                name_node: ctx.token(out::Identifier, name),
                type_parameter: ctx
                    .translate(generic_parameters(ast, decl.generic_parameter_clause)),
                r#type: ctx.translate_one(val),
                type_constraint: vec![],
            }
            .build(ctx)
        }
        // Associated type declaration (with optional bound)
        AssociatedTypeDecl(decl) if let Some(name) = decl.name => {
            let bound = base_types(decl.inheritance_clause).next();
            out::AssociatedTypeDeclaration {
                modifier: ctx.translate(decl.modifiers),
                name_node: ctx.token(out::Identifier, name),
                bound: ctx.translate_optional(bound),
            }
            .build(ctx)
        }
        // ---- Explicitly unsupported roots ----
        // These kinds can reach translation independently, but we do not
        // currently map them to the unified AST. Syntax nested inside one of
        // these roots is discarded with its parent and needs no separate rule.
        // Explicit empty content preserves their existing representation
        // instead of inheriting the matched source text.
        ClassRestrictionType(_)
        | CompositionType(_)
        | DiscardStmt(_)
        | ImplicitlyUnwrappedOptionalType(_)
        | InlineArrayType(_)
        | KeyPathExpr(_)
        | MacroDecl(_)
        | MetatypeType(_)
        | NamedOpaqueReturnType(_)
        | OperatorDecl(_)
        | PackElementExpr(_)
        | PackElementType(_)
        | PackExpansionExpr(_)
        | PackExpansionType(_)
        | PoundSourceLocation(_)
        | PrecedenceGroupDecl(_)
        | SuppressedType(_)
        | YieldStmt(_) => ctx.token(out::UnsupportedNode, ""),
        _ => return None,
    };
    Some(vec![result])
}

fn unhandled_node(ctx: &mut SwiftBuildCtx<'_>, node: yeast::Id) -> yeast::OutputId {
    let input = ctx.ast().get_node(node).expect("matched node must exist");
    tracing::error!(
        target: "unified_extractor",
        node_kind = input.kind_name(),
        source_range = ?input.source_range(),
        "Unhandled Swift syntax node reached translation"
    );
    ctx.token(out::UnhandledNode, "")
}

pub fn language_spec(desugared_ast_schema: &'static str) -> desugaring::LanguageSpec {
    let config = DesugaringConfig::from_fn(translate_node)
        .with_ignored_location_fields(["trailingComma"])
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
                        trap_writer
                            .add_tuple(STRING_VALUE_TABLE, [(*label).into(), value.clone().into()]);
                    }
                }
                Ok(())
            },
        )),
    }
    .build()
    .expect("failed to build Swift desugarer")
}
