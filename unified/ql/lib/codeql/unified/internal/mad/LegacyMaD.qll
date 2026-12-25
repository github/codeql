/**
 * Provides an approximate interpreter for MaD models imported from legacy Swift.
 */

private import unified
private import codeql.dataflow.internal.AccessPathSyntax
private import codeql.unified.internal.typeinference.TypeInference as T
private import codeql.unified.internal.typeinference.Type as Types
private import codeql.unified.internal.StaticNameBinding as N
private import codeql.unified.internal.NameBindingPlugin as NameBindingPlugin
private import codeql.unified.internal.dataflow.DataFlowCall
private import codeql.unified.internal.dataflow.DataFlowNode

extensible predicate legacySourceModel(
  string namespace, string type, boolean subtypes, string name, string signature, string ext,
  string output, string kind, string provenance
);

extensible predicate legacySinkModel(
  string namespace, string type, boolean subtypes, string name, string signature, string ext,
  string input, string kind, string provenance
);

extensible predicate legacySummaryModel(
  string namespace, string type, boolean subtypes, string name, string signature, string ext,
  string input, string output, string kind, string provenance
);

private predicate modelContainsMethodName(string name) {
  legacySourceModel(_, _, _, name, _, _, _, _, _)
  or
  legacySinkModel(_, _, _, name, _, _, _, _, _)
  or
  legacySummaryModel(_, _, _, name, _, _, _, _, _, _)
}

private predicate parsedRawMethodName(string rawName, string name, string argLabels) {
  modelContainsMethodName(rawName) and
  exists(string regex |
    regex = "([^(]+)\\((.*)\\)" and
    name = rawName.regexpCapture(regex, 1) and
    argLabels = rawName.regexpCapture(regex, 2)
  )
}

/**
 * Holds if the argument at `index` of `call` has the given `label`, `_` if positional,
 * or `~` if it is an unlabeled trailing closure.
 */
private predicate callArgLabel(CallExpr call, int index, string label) {
  exists(Argument arg |
    arg = call.getAnArgument() and
    index = arg.getParentIndex()
  |
    arg.isPositional() and
    (if arg.hasModifier("trailing_closure") then label = "~" else label = "_")
    or
    label = arg.getName()
  )
}

private string getArgLabelsFromCall(CallExpr call) {
  result =
    concat(int index, string label | callArgLabel(call, index, label) | label + ":" order by index)
}

/**
 * Gets the labels used to join `call` with selectors that have the method name `name`.
 *
 * This consists of the named argument labels, ignoring positional arguments, unlabeled trailing
 * closures, and labels that are optional for some selector with the same method name. For method
 * names called with an unlabeled trailing closure, all named labels are ignored. Since this
 * discards some information, the full argument labels are checked after the join.
 */
bindingset[name]
pragma[inline_late]
private string getJoinLabelsFromCall(CallExpr call, string name) {
  result =
    concat(int index, string label |
      callArgLabel(call, index, label) and
      not label in ["_", "~"] and
      not optionalArgLabel(name, label) and
      not hasTrailingClosureCall(name)
    |
      label + ":" order by index
    )
}

/**
 * Holds if `call` is a method call with the given `name` and `argLabels`.
 *
 * A call to a setter method, such as `x[i]` in `x[i] = y`, passes the new value as an extra
 * argument named `#newValue`, so models refer to it as e.g. `subscript(_:#newValue:)`.
 */
pragma[nomagic]
private predicate methodCallSelector(
  DataFlowCall call, string name, string joinLabels, string argLabels
) {
  exists(CallExpr e, string suffix |
    e = call.getCallExpr() and
    name = e.getCalleeName() and
    name = any(MemberSelector s).getName() and
    (if e = call.asSetterCall() then suffix = "#newValue:" else suffix = "") and
    joinLabels = getJoinLabelsFromCall(e, name) + suffix and
    argLabels = getArgLabelsFromCall(e) + suffix
  )
}

pragma[nomagic]
private predicate constructorCallTarget(CallExpr call, TypeSelector type) {
  if call.getCallee().(MemberAccessExpr).getMemberName() = "init"
  then type.getAStaticRef() = call.getCallee().(MemberAccessExpr).getBase()
  else type.getAStaticRef() = call.getCallee()
}

pragma[nomagic]
private predicate constructorCallSelector(
  CallExpr call, TypeSelector type, string joinLabels, string argLabels
) {
  constructorCallTarget(call, type) and
  joinLabels = getJoinLabelsFromCall(call, "init") and
  argLabels = getArgLabelsFromCall(call)
}

