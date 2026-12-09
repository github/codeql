use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;

use anyhow::{Result, anyhow};
use serde::ser::SerializeTuple;
use serde::{Serialize, Serializer};
use tree_sitter::{Language, Parser, Tree};
use tree_sitter_language::LanguageFn;
use yeast::build::BuildCtx;
use yeast::{DesugaringConfig, Id, OutputAst, OutputId, Range, Runner};

unsafe extern "C" {
    fn tree_sitter_python() -> *const ();
}

yeast::query_match_schema! {
    python_input,
    "../tsg-python/tsp/src/node-types.json",
}

yeast::query_match_schema! {
    python_output,
    "legacy_ast_types.yml",
}

yeast::tree_schema! {
    python_tree,
    "legacy_ast_types.yml",
}

use python_input::query_match;
use python_output::query_match as output_query_match;
use python_tree::{SCHEMA as OUTPUT_SCHEMA, tree, trees};

struct Prefix {
    flags: String,
    quotes: String,
}

impl Prefix {
    fn full(&self) -> String {
        format!("{}{}", self.flags, self.quotes)
    }

    fn normalized_full(&self) -> String {
        format!("{}{}", self.flags.to_ascii_lowercase(), self.quotes)
    }

    fn safe(&self) -> Prefix {
        Prefix {
            flags: self
                .flags
                .replace(['f', 'F', 't', 'T'], "")
                .to_ascii_lowercase(),
            quotes: self.quotes.clone(),
        }
    }
}

fn get_prefix(source: &str) -> Prefix {
    let end = source
        .bytes()
        // Python string prefixes contain at most two flags.
        .take(2)
        .take_while(|byte| {
            matches!(
                byte,
                b'b' | b'f' | b'u' | b'r' | b't' | b'B' | b'F' | b'U' | b'R' | b'T'
            )
        })
        .count();
    let flags = &source[..end];
    let rest = &source[end..];
    let quotes = if rest.starts_with("\"\"\"") {
        "\"\"\""
    } else if rest.starts_with("'''") {
        "'''"
    } else if rest.starts_with('"') {
        "\""
    } else if rest.starts_with('\'') {
        "'"
    } else if rest.starts_with('}') {
        "}"
    } else {
        ""
    };
    Prefix {
        flags: flags.to_owned(),
        quotes: quotes.to_owned(),
    }
}

fn get_string_contents(source: String) -> String {
    let prefix = get_prefix(&source);
    source
        .strip_prefix(&prefix.full())
        .unwrap()
        .strip_suffix(&prefix.quotes)
        .unwrap()
        .to_owned()
}

#[derive(Clone, Default)]
enum ImportContext {
    #[default]
    None,
    Absolute,
    From {
        module_level: usize,
        module_name: Option<String>,
        module_source: Option<Id>,
    },
}

#[derive(Clone, Default)]
struct PythonContext {
    expression_context: ExpressionContext,
    in_string_concatenation: bool,
    import_context: ImportContext,
    generator_is_call_argument: bool,
    is_python_2: bool,
}

#[derive(Clone, Copy, Default)]
enum ExpressionContext {
    #[default]
    Load,
    Store,
    Param,
    Delete,
}

impl PythonContext {
    fn from_environment() -> Self {
        Self {
            is_python_2: std::env::var("CODEQL_EXTRACTOR_PYTHON_ANALYSIS_VERSION")
                .is_ok_and(|version| version.starts_with('2')),
            ..Self::default()
        }
    }

    fn load(&mut self) {
        self.expression_context = ExpressionContext::Load;
        self.in_string_concatenation = false;
    }

    fn store(&mut self) {
        self.expression_context = ExpressionContext::Store;
        self.in_string_concatenation = false;
    }

    fn param(&mut self) {
        self.expression_context = ExpressionContext::Param;
        self.in_string_concatenation = false;
    }

    fn delete(&mut self) {
        self.expression_context = ExpressionContext::Delete;
        self.in_string_concatenation = false;
    }
}

impl IntoIterator for ExpressionContext {
    type Item = Self;
    type IntoIter = std::iter::Once<Self>;

    fn into_iter(self) -> Self::IntoIter {
        std::iter::once(self)
    }
}

impl yeast::IntoFieldId<PythonContext> for ExpressionContext {
    fn extend_into(self, ctx: &mut BuildCtx<'_, PythonContext>, out: &mut Vec<OutputId>) {
        let context = match self {
            ExpressionContext::Load => tree!((Load location: none)),
            ExpressionContext::Store => tree!((Store location: none)),
            ExpressionContext::Param => tree!((Param location: none)),
            ExpressionContext::Delete => tree!((Del location: none)),
        };
        out.push(context);
    }
}

fn tuple_range(
    ctx: &BuildCtx<'_, PythonContext>,
    source: Id,
    elements: &[Id],
    include_trailing_comma: bool,
) -> Option<Range> {
    let source_range = ctx.source_range(source)?;
    let mut range = elements
        .iter()
        .filter_map(|element| ctx.source_range(*element))
        .reduce(Range::union)
        .unwrap_or(source_range);
    if !include_trailing_comma {
        return Some(range);
    }
    let source_text = ctx.source_text(source);
    let Some(comma_end) = source_text.rfind(',').map(|comma| comma + 1) else {
        return Some(range);
    };
    let comma_end_byte = source_range.start_byte + comma_end;
    if comma_end_byte <= range.end_byte {
        return Some(range);
    }
    let prefix = &source_text[..comma_end];
    range.end_byte = comma_end_byte;
    if let Some(last_newline) = prefix.rfind('\n') {
        range.end_point.row =
            source_range.start_point.row + prefix.bytes().filter(|byte| *byte == b'\n').count();
        range.end_point.column = prefix[last_newline + 1..].len();
    } else {
        range.end_point.column = source_range.start_point.column + prefix.len();
    }
    Some(range)
}

fn dotted_name(ctx: &BuildCtx<'_, PythonContext>, identifiers: &[Id]) -> String {
    identifiers
        .iter()
        .map(|identifier| ctx.source_text(*identifier))
        .collect::<Vec<_>>()
        .join(".")
}

fn operator_node(ctx: &mut BuildCtx<'_, PythonContext>, operator: &str) -> OutputId {
    match operator {
        "+" => tree!((Add location: none)),
        "-" => tree!((Sub location: none)),
        "*" => tree!((Mult location: none)),
        "@" => tree!((MatMult location: none)),
        "/" => tree!((Div location: none)),
        "//" => tree!((FloorDiv location: none)),
        "%" => tree!((Mod location: none)),
        "**" => tree!((Pow location: none)),
        "<<" => tree!((LShift location: none)),
        ">>" => tree!((RShift location: none)),
        "|" => tree!((BitOr location: none)),
        "^" => tree!((BitXor location: none)),
        "&" => tree!((BitAnd location: none)),
        "and" => tree!((And location: none)),
        "or" => tree!((Or location: none)),
        "~" => tree!((Invert location: none)),
        "uadd" => tree!((UAdd location: none)),
        "usub" => tree!((USub location: none)),
        "not" => tree!((Not location: none)),
        "<" => tree!((Lt location: none)),
        "<=" => tree!((LtE location: none)),
        "==" => tree!((Eq location: none)),
        "!=" | "<>" => tree!((NotEq location: none)),
        ">" => tree!((Gt location: none)),
        ">=" => tree!((GtE location: none)),
        "is" => tree!((Is location: none)),
        "is not" => tree!((IsNot location: none)),
        "in" => tree!((In location: none)),
        "not in" => tree!((NotIn location: none)),
        _ => panic!("unknown Python operator {operator:?}"),
    }
}

fn translate_parenthesised(ctx: &mut BuildCtx<'_, PythonContext>, inner: Id) -> OutputId {
    let parenthesised = tree!((boolean_literal "true"));
    let node = ctx.translate_one(inner);

    // Nested parentheses collapse to the same output node.
    if ctx
        .output
        .field_children_by_name(node, "parenthesised")
        .is_empty()
    {
        ctx.output
            .extend_field_by_name(node, "parenthesised", [parenthesised])
            .unwrap();
    }
    node
}

/// Flatten nested Boolean operators of the same kind into one n-ary operation.
///
/// Tree-sitter represents these as binary operators, while the legacy AST
/// stores all operands of an `and` or `or` chain in one node.
fn collect_boolean_values(
    ctx: &BuildCtx<'_, PythonContext>,
    id: Id,
    operator: &str,
    values: &mut Vec<Id>,
) {
    query_match!(
        id,
        (boolean_operator
            left: @left
            operator: _ @candidate_operator
            right: @right)
        => {
            if ctx.source_text(candidate_operator) == operator {
                collect_boolean_values(ctx, left, operator, values);
                collect_boolean_values(ctx, right, operator, values);
                return;
            }
        },
        _ => {},
    );
    values.push(id);
}

fn assignment_parts(ctx: &BuildCtx<'_, PythonContext>, mut assignment: Id) -> (Vec<Id>, Id) {
    let mut targets = Vec::new();
    loop {
        let [left] = ctx.ast().field_children_by_name(assignment, "left") else {
            panic!("assignment has no unique left-hand side");
        };
        let [right] = ctx.ast().field_children_by_name(assignment, "right") else {
            panic!("assignment has no unique right-hand side");
        };
        targets.push(*left);
        if ctx
            .ast()
            .get_node(*right)
            .is_some_and(|node| node.kind_name() == "assignment")
            && ctx.ast().field_children_by_name(*right, "type").is_empty()
        {
            assignment = *right;
        } else {
            return (targets, *right);
        }
    }
}

struct ParameterNodes {
    arguments: OutputId,
    args: Vec<OutputId>,
    vararg: Vec<OutputId>,
    kwonlyargs: Vec<OutputId>,
    kwarg: Vec<OutputId>,
}

