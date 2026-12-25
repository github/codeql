/**
 * Matches call signatures and maps raw argument indices to parameter slots.
 *
 * This module uses declaration shape only, never inferred argument types. Matching
 * is deliberately a filter on an already discovered call/target pair.
 */

private import unified
private import ParameterEx
private import typeinference.Type as T
private import typeinference.TypeInference as TI
private import typeinference.TypeMention
private import typeinference.TypeInferencePluginSwift

/** Holds if `p` belongs to `target` at the given explicit signature slot. */
pragma[nomagic]
predicate parameterSlot(Callable target, int slot, ParameterEx p) {
  p.asParameter() = target.getParameter(slot - 1) and
  not p.getExternalName() = "#newValue"
  or
  p.isImplicitFunctionExprParameter(target, slot - 1)
  or
  p.isDefaultConstructorParameter(target, slot, _)
}

private string argumentLabel(Argument arg) {
  result = arg.getName()
  or
  not exists(arg.getName()) and
  if arg.isTrailingClosure() then result = "~" else result = "_"
}

pragma[nomagic]
private string argumentLabel(CallExpr call, int index) {
  result = argumentLabel(call.getArgument(index)) + ":" + index + ";"
}

pragma[nomagic]
string callSignature(CallExpr call) {
  result = concat(string arg, int index | arg = argumentLabel(call, index) | arg order by index)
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
  result =
    parameterLabel(p).regexpReplaceAll("[\\\\.^$|?*+()\\[\\]{}]", "\\\\$0").replaceAll("@", "\\x40")
}

/** Gets a regexp template matching one encoded argument. */
bindingset[label]
private string elementPart(ParameterEx p, string label) {
  if mayAcceptTrailingClosure(p) then result = "(?:" + label + "|~):@;" else result = label + ":@;"
}

/**
 * Gets a regexp template with one capture group for the arguments consumed by `p`.
 * Only the first argument of a variadic run carries the parameter's label.
 */
private string parameterPart(ParameterEx p) {
  exists(string first | first = elementPart(p, escapedLabel(p)) |
    if isVariadic(p)
    then result = "((?:" + first + "(?:" + elementPart(p, "_") + ")*)?)"
    else
      if p.hasDefault()
      then result = "(" + first + ")?"
      else result = "(" + first + ")"
  )
}

pragma[nomagic]
private string signaturePart(Callable target, int i) {
  // signature = parameterSignature(target) and
  result =
    rank[i + 1](int slot, string part |
      exists(ParameterEx p | parameterSlot(target, slot, p) and part = parameterPart(p))
    |
      part order by slot, part
    )
}

/**
 * Gets the declaration signature as an ordered list of regexp templates.
 * Each template includes exactly one capture group; `@` stands for an argument index.
 */
pragma[nomagic]
string parameterSignature(Callable target) {
  result = concat(int i, string part | part = signaturePart(target, i) | part, "\n" order by i)
}

pragma[nomagic]
private string signaturePart(Callable target, string signature, int i) {
  signature = parameterSignature(target) and
  result = signaturePart(target, i)
}

/** Gets the one-based capture group for a declaration slot. */
pragma[nomagic]
int parameterGroup(Callable target, int slot) {
  parameterSlot(target, slot, _) and
  result = 1 + count(int before | parameterSlot(target, before, _) and before < slot)
}

/** Holds if `p` is capture group `group` in declaration signature `signature`. */
predicate sourceParameter(ParameterEx p, string signature, int group) {
  exists(Callable target, int slot |
    parameterSlot(target, slot, p) and
    signature = parameterSignature(target) and
    group = parameterGroup(target, slot)
  )
}

/**
 * Gets the exact call signature for a fixed-arity declaration when all arguments
 * supply their normal labels.
 */
pragma[nomagic]
private string fixedCallSignature(string parameters) {
  exists(Callable target |
    parameters = parameterSignature(target) and
    not exists(ParameterEx p |
      parameterSlot(target, _, p) and
      (p.hasDefault() or isVariadic(p))
    )
  |
    result =
      concat(int slot, string label |
        exists(ParameterEx p | parameterSlot(target, slot, p) and label = parameterLabel(p))
      |
        label + ":" + (parameterGroup(target, slot) - 1) + ";" order by slot
      )
  )
}

pragma[nomagic]
private string parameterRegexp(Callable target, string signature) {
  signature = parameterSignature(target) and
  result =
    concat(string part, int i |
      part = signaturePart(target, signature, i).replaceAll("@", "[0-9]+")
    |
      part order by i
    )
}

pragma[nomagic]
private string focusedRegexpPart(string signature, int i) {
  not exists(fixedCallSignature(signature)) and
  result = signaturePart(_, signature, i)
}

bindingset[signature, group]
private string focusedRegexp(string signature, int group) {
  result =
    concat(int i, string part, string index |
      part = focusedRegexpPart(signature, i).replaceAll("@", index) and
      if i = group - 1 then index = "!?[0-9]+" else index = "[0-9]+"
    |
      part order by i
    )
}

/** Holds if all explicit arguments can be consumed by the declaration's signature. */
bindingset[call, target]
pragma[inline_late]
predicate matchesCall(CallExpr call, Callable target) {
  callSignature(call).regexpMatch(parameterRegexp(target, _))
}

/**
 * Holds if argument `index` can be consumed by group `group` in a complete alignment.
 * With fixed arity, the alignment is positional. With defaulted or variadic
 * parameters, mark the argument so only the requested group can consume it.
 */
bindingset[arguments, parameters, index, group]
pragma[inline_late]
predicate matchesPosition(string arguments, int index, string parameters, int group) {
  exists(fixedCallSignature(parameters)) and
  group = index + 1 and
  arguments.indexOf(":" + index + ";") >= 0 and
  (
    // An unlabeled trailing closure may stand in for a parameter label.
    if arguments.indexOf("~:") >= 0
    then arguments.regexpMatch(parameterRegexp(_, parameters))
    else arguments = fixedCallSignature(parameters)
  )
  or
  capturesPosition(arguments, index, parameters, group)
}

bindingset[arguments, parameters, index, group]
pragma[inline_late]
private predicate capturesPosition(string arguments, int index, string parameters, int group) {
  exists(string token, string marked, string captured |
    token = ":" + index + ";" and
    marked = ":!" + index + ";" and
    captured =
      arguments.replaceAll(token, marked).regexpCapture(focusedRegexp(parameters, group), group)
  |
    captured.indexOf(marked) >= 0
  )
}

/**
 * Holds if raw argument `argument` may be consumed by parameter `slot` in some
 * complete alignment. Unlike one greedy capture, this preserves ambiguity.
 * All arguments of a variadic run are consumed by the variadic parameter.
 */
bindingset[call, target, argument]
pragma[inline_late]
predicate argumentParameter(CallExpr call, Callable target, int argument, int slot) {
  // exists(call.getArgument(argument)) and
  matchesPosition(callSignature(call), argument, parameterSignature(target),
    parameterGroup(target, slot))
}
