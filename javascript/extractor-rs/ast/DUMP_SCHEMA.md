# AST dump schema

A canonical JSON rendering of one parse result, emitted by two independent dumpers so that their output can
be compared byte for byte:

- the Rust dumper in this crate (`codeql_js_ast::dump::to_json`, used only by tests), and
- a Java reflection dumper that walked the objects of the Java extractor
  (`com.semmle.js.parser.JSParser.Result` and everything reachable from it). It is not in the
  repository; its output is checked in as frozen expected results (`parser/tests/jcorn/expected*.jsonl`,
  `ts/tests/convert/*.json`), and a deliberate change to the AST updates them by hand.

The schema is defined in terms of the Java classes and their **declared instance fields**, so the Java dumper
could be written generically with reflection. The Rust dumper reproduces the same names and values.

## Document

One JSON object, written without any whitespace, with these keys in this order:

```
{"source":<string>,"ast":<node>|null,"tokens":[<token>...],"comments":[<comment>...],"errors":[<error>...]}
```

- `source`: `Result.getSource()`.
- `ast`: `Result.getAST()` (`null` if parsing failed).
- `tokens`, `comments`, `errors`: the lists of the result, in list order.

The same rules apply to sub-results that are not a `JSParser.Result` (for example a TypeScript parse result):
dump whatever the producer returns as `source`, AST root, tokens, comments and errors.

## Values

Every Java value is rendered by its runtime type:

| Java value | JSON |
|---|---|
| `null` | `null` |
| `boolean` / `Boolean` field | `true` / `false` |
| `int` field | number, e.g. `-1` |
| `String` | string (see "Strings") |
| `List` | array of the rendered elements (elements may be `null`); a `null` list is rendered as `[]` (the Rust model has no null lists, and no consumer distinguishes them) |
| `com.semmle.util.data.IntList` | array of numbers |
| Java `enum` constant | its `name()` as a string, e.g. `"INIT"`, `"BLOCK"`, `"NAME"`, `"DEFER"` |
| `com.semmle.jcorn.TokenType` (not an enum) | its `label` as a string, e.g. `"num"`, `"jsxText"` |
| `Position` | `[line,column,offset]` |
| `SourceLocation` | `{"start":<position>,"end":<position>\|null,"source":<string>\|null}` |
| an `INode` | a node object (see "Nodes") |
| `AClass`, `AFunction` (non-node helpers) | `{"$class":"AFunction",<fields>}`, fields as for nodes; no identity |
| a field of static type `Object` (`Literal.value`, `TemplateElement.cooked`) | tagged value, see below |

Tagged values make the runtime type of `Object` fields visible:

| Runtime type | JSON |
|---|---|
| `null` | `null` |
| `Boolean` | `{"Boolean":true}` |
| `Integer` | `{"Integer":42}` |
| `Long` | `{"Long":"42"}` (decimal string, avoids JSON number precision loss) |
| `Double` | `{"Double":"3ff8000000000000"}`: `Double.doubleToLongBits` (NaN canonicalised) as 16 lowercase hex digits |
| `java.math.BigInteger` | `{"BigInteger":"123"}` (decimal string) |
| `String` | `{"String":"abc"}` |

`Integer` and `BigInteger` do not currently occur (jcorn produces `Double`, normalised to `Long` by the
`Literal` constructor, and the TypeScript converter uses `String` for bigint values); they are listed so that
the Java dumper never has to fail on them. Any other runtime type is an error in both dumpers.

## Strings