#[derive(Default)]
struct ParameterSources {
    args: Vec<Id>,
    vararg: Option<Id>,
    kwonlyargs: Vec<Id>,
    kwarg: Option<Id>,
    defaults: Vec<Option<Id>>,
    kw_defaults: Vec<Option<Id>>,
    annotations: Vec<Option<Id>>,
    varargannotation: Option<Id>,
    kwargannotation: Option<Id>,
    kw_annotations: Vec<Option<Id>>,
}

impl ParameterSources {
    fn into_nodes(
        self,
        ctx: &mut BuildCtx<'_, PythonContext>,
        location_sources: Vec<Id>,
        trailing_comma: bool,
    ) -> ParameterNodes {
        let Self {
            args: arg_sources,
            vararg: vararg_source,
            kwonlyargs: kwonlyarg_sources,
            kwarg: kwarg_source,
            defaults: default_sources,
            kw_defaults: kw_default_sources,
            annotations: annotation_sources,
            varargannotation: varargannotation_source,
            kwargannotation: kwargannotation_source,
            kw_annotations: kw_annotation_sources,
        } = self;
        assert_eq!(arg_sources.len(), annotation_sources.len());
        assert_eq!(arg_sources.len(), default_sources.len());
        assert_eq!(kwonlyarg_sources.len(), kw_annotation_sources.len());
        assert_eq!(kwonlyarg_sources.len(), kw_default_sources.len());

        let mut args = Vec::new();
        let mut defaults = Vec::new();
        let mut annotations = Vec::new();
        for ((name, annotation), default) in arg_sources
            .into_iter()
            .zip(annotation_sources)
            .zip(default_sources)
        {
            ctx.param();
            args.extend(ctx.translate(name));
            match annotation {
                Some(annotation) => {
                    ctx.load();
                    annotations.extend(ctx.translate(annotation));
                }
                None => annotations.push(tree!((none_literal ""))),
            }
            match default {
                Some(default) => {
                    ctx.load();
                    defaults.extend(ctx.translate(default));
                }
                None => defaults.push(tree!((none_literal ""))),
            }
        }

        let mut vararg = Vec::new();
        let mut varargannotation = Vec::new();
        if let Some(name) = vararg_source {
            ctx.param();
            vararg = ctx.translate(name);
            if let Some(annotation) = varargannotation_source {
                ctx.load();
                varargannotation = ctx.translate(annotation);
            }
        }

        let mut kwonlyargs = Vec::new();
        let mut kw_defaults = Vec::new();
        let mut kw_annotations = Vec::new();
        for ((name, annotation), default) in kwonlyarg_sources
            .into_iter()
            .zip(kw_annotation_sources)
            .zip(kw_default_sources)
        {
            ctx.param();
            kwonlyargs.extend(ctx.translate(name));
            match annotation {
                Some(annotation) => {
                    ctx.load();
                    kw_annotations.extend(ctx.translate(annotation));
                }
                None => kw_annotations.push(tree!((none_literal ""))),
            }
            match default {
                Some(default) => {
                    ctx.load();
                    kw_defaults.extend(ctx.translate(default));
                }
                None => kw_defaults.push(tree!((none_literal ""))),
            }
        }

        let mut kwarg = Vec::new();
        let mut kwargannotation = Vec::new();
        if let Some(name) = kwarg_source {
            ctx.param();
            kwarg = ctx.translate(name);
            if let Some(annotation) = kwargannotation_source {
                ctx.load();
                kwargannotation = ctx.translate(annotation);
            }
        }

        let arguments = tree!((arguments
            defaults: {defaults}
            kw_defaults: {kw_defaults}
            annotations: {annotations}
            kw_annotations: {kw_annotations}
            varargannotation: {varargannotation}
            kwargannotation: {kwargannotation}
            location: {location_sources.iter().copied()}
        ));
        let arguments = if location_sources.is_empty() {
            ctx.set_node_locationless(arguments)
        } else if trailing_comma {
            let mut range = ctx.source_range(arguments).unwrap();
            range.end_byte += 1;
            range.end_point.column += 1;
            ctx.set_node_source_range(arguments, Some(range))
        } else {
            arguments
        };
        ParameterNodes {
            arguments,
            args,
            vararg,
            kwonlyargs,
            kwarg,
        }
    }
}

fn parameter_nodes(
    ctx: &mut BuildCtx<'_, PythonContext>,
    parameter_list: Option<Id>,
    parameter_sources: Vec<Id>,
) -> ParameterNodes {
    let location_sources = parameter_sources.clone();
    let trailing_comma = parameter_list.is_some_and(|parameter_list| {
        ctx.source_text(parameter_list)
            .strip_suffix(')')
            .is_some_and(|parameters| parameters.trim_end().ends_with(','))
    });
    let mut parameters = ParameterSources::default();
    let mut keyword_only = false;

    for parameter in parameter_sources {
        query_match!(
            parameter,
            (keyword_separator) => {
                keyword_only = true;
            },
            (positional_separator) => {},
            (typed_parameter
                (list_splat_pattern vararg: @name)
                type: @annotation)
            => {
                parameters.vararg = Some(name);
                parameters.varargannotation = Some(annotation);
                keyword_only = true;
            },
            (typed_parameter
                (dictionary_splat_pattern kwarg: @name)
                type: @annotation)
            => {
                parameters.kwarg = Some(name);
                parameters.kwargannotation = Some(annotation);
            },
            (list_splat_pattern vararg: @name)
            => {
                parameters.vararg = Some(name);
                keyword_only = true;
            },
            (dictionary_splat_pattern kwarg: @name)
            => {
                parameters.kwarg = Some(name);
            },
            (typed_default_parameter
                name: @name
                type: @annotation
                value: @default)
            => {
                if keyword_only {
                    parameters.kwonlyargs.push(name);
                    parameters.kw_annotations.push(Some(annotation));
                    parameters.kw_defaults.push(Some(default));
                } else {
                    parameters.args.push(name);
                    parameters.annotations.push(Some(annotation));
                    parameters.defaults.push(Some(default));
                }
            },
            (default_parameter
                name: @name
                value: @default)
            => {
                if keyword_only {
                    parameters.kwonlyargs.push(name);
                    parameters.kw_annotations.push(None);
                    parameters.kw_defaults.push(Some(default));
                } else {
                    parameters.args.push(name);
                    parameters.annotations.push(None);
                    parameters.defaults.push(Some(default));
                }
            },
            (typed_parameter
                (_) @name
                type: @annotation)
            => {
                if keyword_only {
                    parameters.kwonlyargs.push(name);
                    parameters.kw_annotations.push(Some(annotation));
                    parameters.kw_defaults.push(None);
                } else {
                    parameters.args.push(name);
                    parameters.annotations.push(Some(annotation));
                    parameters.defaults.push(None);
                }
            },
            (identifier)
            => {
                if keyword_only {
                    parameters.kwonlyargs.push(parameter);
                    parameters.kw_annotations.push(None);
                    parameters.kw_defaults.push(None);
                } else {
                    parameters.args.push(parameter);
                    parameters.annotations.push(None);
                    parameters.defaults.push(None);
                }
            },
            _ => {
                panic!("unsupported parameter");
            },
        );
    }

    parameters.into_nodes(ctx, location_sources, trailing_comma)
}

struct DefinitionParts {
    target: Id,
    value: OutputId,
    location: Vec<Id>,
}

struct DefinitionHeader {
    name: Id,
    start: Id,
    end: Id,
}

struct ParameterListSources {
    list: Option<Id>,
    parameters: Vec<Id>,
}

