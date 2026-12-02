use proc_macro2::{Ident, Span, TokenStream, TokenTree};
use quote::{ToTokens, quote, quote_spanned};
use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use syn::spanned::Spanned;

use crate::ast::{
    Alternative, Cardinality, Content, Field, Node, Pattern, QueryMatch, QueryMatchArm,
    Replacement, Rule, Template,
};

#[derive(Clone, Copy)]
struct LoweringContext<'a> {
    choice_alternative_scope: Option<ChoiceAlternativeScope<'a>>,
    ctx: &'a Ident,
}

#[derive(Clone, Copy)]
struct ChoiceAlternativeScope<'a> {
    interpolations: &'a RefCell<Vec<GuardingInterpolation>>,
}

/// A `#{expr}` interpolation that must succeed before constructing a choice
/// alternative. Lowering first emits `expression`, which evaluates `expr` and
/// returns its rendered text and optional source range. A `None` result rejects
/// the alternative without constructing any nodes. On success, the generated
/// bindings are reused later when constructing the interpolated leaf.
struct GuardingInterpolation {
    /// Generated binding for the interpolation's rendered text.
    value: Ident,
    /// Generated binding for the interpolation's optional source range.
    source_range: Ident,
    /// Generated `Option<(String, Option<Range>)>` expression that evaluates
    /// the original interpolation exactly once.
    expression: TokenStream,
}

fn fresh_prepared_ident(suffix: &str) -> Ident {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    Ident::new(&format!("__yeast_prepared_{suffix}_{n}"), Span::call_site())
}

#[derive(Clone)]
struct CaptureBinding {
    name: Ident,
    raw: bool,
    cardinality: Cardinality,
}

#[derive(Clone, Copy)]
struct QueryMatchLoweringContext<'a> {
    build_ctx: &'a Ident,
    ctx: &'a Ident,
    ast: &'a Ident,
    ast_expr: &'a TokenStream,
}