Strings are JSON strings over the Java UTF-16 code units: `"` becomes `\"`, `\` becomes `\\`, every code unit in
`0x20..=0x7E` other than these two is written as is, and every other code unit (control characters, all
non-ASCII characters, each half of a surrogate pair, lone surrogates) is written as `\u` followed by four
lowercase hex digits. Rust strings are rendered via their UTF-16 encoding, which yields the same text; values
that may hold lone surrogates in Java are stored as UTF-16 in Rust where the AST model allows it.

## Nodes

An `INode` that is dumped for the first time is rendered as

```
{"$class":<simple class name>,"$type":<getType()>[,"$id":<n>],"loc":<loc>,<field>:<value>,...}
```

- `$class`: `getClass().getSimpleName()`, e.g. `"JSXIdentifier"`.
- `$type`: `Node.getType()`. It differs from `$class` for `JSXIdentifier` (`"Identifier"`) and `JSXThisExpr`
  (`"ThisExpression"`).
- `$id`: present only on node objects that are reachable more than once from the root (Java object identity,
  `==`, counting every reference from a field or list element of a reachable node or of an `AClass`/
  `AFunction` inside one). These shared nodes are numbered 0, 1, 2, … in the order in which they are first
  rendered while writing the document front to back (depth-first, pre-order, in key order); every later
  occurrence is rendered as `{"$ref":<n>}`. Unshared nodes carry no number, so a structural difference does
  not renumber the rest of the document. Only `INode`s have identity; `AClass`, `AFunction`, locations,
  positions and lists are always rendered in full where they occur, even when Java shares them.
- `loc`: `SourceElement.loc` (always present for nodes).
- The remaining keys are all declared non-static instance fields of the class and its superclasses up to
  `Node`, keyed by Java field name and sorted by `String.compareTo`, except:
  - `Node.type` (rendered as `$type`) and `SourceElement.loc` (rendered as `loc`);
  - the TypeScript symbol/type-id fields, which are never set because the extractor runs no type checker
    (the Rust AST does not model them). The Java dumper checked that each was `-1` and failed otherwise, so
    that the omission could not hide a difference:

    | Class | Omitted fields |
    |---|---|
    | `Expression`, `TypeExpression` | `staticTypeId` |
    | `Program` | `symbolId` |
    | `Identifier`, `ImportDeclaration`, `MemberExpression`, `NamespaceDeclaration`, `ExternalModuleDeclaration`, `ExternalModuleReference` | `symbol` |
    | `AFunctionExpression` | `symbol`, `declaredSignature` |
    | `FunctionDeclaration` | `symbol`, `staticType`, `declaredSignature` |
    | `InvokeExpression` | `symbol`, `resolvedSignatureId`, `overloadIndex` |
    | `AClass`, `EnumDeclaration`, `EnumMember`, `InterfaceDeclaration`, `TypeAliasDeclaration` | `typeSymbol` |

  Field names are unique within each class hierarchy once `Node.type` is excluded (`PredicateTypeExpr.type`
  is an ordinary field holding a node); a dumper that finds a duplicate must fail.

The same field rules (all declared non-static fields, sorted, the table above applied) hold for `AClass` and
`AFunction`.

## Tokens, comments and errors

```
<token>   = {"loc":<loc>,"type":<Token.Type name>,"value":<string>|null}
<comment> = {"loc":<loc>,"kind":<Comment.Kind name>,"text":<string>}
<error>   = {"message":<getMessage()>,"position":<position>}
```

`Token.value` and `Comment.text` are the respective fields; `<error>` is a `com.semmle.js.parser.ParseError`.

## Example

`x = {a}` parsed by jcorn renders `ast.body[0].expression.right.properties[0]` (a shorthand property, whose
`key` and `rawValue` are the same object and whose `value` is a copy) as

```
{"$class":"Property","$type":"Property","loc":{"start":[1,5,5],"end":[1,6,6],"source":"a"},
 "computed":false,"decorators":[],"defaultValue":null,
 "key":{"$class":"Identifier","$type":"Identifier","$id":0,"loc":{...},"name":"a"},
 "kind":"INIT","method":false,"rawValue":{"$ref":0},
 "value":{"$class":"Identifier","$type":"Identifier","loc":{...},"name":"a"}}
```

(wrapped here for readability; the dump itself has no whitespace).