/** Holds if `name` is called with an unlabeled trailing closure. */
private predicate hasTrailingClosureCall(string name) {
  exists(CallExpr call | callArgLabel(call, _, "~") |
    name = call.getCalleeName()
    or
    name = "init" and constructorCallTarget(call, _)
  )
}

private predicate isSubclassOfType(ClassLikeDeclaration cls, TypeSelector typeName) {
  getQualifiedNameFromExpr(cls.getABaseType().getType()) = typeName
  or
  isSubclassOfType(cls.getABaseClass(), typeName)
}

private string getArgLabelsFromCallable(Callable callable) {
  result =
    concat(Parameter param, string name |
      param.getParent() = callable and
      (
        param.isPositional() and
        name = "_"
        or
        name = param.getExternalName()
      )
    |
      name + ":" order by param.getParentIndex()
    )
}

pragma[nomagic]
private predicate callableSelector(
  FunctionDeclaration callable, string type, string name, string argLabels
) {
  name = callable.getName() and
  argLabels = getArgLabelsFromCallable(callable) and
  exists(ClassLikeElement cls, TypeSelector baseType |
    callable = cls.getAMember() and
    isSubclassOfType(cls.asClassLikeDeclaration(), baseType)
  |
    // Static members are members of the meta type
    if NameBindingPlugin::isStaticMember(callable)
    then type = baseType.getMetaType()
    else type = baseType
  )
}

/** Holds if `name` from a model refers to a property, such as `count` in `String.count`. */
private predicate isRawPropertyName(string name) {
  modelContainsMethodName(name) and
  not name.contains("(")
}

/** Holds if `access` may be an access to the property `name`. */
pragma[nomagic]
private predicate propertyAccessSelector(MemberAccess access, string name) {
  name = access.getMemberName() and
  name = any(MemberSelector s).getPropertyName() and
  not access = any(CallExpr call).getCallee()
}

private newtype TMemberSelector =
  MkCallSelector(string type, boolean subtypes, string name, string argLabels, string argTypes) {
    exists(string rawName |
      legacySourceModel(_, type, subtypes, rawName, argTypes, _, _, _, _)
      or
      legacySinkModel(_, type, subtypes, rawName, argTypes, _, _, _, _)
      or
      legacySummaryModel(_, type, subtypes, rawName, argTypes, _, _, _, _, _)
    |
      parsedRawMethodName(rawName, name, argLabels)
    )
  } or
  MkPropertySelector(string type, boolean subtypes, string name) {
    (
      legacySourceModel(_, type, subtypes, name, _, _, _, _, _)
      or
      legacySinkModel(_, type, subtypes, name, _, _, _, _, _)
    ) and
    isRawPropertyName(name)
  }

/**
 * Holds if the `n`th label in `selector` is `label`, with any `?` suffix removed, and
 * `optional` indicates whether the label had a `?` suffix.
 *
 * For example, `init(contentsOf:encoding?:)` has the labels `contentsOf` and `encoding`,
 * where the latter is optional.
 */
private predicate selectorLabel(MemberSelector selector, int n, string label, boolean optional) {
  exists(string rawLabel |
    rawLabel = selector.getArgLabels().splitAt(":", n) and
    rawLabel != ""
  |
    if rawLabel.endsWith("?")
    then label = rawLabel.prefix(rawLabel.length() - 1) and optional = true
    else (
      label = rawLabel and optional = false
    )
  )
}

/** Holds if `label` is an optional named parameter of some selector with the method name `name`. */
private predicate optionalArgLabel(string name, string label) {
  exists(MemberSelector selector |
    name = selector.getName() and
    selectorLabel(selector, _, label, true) and
    label != "_"
  )
}

/**
 * Gets the named labels of `selector` that are not optional for any selector with the same
 * method name. For method names called with an unlabeled trailing closure, only the synthetic
 * setter label `#newValue` is retained, matching the suffix in `methodCallSelector`.
 */
private string getNamedJoinLabels(MemberSelector selector) {
  exists(string name |
    name = selector.getName() and
    result =
      concat(int n, string label |
        selectorLabel(selector, n, label, _) and
        label != "_" and
        not optionalArgLabel(name, label) and
        (label = "#newValue" or not hasTrailingClosureCall(name))
      |
        label + ":" order by n
      )
  )
}