impl QueryMatch {
    pub(crate) fn lower(self, explicit_ctx: Option<Ident>) -> TokenStream {
        let node_span = self.node.span();
        let has_explicit_ctx = explicit_ctx.is_some();
        let hygiene_span = explicit_ctx.as_ref().map_or(node_span, Ident::span);
        let ctx = Ident::new("ctx", hygiene_span);
        let ast = Ident::new("ast", hygiene_span);
        let build_ctx = explicit_ctx.unwrap_or_else(|| ctx.clone());
        let ast_expr = quote! { yeast::query::QueryTarget::query_ast(__node, &#build_ctx) };
        let context = QueryMatchLoweringContext {
            build_ctx: &build_ctx,
            ctx: &ctx,
            ast: &ast,
            ast_expr: &ast_expr,
        };
        let fallback = if has_explicit_ctx {
            quote! { ::core::panic!("no query arm matched") }
        } else {
            let node_ident = Ident::new("__node", Span::call_site());
            let matched_node_ident = Ident::new("__matched_node", Span::call_site());
            let panic = quote_spanned! {node_span=>
                ::core::panic!(
                    "no query arm matched node of kind `{}` in {}:{}:{}",
                    #matched_node_ident.kind_name(),
                    ::core::file!(),
                    ::core::line!(),
                    ::core::column!(),
                )
            };
            quote! {
                {
                    let __ast = #ast_expr;
                    let #matched_node_ident = __ast
                        .get_node(#node_ident)
                        .expect("query_match! node must exist in its AST");
                    #panic
                }
            }
        };
        let matching = self
            .arms
            .into_iter()
            .rev()
            .fold(fallback, |fallback, arm| arm.lower(&fallback, context));

        let node = self.node;
        quote! {
            {
                let __node = #node;
                #matching
            }
        }
    }
}

impl QueryMatchArm {
    fn lower(self, fallback: &TokenStream, context: QueryMatchLoweringContext<'_>) -> TokenStream {
        let Self {
            pattern,
            guard,
            body,
        } = self;
        let query = pattern.lower();
        let captures_ident = Ident::new("__captures", Span::call_site());
        let captures = pattern.captures();
        let id_type = quote! { _ };
        // Give guards and bodies independent bindings so either can consume a
        // repeated capture without affecting the other.
        let body_bindings = capture_bindings(captures.iter(), &id_type, &captures_ident);
        let QueryMatchLoweringContext {
            build_ctx,
            ctx,
            ast,
            ast_expr,
        } = context;
        let guard = guard.map_or_else(
            || quote! { true },
            |guard| {
                let guard_bindings = capture_bindings(captures.iter(), &id_type, &captures_ident);
                let guard_values = Ident::new("__yeast_query_guard_values", Span::mixed_site());
                quote! {
                    {
                        let #guard_values = (#ast_expr, &*#build_ctx.user_ctx);
                        #(#guard_bindings)*
                        #[allow(unused_variables)]
                        let #ast = #guard_values.0;
                        #[allow(unused_variables)]
                        let #ctx = #guard_values.1;
                        let __guard: bool = #guard;
                        __guard
                    }
                }
            },
        );
        let statements = &body.stmts;
        let body = quote!({ #(#statements)* });

        quote! {
            {
                let __query = #query;
                let mut __captures = yeast::captures::Captures::new();
                let __matched = {
                    let __ast = #ast_expr;
                    __query.do_match(__ast, __node, &mut __captures)
                };
                if __matched && #guard {
                    #(#body_bindings)*
                    #[allow(unreachable_code)]
                    {
                        #body
                    }
                } else {
                    #fallback
                }
            }
        }
    }
}

impl Rule {
    pub(crate) fn lower(&self) -> TokenStream {
        let query = self.pattern.lower();
        let captures = self.pattern.captures();
        let (raw_captures, translated_captures): (Vec<_>, Vec<_>) =
            captures.iter().partition(|capture| capture.raw);
        let raw_capture_names = raw_captures
            .iter()
            .map(|capture| capture.name.to_string())
            .collect::<Vec<_>>();
        let captures_ident = Ident::new("__captures", Span::call_site());
        let translated_captures_ident = Ident::new("__translated_captures", Span::call_site());
        let guard_bindings =
            capture_bindings(captures.iter(), &quote! { yeast::Id }, &captures_ident);
        let raw_bindings = capture_bindings(
            raw_captures.into_iter(),
            &quote! { yeast::Id },
            &captures_ident,
        );
        let translated_bindings = capture_bindings(
            translated_captures.into_iter(),
            &quote! { yeast::OutputId },
            &translated_captures_ident,
        );
        let ctx = Ident::new("ctx", Span::call_site());
        let replacement = self.replacement.lower(&ctx);
        let guard = self
            .guard
            .clone()
            .unwrap_or_else(|| syn::parse_quote!(true));

        quote! {
            {
                let __query = #query;
                yeast::Rule::guarded(
                    __query,
                    Box::new(|__ast: &yeast::Ast, __captures: &yeast::captures::Captures, __user_ctx: &_| {
                        #(#guard_bindings)*
                        let ast = __ast;
                        let #ctx = __user_ctx;
                        let __guard: bool = #guard;
                        __guard
                    }),
                    Box::new(|__ast: &yeast::Ast, __output: &mut yeast::OutputAst, __captures: yeast::captures::Captures, __source_range: Option<yeast::Range>, __user_ctx: &mut _, __translator: yeast::TranslatorHandle<'_, _>| {
                        let __skip: &[&str] = &[#(#raw_capture_names),*];
                        let __translated_captures =
                            __translator.translate_captures(&__captures, __ast, __output, __user_ctx, __skip);
                        #(#raw_bindings)*
                        #(#translated_bindings)*
                        let mut #ctx = yeast::build::BuildCtx::with_translator(__ast, __output, __source_range, __user_ctx, __translator);
                        let __result: Vec<yeast::OutputId> = { #replacement };
                        #ctx.finish_rule(__result)
                    }),
                )
            }
        }
    }
}

impl Replacement {
    fn lower(&self, ctx: &Ident) -> TokenStream {
        match self {
            Replacement::Templates(templates) => Template::lower_list(templates, ctx),
            Replacement::Rust { body, .. } => {
                let body = rust_block(body);
                quote! {
                    let __value = ::std::iter::IntoIterator::into_iter(#body)
                        .collect::<Vec<_>>();
                    let mut __ids: Vec<yeast::OutputId> = Vec::new();
                    #ctx.extend_field_ids(__value, &mut __ids);
                    __ids
                }
            }
        }
    }
}

impl Pattern {
    pub(crate) fn lower(&self) -> TokenStream {
        match self {
            Pattern::Any { match_unnamed } => {
                quote! { yeast::query::QueryNode::Any { match_unnamed: #match_unnamed } }
            }
            Pattern::Node { kind, fields } => {
                let fields = fields.iter().map(|(name, pattern)| {
                    let elements = pattern.lower_list();
                    quote! { (#name, vec![#(#elements),*]) }
                });
                quote! {
                    yeast::query::QueryNode::Node {
                        kind: #kind,
                        children: vec![#(#fields),*],
                    }
                }
            }
            Pattern::Unnamed(kind) => {
                quote! { yeast::query::QueryNode::UnnamedNode { kind: #kind } }
            }
            Pattern::Capture {
                name,
                pattern,
                cardinality,
                ..
            } => {
                debug_assert_eq!(*cardinality, Cardinality::SINGLE);
                let name = name.to_string();
                let pattern = pattern.lower();
                quote! {
                    yeast::query::QueryNode::Capture {
                        capture: #name,
                        node: Box::new(#pattern),
                    }
                }
            }
            Pattern::Sequence(_) | Pattern::Repeated { .. } => {
                unreachable!("sequence and repeated patterns cannot match a single node")
            }
        }
    }

    fn lower_list(&self) -> Vec<TokenStream> {
        match self {
            Pattern::Sequence(patterns) => patterns.iter().flat_map(Pattern::lower_list).collect(),
            Pattern::Capture {
                name,
                pattern,
                cardinality,
                ..
            } => {
                let capture = name.to_string();
                let pattern = pattern.lower();
                let captured = quote! {
                    yeast::query::QueryListElem::SingleNode(
                        yeast::query::QueryNode::Capture {
                            capture: #capture,
                            node: Box::new(#pattern),
                        }
                    )
                };
                if *cardinality == Cardinality::SINGLE {
                    vec![captured]
                } else {
                    let repetition = match (cardinality.multiple, cardinality.required) {
                        (true, false) => quote! { yeast::query::Repetition::ZeroOrMore },
                        (true, true) => quote! { yeast::query::Repetition::OneOrMore },
                        (false, false) => quote! { yeast::query::Repetition::ZeroOrOne },
                        (false, true) => unreachable!("single cardinality handled above"),
                    };
                    vec![quote! {
                        yeast::query::QueryListElem::Repeated {
                            children: vec![#captured],
                            rep: #repetition,
                        }
                    }]
                }
            }
            Pattern::Repeated {
                pattern,
                cardinality,
            } => {
                let children = pattern.lower_list();
                let repetition = match (cardinality.multiple, cardinality.required) {
                    (true, false) => quote! { yeast::query::Repetition::ZeroOrMore },
                    (true, true) => quote! { yeast::query::Repetition::OneOrMore },
                    (false, false) => quote! { yeast::query::Repetition::ZeroOrOne },
                    (false, true) => unreachable!("single patterns are not wrapped as repeated"),
                };
                vec![quote! {
                    yeast::query::QueryListElem::Repeated {
                        children: vec![#(#children),*],
                        rep: #repetition,
                    }
                }]
            }
            pattern => {
                let pattern = pattern.lower();
                vec![quote! { yeast::query::QueryListElem::SingleNode(#pattern) }]
            }
        }
    }

    fn captures(&self) -> Vec<CaptureBinding> {
        let mut captures = Vec::new();
        self.collect_captures(Cardinality::SINGLE, &mut captures);
        captures
    }

    fn collect_captures(&self, cardinality: Cardinality, captures: &mut Vec<CaptureBinding>) {
        match self {
            Pattern::Any { .. } | Pattern::Unnamed(_) => {}
            Pattern::Node { fields, .. } => {
                for (_, pattern) in fields {
                    pattern.collect_captures(cardinality, captures);
                }
            }
            Pattern::Capture {
                name,
                raw,
                pattern,
                cardinality: captured,
            } => {
                let cardinality = combine_cardinality(cardinality, *captured);
                pattern.collect_captures(cardinality, captures);
                captures.push(CaptureBinding {
                    name: name.clone(),
                    raw: *raw,
                    cardinality,
                });
            }
            Pattern::Sequence(patterns) => {
                for pattern in patterns {
                    pattern.collect_captures(cardinality, captures);
                }
            }
            Pattern::Repeated {
                pattern,
                cardinality: repeated,
            } => {
                pattern.collect_captures(combine_cardinality(cardinality, *repeated), captures);
            }
        }
    }
}

fn combine_cardinality(parent: Cardinality, child: Cardinality) -> Cardinality {
    Cardinality {
        multiple: parent.multiple || child.multiple,
        required: parent.required && child.required,
    }
}

fn capture_bindings<'a>(
    captures: impl Iterator<Item = &'a CaptureBinding>,
    id_type: &TokenStream,
    captures_ident: &Ident,
) -> Vec<TokenStream> {
    captures
        .map(|capture| {
            let name_string = capture.name.to_string();
            let name = &capture.name;
            match (capture.cardinality.multiple, capture.cardinality.required) {
                (true, _) => {
                    quote! {
                        #[allow(unused_variables)]
                        let #name: Vec<#id_type> = #captures_ident.get_all(#name_string);
                    }
                }
                (false, false) => {
                    quote! {
                        #[allow(unused_variables)]
                        let #name: Option<#id_type> = #captures_ident.get_opt(#name_string);
                    }
                }
                (false, true) => {
                    quote! {
                        #[allow(unused_variables)]
                        let #name: #id_type = #captures_ident.get_var(#name_string).unwrap();
                    }
                }
            }
        })
        .collect()
}

impl Template {
    pub(crate) fn lower_root(&self, ctx: &Ident) -> TokenStream {
        let context = LoweringContext {
            choice_alternative_scope: None,
            ctx,
        };
        match self {
            Template::Choice(alternatives) => Self::lower_choice(alternatives, context),
            _ => self.lower_single(context),
        }
    }

    pub(crate) fn lower_list(templates: &[Self], ctx: &Ident) -> TokenStream {
        let context = LoweringContext {
            choice_alternative_scope: None,
            ctx,
        };
        let ctx = context.ctx;
        let items = templates
            .iter()
            .map(|template| match template {
                Template::Node(node) => {
                    let node = node.lower(context);
                    quote! { __nodes.push(#node); }
                }
                Template::Splice(block) => {
                    let uses_ctx = block_uses_ctx(block);
                    let block = rust_block(block);
                    isolated_interpolation(
                        uses_ctx,
                        ctx,
                        &quote! {
                            let __value = ::std::iter::IntoIterator::into_iter(#block)
                                .collect::<Vec<_>>();
                            #ctx.extend_field_ids(__value, &mut __nodes);
                        },
                    )
                }
                Template::Choice(alternatives) => {
                    let pick = Self::lower_choice(alternatives, context);
                    quote! {
                        if let ::std::option::Option::Some(__id) = #pick {
                            __nodes.push(__id);
                        }
                    }
                }
            })
            .collect::<Vec<_>>();

        quote! {
            {
                let mut __nodes: Vec<yeast::OutputId> = Vec::new();
                #(#items)*
                __nodes
            }
        }
    }

    fn lower_single(&self, context: LoweringContext<'_>) -> TokenStream {
        let ctx = context.ctx;
        match self {
            Template::Node(node) => node.lower(context),
            Template::Splice(block) => {
                let uses_ctx = block_uses_ctx(block);
                let block = rust_block(block);
                isolated_interpolation(
                    uses_ctx,
                    ctx,
                    &quote! {
                        ::std::convert::Into::<yeast::OutputId>::into(#block)
                    },
                )
            }
            Template::Choice(_) => {
                unreachable!("choices are lowered through Template::lower_choice")
            }
        }
    }

    fn lower_choice(alternatives: &[Alternative], context: LoweringContext<'_>) -> TokenStream {
        let pick = alternatives.iter().rev().fold(
            quote! { ::std::option::Option::None },
            |fallback, alternative| alternative.lower_candidate(&fallback, context),
        );
        quote! {{ #pick }}
    }
}

impl Alternative {
    fn lower_candidate(
        &self,
        fallback: &TokenStream,
        parent_context: LoweringContext<'_>,
    ) -> TokenStream {
        let interpolations = RefCell::new(Vec::new());
        let context = LoweringContext {
            choice_alternative_scope: Some(ChoiceAlternativeScope {
                interpolations: &interpolations,
            }),
            ctx: parent_context.ctx,
        };
        let value = self.template.lower_single(context);
        let interpolations = interpolations.into_inner();
        let prepared_values = interpolations
            .iter()
            .flat_map(|interpolation| {
                [
                    interpolation.value.clone(),
                    interpolation.source_range.clone(),
                ]
            })
            .collect::<Vec<_>>();
        let prepared = quote! {
            ::std::option::Option::Some((#(#prepared_values),*))
        };

        // Nest dependency matches around preparation in reverse, so they are
        // evaluated in source order. Construction happens only after the
        // resulting option has been matched, keeping it in a separate branch
        // from the fallback.
        let prepared =
            interpolations
                .into_iter()
                .rev()
                .fold(prepared, |candidate, interpolation| {
                    let GuardingInterpolation {
                        value,
                        source_range,
                        expression,
                    } = interpolation;
                    // Do not use `map`/`and_then` here: `candidate` may contain
                    // embedded user Rust, and putting it in a closure would change
                    // the target of `return` and the result type seen by `?`.
                    quote! {
                        match #expression {
                            ::std::option::Option::Some((#value, #source_range)) => #candidate,
                            ::std::option::Option::None => ::std::option::Option::None,
                        }
                    }
                });
        let prepared = if let Some(guard) = &self.guard {
            let guard = rust_block(guard);
            quote! {
                if #guard {
                    #prepared
                } else {
                    ::std::option::Option::None
                }
            }
        } else {
            prepared
        };

        quote! {
            match #prepared {
                ::std::option::Option::Some((#(#prepared_values),*)) => {
                    ::std::option::Option::Some(#value)
                }
                ::std::option::Option::None => #fallback,
            }
        }
    }
}

impl Node {
    #[allow(clippy::too_many_lines)]
    fn lower(&self, context: LoweringContext<'_>) -> TokenStream {
        let ctx = context.ctx;
        let kind_str = self.kind.to_string();

        let node_init = if let Some(content) = &self.content {
            let node = match content {
                Content::Static(lit) => quote! { #ctx.literal(#kind_str, #lit) },
                Content::Computed(block) => {
                    let uses_ctx = block_uses_ctx(block);
                    let block = rust_block(block);
                    if let Some(scope) = context.choice_alternative_scope {
                        let value = fresh_prepared_ident("value");
                        let source_range = fresh_prepared_ident("source_range");
                        let expression = isolated_interpolation(
                            uses_ctx,
                            ctx,
                            &quote! {
                                let __expr = #block;
                                yeast::MaybeYeastValue::maybe_yeast_value(&__expr).map(
                                    |__value_ref| {
                                        (
                                            yeast::YeastDisplay::yeast_to_string(
                                                __value_ref,
                                                &#ctx,
                                            ),
                                            yeast::YeastSourceRange::yeast_source_range(
                                                __value_ref,
                                                &#ctx,
                                            ),
                                        )
                                    },
                                )
                            },
                        );
                        scope
                            .interpolations
                            .borrow_mut()
                            .push(GuardingInterpolation {
                                value: value.clone(),
                                source_range: source_range.clone(),
                                expression,
                            });
                        quote! {
                            #ctx.literal_with_source_range(
                                #kind_str,
                                &#value,
                                #source_range,
                            )
                        }
                    } else {
                        isolated_interpolation(
                            uses_ctx,
                            ctx,
                            &quote! {
                                let __expr = #block;
                                let __value =
                                    yeast::YeastDisplay::yeast_to_string(&__expr, &#ctx);
                                let __source_range =
                                    yeast::YeastSourceRange::yeast_source_range(&__expr, &#ctx);
                                #ctx.literal_with_source_range(
                                    #kind_str,
                                    &__value,
                                    __source_range,
                                )
                            },
                        )
                    }
                }
                Content::Inherited => quote! { #ctx.inherited_literal(#kind_str) },
            };
            quote! { let __node: yeast::OutputId = #node; }
        } else {
            TokenStream::new()
        };

        let mut stmts = Vec::new();
        let mut field_args = Vec::new();
        let location_none = self
            .fields
            .iter()
            .any(|field| matches!(field, Field::LocationNone));

        for (field_counter, field) in self.fields.iter().enumerate() {
            match field {
                Field::Location { block } => {
                    let uses_ctx = block_uses_ctx(block);
                    let block = rust_block(block);
                    stmts.push(isolated_interpolation(
                        uses_ctx,
                        ctx,
                        &quote! {
                            let __value = ::std::iter::IntoIterator::into_iter(#block)
                                .collect::<Vec<_>>();
                            __location_ranges.extend(
                                __value
                                    .into_iter()
                                    .filter_map(|__source| #ctx.location_source_range(__source)),
                            );
                        },
                    ));
                }
                Field::LocationNone => {}
                Field::Named { name, value } => {
                    let field_name = name.to_string();
                    let field_str = field_name
                        .strip_prefix("r#")
                        .unwrap_or(&field_name)
                        .to_string();
                    let temp = Ident::new(
                        &format!("__field_{field_str}_{field_counter}"),
                        Span::call_site(),
                    );
                    match value {
                        Template::Splice(block) => {
                            let uses_ctx = block_uses_ctx(block);
                            let block = rust_block(block);
                            let interpolation = isolated_interpolation(
                                uses_ctx,
                                ctx,
                                &quote! {
                                    let __value = ::std::iter::IntoIterator::into_iter(#block)
                                        .collect::<Vec<_>>();
                                    #ctx.extend_field_ids(__value, &mut #temp);
                                },
                            );
                            stmts.push(quote! {
                                let mut #temp: Vec<yeast::OutputId> = Vec::new();
                                #interpolation
                            });
                            field_args.push(quote! {
                                if !#temp.is_empty() {
                                    __fields.push((#field_str, #temp));
                                }
                            });
                        }
                        Template::Choice(alternatives) => {
                            let pick = Template::lower_choice(alternatives, context);
                            stmts.push(quote! {
                                let #temp: ::std::option::Option<yeast::OutputId> = #pick;
                            });
                            field_args.push(quote! {
                                if let ::std::option::Option::Some(__id) = #temp {
                                    __fields.push((#field_str, vec![__id]));
                                }
                            });
                        }
                        Template::Node(child) => {
                            let value = child.lower(context);
                            stmts.push(quote! { let #temp: yeast::OutputId = #value; });
                            field_args.push(quote! {
                                __fields.push((#field_str, vec![#temp]));
                            });
                        }
                    }
                }
            }
        }

        let build_node = if self.content.is_none() {
            quote! {
                let mut __fields: Vec<(&str, Vec<yeast::OutputId>)> = Vec::new();
                #(#field_args)*
                let __node: yeast::OutputId = #ctx.node(#kind_str, __fields);
            }
        } else {
            TokenStream::new()
        };

        quote! {
            {
                let mut __location_ranges: Vec<yeast::Range> = Vec::new();
                #node_init
                #(#stmts)*
                #build_node
                if #location_none {
                    #ctx.set_node_locationless(__node)
                } else {
                    let __source_range =
                        __location_ranges.into_iter().reduce(yeast::Range::union);
                    #ctx.set_node_source_range(__node, __source_range)
                }
            }
        }
    }
}

fn rust_block(block: &syn::Block) -> TokenStream {
    let statements = &block.stmts;
    quote!({ #(#statements)* })
}

fn isolated_interpolation(uses_ctx: bool, ctx: &Ident, body: &TokenStream) -> TokenStream {
    if uses_ctx {
        quote! {{
            let __saved_user_ctx = (*#ctx.user_ctx).clone();
            let __result = { #body };
            *#ctx.user_ctx = __saved_user_ctx;
            __result
        }}
    } else {
        quote! {{ #body }}
    }
}

/// Returns whether `block` directly mentions `ctx`.
///
/// This lexical check cannot see context access hidden behind a helper or
/// macro. Such an interpolation can opt into isolation by explicitly
/// mentioning `ctx`, for example with `let _ = &ctx;`.
fn block_uses_ctx(block: &syn::Block) -> bool {
    fn uses_ctx(tokens: TokenStream) -> bool {
        tokens.into_iter().any(|token| match token {
            TokenTree::Ident(ident) => ident == "ctx",
            TokenTree::Group(group) => uses_ctx(group.stream()),
            TokenTree::Punct(_) | TokenTree::Literal(_) => false,
        })
    }

    uses_ctx(block.to_token_stream())
}
