# YEAST — YEAST Elaborates Abstract Syntax Trees

YEAST is a framework for transforming tree-sitter parse trees before they are
extracted into a CodeQL database. It sits between the tree-sitter parser and
the TRAP extractor, rewriting parts of the AST according to declarative rules.

## Motivation

Tree-sitter grammars describe the **concrete syntax** of a language — every
keyword, operator, and punctuation token appears in the parse tree. CodeQL
analyses often prefer a **simplified abstract syntax** where syntactic sugar
has been removed. YEAST bridges this gap by desugaring the tree-sitter output
into a cleaner form before extraction.

For example, Ruby's `for x in list do ... end` is syntactic sugar for
`list.each { |x| ... }`. A YEAST rule can rewrite the former into the latter
so that CodeQL queries only need to reason about the `.each` form.

## Architecture

```
     Source code
         │
         ▼
  ┌──────────────┐
  │  tree-sitter │  Parse source into a concrete syntax tree
  │    parser    │
  └──────┬───────┘
         │ tree_sitter::Tree
         ▼
  ┌──────────────┐
  │    YEAST     │  Apply desugaring rules, producing a new AST
  │   Runner     │
  └──────┬───────┘
         │ yeast::Ast
         ▼
  ┌──────────────┐
  │    TRAP      │  Walk the (possibly rewritten) AST and emit TRAP tuples
  │  extractor   │
  └──────────────┘
```

The entry point is `extract()` in the shared tree-sitter extractor. When
called with a non-empty `rules` vector, the parsed tree is run through the
YEAST `Runner` before TRAP extraction; with an empty `rules` vector the
tree is extracted unchanged.

## How desugaring works

A YEAST `Rule` has two parts:

1. A **query** that matches nodes in the AST using a tree-sitter-inspired
   pattern language.
2. A **transform** that produces replacement nodes from the match captures.

The `Runner` translates the root with the first matching rule. Before the
rule's transform runs, captured input nodes are recursively translated with
the same rules. Every visited input node must match a rule; a missing match is
an error.

A rule can replace one node with zero nodes (deletion), one node (rewriting),
or multiple nodes (expansion).

A rule's output is final for the current phase: it is not matched or traversed
again. This allows rule queries to describe the input schema while transforms
build nodes from a different output schema. Use another named phase when the
output of one exhaustive translation must become the input to another.

### Translating with Rust patterns

Instead of a list of rules, `DesugaringConfig::from_fn` accepts a function
that translates one input ID into zero or more output IDs. The Unified Swift
extractor matches views of its input arena and constructs output nodes with
Rust structs, both generated from the respective schemas:

```rust
yeast::node_views!(syntax, "swift_node_types.yml");
yeast::node_structs!(out, "ast_types.yml");
use yeast::build::BuildNode;

// Inside the translation function:
match syntax::view(ctx.ast(), id) {
    syntax::Node::IntegerLiteralExpr(_) => out::IntLiteral(ctx.leaf(id)).build(ctx),
    syntax::Node::DictionaryElement(pair) if let (Some(key), Some(value)) = (pair.key, pair.value) =>
        ctx.translate_one(out::KeyValuePair { key, value }),
    // ...
}
```

In a view, lists borrow slices and single-child fields return `Option` because
parser recovery can omit even required syntax. Each enum variant wraps a named
struct. When looking for just one kind, `view.as_dictionary_element()` returns
the same struct as an `Option`, so you can use `?` instead of a nested match.

To match a parent and its immediate children together, use
`view(id).map(|child| (child, view(child)))`, where `view` looks up an ID in the
arena. For example, `accessor_block: Some((id, AccessorBlock(block)))` binds both
the child's ID and its typed fields. Mapping is shallow: it visits each present
child and collects repeated fields into vectors. If only one field needs a
lookup, map just that field instead, e.g. `decl.body.map(|id| (id, view(id)))`.

Output structs instead enforce
the declared shape: a required child is an ID, an optional child is `Option<I>`,
and a list is `Vec<I>`. A struct with children also has a shallow `.map(f)` for
remapping its IDs before building. It does not recursively translate them.

Use `.build(ctx)` when all children are already output IDs. Alternatively,
pass the struct to `ctx.translate_one`: the `Translatable` trait recurses on
input IDs and nested output structs, and reuses existing output IDs unchanged.
List fields splice all child results in order; required and optional fields
check for exactly one or at most one result, respectively. Use `out::UnifiedNode<I>`
when a value can be any of the generated structs, for example a list of
different kinds of pending output nodes.

