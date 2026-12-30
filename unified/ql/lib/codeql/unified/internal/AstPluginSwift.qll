overlay[local?]
module;

private import unified
private import AstPlugin

/**
 * Holds if a constructor declaration `cd` of a struct has a parameter for the
 * field `decl` at member index `i`, with name `name`. `hasDefault` indicates
 * whether the parameter has a default value.
 */
private predicate structHasParameterForField(
  ConstructorDeclaration cd, VariableDeclaration decl, int i, string name, boolean hasDefault
) {
  exists(ClassLikeDeclaration struct |
    struct.hasModifier("struct") and
    cd = struct.getAMember() and
    decl = struct.getMember(i) and
    not decl.hasModifier("static") and
    name = decl.getPattern().(Identifier).getValue()
  |
    // if `decl` has an initializer or `Optional` type then the parameter has a default value
    decl.hasModifier("var") and
    if
      exists(decl.getValue())
      or
      // we could make this more precise using static name binding, but for now we
      // use a simpler approach to avoid the dependency on static name binding
      decl.getType().(GenericTypeExpr).getBase().(Identifier).getValue() = "Optional"
    then hasDefault = true
    else hasDefault = false
    or
    decl.hasModifier("let") and
    not exists(decl.getValue()) and
    hasDefault = false
  )
}

private class AstPluginSwift extends AstPlugin {
  bindingset[f]
  override string getFunctionDeclarationKeyword(FunctionDeclaration f) {
    exists(f) and result = "func"
  }

  bindingset[c]
  override string getConstructorDeclarationKeyword(ConstructorDeclaration c) {
    c.hasModifier(result) and
    result = "convenience"
  }

  override string getClassLikeDeclarationKeyword(ClassLikeDeclaration cls) {
    cls.hasModifier(result) and
    result in ["class", "struct", "enum", "actor", "extension", "protocol"]
  }

  override string getVariableDeclarationKeyword(VariableDeclaration decl) {
    decl.hasModifier(result) and
    result in ["var", "let"]
  }

  override predicate implicitFunctionExprParamAccess(Identifier ident, int n) {
    // In Swift implicit function expression parameters are called "shorthand
    // argument names" and are denoted by `$` followed by a number:
    // https://docs.swift.org/latest/documentation/the-swift-programming-language/closures/#Shorthand-Argument-Names
    n = ident.getValue().regexpCapture("\\$([0-9]+)", 1).toInt()
  }

  bindingset[cd]
  override predicate defaultConstructorParameter(
    ConstructorDeclaration cd, int i, string name, boolean hasDefault
  ) {
    // Alternative declarations of the same field contribute one parameter, in
    // first declaration order. The argument can be omitted if any variant has a default.
    name =
      rank[i](int j, string s |
        structHasParameterForField(cd, _, j, s, _) and
        not exists(int earlier | earlier < j and structHasParameterForField(cd, _, earlier, s, _))
      |
        s order by j
      ) and
    if structHasParameterForField(cd, _, _, name, true)
    then hasDefault = true
    else hasDefault = false
  }

  bindingset[cd]
  override predicate defaultConstructorParameterType(ConstructorDeclaration cd, int i, AstNode type) {
    exists(VariableDeclaration decl, string name |
      this.defaultConstructorParameter(cd, i, name, _) and
      structHasParameterForField(cd, decl, _, name, _) and
      type = decl.getType()
    )
  }
}