/**
 * A tuple from a model that identifies call sites, callables, or property accesses.
 *
 * Static members are members of the meta type, so their type is written as, for example,
 * `String.Type`. A trailing `?` also allows a receiver whose inferred type is unknown.
 */
class MemberSelector extends TMemberSelector {
  private string getRawTypeString() {
    this = MkCallSelector(result, _, _, _, _) or this = MkPropertySelector(result, _, _)
  }

  /** Gets the type name without the optional receiver suffix. */
  string getTypeString() {
    exists(string rawType | rawType = this.getRawTypeString() |
      if rawType.endsWith("?")
      then result = rawType.prefix(rawType.length() - 1)
      else result = rawType
    )
  }

  boolean getSubtypesFlag() {
    this = MkCallSelector(_, result, _, _, _) or this = MkPropertySelector(_, result, _)
  }

  string getName() {
    this = MkCallSelector(_, _, result, _, _) or this = MkPropertySelector(_, _, result)
  }

  /** Gets the property name, if this is a property selector. */
  string getPropertyName() { this = MkPropertySelector(_, _, result) }

  string getArgLabels() { this = MkCallSelector(_, _, _, result, _) }

  string getArgTypes() { this = MkCallSelector(_, _, _, _, result) }

  private string ppSubtypes() {
    if this.getSubtypesFlag() = true then result = "+" else result = ""
  }

  string toString() {
    result =
      this.getRawTypeString() + this.ppSubtypes() + "." + this.getName() + "(" + this.getArgLabels()
        + ")" + this.getArgTypes()
    or
    result = this.getRawTypeString() + this.ppSubtypes() + "." + this.getPropertyName()
  }

  /** Holds if this selector has an optional argument, marked with a `?` suffix. */
  predicate hasOptionalArgument() { selectorLabel(this, _, _, true) }

  private predicate needsArgLabelsRegexp() {
    this.hasOptionalArgument() or hasTrailingClosureCall(this.getName())
  }

  /**
   * Gets a regular expression matching the argument labels of call sites matched by this
   * selector, when optional parameters or trailing closures require one. An unlabeled trailing
   * closure (`~`) may supply any parameter.
   */
  string getArgLabelsRegexp() {
    this.needsArgLabelsRegexp() and
    result =
      concat(int n, string label, boolean optional, string part |
        selectorLabel(this, n, label, optional) and
        if optional = true then part = "((" + label + "|~):)?" else part = "(" + label + "|~):"
      |
        part order by n
      )
  }

  /** Holds if `argLabels` from a call site is matched by this selector. */
  bindingset[this, argLabels]
  pragma[inline_late]
  private predicate matchesArgLabels(string argLabels) {
    argLabels.regexpMatch(this.getArgLabelsRegexp())
    or
    not this.needsArgLabelsRegexp() and
    argLabels = this.getArgLabels()
  }

  /** Holds if `name,joinLabels` should be used to join with `methodCallSelector`. */
  pragma[nomagic]
  private predicate matchesMethodCallSelector(string name, string joinLabels) {
    this = MkCallSelector(_, _, name, _, _) and
    name != "init" and
    joinLabels = getNamedJoinLabels(this)
  }

  /** Holds if `type,joinLabels` should be used to join with `constructorCallSelector`. */
  pragma[nomagic]
  private predicate matchesConstructorCallSelector(string type, string joinLabels) {
    this = MkCallSelector(_, _, "init", _, _) and
    type = this.getTypeString() and
    joinLabels = getNamedJoinLabels(this)
  }

  /** Holds if the receiver of `access` matches the type in this selector. */
  private predicate matchesReceiver(MemberAccess access) {
    exists(TypeSelector type, boolean subtypes |
      type = this.getTypeString() and
      subtypes = this.getSubtypesFlag() and
      (
        T::inferBaseType(access) = type.getAnInstanceType([false, subtypes])
        or
        type != "" and
        this.getRawTypeString() = type + "?" and
        forall(T::Type baseType | baseType = T::inferBaseType(access) |
          baseType instanceof Types::UnknownType
        )
      )
    )
  }

  predicate matchesCall(DataFlowCall call) {
    exists(string nameOrType, string joinLabels, string argLabels |
      this.matchesMethodCallSelector(nameOrType, joinLabels) and
      methodCallSelector(call, nameOrType, joinLabels, argLabels) and
      (
        this.getRawTypeString() = "" // Global function models have no receiver type.
        or
        this.matchesReceiver(call.getCallExpr().getCallee())
      )
      or
      this.matchesConstructorCallSelector(nameOrType, joinLabels) and
      constructorCallSelector(call.asExplicitCall(), nameOrType, joinLabels, argLabels)
    |
      this.matchesArgLabels(argLabels)
    )
  }