## Query language

Queries use a syntax inspired by
[tree-sitter queries](https://tree-sitter.github.io/tree-sitter/using-parsers/queries/index.html),
written inside the `yeast::query!()` proc macro.

### Node patterns

```rust
// Match any named node
(_)

// Match a node of a specific kind
(assignment)

// Match an unnamed token by its text
("end")
```

### Fields

```rust
// Match a node with specific fields
(assignment
    left: (identifier) @lhs
    right: (_) @rhs
)
```

Fields are matched by name. Unmentioned fields are ignored — the pattern
`(assignment left: (_) @x)` matches any `assignment` node regardless of
what's in `right`.

### Captures

Captures bind matched nodes to names for use in the transform. A capture
`@name` always follows the pattern it captures:

```rust
(identifier) @name          // capture an identifier node
(_) @value                  // capture any named node
(identifier)* @items        // capture each repeated match
("=") @op                   // capture an unnamed token by its text
"=" @op                     // shorthand for the line above
_ @anything                 // capture any node, named or unnamed
```

### `query_match!` schema namespaces

Instantiate a matcher namespace for each AST schema being queried:

```rust
yeast::query_match_schema! {
    swift_input,
    "swift_node_types.yml",
}

yeast::query_match_schema! {
    swift_output,
    "ast_types.yml",
}

use swift_input::{query_match, query_match_with_context};
use swift_output::{query_match as output_query_match, SCHEMA as OUTPUT_SCHEMA};
```

Use `query_match!` when matching a query imperatively and consuming its
captures immediately:

```rust
let result = query_match!(
    node,
    (assignment
        left: (_) @left
        type: _? @annotation
        right: (_) @right)
    => {
        (left, annotation, right)
    },
    (call function: (_) @function)
    => {
        (function, None, function)
    },
);
```

Query arms are tried in order. The result is the expression from the first
matching arm, and the macro panics when none match. Add a catch-all arm such as
`_ => { None }` when an unmatched node is expected. Captures are bound as raw
input ids: a required capture is an `Id`, an optional capture is an
`Option<Id>`, and a repeated capture is a `Vec<Id>`. Like `tree!` and `trees!`,
`query_match!` uses the ambient `BuildCtx` binding named `ctx`.

An arm may include a rule-style `where` guard:

```rust
query_match!(
    node,
    (tuple element: _* @elements)
    where elements.is_empty()
    => {
        // ...
    },
);
```

The guard receives raw captures, the input AST as `ast`, and the user context
as read-only `ctx`. Guard bindings are independent of body bindings, so the
guard may consume a repeated capture without affecting the body's `Vec<Id>`.
A false guard continues with the next arm.

Passing an `OutputId` makes `query_match!` match against the current output
tree. Its captures are then raw `OutputId` values, and `ast` in a guard refers
to the output AST. The output-tree borrow used for matching and guard evaluation
ends before the body runs, so the body may construct or mutate output nodes.

Each namespace exports a `query_match!` macro alongside its `SCHEMA` constant.
The node ID selects the input or output tree. Aliasing allows both macros to be
used together without repeating the paths:

```rust
query_match!(node, (identifier) => { node });
output_query_match!(output_node, (Name) => { output_node });
```

Each generated namespace exposes its schema as the `SCHEMA` constant. Multiple
schema namespaces may coexist in one crate. `rules!` continues to specify both
of its schema paths explicitly.

The default matcher infers the hygiene of the ambient `ctx` binding from the
matched node expression. A macro that forwards that expression must use
`query_match_with_context!` to pass its local context explicitly. Otherwise the
generated code may fail to resolve `ctx`, or silently use an unrelated `ctx`
from the scope where the node expression originated:

```rust
macro_rules! match_node {
    ($node:expr, $context:expr) => {{
        let ctx = $context;
        query_match_with_context!(
            ctx,
            $node,
            (identifier) => { $node },
        )
    }};
}
```

### Named vs unnamed children

The two wildcard forms `(_)` and bare `_` differ:

- `(_)` matches only **named** nodes. When used as a positional pattern,
  unnamed children (keywords, operators, punctuation) are skipped over.
- Bare `_` matches **any** node, named or unnamed, taking whatever is next
  in the child list.

Bare child patterns are matched **forward-scan**: each pattern advances
through the iterator until it finds a child that matches, skipping
non-matching children along the way. So `(foo ("baz"))` against a `foo`
whose children are `[bar, baz]` succeeds — the matcher scans past `bar`
and matches `baz`. The iterator advances as it goes, so subsequent
patterns can never match children that appear earlier in source order
than already-matched ones.

For named-only patterns (`(_)`, `(some_kind ...)`), the scan additionally
skips past unnamed tokens without trying to match them, since they can
never match anyway.

Anchors (`.`) for forcing immediate adjacency, like in tree-sitter
queries, are not supported.

```rust
(for
    pattern: (_) @pat             // named field, captures any named node
    value: (in (_) @val)          // "in" wrapper is a named node here
    body: (do (_)* @body)         // "do" and "end" tokens skipped by (_)
)
```

### Repetitions

```rust
(_)*                   // zero or more
(_)+                   // one or more
(_)?                   // zero or one
(identifier)* @names   // capture each repeated match
"+"* @operators        // repeat and capture an unnamed token
```

When a parenthesized query starts with a node-kind identifier, it is always
parsed as that node pattern, and every remaining token must belong to that
node's fields or children. Otherwise, two or more sibling patterns form a
sequence. A sequence may be repeated, but it cannot itself be captured because
the sequence does not correspond to one AST node:

```rust
((identifier) @items (integer) @items)*  // explicit flattened captures
((identifier) (integer))* @items         // error: sequence capture
```

Literal- and wildcard-led sequences are valid and unambiguous because neither
can introduce node fields:

```rust
("+" ",")*  // repeat a two-token sequence
(_ ",")*    // repeat a wildcard followed by a comma
```

Single-pattern and empty query groups are rejected as redundant or meaningless.
This does not affect the empty output template `()`, which intentionally means
“emit no replacement nodes.”

## Template language

Templates construct new AST nodes using the `tree!` and `trees!` macros.
All children in a template must be in named fields — output AST nodes are
always fully fielded.

Declare the output schema and import its builders:

```rust
yeast::tree_schema! {
    swift_tree,
    "ast_types.yml",
}

use swift_tree::{
    tree, tree_with_context, trees, trees_with_context, SCHEMA as OUTPUT_SCHEMA,
};
```

The generated namespace exposes the schema contents as `SCHEMA` for runtime
configuration.

The default builders infer the hygiene of the ambient `ctx` binding from the
template tokens. A macro that forwards any of those tokens must use
`tree_with_context!` or `trees_with_context!` to pass its local context
explicitly. Otherwise the generated code may fail to resolve `ctx`, or silently
use an unrelated `ctx` from the scope where the forwarded tokens originated:

```rust
macro_rules! build_kind {
    ($kind:ident, $context:expr) => {{
        let mut ctx = $context;
        tree_with_context!(ctx, ($kind "generated"))
    }};
}
```

The macros use a `BuildCtx` binding named `ctx` from the surrounding scope.
`rule!` provides this binding automatically; standalone uses must create it:

```rust
// Inside rule! — ctx is provided automatically, captures are Rust variables
yeast::rule!(
    (assignment left: (_) @left right: (_) @right)
    =>
    (assignment left: {right} right: {left})
);

// Standalone — create a binding named ctx
let mut user_ctx = ();
let mut ctx = BuildCtx::new(ast, &captures, &mut user_ctx);
let id = tree!(
    (assignment
        left: {ctx.capture("lhs")}
        right: {ctx.capture("rhs")}
    )
);
```

### `tree!` — build a single node

`tree!(...)` returns a single node `Id`:

```rust
tree!(
    (assignment
        left: {ctx.capture("lhs")}
        right: {ctx.capture("rhs")}
    )
)
```

### `trees!` — build multiple nodes

`trees!(...)` returns `Vec<Id>`:

```rust
trees!(
    (assignment left: {tmp} right: {right})
    {body}
)
```

### Literal nodes

`(kind "text")` creates a leaf node with fixed text content:

```rust
(identifier "each")          // an identifier node whose text is "each"
```

### Computed literals

`(kind #{expr})` creates a leaf node whose content is `expr.to_string()`:

```rust
(integer #{i})               // an integer node with the value of i
(identifier #{name})         // an identifier from a Rust variable
```

### Source locations

Captured nodes keep the locations assigned by their own translations. New
nodes in an output template derive their locations from their children. A
source-less nested node receives an empty location at the start of the matched
input node. After the transform completes, the full matched range is added only
to locally-created nodes returned as rule results:

```rust
rule!(
    (wrapper child: (_) @child)
    =>
    (outer nested: (inner value: {child}))
)
```

Here `inner` derives its range from `child`, while the returned `outer` node
also includes the full `wrapper` range. A nested node with no located children
would instead receive an empty range at the start of `wrapper`. This lets
replacement roots include elided keywords or delimiters without assigning the
same broad range to every synthetic descendant. A transform that simply
returns a translated capture does not widen that capture to the wrapper's
range.

The special `location` field overrides the location of the node on which it
appears. Its value must be a Rust block and uses the same node-splicing rules
as an ordinary field block, but is metadata and is not added to the output AST:

```rust
rule!(
    (wrapper
        first: (_) @first
        second: (_) @second
        child: (_) @child)
    =>
    (synthetic_node
        child: {child}
        location: {[first, second]})
)
```

If a `location` value yields several nodes, their locations are combined into
the smallest range containing all of them. Multiple `location` fields on the
same node are combined in the same way. The field can also be used on literal
leaf nodes:

```rust
(identifier "synthetic" location: {source_node})
```

The block may also yield a `Range` or `Option<Range>` directly, allowing an
exact or computed source range:

```rust
(identifier "synthetic"
    location: {ctx.source_range(source_node).map(|range| range.empty_at_end())})
```

The override applies only to the node carrying the `location` field; nested
nodes still derive their locations normally.

As an exception to the Rust-block requirement above, use `location: none` for a
synthetic node that intentionally has no source location. The field-combination
rules above apply only to block-valued fields: `location: none` cannot be
combined with any other `location` field on the same node. A locationless node
does not contribute to its parent's derived range, and a returned rule result
marked this way does not inherit the matched input range:

```rust
(metadata_node location: none)
```

For input fields whose leading or trailing syntax should never belong to rule
results, configure them once with
`DesugaringConfig::with_ignored_location_fields(...)`. For example, ignoring
`trailingComma` retains the rest of each matched list element without requiring
every rule to capture or handle the comma.

For literals, `ctx.literal_at_start_of(...)` creates an empty range at another
node's start.

For reviewing locations, `DumpOptions::show_abridged_source` prints each node's
source range with every direct child replaced by its field name in Unicode
angle brackets. This keeps delimiters and other parent-owned syntax visible
without repeating entire subtrees:

```text
return_expr source="return ⟨value⟩"
  value:
    call_expr source="⟨callee⟩(⟨argument⟩)"
```

Children outside the node's source range retain their own locations and are
annotated where they are printed rather than being treated as errors:

```text
accessor_declaration source="⟨accessor_kind⟩"
  name_node: identifier "value" source="value" (external)
```

Node and child ranges are still validated against the source text and UTF-8
boundaries.

### Template choices (`[]`)

Brackets contain one or more ordered template alternatives. For each
alternative, Yeast evaluates its optional `if {guard}` and preflights every
`#{expr}` beneath it. If the guard is false or an interpolation produces
`None`, that alternative is skipped without constructing any of its template
nodes. The first alternative that can be constructed is emitted:

```rust
rule!((breakStmt label: _? @lbl) => (break_expr label: [(identifier #{lbl})]))
```

Here an optional capture is being wrapped in a leaf. A multi-way choice can
provide a fallback, and alternatives can have explicit guards:

```rust
(import_declaration
    pattern: [
        (identifier #{last}) if { kind.is_some() }
        (bulk_importing_pattern)
    ])
```

A choice may contain any nonzero number of alternatives. A single-alternative
choice expresses an optional tree. Nested choices handle their own
dependencies, so an inner absent value need not discard the outer node:

```rust
// If `name` is absent, `pattern` is left unset — but `type` is still set.
(parameter
    pattern: [
        (name_pattern identifier: [(identifier #{name})])
    ]
    type: {ty})
```

Only `#{expr}` propagates absence, because it supplies a node's *content*: with
no value there is no leaf to build. A `{expr}` splice supplies *children*, where
yielding nothing already leaves the field unset (see below). How many children
a `{expr}` contributes is a property of the expression rather than of the
template syntax.

Outside a choice, interpolating an `Option` with `#{expr}` remains a compile
error. That is deliberate: it keeps the choice between rejecting an
alternative and unwrapping the value explicit at every interpolation.

Choice dependencies are evaluated before construction begins. A rejected
alternative therefore leaves no partially constructed template nodes in the
AST. Guards and dependencies are evaluated once, in source order. A nested
choice is a separate dependency boundary.

### Embedded Rust expressions

`{expr}` embeds a Rust expression whose value is appended to the
enclosing field (or to the rule body's id list). Dispatch happens via
the [`IntoFieldIds`] trait, which is implemented for:

- `OutputId` — appends the output node directly.
- `Id` — recursively translates the input node before appending its results.
- Any `IntoIterator` of either type — appends or translates every yielded id
  (covering `Vec`, `Option`, iterator chains, etc.).

So the same `{expr}` syntax handles single ids, splices, and zero-or-many
options uniformly:

```rust
(assignment
    left: {some_node_id}       // a single Id
    right: {rhs}               // a captured value (inside rule!)
)

trees!(
    (assignment left: {tmp} right: {right})
    {extra_nodes}              // splices a Vec<Id>
)
```

Because an `Option<Id>` splices as zero or one id, `field: {opt}` already
leaves the field unset when `opt` is `None`. Use a
[single-alternative template choice](#template-choices-) instead when the
optional value has to be *wrapped* in a node first, so that there is nothing
to wrap when it is absent.

The contents of `{…}` are treated as a Rust block, so multi-statement
expressions (with `let` bindings) work too:

```rust
(assignment
    left: {tmp}
    right: {
        let lit = ctx.literal("integer", "0");
        tree!((binary_expr op: (operator "+") left: {tmp} right: {lit}))
    })
```

Inside `rule!`, captures are Rust variables — `{name}` works for
single, optional, and repeated captures alike:

```rust
rule!(
    (assignment left: @lhs right: _* @parts)
    =>
    (assignment left: {lhs} right: (block stmt: {parts}))
)
```

### Capture translation

Every capture binds the original input-schema `Id`. Captures are recursively
translated when returned from a transform or structurally interpolated into an
output template. This allows each interpolation to apply its own user context.

Imperative transforms can inspect a capture before translating it or call
`ctx.translate(...)` explicitly:

```rust
yeast::rule!(
    (assignment left: (_) @lhs right: (_) @rhs)
    =>
    call {
        let text = ctx.source_text(lhs);
        tree!((call
            method: (identifier #{text.as_str()})
            receiver: {rhs}))
    }
);
```

## The `rule!` macro

`rule!` combines a query and a transform into a single declaration.
There are two transform forms, each suited to a different level of
rule complexity:

```rust
// 1. Template form — a tree literal describing the output.
yeast::rule!(
    (query_pattern field: (_) @capture)
    =>
    (output_template field: {capture})
)

// 2. Annotation form — a Rust block body preceded by the output kind.
yeast::rule!(
    (query_pattern child: (_)+ @children)
    =>
    output_kind* {
        // arbitrary Rust; must evaluate to a value compatible with the
        // declared multiplicity (see below).
        let mut result = Vec::new();
        for child in children {
            result.extend(ctx.translate(child));
        }
        result
    }
)
```

### Guards

A rule may include a Rust guard between its query and `=>`. The guard runs
after the query matches and before the transform. If it returns `false`, the
rule is treated as a non-match and the driver tries the next rule.
Omitting the guard is equivalent to writing `where true`:

```rust
rule!(
    (tupleExpr
        elements: (labeledExpr
            label: _? @label
            expression: @inner)
        elements: _* @rest)
    where label.is_none() && rest.is_empty()
    =>
    expr { inner }
)
```

Every capture is a raw input-schema id in both the guard and transform. In this
example `label` and `rest` are empty whenever the guard succeeds, so only
`inner` is translated when the transform returns it.

Guards receive the user context as read-only `ctx` and the raw AST as `ast`.
The transform receives a private clone of the context after the guard succeeds:

```rust
rule!(
    (tupleExpr elements: _* @elements)
    where ctx.in_pattern
        && elements
            .first()
            .and_then(|element| ast.get_node(*element))
            .is_some()
    =>
    (tuple_pattern element: {elements})
)
```

### Annotation form

Rules that need imperative logic — mutating [`BuildCtx`] state per
iteration, computing intermediate values, or looping over captures —
use the annotation form. It has three shapes distinguished by a suffix
on the output-kind identifier:

| Syntax             | Body must evaluate to              | Meaning                                                 |
| ------------------ | ---------------------------------- | ------------------------------------------------------- |
| `=> kind { ... }`  | a single node id of `kind`         | Emit exactly one node.                                  |
| `=> kind? { ... }` | an `Option` of a node id of `kind` | Emit 0 or 1 nodes (`None`/`Some`).                      |
| `=> kind* { ... }` | an iterable of node ids of `kind`  | Emit 0+ nodes; flattens into the enclosing splice slot. |

The suffix mirrors the `?` / `*` markers used elsewhere in the schema
DSL (see [`ast_types.yml`](../../../unified/extractor/ast_types.yml)):
bare identifier = required single, `?` = optional single, `*` =
repeated.

The annotation names the schema kind of the output, giving the macro
enough information for future static analysis (e.g. computing the
static output type of translated captures at their consumer sites).

**Bare `=> { ... }` block bodies are rejected** — every Rust-block body
must carry an annotation, so the output kind is always visible without
having to inspect the block's expression.

### Choosing between the forms

Prefer the simplest form that fits:

- If the whole transform is a tree literal, use the **template form**.
- If the transform needs Rust logic (loops, `let` bindings, calls to
  `ctx.translate`, etc.), use the **annotation form**.

## Integration with the extractor

A YEAST translation pass is configured with a [`DesugaringConfig`], which
carries one or more named [`Phase`]s of exhaustive rules and an optional
output node-types schema (in YAML format). Each phase translates the previous
phase's root before the next phase starts; only the current phase's rules are
considered during that translation. Attach the config to a language spec to
enable rewriting:

```rust
let desugar = yeast::DesugaringConfig::new()
    .add_phase("normalize", normalization_rules())
    .add_phase("translate", translation_rules())
    .with_output_node_types_yaml(include_str!("output-node-types.yml"));

let lang = simple::LanguageSpec {
    prefix: "ruby",
    ts_language: tree_sitter_ruby::LANGUAGE.into(),
    node_types: tree_sitter_ruby::NODE_TYPES,
    desugar: Some(desugar),
    file_globs: vec!["*.rb".into()],
};
```

A single-phase config is just `.add_phase(...)` called once. Phase names
appear in error messages so you can tell which phase failed.

Every phase uses one-shot translation: each visited input node is processed by
the first matching rule, captured nodes are recursively translated, and the
phase errors if no rule matches. Output nodes are not reprocessed in the same
phase.

The same YAML node-types is used for both the runtime yeast `Schema` (so
rules can refer to output-only kinds and fields) and TRAP validation (it
is converted to JSON internally).

For the dbscheme/QL code generator, set `Language::desugar` to a
`DesugaringConfig` carrying the same YAML; the generator converts it to
JSON for downstream code generation. The `phases` field of the config is
unused at code-generation time.

## The `rules!` macro

The [`rules!`] macro bundles a list of rewrite rules with the input and
output node-types schema paths. It's a drop-in replacement for the
hand-written `vec![rule!(...), rule!(...), ...]` form and accepts a
slightly looser syntax: bare rule bodies don't need an explicit
`rule!(...)` wrapper.

```rust
let translation_rules: Vec<yeast::Rule> = yeast::rules! {
    input: "tree-sitter-swift/node-types.yml",
    output: "ast_types.yml",
    [
        (simple_identifier) @name
        =>
        (name_expr identifier: (identifier #{name})),

        (integer_literal) @lit
        =>
        (int_literal #{lit}),
    ]
};
```

Each comma-separated item in the bracketed list may be:

- A **bare rule body** `(query) => (template)` — no `rule!(...)` wrapper.
- An explicit `rule!(...)` invocation.
- Any other expression returning a `Rule` (helper functions, etc.).

Schema paths are resolved relative to the consuming crate's
`CARGO_MANIFEST_DIR` (the same convention `include_str!` uses for
relative paths). The resolved paths are emitted as `include_str!`
references in the expansion so the consuming crate's incremental cache
invalidates when a schema YAML changes — laying the groundwork for
schema-aware compile-time checks on the rule bodies.

The `Vec<Rule>` produced by `rules!` flows into `add_phase` exactly as
before.