fn function_definition_parts(
    ctx: &mut BuildCtx<'_, PythonContext>,
    header: DefinitionHeader,
    parameters: ParameterListSources,
    return_type: Option<Id>,
    type_parameters: Vec<Id>,
    body: Vec<Id>,
    is_async: bool,
) -> DefinitionParts {
    let DefinitionHeader {
        name: name_source,
        start: location_start,
        end: location_end,
    } = header;
    let name_text = ctx.source_text(name_source);
    let ParameterNodes {
        arguments,
        args,
        vararg,
        kwonlyargs,
        kwarg,
    } = parameter_nodes(ctx, parameters.list, parameters.parameters);

    DefinitionParts {
        target: name_source,
        value: tree!((FunctionExpr
            name: (string_literal #{&name_text})
            args: {arguments}
            returns: {ctx.load(); return_type}
            inner_scope: (Function
                name: (string_literal #{&name_text})
                args: {args}
                vararg: {vararg}
                kwonlyargs: {kwonlyargs}
                kwarg: {kwarg}
                body: {ctx.load(); body}
                is_async: [(boolean_literal "true") if {is_async}]
                type_parameters: {ctx.load(); type_parameters}
                location: {[location_start, location_end]})
            location: {[location_start, location_end]}
        )),
        location: vec![location_start, location_end],
    }
}

fn class_definition_parts(
    ctx: &mut BuildCtx<'_, PythonContext>,
    header: DefinitionHeader,
    arguments: Vec<Id>,
    type_parameters: Vec<Id>,
    body: Vec<Id>,
) -> DefinitionParts {
    let DefinitionHeader {
        name: name_source,
        start: location_start,
        end: location_end,
    } = header;
    let name_text = ctx.source_text(name_source);

    let mut bases = Vec::new();
    let mut keywords = Vec::new();
    for argument in arguments {
        let is_keyword = query_match!(
            argument,
            (keyword_argument) => { true },
            (dictionary_splat) => { true },
            _ => { false },
        );
        if is_keyword {
            keywords.push(argument);
        } else {
            bases.push(argument);
        }
    }
    DefinitionParts {
        target: name_source,
        value: tree!((ClassExpr
            name: (string_literal #{&name_text})
            bases: {ctx.load(); bases}
            keywords: {ctx.load(); keywords}
            inner_scope: (Class
                name: (string_literal #{&name_text})
                body: {ctx.load(); body}
                location: {[location_start, location_end]})
            type_parameters: {ctx.load(); type_parameters}
            location: {[location_start, location_end]}
        )),
        location: vec![location_start, location_end],
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ComprehensionKind {
    Generator,
    List,
    Set,
    Dict,
}

fn comprehension_iterable(ctx: &mut BuildCtx<'_, PythonContext>, expressions: &[Id]) -> OutputId {
    tree!([
        {ctx.load(); ctx.translate_one(expressions[0])} if {expressions.len() == 1}
        (Tuple
            elts: {ctx.load(); expressions}
            ctx: (Load location: none)
            location: {expressions})
    ])
    .expect("comprehension iterable template has no alternative")
}

/// Create the value yielded by the synthetic function for a comprehension.
fn comprehension_yield(
    ctx: &mut BuildCtx<'_, PythonContext>,
    kind: ComprehensionKind,
    body: Id,
) -> OutputId {
    if kind == ComprehensionKind::Dict {
        query_match!(
            body,
            (pair key: @key value: @value) => {
                return tree!((Yield
                    location: {[key, value]}
                    value: (Tuple
                        location: {[key, value]}
                        elts: {ctx.load(); key}
                        elts: {ctx.load(); value}
                        ctx: (Load location: none))
                ));
            },
            (dictionary_splat value: @value) => {
                return tree!((YieldFrom
                    location: {body}
                    value: (Call
                        func: (Attribute
                            value: {ctx.load(); value}
                            attr: (string_literal "items")
                            ctx: (Load location: none)
                            location: {value})
                        location: {value})
                ));
            },
            _ => {},
        );
    }
    query_match!(
        body,
        (list_splat (_) @inner) => {
            return tree!((YieldFrom
                location: {body}
                value: {ctx.load(); inner}
            ));
        },
        _ => {},
    );
    let empty_tuple_location = query_match!(
        body,
        (tuple
            "(" @open
            element: _* @elements
            ")")
        where elements.is_empty()
        => {
            ctx.source_range(open).map(|range| range.empty_at_end())
        },
        _ => { None },
    );
    ctx.load();
    let value = ctx.translate(body);
    match empty_tuple_location {
        Some(location) => tree!((Yield
            location: {location}
            value: {value}
        )),
        None => tree!((Yield
            location: {value.clone()}
            value: {value}
        )),
    }
}

/// Wrap a comprehension yield in its nested `if` and `for` statements.
fn comprehension_function_body(
    ctx: &mut BuildCtx<'_, PythonContext>,
    clauses: Vec<Id>,
    generated_location: &[Id],
    yield_node: OutputId,
) -> Vec<OutputId> {
    let mut body = vec![tree!((Expr
        value: {yield_node}
        location: {yield_node}
    ))];
    let mut if_tests = Vec::new();
    for (clause_index, clause) in clauses.into_iter().enumerate().rev() {
        query_match!(
            clause,
            (if_clause (_) @test) => {
                if_tests.push(test);
                continue;
            },
            (for_in_clause
                "async"? @is_async
                left: @target
                right: (_)* @iterable_sources)
            => {
                for test_source in if_tests.drain(..).rev() {
                    body = vec![tree!((If
                        test: {ctx.load(); test_source}
                        body: {body}
                        location: {test_source}
                    ))];
                }
                let iter = if clause_index == 0 {
                    vec![tree!((Name
                        variable: (variable_literal ".0")
                        ctx: (Load location: none)
                        location: {generated_location}
                    ))]
                } else {
                    vec![comprehension_iterable(ctx, &iterable_sources)]
                };
                let is_async = is_async.is_some();
                body = vec![tree!((For
                    target: {ctx.store(); target}
                    iter: {iter}
                    body: {body}
                    is_async: [(boolean_literal "true") if {is_async}]
                    location: {generated_location}
                ))];
                continue;
            },
        );
    }
    body
}

/// Lower a comprehension into a synthetic function and its invocation node.
fn comprehension_node(
    ctx: &mut BuildCtx<'_, PythonContext>,
    kind: ComprehensionKind,
    comprehension: Id,
    body_source: Id,
    iterable_sources: Vec<Id>,
    first_clause: Id,
    clauses: Vec<Id>,
) -> OutputId {
    let function_name = match kind {
        ComprehensionKind::Generator => "genexpr",
        ComprehensionKind::List => "listcomp",
        ComprehensionKind::Set => "setcomp",
        ComprehensionKind::Dict => "dictcomp",
    };
    let is_call_argument = std::mem::take(&mut ctx.generator_is_call_argument);
    let parenthesised = kind == ComprehensionKind::Generator && !is_call_argument;
    let clauses = std::iter::once(first_clause)
        .chain(clauses)
        .collect::<Vec<_>>();
    let last_clause = *clauses.last().expect("comprehension has no clauses");
    let generated_location = if kind == ComprehensionKind::Generator {
        vec![body_source, last_clause]
    } else {
        vec![comprehension]
    };
    let yield_node = comprehension_yield(ctx, kind, body_source);
    let body = comprehension_function_body(ctx, clauses, &generated_location, yield_node);
    let iterable = comprehension_iterable(ctx, &iterable_sources);

    let function = tree!((Function
        name: (string_literal #{function_name})
        args: (Name
            variable: (variable_literal ".0")
            ctx: (Param location: none)
            location: {&generated_location})
        kwonlyargs: (none_literal "")
        body: {body}
        location: {&generated_location}
    ));
    match kind {
        ComprehensionKind::Generator => tree!((GeneratorExp
            function: {function}
            iterable: {iterable}
            parenthesised: [(boolean_literal "true") if {parenthesised}]
            location: {generated_location}
        )),
        ComprehensionKind::List => tree!((ListComp
            function: {function}
            iterable: {iterable}
            parenthesised: [(boolean_literal "true") if {parenthesised}]
            location: {generated_location}
        )),
        ComprehensionKind::Set => tree!((SetComp
            function: {function}
            iterable: {iterable}
            parenthesised: [(boolean_literal "true") if {parenthesised}]
            location: {generated_location}
        )),
        ComprehensionKind::Dict => tree!((DictComp
            function: {function}
            iterable: {iterable}
            parenthesised: [(boolean_literal "true") if {parenthesised}]
            location: {generated_location}
        )),
    }
}

fn regular_string_node(ctx: &mut BuildCtx<'_, PythonContext>, string: Id) -> OutputId {
    let source = ctx.source_text(string);
    let parsed_prefix = get_prefix(&source);
    let prefix = parsed_prefix.normalized_full();
    let safe_source = format!(
        "{}{}{}",
        parsed_prefix.safe().full(),
        get_string_contents(source),
        parsed_prefix.quotes
    );
    if ctx.in_string_concatenation {
        return tree!((StringPart
            prefix: (string_literal #{prefix})
            text: (string_literal #{&safe_source})
            s: (python_string_literal #{&safe_source})
        ));
    }

    tree!((Str
        s: (python_string_literal #{safe_source})
        prefix: (string_literal #{prefix})
        implicitly_concatenated_parts: (none_literal "")
    ))
}

struct InterpolatedStringParts {
    prefix: Id,
    suffix: Id,
    string_contents: Vec<Id>,
    interpolations: Vec<Id>,
}

fn interpolated_string_node(
    ctx: &mut BuildCtx<'_, PythonContext>,
    string: Id,
    parts: InterpolatedStringParts,
) -> OutputId {
    let InterpolatedStringParts {
        prefix: prefix_source,
        suffix: suffix_source,
        string_contents,
        interpolations,
    } = parts;
    let source = ctx.source_text(string);
    let prefix = get_prefix(&source);
    let mut children = string_contents;
    children.extend(interpolations.iter().copied());
    children.sort_by_key(|child| {
        ctx.source_range(*child)
            .expect("string child has no source range")
            .start_byte
    });
    let interpolations: HashMap<_, _> = interpolations
        .into_iter()
        .map(|interpolation| {
            let range = query_match!(
                interpolation,
                (interpolation
                    "{" @start
                    "}" @end)
                => {
                    (start, end)
                }
            );
            (interpolation, range)
        })
        .collect();
    let mut values = Vec::new();
    if let Some(&(interpolation_start, _)) =
        children.first().and_then(|child| interpolations.get(child))
    {
        let prefix = prefix.normalized_full();
        values.push(tree!((Str
            s: (python_string_literal "\"\"")
            prefix: (string_literal #{prefix})
            implicitly_concatenated_parts: (none_literal "")
            location: {[prefix_source, interpolation_start]}
        )));
    }
    let mut previous_interpolation_end = None;
    let mut last_was_interpolation = false;

    for (index, child) in children.iter().copied().enumerate() {
        if let Some(&(interpolation_start, interpolation_end)) = interpolations.get(&child) {
            if last_was_interpolation {
                let location_start = previous_interpolation_end.unwrap();
                let prefix = prefix.normalized_full();
                values.push(tree!((Str
                    s: (python_string_literal "\"\"")
                    prefix: (string_literal #{prefix})
                    implicitly_concatenated_parts: (none_literal "")
                    location: {[location_start, interpolation_start]}
                )));
            }
            ctx.load();
            values.extend(ctx.translate(child));
            previous_interpolation_end = Some(interpolation_end);
            last_was_interpolation = true;
        } else {
            let next_interpolation_start = children[index + 1..]
                .iter()
                .find_map(|child| interpolations.get(child).map(|&(start, _end)| start));
            let location_start = previous_interpolation_end.unwrap_or(prefix_source);
            let location_end = match next_interpolation_start {
                Some(next_interpolation_start) => next_interpolation_start,
                None => suffix_source,
            };
            let safe_source = format!(
                "{}{}{}",
                prefix.safe().full(),
                ctx.source_text(child),
                prefix.quotes
            );
            let prefix = prefix.normalized_full();
            values.push(tree!((Str
                s: (python_string_literal #{safe_source})
                prefix: (string_literal #{prefix})
                implicitly_concatenated_parts: (none_literal "")
                location: {[location_start, location_end]}
            )));
            last_was_interpolation = false;
        }
    }
    if last_was_interpolation && let Some(interpolation_end) = previous_interpolation_end {
        let prefix = prefix.normalized_full();
        values.push(tree!((Str
            s: (python_string_literal "\"\"")
            prefix: (string_literal #{prefix})
            implicitly_concatenated_parts: (none_literal "")
            location: {[interpolation_end, suffix_source]}
        )));
    }
    tree!((JoinedStr values: {values}))
}

fn grouped_str_from_parts(ctx: &mut BuildCtx<'_, PythonContext>, parts: Vec<OutputId>) -> OutputId {
    let part = *parts.first().expect("string part group is empty");
    output_query_match!(
        part,
        (StringPart
            s: @value
            prefix: @prefix)
        where parts.len() == 1
        => {
            tree!((Str
                s: {value}
                prefix: {prefix}
                implicitly_concatenated_parts: (none_literal "")
                location: {part}
            ))
        },
        _ => {
            tree!((Str
                location: {parts.clone()}
                implicitly_concatenated_parts: {parts}
            ))
        }
    )
}

fn str_to_string_part(ctx: &mut BuildCtx<'_, PythonContext>, string: OutputId) -> OutputId {
    output_query_match!(
        string,
        (Str
            s: @value
            prefix: @prefix)
        => {
            let value_source = ctx.source_text(value);
            let prefix_source = ctx.source_text(prefix);
            let text_source = if value_source == "\"\"" {
                let prefix = get_prefix(&prefix_source);
                format!("{}{}", prefix.safe().full(), prefix.quotes)
            } else {
                value_source
            };
            tree!((StringPart
                prefix: {prefix}
                text: (string_literal #{text_source})
                s: {value}
                location: {string}
            ))
        }
    )
}

fn flush_string_parts(
    ctx: &mut BuildCtx<'_, PythonContext>,
    pending: &mut Vec<OutputId>,
    values: &mut Vec<OutputId>,
) {
    if !pending.is_empty() {
        values.push(grouped_str_from_parts(ctx, std::mem::take(pending)));
    }
}

fn concatenated_string_node(ctx: &mut BuildCtx<'_, PythonContext>, strings: Vec<Id>) -> OutputId {
    let location_sources = strings.clone();
    ctx.in_string_concatenation = true;
    let translated = ctx.translate(strings);
    if translated.iter().all(|child| {
        output_query_match!(
            *child,
            (StringPart) => { true },
            _ => { false },
        )
    }) {
        return tree!((Str
            implicitly_concatenated_parts: {translated}
            location: {location_sources}
        ));
    }

    let mut values = Vec::new();
    let mut pending_parts = Vec::new();
    for child in translated {
        output_query_match!(
            child,
            (StringPart) => {
                pending_parts.push(child);
                continue;
            },
            (JoinedStr values: _* @joined_values) => {
                for value in joined_values {
                    output_query_match!(
                        value,
                        (Str) => {
                            pending_parts.push(str_to_string_part(ctx, value));
                            continue;
                        },
                        (_) => {
                            flush_string_parts(ctx, &mut pending_parts, &mut values);
                            values.push(value);
                            continue;
                        },
                    );
                }
                continue;
            },
            (_) @unexpected => {
                let kind = ctx.output.get_node(unexpected).unwrap().kind_name();
                panic!("unexpected concatenated string child {kind}");
            },
        );
    }
    flush_string_parts(ctx, &mut pending_parts, &mut values);
    tree!((JoinedStr
        values: {values}
        location: {location_sources}
    ))
}

fn template_string_node(
    ctx: &mut BuildCtx<'_, PythonContext>,
    string: Id,
    string_contents: Vec<Id>,
    interpolations: Vec<Id>,
) -> OutputId {
    let source = ctx.source_text(string);
    let prefix = get_prefix(&source);
    let mut children = string_contents;
    children.extend(interpolations.iter().copied());
    children.sort_by_key(|child| {
        ctx.source_range(*child)
            .expect("template string child has no source range")
            .start_byte
    });
    let interpolations = interpolations.into_iter().collect::<HashSet<_>>();
    let mut values = Vec::new();
    for child in children {
        if interpolations.contains(&child) {
            query_match!(
                child,
                (interpolation expression: @expression) => {
                    ctx.load();
                    values.extend(ctx.translate(expression));
                }
            );
        } else {
            let safe_source = format!(
                "{}{}{}",
                prefix.safe().full(),
                ctx.source_text(child),
                prefix.quotes
            );
            values.push(tree!((TemplateStringPart
                text: (string_literal #{&safe_source})
                s: (python_string_literal #{&safe_source})
                location: {child}
            )));
        }
    }
    let prefix = prefix.normalized_full();
    tree!((TemplateString
        prefix: (string_literal #{prefix})
        values: {values}
    ))
}

fn dotted_name_expr(ctx: &mut BuildCtx<'_, PythonContext>, identifiers: Vec<Id>) -> Vec<OutputId> {
    let mut identifiers = identifiers.into_iter();
    let first = identifiers.next().expect("dotted name has no identifier");
    ctx.load();
    let mut value = ctx.translate(first);
    for identifier in identifiers {
        value = vec![tree!((Attribute
            value: {value}
            attr: (string_literal #{identifier})
            ctx: (Load location: none)
            location: {identifier}
        ))];
    }
    value
}

fn translation_rules() -> Vec<yeast::Rule<PythonContext>> {
    yeast::rules! {
        input: "../tsg-python/tsp/src/node-types.json",
        output: "legacy_ast_types.yml",
        [
            (module (_)* @body) =>
                (Module body: {ctx.load(); body})
            ,
            (pass_statement) => (Pass),
            (break_statement) => (Break),
            (continue_statement) => (Continue),
            (expression_statement (assignment) @value) => stmt { value },
            (expression_statement (augmented_assignment) @value) => stmt { value },
            (expression_statement (_) @value) =>
                (Expr value: {value})
            ,
            (parenthesized_expression inner: @inner) => expr {
                translate_parenthesised(&mut ctx, inner)
            },
            (integer) @value => (
                Num
                n: (number_literal #{value})
                text: (string_literal #{value})
            ),
            (float) @value => (
                Num
                n: (number_literal #{value})
                text: (string_literal #{value})
            ),
            (identifier) @value =>
                (Name
                    variable: (variable_literal #{value})
                    ctx: {ctx.expression_context})
            ,
            (true) @value =>
                (Name
                    variable: (variable_literal #{value})
                    ctx: {ctx.expression_context})
            ,
            (false) @value =>
                (Name
                    variable: (variable_literal #{value})
                    ctx: {ctx.expression_context})
            ,
            (none) @value =>
                (Name
                    variable: (variable_literal #{value})
                    ctx: {ctx.expression_context})
            ,
            (tuple
                element: _* @element_sources
                trailing_comma: _? @trailing_comma) @source =>
                expr {
                let has_elements = !element_sources.is_empty();
                let mut location = element_sources
                    .iter()
                    .copied()
                    .chain(trailing_comma)
                    .filter_map(|location| ctx.source_range(location))
                    .reduce(Range::union)
                    .or_else(|| ctx.source_range(source));
                let source_text = ctx.source_text(source);
                if matches!(ctx.expression_context, ExpressionContext::Load)
                    && !source_text.contains('\n')
                    && source_text.trim_end().ends_with(',')
                {
                    location = tuple_range(&ctx, source, &element_sources, true);
                }
                tree!((Tuple
                    location: {location}
                    parenthesised: [(boolean_literal "true") if {has_elements}]
                    elts: {element_sources}
                    ctx: {ctx.expression_context}
                ))
                }
            ,
            (expression_list element: _* @elements) @source =>
                expr {
                tree!((Tuple
                    location: {tuple_range(&ctx, source, &elements, true)}
                    elts: {elements}
                    ctx: {ctx.expression_context}))
                }
            ,
            (tuple_pattern
                element: _* @element_sources
                trailing_comma: _? @trailing_comma) @source =>
                expr {
                if let [element] = element_sources.as_slice()
                    && trailing_comma.is_none()
                {
                    translate_parenthesised(&mut ctx, *element)
                } else {
                    tree!((Tuple
                        location: {
                            tuple_range(
                                &ctx,
                                source,
                                &element_sources,
                                matches!(ctx.expression_context, ExpressionContext::Load),
                            )
                        }
                        parenthesised: (boolean_literal "true")
                        elts: {element_sources}
                        ctx: {ctx.expression_context}
                    ))
                }
                }
            ,
            (pattern_list element: _* @elements) =>
                (Tuple
                    elts: {elements}
                    ctx: {ctx.expression_context})
            ,
            (index_expression_list element: _* @elements) =>
                (Tuple
                    elts: {elements}
                    ctx: {ctx.expression_context})
            ,
            (exception_list element: _* @elements) =>
                (Tuple
                    elts: {elements}
                    ctx: {ctx.expression_context})
            ,
            (list element: _* @elements) =>
                (List
                    elts: {elements}
                    ctx: {ctx.expression_context})
            ,
            (list_pattern element: _* @elements) =>
                (List
                    elts: {elements}
                    ctx: {ctx.expression_context})
            ,
            (list_splat (_) @value) =>
                (Starred
                    value: {value}
                    ctx: {ctx.expression_context})
            ,
            (list_splat_pattern vararg: @value) =>
                (Starred
                    value: {value}
                    ctx: {ctx.expression_context})
            ,
            (dictionary element: _* @items) =>
                (Dict items: {items})
            ,
            (pair key: @key value: @value) =>
                (KeyValuePair key: {key} value: {value})
            ,
            (dictionary_splat value: @value) =>
                (DictUnpacking value: {value})
            ,
            (set element: _* @elements) =>
                (Set elts: {elements})
            ,
            (keyword_argument name: @name value: @value) =>
                (keyword
                    arg: (string_literal #{name})
                    value: {value})
            ,
            (call
                function: @function
                arguments: (generator_expression) @argument)
                =>
                (Call
                    func: {function}
                    positional_args: {ctx.generator_is_call_argument = true; argument})
            ,
            (call
                function: @function
                arguments: (argument_list element: _* @arguments))
                =>
                expr {
                let mut positional_args = Vec::new();
                let mut named_args = Vec::new();
                for argument in arguments {
                    let is_named = query_match!(
                        argument,
                        (keyword_argument) => { true },
                        (dictionary_splat) => { true },
                        _ => { false },
                    );
                    if is_named {
                        named_args.push(argument);
                    } else {
                        positional_args.push(argument);
                    }
                }
                tree!((Call
                    func: {function}
                    positional_args: {ctx.load(); positional_args}
                    named_args: {ctx.load(); named_args}
                ))
                }
            ,
            (binary_operator left: @left operator: _ @operator right: @right) =>
                (BinOp
                    left: {left}
                    op: {
                        let operator_text = ctx.source_text(operator);
                        operator_node(&mut ctx, &operator_text)
                    }
                    right: {right})
            ,
            (unary_operator operator: _ @operator argument: @operand) => expr {
                let operator = match ctx.source_text(operator).as_str() {
                    "+" => operator_node(&mut ctx, "uadd"),
                    "-" => operator_node(&mut ctx, "usub"),
                    value => operator_node(&mut ctx, value),
                };
                tree!((UnaryOp op: {operator} operand: {operand}))
            },
            (not_operator argument: @operand) =>
                (UnaryOp
                    op: {operator_node(&mut ctx, "not")}
                    operand: {operand})
            ,
            (boolean_operator operator: _ @operator) @root => expr {
                let operator_text = ctx.source_text(operator);
                let mut values = Vec::new();
                collect_boolean_values(&ctx, root, &operator_text, &mut values);
                let operator = operator_node(&mut ctx, &operator_text);
                tree!((BoolOp
                    op: {operator}
                    values: {ctx.load(); values}))
            },
            (comparison_operator
                (_) @left
                (_)* @comparators
                operators: _* @operators)
                =>
                expr {
                let mut operator_nodes = Vec::new();
                let mut operators = operators.into_iter().peekable();
                while let Some(operator_id) = operators.next() {
                    let operator = ctx
                        .ast()
                        .get_node(operator_id)
                        .expect("comparison operator does not exist")
                        .kind_name();
                    if let Some(next_id) = operators.peek().copied() {
                        let next = ctx
                            .ast()
                            .get_node(next_id)
                            .expect("comparison operator does not exist")
                            .kind_name();
                        if matches!(operator, "is not" | "not in") && next == operator
                        {
                            operators.next();
                        }
                    }
                    operator_nodes.push(operator_node(&mut ctx, operator));
                }
                tree!((Compare
                    left: {left}
                    ops: {operator_nodes}
                    comparators: {comparators}
                ))
                }
            ,
            (attribute object: @value attribute: @attribute) =>
                (Attribute
                    value: {ctx.load(); value}
                    attr: (string_literal #{attribute})
                    ctx: {ctx.expression_context})
            ,
            (subscript value: @value subscript: @index) =>
                (Subscript
                    value: {ctx.load(); value}
                    index: {ctx.load(); index}
                    ctx: {ctx.expression_context})
            ,
            (slice start: _? @start stop: _? @stop step: _? @step) =>
                (Slice
                    start: {start}
                    stop: {stop}
                    step: {step})
            ,
            (function_definition
                "async"? @is_async
                "def" @start
                name: (identifier) @name
                parameters: (parameters (_)* @parameters)? @parameter_list
                return_type: (type)? @return_type
                type_parameters: (type_parameters
                    type_parameter: _* @type_parameters)?
                ":" @end
                body: (block (_)* @body)) => stmt {
                let DefinitionParts {
                    target,
                    value,
                    location,
                } =
                    function_definition_parts(
                        &mut ctx,
                        DefinitionHeader { name, start, end },
                        ParameterListSources {
                            list: parameter_list,
                            parameters,
                        },
                        return_type,
                        type_parameters,
                        body,
                        is_async.is_some(),
                    );
                tree!((Assign
                        targets: {ctx.store(); target}
                    value: {value}
                    location: {location}
                ))
            },
            (class_definition
                "class" @start
                name: (identifier) @name
                superclasses: (argument_list
                    element: _* @arguments)?
                type_parameters: (type_parameters
                    type_parameter: _* @type_parameters)?
                ":" @end
                body: (block (_)* @body)) => stmt {
                let DefinitionParts {
                    target,
                    value,
                    location,
                } = class_definition_parts(
                    &mut ctx,
                    DefinitionHeader { name, start, end },
                    arguments,
                    type_parameters,
                    body,
                );
                tree!((Assign
                    targets: {ctx.store(); target}
                    value: {value}
                    location: {location}
                ))
            },
            (decorated_definition
                (decorator (_) @decorator_expressions)* @decorators
                definition: (function_definition
                    "async"? @is_async
                    "def" @start
                    name: (identifier) @name
                    parameters: (parameters (_)* @parameters)? @parameter_list
                    return_type: (type)? @return_type
                    type_parameters: (type_parameters
                        type_parameter: _* @type_parameters)?
                    ":" @end
                    body: (block (_)* @body)))
                =>
                stmt {
                let parts =
                    function_definition_parts(
                        &mut ctx,
                        DefinitionHeader { name, start, end },
                        ParameterListSources {
                            list: parameter_list,
                            parameters,
                        },
                        return_type,
                        type_parameters,
                        body,
                        is_async.is_some(),
                    );
                let mut value = parts.value;
                for (index, (decorator, expression)) in decorators
                    .into_iter()
                    .zip(decorator_expressions)
                    .rev()
                    .enumerate()
                {
                    let decorator_end = (index != 0)
                        .then(|| {
                            ctx.literal_with_source_range(
                                "string_literal",
                                "",
                                ctx.source_range(decorator).map(|range| range.empty_at_end()),
                            )
                        });
                    value = tree!((Call
                        func: {ctx.load(); expression}
                        positional_args: {value}
                        location: {expression}
                        location: {decorator_end}
                    ));
                }
                let target = parts.target;
                let mut location = parts.location;
                if let Some(async_keyword) = is_async {
                    location[0] = async_keyword;
                }
                tree!((Assign
                    targets: {ctx.store(); target}
                    value: {value}
                    location: {location}
                ))
                }
            ,
            (decorated_definition
                (decorator (_) @decorator_expressions)* @decorators
                definition: (class_definition
                    "class" @start
                    name: (identifier) @name
                    superclasses: (argument_list
                        element: _* @arguments)?
                    type_parameters: (type_parameters
                        type_parameter: _* @type_parameters)?
                    ":" @end
                    body: (block (_)* @body)))
                =>
                stmt {
                let parts = class_definition_parts(
                    &mut ctx,
                    DefinitionHeader { name, start, end },
                    arguments,
                    type_parameters,
                    body,
                );
                let mut value = parts.value;
                for (index, (decorator, expression)) in decorators
                    .into_iter()
                    .zip(decorator_expressions)
                    .rev()
                    .enumerate()
                {
                    let decorator_end = (index != 0)
                        .then(|| {
                            ctx.literal_with_source_range(
                                "string_literal",
                                "",
                                ctx.source_range(decorator).map(|range| range.empty_at_end()),
                            )
                        });
                    value = tree!((Call
                        func: {ctx.load(); expression}
                        positional_args: {value}
                        location: {expression}
                        location: {decorator_end}
                    ));
                }
                let target = parts.target;
                let location = parts.location;
                tree!((Assign
                    targets: {ctx.store(); target}
                    value: {value}
                    location: {location}
                ))
                }
            ,
            // `import package.module`
            (dotted_name (identifier)* @identifiers) @module_source
                where matches!(&ctx.import_context, ImportContext::Absolute)
                =>
                alias {
                let module_name = dotted_name(&ctx, &identifiers);
                let binding_source = *identifiers
                    .first()
                    .expect("imported module has no identifier");
                let binding_name = ctx.source_text(binding_source);
                tree!((alias
                    value: (ImportExpr
                        level: (integer_literal "0")
                        name: (string_literal #{module_name})
                        top: (boolean_literal "true")
                        location: {module_source})
                    asname: (Name
                        variable: (variable_literal #{binding_name})
                        ctx: (Store location: none)
                        location: {module_source})
                    location: {module_source}
                ))
                }
            ,
            // `from package import name`
            (dotted_name (identifier)* @identifiers) @source
                where matches!(&ctx.import_context, ImportContext::From { .. })
                =>
                alias {
                let ImportContext::From {
                    module_level,
                    module_name,
                    module_source,
                } = ctx.import_context.clone() else {
                    unreachable!()
                };
                let imported_name = dotted_name(&ctx, &identifiers);
                let binding_name = ctx.source_text(
                    *identifiers.last().expect("imported name has no identifier")
                );
                tree!((alias
                    value: (ImportMember
                        module: (ImportExpr
                            level: (integer_literal #{module_level})
                            name: [(string_literal #{module_name.as_deref()})]
                            top: (boolean_literal "false")
                            location: {module_source})
                        name: (string_literal #{imported_name})
                        location: {source})
                    asname: (Name
                        variable: (variable_literal #{binding_name})
                        ctx: (Store location: none)
                        location: {source})
                ))
                }
            ,
            // `import package.module as alias`
            (aliased_import
                name: (dotted_name (identifier)* @module_identifiers) @module_source
                alias: (identifier) @binding_source)
                where matches!(&ctx.import_context, ImportContext::Absolute)
                =>
                alias {
                let module_name = dotted_name(&ctx, &module_identifiers);
                let binding_name = ctx.source_text(binding_source);
                tree!((alias
                    value: (ImportExpr
                        level: (integer_literal "0")
                        name: (string_literal #{module_name})
                        top: (boolean_literal "false")
                        location: {module_source})
                    asname: (Name
                        variable: (variable_literal #{binding_name})
                        ctx: (Store location: none)
                        location: {binding_source})
                ))
                }
            ,
            // `from package import name as alias`
            (aliased_import
                name: (dotted_name (identifier)* @imported_identifiers) @imported_source
                alias: (identifier) @binding_source) @source
                where matches!(&ctx.import_context, ImportContext::From { .. })
                =>
                alias {
                let ImportContext::From {
                    module_level,
                    module_name,
                    module_source,
                } = ctx.import_context.clone() else {
                    unreachable!()
                };
                let imported_name = dotted_name(&ctx, &imported_identifiers);
                let binding_name = ctx.source_text(binding_source);
                tree!((alias
                    value: (ImportMember
                        module: (ImportExpr
                            level: (integer_literal #{module_level})
                            name: [(string_literal #{module_name.as_deref()})]
                            top: (boolean_literal "false")
                            location: {module_source})
                        name: (string_literal #{imported_name})
                        location: {source})
                    asname: (Name
                        variable: (variable_literal #{binding_name})
                        ctx: (Store location: none)
                        location: {binding_source})
                ))
                }
            ,
            // `import package.module`
            (import_statement
                is_lazy: _? @is_lazy
                name: _* @imports)
                =>
                stmt {
                ctx.import_context = ImportContext::Absolute;
                tree!((Import
                    names: {imports}
                    is_lazy: [(boolean_literal "true") if {is_lazy.is_some()}]
                ))
                }
            ,
            // `from package import *`
            (import_from_statement
                is_lazy: _? @is_lazy
                module_name: (dotted_name
                    (identifier)* @module_identifiers) @module_source
                (wildcard_import))
                =>
                stmt {
                let module_name = dotted_name(&ctx, &module_identifiers);
                tree!((ImportFrom
                    module: (ImportExpr
                        level: (integer_literal "0")
                        name: (string_literal #{module_name})
                        top: (boolean_literal "false")
                        location: {module_source})
                    is_lazy: [(boolean_literal "true") if {is_lazy.is_some()}]))
                }
            ,
            // `from .package import *`
            (import_from_statement
                is_lazy: _? @is_lazy
                module_name: (relative_import
                    (import_prefix "."* @prefix_dots)
                    name: (dotted_name
                        (identifier)* @module_identifiers)?) @module_source
                (wildcard_import))
                =>
                stmt {
                let module_level = prefix_dots.len();
                let module_name = (!module_identifiers.is_empty())
                    .then(|| dotted_name(&ctx, &module_identifiers));
                tree!((ImportFrom
                    module: (ImportExpr
                        level: (integer_literal #{module_level})
                        name: [(string_literal #{module_name.as_deref()})]
                        top: (boolean_literal "false")
                        location: {module_source})
                    is_lazy: [(boolean_literal "true") if {is_lazy.is_some()}]
                ))
                }
            ,
            // `from package import name`
            (import_from_statement
                is_lazy: _? @is_lazy
                module_name: (dotted_name
                    (identifier)* @module_identifiers) @module_source
                name: _* @imports)
                =>
                stmt {
                ctx.import_context = ImportContext::From {
                    module_level: 0,
                    module_name: Some(dotted_name(&ctx, &module_identifiers)),
                    module_source: Some(module_source),
                };
                tree!((Import
                    names: {imports}
                    is_lazy: [(boolean_literal "true") if {is_lazy.is_some()}]
                ))
                }
            ,
            // `from .package import name`
            (import_from_statement
                is_lazy: _? @is_lazy
                module_name: (relative_import
                    (import_prefix "."* @prefix_dots)
                    name: (dotted_name
                        (identifier)* @module_identifiers)?) @module_source
                name: _* @imports)
                =>
                stmt {
                let module_level = prefix_dots.len();
                ctx.import_context = ImportContext::From {
                    module_level,
                    module_name: (!module_identifiers.is_empty())
                        .then(|| dotted_name(&ctx, &module_identifiers)),
                    module_source: Some(module_source),
                };
                tree!((Import
                    names: {imports}
                    is_lazy: [(boolean_literal "true") if {is_lazy.is_some()}]
                ))
                }
            ,
            // `from __future__ import name`
            (future_import_statement
                "__future__" @module_source
                name: _* @imports)
                =>
                stmt {
                ctx.import_context = ImportContext::From {
                    module_level: 0,
                    module_name: Some("__future__".to_string()),
                    module_source: Some(module_source),
                };
                tree!((Import names: {imports}))
                }
            ,
            (generator_expression
                body: @body
                (for_in_clause right: (_)* @iterable_sources) @first_clause
                (_)* @clauses) @expression => expr {
                comprehension_node(
                    &mut ctx,
                    ComprehensionKind::Generator,
                    expression,
                    body,
                    iterable_sources,
                    first_clause,
                    clauses,
                )
            },
            (list_comprehension
                body: @body
                (for_in_clause right: (_)* @iterable_sources) @first_clause
                (_)* @clauses) @expression => expr {
                comprehension_node(
                    &mut ctx,
                    ComprehensionKind::List,
                    expression,
                    body,
                    iterable_sources,
                    first_clause,
                    clauses,
                )
            },
            (set_comprehension
                body: @body
                (for_in_clause right: (_)* @iterable_sources) @first_clause
                (_)* @clauses) @expression => expr {
                comprehension_node(
                    &mut ctx,
                    ComprehensionKind::Set,
                    expression,
                    body,
                    iterable_sources,
                    first_clause,
                    clauses,
                )
            },
            (dictionary_comprehension
                body: @body
                (for_in_clause right: (_)* @iterable_sources) @first_clause
                (_)* @clauses) @expression => expr {
                comprehension_node(
                    &mut ctx,
                    ComprehensionKind::Dict,
                    expression,
                    body,
                    iterable_sources,
                    first_clause,
                    clauses,
                )
            },
            (interpolation
                expression: @expression
                (format_specifier)* @format_specifiers)
                =>
                expr* {
                trees!({ctx.load(); expression} {format_specifiers})
                }
            ,
            (format_specifier (format_expression)* @expressions)
                =>
                expr* {
                trees!({expressions})
                }
            ,
            (format_expression
                expression: @expression)
                =>
                expr* {
                trees!({ctx.load(); expression})
                }
            ,
            (string
                prefix: _ @prefix_source
                suffix: _ @suffix_source
                interpolation: (interpolation)+ @interpolations
                string_content: (string_content)* @string_contents) @string => expr {
                interpolated_string_node(
                    &mut ctx,
                    string,
                    InterpolatedStringParts {
                        prefix: prefix_source,
                        suffix: suffix_source,
                        string_contents,
                        interpolations,
                    },
                )
            },
            (string) @string => expr {
                regular_string_node(&mut ctx, string)
            },
            (concatenated_string (string)* @strings) => expr {
                concatenated_string_node(&mut ctx, strings)
            },
            (template_string
                interpolation: (interpolation)* @interpolations
                string_content: (string_content)* @string_contents) @string => expr {
                template_string_node(
                    &mut ctx,
                    string,
                    string_contents,
                    interpolations,
                )
            },
            (concatenated_template_string (template_string)* @strings) =>
                (JoinedTemplateString strings: {strings})
            ,
            (match_statement
                subject: @subject
                cases: (cases (case_block)* @cases))
                =>
                (Match subject: {subject} cases: {cases})
            ,
            (case_block
                pattern: @pattern
                guard: _? @guard
                body: (block (_)* @body)) =>
                (Case
                    pattern: {pattern}
                    guard: {guard}
                    body: {body})
            ,
            (guard test: @test) => (Guard test: {test}),
            (match_as_pattern pattern: @pattern alias: @alias) =>
                (MatchAsPattern
                    pattern: {pattern}
                    alias: {ctx.store(); alias})
            ,
            (match_or_pattern (_)* @patterns) =>
                (MatchOrPattern patterns: {patterns})
            ,
            (match_literal_pattern
                prefix_operator: _? @prefix
                real: @real
                operator: _? @operator
                imaginary: _? @imaginary)
                =>
                pattern {
                let real = ctx.translate_one(real);
                let literal = match prefix {
                    Some(prefix_source) => {
                        let prefix = ctx.source_text(prefix_source);
                        let operator = operator_node(
                            &mut ctx,
                            if prefix == "+" { "uadd" } else { "usub" },
                        );
                        tree!((UnaryOp
                            op: {operator}
                            operand: {real}
                            location: {prefix_source}
                            location: {real}))
                    }
                    None => real,
                };
                let literal = match (operator, imaginary) {
                    (Some(operator), Some(imaginary)) => {
                        let operator_text = ctx.source_text(operator);
                        let operator = operator_node(&mut ctx, &operator_text);
                        tree!((BinOp
                            left: {literal}
                            op: {operator}
                            right: {imaginary}))
                    }
                    (None, None) => literal,
                    _ => unreachable!("imaginary literal has incomplete operands"),
                };
                tree!((MatchLiteralPattern literal: {literal}))
                }
            ,
            (match_literal_pattern (_) @literal) =>
                (MatchLiteralPattern literal: {literal})
            ,
            (match_capture_pattern (identifier) @name) =>
                (MatchCapturePattern variable: {ctx.store(); name})
            ,
            (match_wildcard_pattern) => (MatchWildcardPattern),
            (match_value_pattern (identifier)* @identifiers) =>
                (MatchValuePattern value: {dotted_name_expr(&mut ctx, identifiers)})
            ,
            (match_group_pattern content: @pattern) => pattern {
                ctx.translate_one(pattern)
            },
            (match_sequence_pattern (_)* @patterns) =>
                (MatchSequencePattern patterns: {patterns})
            ,
            (match_star_pattern target: @target) =>
                (MatchStarPattern target: {target})
            ,
            (match_mapping_pattern (_)* @mappings) =>
                (MatchMappingPattern mappings: {mappings})
            ,
            (match_double_star_pattern target: @target) =>
                (MatchDoubleStarPattern target: {target})
            ,
            (match_key_value_pattern key: @key value: @value) =>
                (MatchKeyValuePattern key: {key} value: {value})
            ,
            (match_class_pattern
                class: (pattern_class_name (identifier)* @class)
                (match_positional_pattern (_) @positional)*
                (match_keyword_pattern)* @keyword)
                =>
                (MatchClassPattern
                    class_name: {dotted_name_expr(&mut ctx, class)}
                    positional: {positional}
                    keyword: {keyword})
            ,
            (match_keyword_pattern attribute: @attribute value: @value) =>
                (MatchKeywordPattern attribute: {attribute} value: {value})
            ,
            (match_positional_pattern (_) @pattern) => pattern { pattern },
            (lambda
                parameters: (lambda_parameters (_)* @parameters)? @parameter_list
                body: @body_source) @source => expr {
                let ParameterNodes {
                    arguments,
                    args,
                    vararg,
                    kwonlyargs,
                    kwarg,
                } = parameter_nodes(&mut ctx, parameter_list, parameters);
                tree!((Lambda
                    args: {arguments}
                    inner_scope: (Function
                        name: (string_literal "lambda")
                        args: {args}
                        vararg: {vararg}
                        kwonlyargs: {kwonlyargs}
                        kwarg: {kwarg}
                        body: (Return
                            value: {ctx.load(); body_source}
                            location: {body_source})
                        location: {source})
                ))
            },
            (type (_) @value) => expr { value },
            (type_alias_statement
                name: @name
                value: @value
                type_parameters: (type_parameters
                    type_parameter: _* @type_parameters)?) =>
                (TypeAlias
                    name: {ctx.store(); name}
                    value: {value}
                    type_parameters: {type_parameters})
            ,
            (typevar_parameter
                name: @name
                bound: _? @bound
                default: _? @default) =>
                (TypeVar
                    name: {ctx.store(); name}
                    bound: {bound}
                    default: {default})
            ,
            (typevartuple_parameter name: @name default: _? @default) =>
                (TypeVarTuple
                    name: {ctx.store(); name}
                    default: {default})
            ,
            (paramspec_parameter name: @name default: _? @default) =>
                (ParamSpec
                    name: {ctx.store(); name}
                    default: {default})
            ,
            (assignment
                left: @target
                type: (type (_) @annotation)
                right: _? @value)
                =>
                (AnnAssign
                    target: {ctx.store(); target}
                    annotation: {annotation}
                    value: {value})
            ,
            (assignment) @assignment => stmt {
                let (targets, value) = assignment_parts(&ctx, assignment);
                tree!((Assign
                    targets: {ctx.store(); targets}
                    value: {ctx.load(); value}
                ))
            },
            (augmented_assignment left: @left operator: _ @operator right: @right) @source =>
                (AugAssign
                    operation: (BinOp
                        left: {left}
                        op: {
                            let operator_text = ctx.source_text(operator);
                            operator_node(
                                &mut ctx,
                                operator_text.strip_suffix('=').unwrap_or(&operator_text),
                            )
                        }
                        right: {right}
                        location: {source})
                    )
            ,
            (if_statement
                "if" @start
                condition: @test
                ":" @end
                consequence: (block (_)* @body)
                alternative: (elif_clause)* @elifs
                alternative: (else_clause
                    body: (block (_)* @orelse))?)
                =>
                stmt {
                let mut orelse = ctx.translate(orelse);
                for elif_clause in elifs.into_iter().rev() {
                    orelse = query_match!(
                        elif_clause,
                        (elif_clause
                            "elif" @start
                            condition: @test
                            ":" @end
                            consequence: (block (_)* @body))
                        => {
                            vec![tree!((If
                                test: {ctx.load(); test}
                                body: {ctx.load(); body}
                                orelse: {orelse}
                                location: {[start, end]}
                            ))]
                        }
                    );
                }
                tree!((If
                    test: {test}
                    body: {body}
                    orelse: {orelse}
                    location: {[start, end]}
                ))
                }
            ,
            (for_statement
                "async"? @is_async
                "for" @start
                left: @target
                right: @iterable
                ":" @end
                body: (block (_)* @body)
                alternative: (else_clause
                    body: (block (_)* @orelse))?)
                =>
                (For
                    target: {ctx.store(); target}
                    iter: {iterable}
                    body: {body}
                    orelse: {orelse}
                    is_async: [(boolean_literal "true") if {is_async.is_some()}]
                    location: {[start, end]})
            ,
            (while_statement
                "while" @start
                condition: @test
                ":" @end
                body: (block (_)* @body)
                alternative: (else_clause
                    body: (block (_)* @orelse))?) =>
                (While
                    test: {test}
                    body: {body}
                    orelse: {orelse}
                    location: {[start, end]})
            ,
            (try_statement
                "try" @start
                ":" @end
                body: (block (_)* @body)
                (except_clause)* @handlers
                (except_group_clause)* @group_handlers
                (else_clause body: (block (_)* @orelse))?
                (finally_clause body: (block (_)* @finalbody))?)
                =>
                (Try
                    body: {body}
                    handlers: {handlers}
                    handlers: {group_handlers}
                    orelse: {orelse}
                    finalbody: {finalbody}
                    location: {[start, end]})
            ,
            (except_clause
                "except" @start
                type: (exception_list element: _* @elements)
                ":" @end
                body: (block (_)* @body))
                where ctx.is_python_2 && elements.len() == 2
                =>
                stmt {
                let exception_type = elements[0];
                let name = elements[1];
                tree!((ExceptStmt
                    type: {ctx.load(); exception_type}
                    name: {ctx.store(); name}
                    body: {body}
                    location: {[start, end]}))
                }
            ,
            (except_clause
                "except" @start
                type: (exception_list)? @exception_list
                type: _? @exception_type
                alias: _? @name
                ":" @end
                body: (block (_)* @body))
                where !ctx.is_python_2 || exception_list.is_none()
                =>
                (ExceptStmt
                    type: {exception_list}
                    type: {exception_type}
                    name: {ctx.store(); name}
                    body: {body}
                    location: {[start, end]})
            ,
            (except_group_clause
                type: _? @exception_type
                alias: _? @name
                body: (block (_)* @body))
                =>
                (ExceptGroupStmt
                    type: {exception_type}
                    name: {ctx.store(); name}
                    body: {body})
            ,
            (with_statement
                "async"? @is_async
                "with" @start
                (with_clause (with_item)* @items)
                ":" @end
                body: (block (_)* @body))
                =>
                stmt {
                let mut body = ctx.translate(body);
                let outer_is_async = is_async.is_some();
                for (index, item) in items.into_iter().enumerate().rev() {
                    body = query_match!(
                        item,
                        (with_item
                            value: @value
                            alias: _? @alias)
                        => {
                            let is_async = index == 0 && outer_is_async;
                            let location = if index == 0 {
                                vec![start, end]
                            } else {
                                vec![item]
                            };
                            vec![tree!((With
                                context_expr: {ctx.load(); value}
                                optional_vars: {ctx.store(); alias}
                                body: {body}
                                is_async: [(boolean_literal "true") if {is_async}]
                                location: {location}
                            ))]
                        }
                    );
                }
                body
                }
            ,
            (raise_statement
                (expression_list
                    element: @exception_type
                    element: @instance
                    element: _? @traceback))
                =>
                (Raise
                    type: {exception_type}
                    inst: {instance}
                    tback: {traceback})
            ,
            (raise_statement (_)? @exception cause: _? @cause) =>
                (Raise
                    exc: {exception}
                    cause: {cause})
            ,
            (return_statement (_)? @value) =>
                (Return value: {value})
            ,
            (assert_statement (_) @test (_)? @message) =>
                (Assert test: {test} msg: {message})
            ,
            (delete_statement
                target: (expression_list element: _* @targets))
                =>
                (Delete targets: {
                    ctx.delete();
                    targets
                })
            ,
            (delete_statement target: @target) =>
                (Delete targets: {
                    ctx.delete();
                    target
                })
            ,
            (global_statement (identifier)* @names) =>
                (Global names: {
                    names
                        .into_iter()
                        .map(|name| tree!((string_literal #{name})))
                })
            ,
            (nonlocal_statement (identifier)* @names) =>
                (Nonlocal names: {
                    names
                        .into_iter()
                        .map(|name| tree!((string_literal #{name})))
                })
            ,
            (named_expression name: @target value: @value) =>
                (AssignExpr target: {ctx.store(); target} value: {value})
            ,
            (conditional_expression (_) @body (_) @test (_) @orelse) =>
                (IfExp
                    test: {test}
                    body: {body}
                    orelse: {orelse})
            ,
            (ellipsis) => (Ellipsis),
            (yield "from" (_)? @value) =>
                (YieldFrom value: {value})
            ,
            (yield (_)? @value) =>
                (Yield value: {value})
            ,
            (await (_) @value) => (Await value: {value}),
            (exec_statement
                code: @body
                (_)? @globals
                (_)? @locals)
                =>
                (Exec
                    body: {body}
                    globals: {ctx.load(); globals}
                    locals: {ctx.load(); locals})
            ,
            (print_statement
                (chevron (_)? @destination)?
                argument: _* @values) @statement
                =>
                (Print
                    dest: {destination}
                    values: {values}
                    nl: (boolean_literal #{!ctx.source_text(statement).trim_end().ends_with(',')}))
            ,
        ]
    }
}

pub(crate) fn parse(source_path: &Path, source: &str) -> Result<OutputAst> {
    // SAFETY: `tree_sitter_python` was generated by tree-sitter for this grammar.
    let language_fn = unsafe { LanguageFn::from_raw(tree_sitter_python) };
    let language = tree_sitter::Language::new(language_fn);
    let mut parser = Parser::new();
    parser.set_language(&language)?;
    let tree = parser
        .parse(source, None)
        .ok_or_else(|| anyhow!("Could not parse {}", source_path.display()))?;
    if tree.root_node().has_error() {
        return Err(anyhow!("Syntax error in {}", source_path.display()));
    }

    translate(language, &tree, source)
}

fn translate(language: Language, tree: &Tree, source: &str) -> Result<OutputAst> {
    translate_with_context(language, tree, source, &PythonContext::from_environment())
}

fn translate_with_context(
    language: Language,
    tree: &Tree,
    source: &str,
    context: &PythonContext,
) -> Result<OutputAst> {
    let config = DesugaringConfig::new()
        .add_phase("legacy AST", translation_rules())
        .with_output_node_types_yaml(OUTPUT_SCHEMA);
    Runner::from_config(language, &config)
        .map_err(anyhow::Error::msg)?
        .run_from_tree_with_ctx(tree, source.as_bytes(), context)
        .map_err(anyhow::Error::msg)
}

struct WireField {
    /// Index into the field-name table.
    field_id: usize,
    /// Whether the schema declares this field as multiple.
    multiple: bool,
    /// Output arena indexes of this field's children.
    children: Vec<usize>,
}

impl Serialize for WireField {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut tuple = serializer.serialize_tuple(3)?;
        tuple.serialize_element(&self.field_id)?;
        tuple.serialize_element(&self.multiple)?;
        tuple.serialize_element(&self.children)?;
        tuple.end()
    }
}

struct WireNode {
    /// Index into the node-kind table.
    kind_id: usize,
    /// Scalar content for leaf nodes.
    content: Option<String>,
    /// Whether this node has source-location metadata.
    has_location: bool,
    /// Zero-based start row.
    start_row: usize,
    /// Zero-based start column.
    start_column: usize,
    /// Zero-based end row.
    end_row: usize,
    /// Zero-based end column.
    end_column: usize,
    /// Populated structural fields.
    fields: Vec<WireField>,
}

impl Serialize for WireNode {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut tuple = serializer.serialize_tuple(8)?;
        tuple.serialize_element(&self.kind_id)?;
        tuple.serialize_element(&self.content)?;
        tuple.serialize_element(&self.has_location)?;
        tuple.serialize_element(&self.start_row)?;
        tuple.serialize_element(&self.start_column)?;
        tuple.serialize_element(&self.end_row)?;
        tuple.serialize_element(&self.end_column)?;
        tuple.serialize_element(&self.fields)?;
        tuple.end()
    }
}

struct UnicodeColumnOffsets {
    lines: Vec<Option<Vec<usize>>>,
}

impl UnicodeColumnOffsets {
    fn new(source: &str) -> Self {
        let lines = source
            .split('\n')
            .map(|line| {
                if line.is_ascii() {
                    return None;
                }
                let mut offsets = (0..=line.len()).collect::<Vec<_>>();
                let mut character_column = 0;
                for (byte_column, character) in line.char_indices() {
                    offsets[byte_column] = character_column;
                    character_column += 1;
                    offsets[byte_column + character.len_utf8()] = character_column;
                }
                Some(offsets)
            })
            .collect();
        Self { lines }
    }

    fn get(&self, row: usize, byte_column: usize) -> usize {
        self.lines
            .get(row)
            .and_then(Option::as_ref)
            .and_then(|offsets| offsets.get(byte_column))
            .copied()
            .unwrap_or(byte_column)
    }
}

pub(crate) fn write_json(ast: &OutputAst, source: &str, mut output: impl Write) -> Result<()> {
    let mut kind_ids = HashMap::new();
    let mut kinds = Vec::new();
    let mut field_ids = HashMap::new();
    let mut fields = Vec::new();
    let unicode_columns = UnicodeColumnOffsets::new(source);

    for (index, node) in ast.nodes().iter().enumerate() {
        if !kind_ids.contains_key(node.kind_name()) {
            kind_ids.insert(node.kind_name(), kinds.len());
            kinds.push(node.kind_name());
        }
        for (name, _children) in ast.field_entries(OutputId(index)) {
            if !field_ids.contains_key(name) {
                field_ids.insert(name, fields.len());
                fields.push(name);
            }
        }
    }

    let nodes = ast
        .nodes()
        .iter()
        .enumerate()
        .map(|(index, node)| {
            let id = OutputId(index);
            let start = node.start_position();
            let end = node.end_position();
            let node_fields = ast
                .field_entries(id)
                .into_iter()
                .filter(|(_name, children)| !children.is_empty())
                .map(|(name, children)| WireField {
                    field_id: field_ids[name],
                    multiple: ast.field_is_multiple(id, name).unwrap_or(false),
                    children: children
                        .iter()
                        .map(|child| {
                            assert!(
                                child.0 < index,
                                "output arena is not leaf-first: node {index} references {}",
                                child.0,
                            );
                            child.0
                        })
                        .collect(),
                })
                .collect();
            WireNode {
                kind_id: kind_ids[node.kind_name()],
                content: node.opt_string_content(),
                has_location: node.source_range().is_some(),
                start_row: start.row,
                start_column: unicode_columns.get(start.row, start.column),
                end_row: end.row,
                end_column: unicode_columns.get(end.row, end.column),
                fields: node_fields,
            }
        })
        .collect::<Vec<_>>();

    serde_json::to_writer(&mut output, &(1, ast.get_root().0, kinds, fields, nodes))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn translate_source(source: &str) -> OutputAst {
        translate_source_with_context(source, &PythonContext::default())
    }

    fn translate_source_with_context(source: &str, context: &PythonContext) -> OutputAst {
        // SAFETY: `tree_sitter_python` was generated by tree-sitter for this grammar.
        let language_fn = unsafe { LanguageFn::from_raw(tree_sitter_python) };
        let language = tree_sitter::Language::new(language_fn);
        let mut parser = Parser::new();
        parser.set_language(&language).unwrap();
        let tree = parser.parse(source, None).unwrap();
        translate_with_context(language, &tree, source, context).unwrap()
    }

    #[test]
    fn translates_simple_statements() {
        let ast = translate_source("pass\n42\n");
        let output = yeast::dump::dump_ast(&ast, ast.get_root(), "");
        assert!(output.contains("Module"));
        assert!(output.contains("Pass"));
        assert!(output.contains("number_literal \"42\""));
    }

    #[test]
    fn rejects_syntax_errors() {
        let error = parse(Path::new("test.py"), "(").unwrap_err();
        assert_eq!(error.to_string(), "Syntax error in test.py");
    }

    #[test]
    fn converts_byte_columns_to_unicode_columns() {
        let columns = UnicodeColumnOffsets::new("éx\nascii");
        assert_eq!(columns.get(0, 2), 1);
        assert_eq!(columns.get(0, 3), 2);
        assert_eq!(columns.get(1, 3), 3);
    }

    fn count_kind(ast: &OutputAst, kind: &str) -> usize {
        ast.nodes()
            .iter()
            .filter(|node| node.kind_name() == kind)
            .count()
    }

    #[test]
    fn recognizes_tuple_pattern_trailing_commas() {
        assert_eq!(
            count_kind(&translate_source("([a, b]) = values\n"), "Tuple"),
            0
        );
        assert_eq!(
            count_kind(&translate_source("(table[1, 2]) = value\n"), "Tuple"),
            1
        );
        assert_eq!(count_kind(&translate_source("(a,) = values\n"), "Tuple"), 1);
    }

    #[test]
    fn preserves_separate_comparison_operators() {
        let ast = translate_source("result = a is b not in c\n");
        assert_eq!(count_kind(&ast, "Is"), 1);
        assert_eq!(count_kind(&ast, "NotIn"), 1);
        assert_eq!(count_kind(&ast, "IsNot"), 0);

        let ast = translate_source("result = a is not b and c not in d\n");
        assert_eq!(count_kind(&ast, "IsNot"), 1);
        assert_eq!(count_kind(&ast, "NotIn"), 1);
    }

    #[test]
    fn parses_imports_from_syntax_tokens() {
        let ast = translate_source(
            "import pkg . sub\n\
             import pkg . sub as alias\n\
             from pkg . sub import name as alias\n\
             from pkg . sub import *\n\
             from . .pkg import value\n\
             from . .pkg import *\n",
        );
        let dump = yeast::dump::dump_ast(&ast, ast.get_root(), "");
        assert!(dump.contains("string_literal \"pkg.sub\""));
        assert!(dump.contains("integer_literal \"2\""));
        assert!(!dump.contains("pkg . sub"));
    }

    #[test]
    fn preserves_python_2_comprehension_iterables() {
        for source in [
            "[x for x in a, b]\n",
            "{x for x in a, b}\n",
            "(x for x in a, b)\n",
            "[x for x in values for y in a, b]\n",
        ] {
            assert_eq!(count_kind(&translate_source(source), "Tuple"), 1);
        }
        assert_eq!(
            count_kind(&translate_source("{x: y for x in a, b}\n"), "Tuple"),
            2
        );
    }

    #[test]
    fn preserves_exec_namespace_expressions() {
        assert_eq!(count_kind(&translate_source("exec \"pass\"\n"), "Call"), 0);
        assert_eq!(
            count_kind(
                &translate_source("exec \"pass\" in get_globals()\n"),
                "Call"
            ),
            1
        );
        assert_eq!(
            count_kind(
                &translate_source("exec \"pass\" in get_globals(), get_locals()\n"),
                "Call"
            ),
            2
        );
    }

    #[test]
    fn preserves_python_2_exception_bindings() {
        let context = PythonContext {
            is_python_2: true,
            ..PythonContext::default()
        };
        let source = "try:\n    pass\nexcept A, e:\n    pass\n";
        let ast = translate_source_with_context(source, &context);
        assert_eq!(count_kind(&ast, "Tuple"), 0);
        assert_eq!(count_kind(&ast, "Store"), 1);

        let source = "try:\n    pass\nexcept A, (x, y):\n    pass\n";
        let ast = translate_source_with_context(source, &context);
        assert_eq!(count_kind(&ast, "Tuple"), 1);
        assert_eq!(count_kind(&ast, "Store"), 3);

        let source = "try:\n    pass\nexcept A, e:\n    pass\n";
        let ast = translate_source(source);
        assert_eq!(count_kind(&ast, "Tuple"), 1);
        assert_eq!(count_kind(&ast, "Store"), 0);
    }
}
