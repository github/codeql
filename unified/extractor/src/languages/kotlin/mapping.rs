use yeast::{Id, OutputId, Rule, build::BuildCtx};

yeast::tree_schema! { output, "ast_types.yml", }
use output::tree;

use super::{Context, strings};

type Ctx<'a> = BuildCtx<'a, Context>;

pub(super) fn rules() -> Vec<Rule<Context>> {
    vec![Rule::new(
        yeast::query!(_ @node),
        Box::new(|ast, output, captures, range, context, translator| {
            let mut ctx = BuildCtx::with_translator(ast, output, range, context, translator);
            let result = translate(&mut ctx, captures.get_var("node").unwrap());
            ctx.finish_rule(result)
        }),
    )]
}

fn kind(ctx: &Ctx<'_>, id: Id) -> &'static str {
    ctx.ast().get_node(id).unwrap().kind_name()
}

// The compiler's LightTree does not label child edges. Keep tokens available
// for distinctions like receiver type versus return type (`.` versus `:`),
// while offering a separate view of just the grammatical children.
struct Parts {
    all: Vec<(&'static str, Id)>,
    syntax: Vec<Id>,
}

impl Parts {
    fn new(ctx: &Ctx<'_>, root: Id) -> Self {
        let mut all = Vec::new();
        let mut syntax = Vec::new();
        for (_, child) in ctx.ast().children(root) {
            let node = ctx.ast().get_node(child).unwrap();
            let k = node.kind_name();
            if matches!(
                k,
                "WHITE_SPACE" | "EOL_COMMENT" | "BLOCK_COMMENT" | "KDoc" | "SHEBANG_COMMENT"
            ) {
                continue;
            }
            all.push((k, child));
            if !node.field_children(yeast::CHILD_FIELD).is_empty()
                || matches!(
                    k,
                    "BLOCK"
                        | "BODY"
                        | "THEN"
                        | "ELSE"
                        | "PACKAGE_DIRECTIVE"
                        | "IMPORT_LIST"
                        | "VALUE_PARAMETER_LIST"
                        | "ERROR_ELEMENT"
                )
            {
                syntax.push(child);
            }
        }
        Self { all, syntax }
    }

    fn of(&self, k: &str) -> Option<Id> {
        self.all.iter().find(|(kind, _)| *kind == k).map(|p| p.1)
    }

    fn every(&self, k: &str) -> Vec<Id> {
        self.all
            .iter()
            .filter(|(kind, _)| *kind == k)
            .map(|p| p.1)
            .collect()
    }

    fn after(&self, k: &str) -> Option<Id> {
        let i = self.all.iter().position(|(kind, _)| *kind == k)?;
        self.all.get(i + 1).map(|p| p.1)
    }

    fn first(&self) -> Option<Id> {
        self.syntax.first().copied()
    }
    fn last(&self) -> Option<Id> {
        self.syntax.last().copied()
    }

    fn modifiers(&self, ctx: &mut Ctx<'_>, keywords: &[&str]) -> Vec<OutputId> {
        let mut mods = ctx.translate(self.of("MODIFIER_LIST"));
        for &(name, id) in &self.all {
            if keywords.contains(&name) {
                mods.push(tree!((modifier #{id})));
            }
        }
        mods
    }
}

fn ident(ctx: &mut Ctx<'_>, id: Id) -> OutputId {
    let text = ctx.source_text(id);
    // Backticks escape a name; they are not part of the declared name.
    ctx.literal_with_source_range(
        "identifier",
        text.strip_prefix('`')
            .and_then(|s| s.strip_suffix('`'))
            .unwrap_or(&text),
        ctx.source_range(id),
    )
}

fn block(ctx: &mut Ctx<'_>, id: Id) -> OutputId {
    if kind(ctx, id) == "BLOCK" {
        ctx.translate_one(id)
    } else {
        tree!((block location: {id} stmt: {id}))
    }
}

fn function_body(ctx: &mut Ctx<'_>, p: &Parts) -> Option<OutputId> {
    if let Some(value) = p.after("EQ") {
        Some(tree!((block location: {value} stmt: (return_expr value: {value}))))
    } else {
        p.of("BLOCK").map(|body| block(ctx, body))
    }
}

fn translate(ctx: &mut Ctx<'_>, id: Id) -> Vec<OutputId> {
    let k = kind(ctx, id);
    let p = Parts::new(ctx, id);
    match k {
        "IMPORT_LIST"
        | "SCRIPT_INITIALIZER"
        | "CLASS_BODY"
        | "VALUE_PARAMETER_LIST"
        | "TYPE_ARGUMENT_LIST"
        | "TYPE_PARAMETER_LIST"
        | "TYPE_CONSTRAINT_LIST"
        | "SUPER_TYPE_LIST"
        | "VALUE_ARGUMENT_LIST" => ctx.translate(p.syntax),
        "SCRIPT" => p
            .of("BLOCK")
            .map_or_else(Vec::new, |b| ctx.translate(Parts::new(ctx, b).syntax)),
        "PACKAGE_DIRECTIVE" if p.of("package").is_none() => Vec::new(),
        "MODIFIER_LIST" => p.all.iter().map(|&(_, m)| tree!((modifier #{m}))).collect(),
        "PROPERTY" => {
            let mut out =
                vec![translate_one(ctx, id, k, &p).unwrap_or_else(|| tree!((unsupported_node "")))];
            for accessor in p.every("PROPERTY_ACCESSOR") {
                out.push(
                    property_accessor(ctx, &p, accessor)
                        .unwrap_or_else(|| tree!((unsupported_node #{accessor}))),
                );
            }
            out
        }
        _ => vec![translate_one(ctx, id, k, &p).unwrap_or_else(|| tree!((unsupported_node "")))],
    }
}

fn translate_one(ctx: &mut Ctx<'_>, id: Id, k: &str, p: &Parts) -> Option<OutputId> {
    Some(match k {
        "kotlin.FILE" => tree!((top_level body: (block stmt: {&p.syntax}))),
        "BLOCK" => tree!((block stmt: {&p.syntax})),
        "IDENTIFIER" | "REFERENCE_EXPRESSION" => ident(ctx, id),
        "THIS_EXPRESSION" => tree!((builtin_expr #{id})),
        "SUPER_EXPRESSION" => tree!((super_expr #{id})),
        "INTEGER_CONSTANT" => tree!((int_literal #{id})),
        "FLOAT_CONSTANT" => tree!((float_literal #{id})),
        "BOOLEAN_CONSTANT" => tree!((boolean_literal #{id})),
        "NULL" | "CHARACTER_CONSTANT" => tree!((builtin_expr #{id})),
        "LITERAL_STRING_TEMPLATE_ENTRY" | "ESCAPE_STRING_TEMPLATE_ENTRY" => {
            string_literal(ctx, id, &[id])
        }
        "STRING_TEMPLATE" => {
            if p.of("SHORT_STRING_TEMPLATE_ENTRY").is_some()
                || p.of("LONG_STRING_TEMPLATE_ENTRY").is_some()
            {
                let elements = p
                    .syntax
                    .iter()
                    .copied()
                    .filter(|&n| kind(ctx, n) != "STRING_INTERPOLATION_PREFIX")
                    .collect::<Vec<_>>();
                tree!((string_interpolation_expr element: {elements}))
            } else {
                string_literal(ctx, id, &p.syntax)
            }
        }
        "PARENTHESIZED"
        | "CONDITION"
        | "THEN"
        | "ELSE"
        | "BODY"
        | "LOOP_RANGE"
        | "LAMBDA_EXPRESSION"
        | "SHORT_STRING_TEMPLATE_ENTRY"
        | "LONG_STRING_TEMPLATE_ENTRY"
        | "WHEN_CONDITION_WITH_EXPRESSION"
        | "PROPERTY_DELEGATE"
        | "CONSTRUCTOR_CALLEE" => ctx.translate_one(p.first()?),
        "BINARY_EXPRESSION"
        | "BINARY_WITH_TYPE"
        | "IS_EXPRESSION"
        | "PREFIX_EXPRESSION"
        | "POSTFIX_EXPRESSION"
        | "DOT_QUALIFIED_EXPRESSION"
        | "SAFE_ACCESS_EXPRESSION"
        | "CALL_EXPRESSION"
        | "VALUE_ARGUMENT"
        | "LAMBDA_ARGUMENT"
        | "ARRAY_ACCESS_EXPRESSION"
        | "CALLABLE_REFERENCE_EXPRESSION"
        | "CLASS_LITERAL_EXPRESSION"
        | "ANNOTATED_EXPRESSION"
        | "COLLECTION_LITERAL_EXPRESSION" => return expression(ctx, k, p),
        "FUNCTION_LITERAL" | "FUNCTION_TYPE" | "TYPE_REFERENCE" | "TYPE_PROJECTION"
        | "NULLABLE_TYPE" | "USER_TYPE" | "TYPE_PARAMETER" | "TYPE_CONSTRAINT"
        | "VALUE_PARAMETER" => return type_or_parameter(ctx, k, p),
        "FUNCTION"
        | "PROPERTY"
        | "DESTRUCTURING_DECLARATION"
        | "TYPEALIAS"
        | "IMPORT_DIRECTIVE" => return declaration(ctx, k, p),
        "CLASS"
        | "OBJECT_DECLARATION"
        | "ENUM_ENTRY"
        | "PRIMARY_CONSTRUCTOR"
        | "SECONDARY_CONSTRUCTOR"
        | "SUPER_TYPE_ENTRY"
        | "SUPER_TYPE_CALL_ENTRY"
        | "DELEGATED_SUPER_TYPE_ENTRY"
        | "CLASS_INITIALIZER" => return class_member(ctx, k, p),
        _ => return control_flow(ctx, k, p),
    })
}

fn expression(ctx: &mut Ctx<'_>, k: &str, p: &Parts) -> Option<OutputId> {
    Some(match k {
        "BINARY_EXPRESSION" | "BINARY_WITH_TYPE" | "IS_EXPRESSION" => {
            let [lhs, op, rhs] = p.syntax.as_slice() else {
                return None;
            };
            let (lhs, op, rhs) = (*lhs, *op, *rhs);
            if kind(ctx, lhs) == "ARRAY_ACCESS_EXPRESSION" && ctx.source_text(op) == "=" {
                return index_call(ctx, &Parts::new(ctx, lhs), Some(rhs));
            }
            match k {
                "BINARY_WITH_TYPE" => {
                    tree!((type_cast_expr expr: {lhs} operator: (infix_operator #{op}) type: {rhs}))
                }
                "IS_EXPRESSION" => {
                    tree!((type_test_expr expr: {lhs} operator: (infix_operator #{op}) type: {rhs}))
                }
                _ => tree!((binary_expr left: {lhs} operator: (infix_operator #{op}) right: {rhs})),
            }
        }
        "PREFIX_EXPRESSION" | "POSTFIX_EXPRESSION" => {
            let op = p.of("OPERATION_REFERENCE")?;
            let operand = p.syntax.iter().copied().find(|&n| n != op)?;
            let operator = if k == "PREFIX_EXPRESSION" {
                tree!((prefix_operator #{op}))
            } else {
                tree!((postfix_operator #{op}))
            };
            tree!((unary_expr operator: {operator} operand: {operand}))
        }
        "DOT_QUALIFIED_EXPRESSION" | "SAFE_ACCESS_EXPRESSION" => {
            let base = ctx.translate_one(p.first()?);
            let selector = p.last()?;
            let safe = p.of("SAFE_ACCESS");
            let base = if let Some(op) = safe {
                // Preserve safe navigation even for a property read (no call to carry a modifier).
                tree!((unary_expr operand: {base} operator: (postfix_operator #{op})))
            } else {
                base
            };
            let call = Parts::new(ctx, selector);
            let is_call = kind(ctx, selector) == "CALL_EXPRESSION";
            let name = if is_call { call.first()? } else { selector };
            if kind(ctx, name) != "REFERENCE_EXPRESSION" {
                return None;
            }
            let member = ident(ctx, name);
            let access = tree!((member_access_expr base: {base} member_name_node: {member}));
            if is_call {
                call_expr(ctx, access, &call)
            } else {
                access
            }
        }
        "CALL_EXPRESSION" => {
            let callee = ctx.translate_one(p.first()?);
            call_expr(ctx, callee, p)
        }
        "VALUE_ARGUMENT" | "LAMBDA_ARGUMENT" => {
            let value = p.last()?;
            let name = p
                .of("VALUE_ARGUMENT_NAME")
                .and_then(|id| Parts::new(ctx, id).first())
                .map(|id| ident(ctx, id));
            let mods = p.modifiers(ctx, &["MUL"]);
            tree!((argument modifier: {mods} name_node: {name} value: {value}))
        }
        "ARRAY_ACCESS_EXPRESSION" => {
            return index_call(ctx, p, None);
        }
        "CALLABLE_REFERENCE_EXPRESSION" | "CLASS_LITERAL_EXPRESSION" => {
            let member = p.after("COLONCOLON")?;
            let name = ident(ctx, member);
            if let Some(base) = p.first().filter(|&b| b != member) {
                tree!((member_access_expr base: {base} member_name_node: {name}))
            } else {
                name
            }
        }
        "ANNOTATED_EXPRESSION" => {
            let value = p.last()?;
            if matches!(kind(ctx, value), "FOR" | "WHILE" | "DO_WHILE") {
                ctx.loop_annotations = p.syntax[..p.syntax.len() - 1].to_vec();
                return Some(ctx.translate_one(value));
            }
            let mut value = ctx.translate_one(value);
            for &annotation in p.syntax.iter().rev().skip(1) {
                value =
                    tree!((unary_expr operator: (prefix_operator #{annotation}) operand: {value}));
            }
            value
        }
        "COLLECTION_LITERAL_EXPRESSION" => tree!((array_literal element: {&p.syntax})),
        _ => return None,
    })
}

fn type_or_parameter(ctx: &mut Ctx<'_>, k: &str, p: &Parts) -> Option<OutputId> {
    Some(match k {
        "FUNCTION_LITERAL" | "FUNCTION_TYPE" => {
            let params = p.of("VALUE_PARAMETER_LIST");
            let body = p.of("BLOCK");
            let ret = p.of("TYPE_REFERENCE");
            tree!((function_expr parameter: {params} return_type: {ret} body: {body}))
        }
        "TYPE_REFERENCE" | "TYPE_PROJECTION" => {
            let mods = p.modifiers(ctx, &[]);
            let ty = p
                .syntax
                .iter()
                .copied()
                .find(|&n| kind(ctx, n) != "MODIFIER_LIST")
                .map(|ty| ctx.translate_one(ty))
                .or_else(|| p.of("MUL").map(|star| tree!((builtin_expr #{star}))))?;
            if mods.is_empty() {
                ty
            } else {
                tree!((modified_type_expr modifier: {mods} type: {ty}))
            }
        }
        "NULLABLE_TYPE" => {
            let ty = p.first()?;
            let op = p.of("QUEST")?;
            tree!((modified_type_expr type: {ty} modifier: (modifier #{op})))
        }
        "USER_TYPE" => {
            let name = ident(ctx, p.of("REFERENCE_EXPRESSION")?);
            let base = if let Some(qualifier) = p.of("USER_TYPE") {
                tree!((member_access_expr base: {qualifier} member_name_node: {name}))
            } else {
                name
            };
            if let Some(args) = p.of("TYPE_ARGUMENT_LIST") {
                tree!((generic_type_expr base: {base} type_argument: {args}))
            } else {
                base
            }
        }
        "TYPE_PARAMETER" => {
            let name = ident(ctx, p.of("IDENTIFIER")?);
            let mods = p.modifiers(ctx, &[]);
            let bound = p.of("TYPE_REFERENCE");
            tree!((type_parameter modifier: {mods} name_node: {name} bound: {bound}))
        }
        "TYPE_CONSTRAINT" => {
            let ty = p.of("REFERENCE_EXPRESSION")?;
            let bound = p.of("TYPE_REFERENCE")?;
            tree!((bound_type_constraint type: {ty} bound: {bound}))
        }
        "VALUE_PARAMETER" => {
            let pattern = parameter_pattern(ctx, p);
            let name = p.of("IDENTIFIER").map(|n| ident(ctx, n));
            let ty = p.of("TYPE_REFERENCE");
            let default = p.after("EQ");
            let mods = p.modifiers(ctx, &["val", "var"]);
            tree!((parameter modifier: {mods} external_name_node: {name} pattern: {pattern} type: {ty} default: {default}))
        }
        _ => return None,
    })
}

fn declaration(ctx: &mut Ctx<'_>, k: &str, p: &Parts) -> Option<OutputId> {
    Some(match k {
        "IMPORT_DIRECTIVE" => {
            let target = p.first()?;
            let pattern = if let Some(alias) = p.of("IMPORT_ALIAS") {
                Some(ident(ctx, Parts::new(ctx, alias).of("IDENTIFIER")?))
            } else {
                p.of("MUL")
                    .map(|star| tree!((bulk_importing_pattern location: {star})))
            };
            tree!((import_declaration imported_expr: {target} pattern: {pattern}))
        }
        "FUNCTION" => {
            let mods = p.modifiers(ctx, &[]);
            let mut params = Vec::new();
            if let Some(receiver) = p.of("TYPE_REFERENCE").filter(|_| p.of("DOT").is_some()) {
                params.push(tree!((parameter modifier: (modifier "receiver") pattern: (identifier "this") type: {receiver})));
            }
            params.extend(ctx.translate(p.of("VALUE_PARAMETER_LIST")));
            let ret = p.after("COLON");
            let body = function_body(ctx, p);
            if let Some(name) = p.of("IDENTIFIER") {
                let name = ident(ctx, name);
                let types = p.of("TYPE_PARAMETER_LIST");
                let constraints = p.of("TYPE_CONSTRAINT_LIST");
                tree!((function_declaration modifier: {mods} name_node: {name} type_parameter: {types} type_constraint: {constraints} parameter: {params} return_type: {ret} body: {body}))
            } else {
                tree!((function_expr modifier: {mods} parameter: {params} return_type: {ret} body: {body}))
            }
        }
        "PROPERTY" => {
            let pattern = ident(ctx, p.of("IDENTIFIER")?);
            let ty = p.after("COLON");
            let value = p.after("EQ").or_else(|| p.of("PROPERTY_DELEGATE"));
            let mut mods = p.modifiers(ctx, &["val", "var"]);
            if let Some(delegate) = p.of("PROPERTY_DELEGATE")
                && let Some(by) = Parts::new(ctx, delegate).of("by")
            {
                mods.push(tree!((modifier #{by})));
            }
            tree!((variable_declaration modifier: {mods} pattern: {pattern} type: {ty} value: {value}))
        }
        "DESTRUCTURING_DECLARATION" => {
            let pattern = tuple_pattern(ctx, p);
            if let Some(value) = p.after("EQ") {
                let mods = p.modifiers(ctx, &["val", "var"]);
                tree!((variable_declaration modifier: {mods} pattern: {pattern} value: {value}))
            } else {
                pattern
            }
        }
        "TYPEALIAS" => {
            let name = ident(ctx, p.of("IDENTIFIER")?);
            let mods = p.modifiers(ctx, &[]);
            let params = p.of("TYPE_PARAMETER_LIST");
            let ty = p.after("EQ")?;
            tree!((type_alias_declaration modifier: {mods} name_node: {name} type_parameter: {params} type: {ty}))
        }
        _ => return None,
    })
}

fn class_member(ctx: &mut Ctx<'_>, k: &str, p: &Parts) -> Option<OutputId> {
    Some(match k {
        "CLASS" | "OBJECT_DECLARATION" | "ENUM_ENTRY" => {
            let mut mods = p.modifiers(ctx, &["class", "interface", "object"]);
            if k == "ENUM_ENTRY" {
                mods.push(tree!((modifier "enum_case")));
            }
            let name = p.of("IDENTIFIER").map(|n| ident(ctx, n));
            let params = p.of("TYPE_PARAMETER_LIST");
            let constraints = p.of("TYPE_CONSTRAINT_LIST");
            let bases = p.of("SUPER_TYPE_LIST");
            let mut members = ctx.translate(p.of("PRIMARY_CONSTRUCTOR"));
            if let Some(ctor) = p.of("PRIMARY_CONSTRUCTOR")
                && let Some(params) = Parts::new(ctx, ctor).of("VALUE_PARAMETER_LIST")
            {
                for param in Parts::new(ctx, params).every("VALUE_PARAMETER") {
                    let spec = Parts::new(ctx, param);
                    if spec.of("val").or_else(|| spec.of("var")).is_some()
                        && let Some(name) = spec.of("IDENTIFIER")
                    {
                        let mods = spec.modifiers(ctx, &["val", "var"]);
                        let ty = spec.of("TYPE_REFERENCE");
                        let pattern = ident(ctx, name);
                        let value = ident(ctx, name);
                        members.push(tree!((variable_declaration location: {param} modifier: {mods} pattern: {pattern} type: {ty} value: {value})));
                    }
                }
            }
            members.extend(ctx.translate(p.of("CLASS_BODY")));
            tree!((class_like_declaration modifier: {mods} name_node: {name} type_parameter: {params} type_constraint: {constraints} base_type: {bases} member: {members}))
        }
        "PRIMARY_CONSTRUCTOR" | "SECONDARY_CONSTRUCTOR" => {
            let params = p.of("VALUE_PARAMETER_LIST");
            let body = if let Some(call) = p
                .of("CONSTRUCTOR_DELEGATION_CALL")
                .filter(|&id| !ctx.source_text(id).is_empty())
            {
                let delegate = Parts::new(ctx, call);
                let target = delegate.of("CONSTRUCTOR_DELEGATION_REFERENCE")?;
                let args = delegate.of("VALUE_ARGUMENT_LIST");
                let init = tree!((call_expr location: {call} modifier: (modifier "constructor") callee: (builtin_expr #{target}) argument: {args}));
                let stmts = p
                    .of("BLOCK")
                    .map_or_else(Vec::new, |id| Parts::new(ctx, id).syntax);
                tree!((block stmt: {init} stmt: {stmts}))
            } else if let Some(id) = p.of("BLOCK") {
                block(ctx, id)
            } else {
                tree!((block))
            };
            let mods = p.modifiers(ctx, &[]);
            tree!((constructor_declaration modifier: {mods} name_node: (identifier "constructor") parameter: {params} body: {body}))
        }
        "SUPER_TYPE_ENTRY" | "SUPER_TYPE_CALL_ENTRY" | "DELEGATED_SUPER_TYPE_ENTRY" => {
            let ty = p.first()?;
            let ty = if k == "SUPER_TYPE_CALL_ENTRY" {
                let args = p.of("VALUE_ARGUMENT_LIST");
                tree!((call_expr modifier: (modifier "constructor") callee: {ty} argument: {args}))
            } else if k == "DELEGATED_SUPER_TYPE_ENTRY" {
                let op = p.of("by")?;
                let rhs = p.after("by")?;
                tree!((binary_expr left: {ty} operator: (infix_operator #{op}) right: {rhs}))
            } else {
                ctx.translate_one(ty)
            };
            tree!((base_type type: {ty}))
        }
        "CLASS_INITIALIZER" => {
            let body = p.of("BLOCK")?;
            tree!((initializer_declaration body: {body}))
        }
        _ => return None,
    })
}

fn string_literal(ctx: &mut Ctx<'_>, id: Id, entries: &[Id]) -> OutputId {
    let literal = tree!((string_literal #{id}));
    let mut parts = Vec::new();
    for &entry in entries {
        let escaped = match kind(ctx, entry) {
            "LITERAL_STRING_TEMPLATE_ENTRY" => false,
            "ESCAPE_STRING_TEMPLATE_ENTRY" => true,
            "STRING_INTERPOLATION_PREFIX" => continue,
            _ => return literal,
        };
        parts.push((escaped, ctx.source_text(entry)));
    }
    if let Some(value) =
        strings::interpret(parts.iter().map(|(escape, text)| (*escape, text.as_str())))
    {
        ctx.strings.borrow_mut().push((literal, value));
    }
    literal
}

fn call_expr(ctx: &mut Ctx<'_>, base: OutputId, p: &Parts) -> OutputId {
    let callee = if let Some(types) = p.of("TYPE_ARGUMENT_LIST") {
        tree!((generic_type_expr base: {base} type_argument: {types}))
    } else {
        base
    };
    let mut args = ctx.translate(p.of("VALUE_ARGUMENT_LIST"));
    args.extend(ctx.translate(p.every("LAMBDA_ARGUMENT")));
    tree!((call_expr callee: {callee} argument: {args}))
}

fn index_call(ctx: &mut Ctx<'_>, p: &Parts, assigned: Option<Id>) -> Option<OutputId> {
    let base = p.first()?;
    let indices = p.of("INDICES")?;
    let mut args = Parts::new(ctx, indices).syntax;
    args.extend(assigned);
    let args = args
        .into_iter()
        .map(|value| tree!((argument value: {value})))
        .collect::<Vec<_>>();
    let method = if assigned.is_some() { "set" } else { "get" };
    let name = ctx.literal_at_start_of("identifier", method, indices);
    Some(
        tree!((call_expr callee: (member_access_expr base: {base} member_name_node: {name}) argument: {args})),
    )
}

fn parameter_pattern(ctx: &mut Ctx<'_>, p: &Parts) -> Option<OutputId> {
    p.of("IDENTIFIER").map(|id| ident(ctx, id)).or_else(|| {
        p.of("DESTRUCTURING_DECLARATION")
            .map(|id| ctx.translate_one(id))
    })
}

fn tuple_pattern(ctx: &mut Ctx<'_>, p: &Parts) -> OutputId {
    let items = p
        .every("DESTRUCTURING_DECLARATION_ENTRY")
        .into_iter()
        .map(|entry| {
            let part = Parts::new(ctx, entry);
            let value = match part.of("IDENTIFIER") {
                Some(id) if ctx.source_text(id) == "_" => tree!((ignore_pattern location: {id})),
                Some(id) => ident(ctx, id),
                None => tree!((unsupported_node #{entry})),
            };
            tree!((argument location: {entry} value: {value}))
        })
        .collect::<Vec<_>>();
    tree!((tuple_expr element: {items}))
}

fn property_accessor(ctx: &mut Ctx<'_>, property: &Parts, id: Id) -> Option<OutputId> {
    let p = Parts::new(ctx, id);
    let name = ident(ctx, property.of("IDENTIFIER")?);
    let keyword = p.of("get").or_else(|| p.of("set"))?;
    let ty = p
        .after("COLON")
        .or_else(|| p.of("get").and_then(|_| property.after("COLON")));
    let params = p.of("VALUE_PARAMETER_LIST");
    let body = function_body(ctx, &p);
    let mut mods = property.modifiers(ctx, &[]);
    mods.extend(p.modifiers(ctx, &[]));
    mods.push(tree!((modifier "chained_declaration")));
    Some(
        tree!((accessor_declaration location: {id} modifier: {mods} name_node: {name} accessor_kind: (accessor_kind #{keyword}) parameter: {params} return_type: {ty} body: {body})),
    )
}

#[allow(clippy::too_many_lines)]
fn control_flow(ctx: &mut Ctx<'_>, k: &str, p: &Parts) -> Option<OutputId> {
    Some(match k {
        "RETURN" | "THROW" => {
            let value = p
                .syntax
                .iter()
                .copied()
                .find(|&n| kind(ctx, n) != "LABEL_QUALIFIER");
            if k == "RETURN" {
                tree!((return_expr value: {value}))
            } else {
                tree!((throw_expr value: {value}))
            }
        }
        "BREAK" | "CONTINUE" => {
            let label = label_name(ctx, p);
            if k == "BREAK" {
                tree!((break_expr label_name_node: {label}))
            } else {
                tree!((continue_expr label_name_node: {label}))
            }
        }
        "LABELED_EXPRESSION" => {
            let label = label_name(ctx, p)?;
            let stmt = p.last()?;
            if matches!(kind(ctx, stmt), "FOR" | "WHILE" | "DO_WHILE") {
                return Some(tree!((labeled_stmt label_name_node: {label} stmt: {stmt})));
            }
            // Kotlin permits labels in expression position; the common AST
            // permits labeled_stmt only where a statement is expected.
            tree!((block stmt: (labeled_stmt label_name_node: {label} stmt: {stmt})))
        }
        "IF" => {
            let cond = p.of("CONDITION")?;
            let then = p
                .of("THEN")
                .and_then(|id| Parts::new(ctx, id).first())
                .map(|id| block(ctx, id));
            let otherwise = p
                .of("ELSE")
                .and_then(|id| Parts::new(ctx, id).first())
                .map(|id| block(ctx, id));
            tree!((if_expr condition: {cond} then: {then} else: {otherwise}))
        }
        "WHILE" | "DO_WHILE" => {
            let mods = loop_modifiers(ctx);
            let cond = p.of("CONDITION")?;
            let body = loop_body(ctx, p);
            if k == "WHILE" {
                tree!((while_stmt modifier: {mods} condition: {cond} body: {body}))
            } else {
                tree!((do_while_stmt modifier: {mods} condition: {cond} body: {body}))
            }
        }
        "FOR" => {
            let mods = loop_modifiers(ctx);
            let param = Parts::new(ctx, p.of("VALUE_PARAMETER")?);
            let pattern = parameter_pattern(ctx, &param)?;
            let iterable = p.of("LOOP_RANGE")?;
            let body = loop_body(ctx, p);
            tree!((for_each_stmt modifier: {mods} pattern: {pattern} iterable: {iterable} body: {body}))
        }
        "WHEN" => {
            let mut declaration = None;
            let value = if let Some(subject) = p
                .syntax
                .iter()
                .copied()
                .find(|&n| kind(ctx, n) != "WHEN_ENTRY")
            {
                if kind(ctx, subject) == "PROPERTY" {
                    let name = Parts::new(ctx, subject).of("IDENTIFIER")?;
                    declaration = Some(subject);
                    ident(ctx, name)
                } else {
                    ctx.translate_one(subject)
                }
            } else {
                tree!((boolean_literal "true"))
            };
            let cases = p.every("WHEN_ENTRY");
            let switch = tree!((switch_expr value: {value} case: {cases}));
            if let Some(decl) = declaration {
                tree!((block stmt: {decl} stmt: {switch}))
            } else {
                switch
            }
        }
        "WHEN_ENTRY" => {
            let patterns: Vec<_> = p
                .syntax
                .iter()
                .copied()
                .filter(|&n| kind(ctx, n).starts_with("WHEN_CONDITION"))
                .collect();
            let pattern = match patterns.as_slice() {
                [] => None,
                [one] => Some(ctx.translate_one(*one)),
                _ => Some(tree!((or_pattern pattern: {patterns}))),
            };
            let pattern = if let Some(guard) = p.of("WHEN_ENTRY_GUARD") {
                let condition = Parts::new(ctx, guard).first()?;
                let pat = pattern.unwrap_or_else(|| tree!((ignore_pattern)));
                Some(tree!((conditional_pattern pattern: {pat} condition: {condition})))
            } else {
                pattern
            };
            let body = block(ctx, p.after("ARROW")?);
            tree!((switch_case pattern: {pattern} body: {body}))
        }
        "WHEN_CONDITION_IN_RANGE" | "WHEN_CONDITION_IS_PATTERN" => {
            // The common conditional pattern makes its subject available to
            // the guard as a binding, without evaluating the subject twice.
            let op = p.all.first()?.1;
            let rhs = p.last()?;
            let condition = if k == "WHEN_CONDITION_IS_PATTERN" {
                tree!((type_test_expr expr: (identifier "#subject") operator: (infix_operator #{op}) type: {rhs}))
            } else {
                tree!((binary_expr left: (identifier "#subject") operator: (infix_operator #{op}) right: {rhs}))
            };
            tree!((conditional_pattern pattern: (named_pattern name_node: (identifier "#subject") sub_pattern: (ignore_pattern)) condition: {condition}))
        }
        "TRY" => {
            let body = p.of("BLOCK")?;
            let clauses = p.every("CATCH");
            let expr = tree!((try_expr body: {body} catch_clause: {clauses}));
            if let Some(finally) = p.of("FINALLY") {
                let cleanup = Parts::new(ctx, finally).of("BLOCK")?;
                tree!((block stmt: (defer_stmt body: {cleanup}) stmt: {expr}))
            } else {
                expr
            }
        }
        "CATCH" => {
            let param = Parts::new(ctx, p.of("VALUE_PARAMETER_LIST")?).of("VALUE_PARAMETER")?;
            let spec = Parts::new(ctx, param);
            let name = ident(ctx, spec.of("IDENTIFIER")?);
            let ty = spec.of("TYPE_REFERENCE")?;
            let body = p.of("BLOCK")?;
            tree!((catch_clause pattern: (named_pattern name_node: {name} sub_pattern: {ty}) body: {body}))
        }
        _ => return None,
    })
}

fn loop_body(ctx: &mut Ctx<'_>, p: &Parts) -> Option<OutputId> {
    Parts::new(ctx, p.of("BODY")?)
        .first()
        .map(|id| block(ctx, id))
}

fn loop_modifiers(ctx: &mut Ctx<'_>) -> Vec<OutputId> {
    std::mem::take(&mut ctx.loop_annotations)
        .into_iter()
        .map(|annotation| tree!((modifier #{annotation})))
        .collect()
}

fn label_name(ctx: &mut Ctx<'_>, p: &Parts) -> Option<OutputId> {
    let label = Parts::new(ctx, p.of("LABEL_QUALIFIER")?).of("LABEL")?;
    Some(ident(ctx, Parts::new(ctx, label).of("IDENTIFIER")?))
}