  /**
   * Gets the argument labels of this selector with any `?` suffixes removed.
   *
   * Callables must declare all parameters, including optional ones, so these are matched exactly
   * against callables.
   */
  string getDeclaredArgLabels() {
    this = MkCallSelector(_, _, _, _, _) and
    result = concat(int n, string label | selectorLabel(this, n, label, _) | label + ":" order by n)
  }

  predicate matchesCallable(Callable callable) {
    exists(string type, string name, string argLabels |
      callableSelector(callable, type, name, argLabels) and
      this = MkCallSelector(_, true, name, _, _) and
      type = this.getTypeString() and
      argLabels = this.getDeclaredArgLabels()
    )
  }

  /**
   * Holds if `access` is an access to the property identified by this selector, as determined
   * by the inferred type of its base.
   *
   * For a static property, the type is a meta type such as `Foo.Type`, so the base must be a
   * reference to the type `Foo` itself.
   */
  predicate matchesPropertyAccess(MemberAccess access) {
    propertyAccessSelector(access, this.getPropertyName()) and this.matchesReceiver(access)
  }

  int getPositionalArity() { result = count(int n | selectorLabel(this, n, "_", _)) }

  string getANamedArgument() { selectorLabel(this, _, result, _) and result != "_" }
}

/** Gets the `n`th `.`-separated component in the given `type` string. */
pragma[nomagic]
private string getTypeComponent(string type, int n) {
  type = any(MemberSelector s).getTypeString() and
  result = type.splitAt(".", n)
}

/** Holds if the `n`th prefix of `type` is `prefix`, which itself consists of `qualifier` followed by a single `component`. */
private predicate splitTypeString(
  string type, int n, string qualifier, string component, string prefix
) {
  component = getTypeComponent(type, n) and
  (
    n = 0 and qualifier = "" and prefix = component
    or
    splitTypeString(type, n - 1, _, _, qualifier) and
    prefix = qualifier + "." + component
  )
}

pragma[nomagic]
private string typeSelectorCons(string qualifier, string component) {
  splitTypeString(_, _, qualifier, component, result)
}

/** Holds if `meta` names the meta type of `type`, as in `Foo.Type` for `Foo`. */
private predicate isMetaTypeOf(string meta, string type) {
  splitTypeString(_, _, _, _, type) and
  type != "" and
  meta = type + ".Type"
}

/**
 * A type, or prefix thereof, mentioned in a model, or the meta type of such a type.
 *
 * The meta type of `Foo` is named `Foo.Type`. Its instances are references to the type `Foo`
 * itself, and its members are the static members of `Foo`.
 */
class TypeSelector extends string {
  TypeSelector() { splitTypeString(_, _, _, _, this) or isMetaTypeOf(this, _) }

  TypeSelector append(string component) { result = typeSelectorCons(this, component) }

  TypeSelector getQualifier() { this = result.append(_) }

  string getHead() { this = typeSelectorCons(_, result) }

  /** Gets the meta type of this type, as in `Foo.Type` for `Foo`. */
  TypeSelector getMetaType() { isMetaTypeOf(result, this) }

  /** Holds if this is the meta type of some type. */
  predicate isMetaType() { isMetaTypeOf(this, _) }

  /** Gets a static reference to this type, not including references via type aliases. */
  AstNode getAnUnexpandedStaticRef() {
    N::trackTypeSelector(this) = N::getNodeFromRef(result)
    or
    // When the class has a declaration in the database, such as a built-in or stub class in a test case,
    // also include references to that class.
    N::getStaticBindingTargetFromRef(result) = this.getDeclaration().getNameNode()
  }

  /** Gets a static reference to this type, possibly via type aliases. */
  AstNode getAStaticRef() {
    N::trackTypeSelectorThroughAliases(this) = N::getNodeFromRef(result)
    or
    N::getExpandedTypeFromRef(result) = this.getDeclaration().getNameNode()
  }

  /** Gets the declaration of this type, if any. */
  ClassLikeDeclaration getDeclaration() {
    result.getQualifiedName() = this and not exists(result.getExtensionTarget())
  }

