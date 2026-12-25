import unified
import codeql.unified.internal.Builtins

query predicate identifier(Identifier node, string value) {
  node.fromSource() and value = node.getValue()
}

query predicate namedPattern(NamedPattern node, string value) {
  not isBuiltin(node) and value = node.getName()
}

private predicate isBuiltin(AstNode node) {
  node.getFile().getParentContainer() instanceof BuiltinsFolder
}

query predicate unsupported(UnsupportedNode node, string value) {
  not isBuiltin(node) and value = node.getValue()
}

query predicate unsupportedBuiltin(
  string file, int startLine, int startColumn, int endLine, int endColumn, string value
) {
  exists(UnsupportedNode node, Location loc |
    isBuiltin(node) and
    loc = node.getLocation() and
    // Keep builtin syntax coverage in the snapshot without recording the extractor's install path.
    file = node.getFile().getBaseName() and
    startLine = loc.getStartLine() and
    startColumn = loc.getStartColumn() and
    endLine = loc.getEndLine() and
    endColumn = loc.getEndColumn() and
    value = node.getValue()
  )
}

query predicate rawStringValue(StringLiteral e, string value) {
  e.fromSource() and value = e.getRawText()
}

query predicate exprStringValue(Expr e, string value) {
  e.fromSource() and value = e.getStringValue()
}

query predicate integerLiteral(IntLiteral e, string raw, string value) {
  e.getFile().getBaseName() = "numbers.swift" and
  raw = e.getRawText() and
  if exists(e.getValue()) then value = e.getValue() else value = "<no value>"
}

query predicate floatLiteral(FloatLiteral e, string raw, string value) {
  e.getFile().getBaseName() = "numbers.swift" and
  raw = e.getRawText() and
  value = e.getValue()
}

query predicate unexpectedUnaryTuple(TupleExpr tuple) { count(tuple.getAnElement()) = 1 }
