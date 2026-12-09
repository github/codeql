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

private predicate isVariadic(ParameterEx p) { p.asParameter().hasModifier("variadic") }

private string escapedLabel(ParameterEx p) {
  result = parameterLabel(p).regexpReplaceAll("[\\\\.^$|?*+()\\[\\]{}]", "\\\\$0")
}

/** Gets a regexp matching one encoded argument with label `label` and index `index`. */
bindingset[label, index]
private string elementPart(ParameterEx p, string label, string index) {
  if mayAcceptTrailingClosure(p)
  then result = "(?:" + label + "|~):" + index + ";"
  else result = label + ":" + index + ";"
}

/**
 * Gets a regexp with exactly one capture group for `p`. For an ordinary parameter,
 * the group contains the consumed raw argument index.
 *
 * A variadic parameter consumes a run of zero or more arguments, of which only the
 * first carries the parameter label. Its group contains the encoded run. If `forced`
 * is not `"[0-9]+"`, the run must contain argument index `forced`.
 */
bindingset[forced]
private string parameterPart(ParameterEx p, string forced) {
  exists(string num | num = "[0-9]+" |
    not isVariadic(p) and
    result = elementPart(p, escapedLabel(p), "(" + forced + ")")
    or
    isVariadic(p) and
    exists(string rest | rest = "(?:" + elementPart(p, "_", num) + ")*" |
      forced = num and
      result = "((?:" + elementPart(p, escapedLabel(p), num) + rest + ")?)"
      or
      forced != num and
      result =
        "(" + elementPart(p, escapedLabel(p), forced) + rest + "|" +
          elementPart(p, escapedLabel(p), num) + rest + elementPart(p, "_", forced) + rest + ")"
    )
  )
}

/**
 * Gets a regexp with one capture group per parameter, describing the raw
 * argument indices it consumes. A nonnegative `argument` forces `slot` to
 * consume that index.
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

/** Holds if all arguments can be consumed by the declaration's signature. */
bindingset[call, target]
pragma[inline_late]
predicate matchesCall(CallExpr call, Callable target) {
  callSignature(call, target).regexpMatch(parameterRegexp(target, -1, -1))
}

/**
 * Holds if raw argument `argument` may be consumed by parameter `slot` in some
 * complete alignment. Unlike one greedy capture, this preserves ambiguity.
 * All arguments of a variadic run are consumed by the variadic parameter.
 */
bindingset[call, target]
pragma[inline_late]
predicate argumentParameter(CallExpr call, Callable target, int argument, int slot) {
  exists(ParameterEx p, int group, string captured |
    parameterSlot(target, slot, p) and
    exists(call.getArgument(argument)) and
    group = count(int before | parameterSlot(target, before, _) and before < slot) + 1 and
    captured =
      callSignature(call, target).regexpCapture(parameterRegexp(target, slot, argument), group)
  |
    not isVariadic(p) and captured = argument.toString()
    or
    isVariadic(p) and captured.matches("%:" + argument + ";%")
  )
}