  /** Gets the class-like element corresponding to this type. */
  ClassLikeElement getClassLikeElement() { result.getQualifiedName() = this }

  /** Gets the declaration of a proper subtype of this type (not the type itself). */
  ClassLikeDeclaration getASubtypeDeclaration() {
    result.getABaseClass*().getABaseType().getType() = this.getAStaticRef()
  }

  /**
   * Gets a `Type` corresponding to instances of this type.
   *
   * The instances of a meta type `Foo.Type` are references to the type `Foo`, whose type is
   * the `MetaType` of `Foo`.
   */
  T::Type getAnInstanceType(boolean subtype) {
    subtype = false and
    result.(Types::ClassLikeType).getClassLikeElement() = this.getClassLikeElement()
    or
    subtype = true and
    result.asClass() = this.getASubtypeDeclaration()
    or
    exists(TypeSelector type | this = type.getMetaType() |
      result.(Types::MetaType).getInstanceType() = type.getAnInstanceType(subtype)
    )
  }

  /**
   * Gets a call to the constructor of this type.
   *
   * Used as a seed for type inference for when the constructor itself is not in the database.
   */
  CallExpr getAConstructorCall() { constructorCallSelector(result, this, _, _) }
}

/** Gets the type selector of `element`, if it is only known from a model. */
TypeSelector getTypeSelector(ClassLikeElement element) {
  result.getClassLikeElement() = element and
  not exists(element.asClassLikeDeclaration())
}

private predicate isAccessPath(string path) {
  legacySourceModel(_, _, _, _, _, _, path, _, _) // output
  or
  legacySinkModel(_, _, _, _, _, _, path, _, _) // input
  or
  legacySummaryModel(_, _, _, _, _, _, path, _, _, _) // input
  or
  legacySummaryModel(_, _, _, _, _, _, _, path, _, _) // output
}

private module AccessPathOutput = AccessPath<isAccessPath/1>;

private import AccessPathOutput

/**
 * Gets the input to `call` specified by `token`. Only singleton access paths are supported.
 */
bindingset[call, token]
private DataFlow::Node getSinkFromCall(DataFlowCall call, AccessPathToken token) {
  token.getName() = "Argument" and
  exists(Argument arg |
    arg = call.getCallExpr().getAnArgument() and
    result.asExpr() = arg.getValue()
  |
    arg.getPositionalIndex() = parseIntUnbounded(token.getAnArgument())
    or
    arg.getName() + ":" = token.getAnArgument()
  )
  or
  // The new value passed to a setter method, as the named argument `#newValue`
  token.getName() = "Argument" and
  token.getAnArgument() = "#newValue:" and
  result.(BuilderNode).isSetterValueArgument(call)
  or
  token.getName() = "Argument" and
  token.getAnArgument() = "self" and
  result.(BuilderNode).isReceiverArgumentEx(call)
}

/**
 * Gets the output from `call` specified by `token`. Only singleton access paths are supported.
 */
bindingset[call, token]
private DataFlow::Node getSourceFromCall(DataFlowCall call, AccessPathToken token) {
  token = "ReturnValue" and
  result.asExpr() = call.asExplicitCall()
  or
  result = getSinkFromCall(call, token).getPostUpdateNode()
}

/**
 * Gets the sink from `callable` specified by `token`. Only singleton access paths are supported.
 */
bindingset[callable, token]
private DataFlow::Node getSinkFromCallable(Callable callable, AccessPathToken token) {
  token = "ReturnValue" and
  result.isReturnNode(callable)
}

/**
 * Gets the source from `callable` specified by `token`. Only singleton access paths are supported.
 */
bindingset[callable, token]
private DataFlow::Node getSourceFromCallable(Callable callable, AccessPathToken token) {
  token.getName() = "Parameter" and
  exists(Parameter param |
    param.getParent() = callable and
    result.asExpr() = param.getPattern()
  |
    param.getPositionalIndex() = parseIntUnbounded(token.getAnArgument())
    or
    param.getExternalName() + ":" = token.getAnArgument()
  )
  or
  token.getName() = "Parameter" and
  token.getAnArgument() = "self" and
  result.isReceiverParameter(callable)
}

/**
 * Gets the source from the property `access` specified by `path`.
 */
bindingset[access, path]
private DataFlow::Node getSourceFromPropertyAccess(MemberAccess access, AccessPath path) {
  path = "" and
  result.isResultValue(access)
}

/**
 * Gets the sink from the property `access` specified by `path`.
 */
