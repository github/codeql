/**
 * Matches call signatures and maps raw argument indices to parameter slots.
 *
 * This module uses declaration shape only, never inferred argument types. Matching
 * is deliberately a filter on an already discovered call/target pair.
 */

private import unified
private import codeql.unified.internal.ParameterEx
private import Type as T
private import TypeInference as TI
private import TypeMention
private import TypeInferencePluginSwift

/** Holds if `p` is an explicit parameter of `target`, at its inference slot. */
predicate parameterSlot(Callable target, int slot, ParameterEx p) {
  p.asParameter() = target.getParameter(slot - 1)
  or
  exists(string name |
    p.isDefaultConstructorParameter(target, slot, name) and
    // Conditional declarations of the same field represent one constructor argument.
    not exists(ParameterEx other, int earlier |
      other.isDefaultConstructorParameter(target, earlier, name) and earlier < slot
    ) and
    // Prefer an optional slot if any conditional declaration supplies a default.
    (
      p.hasDefault()
      or
      not exists(ParameterEx other |
        other.isDefaultConstructorParameter(target, slot, name) and other.hasDefault()
      )
    )
  )
}

private string argumentLabel(Argument arg) {
  result = arg.getName()
  or
  not exists(arg.getName()) and
  if arg.isTrailingClosure() then result = "~" else result = "_"
}

private string callSignature(CallExpr call) {
  result =
    concat(Argument arg, int index |
      arg = call.getArgument(index)
    |
      argumentLabel(arg) + ":" + index + ";" order by index
    )
}

private string callSignature(CallExpr call, Callable target) {
  target instanceof SetterMethodDeclaration and
  result = callSignature(call) + "#newValue:" + call.getNumberOfArguments() + ";"
  or
  not target instanceof SetterMethodDeclaration and
  result = callSignature(call)
}

private predicate mayAcceptTrailingClosureAt(TypeMention mention, TI::TypePath path) {
  exists(T::Type t | t = mention.getTypeAt(path) |
    t instanceof FunctionType
    or
    t instanceof T::TypeParameter
    or
    t instanceof T::UnknownType
    or
    t instanceof OptionalType and
    mayAcceptTrailingClosureAt(mention,
      path.append(TI::TypePath::singleton(t.getPositionalTypeParameter(0))))
  )
}

private predicate mayAcceptTrailingClosure(ParameterEx p) {
  mayAcceptTrailingClosureAt(p.getType(), TI::TypePath::nil())
  or
  not exists(p.getType())
}

private string parameterLabel(ParameterEx p) {
  result = p.getExternalName()
  or
  not exists(p.getExternalName()) and result = "_"
}

bindingset[index]
private string parameterPart(ParameterEx p, string index) {
  exists(string label |
    label = parameterLabel(p).regexpReplaceAll("[\\\\.^$|?*+()\\[\\]{}]", "\\\\$0")
  |
    if mayAcceptTrailingClosure(p)
    then result = "(?:" + label + "|~):(" + index + ");"
    else result = label + ":(" + index + ");"
  )
}

/**
 * Gets a regexp with one capture group per parameter, containing the raw
 * argument index. A nonnegative `argument` forces `slot` to consume that index.
 */
bindingset[slot, argument]
private string parameterRegexp(Callable target, int slot, int argument) {
  result =
    concat(int pos, ParameterEx p, string part |
      parameterSlot(target, pos, p) and
      if pos = slot
      then part = parameterPart(p, argument.toString())
      else (
        part = parameterPart(p, "[0-9]+") and not p.hasDefault()
        or
        part = "(?:" + parameterPart(p, "[0-9]+") + ")?" and p.hasDefault()
      )
    |
      part order by pos
    )
}

/**
 * Holds if all arguments can be consumed by the declaration's signature.
 * Variadic signatures retain the previous unfiltered candidate behavior.
 */
bindingset[call, target]
pragma[inline_late]
predicate matchesCall(CallExpr call, Callable target) {
  not hasVariadicParameter(target) and
  callSignature(call, target).regexpMatch(parameterRegexp(target, -1, -1))
  or
  // Variadic expansion is not modeled yet; do not reject previously viable targets.
  hasVariadicParameter(target) and exists(call)
}

private predicate hasVariadicParameter(Callable target) {
  target.getParameter(_).hasModifier("variadic")
}

/**
 * Holds if raw argument `argument` may be consumed by parameter `slot` in some
 * complete alignment. Unlike one greedy capture, this preserves ambiguity.
 *
 * Variadic expansion is not modeled; those targets retain their previous
 * raw-index and label/rank approximation.
 */
bindingset[call, target]
pragma[inline_late]
predicate argumentParameter(CallExpr call, Callable target, int argument, int slot) {
  not hasVariadicParameter(target) and
  exists(ParameterEx p, int group |
    parameterSlot(target, slot, p) and
    exists(call.getArgument(argument)) and
    group = count(int before | parameterSlot(target, before, _) and before < slot) + 1 and
    callSignature(call, target).regexpCapture(parameterRegexp(target, slot, argument), group) =
      argument.toString()
  )
  or
  hasVariadicParameter(target) and
  exists(Argument arg, ParameterEx p |
    arg = call.getArgument(argument) and
    parameterSlot(target, slot, p)
  |
    not exists(arg.getName()) and slot = argument + 1
    or
    arg.getName() = p.getExternalName() and
    count(int before | before < argument and call.getArgument(before).getName() = arg.getName()) =
      count(int before, ParameterEx previous |
        parameterSlot(target, before, previous) and
        before < slot and
        previous.getExternalName() = p.getExternalName()
      )
  )
}