bindingset[access, path]
private DataFlow::Node getSinkFromPropertyAccess(MemberAccess access, AccessPath path) {
  path = "PostUpdate" and
  (
    // The value being assigned to the property, as in `x.prop = value`
    result.isIncomingValue(access)
    or
    // The property value after being mutated in-place, as in `x.prop.append(value)`
    result.isPostUpdate(access)
  )
}

private predicate normalizedSourceModel(
  MemberSelector selector, AccessPath output, string kind, string provenance
) {
  exists(string type, boolean subtypes, string rawName, string argTypes |
    legacySourceModel(_, type, subtypes, rawName, argTypes, _, output, kind, provenance)
  |
    exists(string name, string argLabels |
      parsedRawMethodName(rawName, name, argLabels) and
      selector = MkCallSelector(type, subtypes, name, argLabels, argTypes)
    )
    or
    selector = MkPropertySelector(type, subtypes, rawName)
  )
}

private predicate normalizedSinkModel(
  MemberSelector selector, AccessPath output, string kind, string provenance
) {
  exists(string type, boolean subtypes, string rawName, string argTypes |
    legacySinkModel(_, type, subtypes, rawName, argTypes, _, output, kind, provenance)
  |
    exists(string name, string argLabels |
      parsedRawMethodName(rawName, name, argLabels) and
      selector = MkCallSelector(type, subtypes, name, argLabels, argTypes)
    )
    or
    selector = MkPropertySelector(type, subtypes, rawName)
  )
}

predicate normalizedSummaryModel(
  MemberSelector selector, string input, string output, string kind, string provenance
) {
  exists(
    string type, boolean subtypes, string rawName, string name, string argLabels, string argTypes
  |
    legacySummaryModel(_, type, subtypes, rawName, argTypes, _, input, output, kind, provenance) and
    parsedRawMethodName(rawName, name, argLabels) and
    selector = MkCallSelector(type, subtypes, name, argLabels, argTypes)
  )
}

/**
 * Gets a flow source with the given `kind` and `provenance`.
 */
DataFlow::Node getASource(string kind, string provenance) {
  exists(MemberSelector selector, AccessPath output |
    normalizedSourceModel(selector, output, kind, provenance)
  |
    exists(DataFlowCall call |
      selector.matchesCall(call) and
      result = getSourceFromCall(call, output)
    )
    or
    exists(Callable callable |
      selector.matchesCallable(callable) and
      result = getSourceFromCallable(callable, output)
    )
    or
    exists(MemberAccess access |
      selector.matchesPropertyAccess(access) and
      result = getSourceFromPropertyAccess(access, output)
    )
  )
}

/**
 * Gets a sink with the given `kind` and `provenance`.
 */
DataFlow::Node getASink(string kind, string provenance) {
  exists(MemberSelector selector, AccessPath input |
    normalizedSinkModel(selector, input, kind, provenance)
  |
    exists(DataFlowCall call |
      selector.matchesCall(call) and
      result = getSinkFromCall(call, input)
    )
    or
    exists(Callable callable |
      selector.matchesCallable(callable) and
      result = getSinkFromCallable(callable, input)
    )
    or
    exists(MemberAccess access |
      selector.matchesPropertyAccess(access) and
      result = getSinkFromPropertyAccess(access, input)
    )
  )
}

module Public {
  /** Provides access to data from library models. */
  module Models {
    /** Holds if `node` is a source of the given `kind`. */
    predicate isSource(DataFlow::Node node, string kind) { node = getASource(kind, _) }

    /** Holds if `node` is a sink of the given `kind`. */
    predicate isSink(DataFlow::Node node, string kind) { node = getASink(kind, _) }
  }
}

private module Debug {
  query predicate invalidAccessPath(MemberSelector selector, AccessPathToken ap) {
    (
      normalizedSourceModel(selector, ap, _, _)
      or
      normalizedSinkModel(selector, ap, _, _)
      or
      normalizedSummaryModel(selector, ap, _, _, _)
      or
      normalizedSummaryModel(selector, _, ap, _, _)
    ) and
    ap.getName() = ["Argument", "Parameter"] and
    (
      exists(int n |
        parseInt(ap.getAnArgument()) = n and
        not n in [0 .. selector.getPositionalArity() - 1]
      )
      or
      exists(string name |
        name = ap.getAnArgument().regexpCapture("(.*):", 1) and
        not name = selector.getANamedArgument()
      )
    )
  }
}
