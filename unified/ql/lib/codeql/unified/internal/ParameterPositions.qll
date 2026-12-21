/**
 * Provides parameter positions, shared by type inference, guards and data flow, and the
 * argument positions used by guards and data flow.
 *
 * Type inference uses its own raw call-site argument positions; see
 * `typeinference/TypeInferencePositions.qll`.
 */

private import unified
private import ParameterEx
private import typeinference.CallSignatures as Signatures
private import typeinference.TypeInference as TI

private predicate sourceParameter(ParameterEx p, string signature, int group) {
  exists(Callable target, int slot |
    Signatures::parameterSlot(target, slot, p) and
    signature = Signatures::parameterSignature(target) and
    group = Signatures::parameterGroup(target, slot)
  )
}

private string modelOperand() {
  exists(int i |
    i = [0 .. 20] or
    i = any(Parameter p).getPositionalIndex() or
    i = any(Argument arg).getPositionalIndex()
  |
    result = i.toString()
  )
  or
  result = any(Parameter p).getExternalName() + ":"
  or
  result = any(Argument arg).getName() + ":"
  or
  result = "#newValue:"
}

private newtype TParameterPosition =
  TReceiverParameterPosition() or
  TCalleeParameterPosition() or
  TSetterValueParameterPosition() or
  TSourceParameterPosition(string signature, int group) { sourceParameter(_, signature, group) } or
  TPositionalParameterPosition(int index) { sourceParameter(_, _, index + 1) } or
  TModeledParameterPosition(string operand) { operand = modelOperand() }

/** A position of a parameter. */
class ParameterPosition extends TParameterPosition {
  predicate isReceiver() { this = TReceiverParameterPosition() }

  predicate isCallee() { this = TCalleeParameterPosition() }

  /** Holds if this is capture group `group` in declaration signature `signature`. */
  predicate isSourcePosition(string signature, int group) {
    this = TSourceParameterPosition(signature, group)
  }

  /**
   * Holds if this is the zero-based `index`, ignoring the signature. Data flow gives
   * each source parameter this as an additional position, for calls to function values.
   */
  predicate isPositional(int index) { this = TPositionalParameterPosition(index) }

  /** Gets the legacy MaD operand for a position used in a flow summary. */
  string getModelOperand() {
    this.isReceiver() and result = "self"
    or
    this.isCallee() and result = "callee"
    or
    this = TModeledParameterPosition(result)
  }

  /** Gets the legacy MaD operand that would select this source parameter. */
  string getSourceOperand() {
    this = TSetterValueParameterPosition() and result = "#newValue:"
    or
    exists(ParameterEx p, string signature, int group |
      this.isSourcePosition(signature, group) and sourceParameter(p, signature, group)
    |
      result = p.getExternalName() + ":"
      or
      result = p.asParameter().getPositionalIndex().toString()
      or
      exists(int i | p.isImplicitFunctionExprParameter(_, i) and result = i.toString())
    )
  }

  string toString() {
    this.isReceiver() and result = "receiver"
    or
    this.isCallee() and result = "callee"
    or
    this = TModeledParameterPosition(result)
    or
    exists(int index | this.isPositional(index) and result = "positional parameter: " + index)
    or
    result = "parameter: " + this.getSourceOperand()
  }
}

private newtype TArgumentPosition =
  TReceiverArgumentPosition() or
  TCalleeArgumentPosition() or
  TSetterValueArgumentPosition() or
  TPropertySetterValueArgumentPosition() or
  TResolvedArgumentPosition(string signature, int group) { sourceParameter(_, signature, group) } or
  TLegacySourceArgumentPosition(string operand) { operand = modelOperand() } or
  TFunctionValueArgumentPosition(int index) { any(CallExpr call).getArgument(index).isPositional() } or
  TModeledArgumentPosition(string operand) { operand = modelOperand() }

/** A position of an argument in guards and data flow. */
class ArgumentPosition extends TArgumentPosition {
  predicate isReceiver() { this = TReceiverArgumentPosition() }

  predicate isCallee() { this = TCalleeArgumentPosition() }

  /** Gets the legacy MaD operand for a position used in a flow summary. */
  string getModelOperand() {
    this.isReceiver() and result = "self"
    or
    this.isCallee() and result = "callee"
    or
    this = TModeledArgumentPosition(result)
  }

  /** Gets the legacy MaD operand that would select this source argument. */
  string getSourceOperand() {
    this = TSetterValueArgumentPosition() and result = "#newValue:"
    or
    this = TPropertySetterValueArgumentPosition() and result = "0"
    or
    this = TLegacySourceArgumentPosition(result)
  }

  string toString() {
    this.isReceiver() and result = "receiver"
    or
    this.isCallee() and result = "callee"
    or
    this = TModeledArgumentPosition(result)
    or
    exists(int index |
      this = TFunctionValueArgumentPosition(index) and result = "function-value argument: " + index
    )
    or
    exists(string signature, int group |
      this = TResolvedArgumentPosition(signature, group) and
      result = "argument for " + TSourceParameterPosition(signature, group).(ParameterPosition)
    )
    or
    result = "argument: " + this.getSourceOperand()
  }
}

/** An argument position that is either `receiver` or `callee`. */
class ImplicitArgumentPosition extends ArgumentPosition {
  ImplicitArgumentPosition() { this.isReceiver() or this.isCallee() }
}

pragma[nomagic]
predicate dataFlowParameterMatch(ParameterPosition ppos, ArgumentPosition apos) {
  ppos.isReceiver() and apos.isReceiver()
  or
  ppos.isCallee() and apos.isCallee()
  or
  ppos = TSetterValueParameterPosition() and apos = TSetterValueArgumentPosition()
  or
  exists(string signature, int group |
    apos = TResolvedArgumentPosition(signature, group) and ppos.isSourcePosition(signature, group)
  )
  or
  // Property setters are resolved as accessor calls, not as call expressions.
  apos = TPropertySetterValueArgumentPosition() and
  exists(ParameterEx p |
    Signatures::parameterSlot(any(SetterDeclaration setter), 1, p) and
    ppos = getParameterExPosition(p)
  )
  or
  // Function values are called without the declaration's original external labels.
  exists(int index | apos = TFunctionValueArgumentPosition(index) and ppos.isPositional(index))
  or
  // Legacy MaD does not distinguish repeated labels and counts only unlabeled arguments.
  ppos.getModelOperand() = apos.getSourceOperand()
  or
  ppos.getSourceOperand() = apos.getModelOperand()
  or
  ppos.getModelOperand() = apos.getModelOperand()
}

ParameterPosition getParameterExPosition(ParameterEx p) {
  p.isImplicitReceiverParameter(_) and result.isReceiver()
  or
  p.isImplicitCalleeParameter(_) and result.isCallee()
  or
  p.getExternalName() = "#newValue" and result = TSetterValueParameterPosition()
  or
  exists(string signature, int group |
    sourceParameter(p, signature, group) and result = TSourceParameterPosition(signature, group)
  )
}

ParameterPosition getParameterPosition(Parameter p) {
  result = getParameterExPosition(any(ParameterEx ex | ex.asParameter() = p))
}

/** Gets the additional signature-independent position of `p`, used only by data flow. */
ParameterPosition getPositionalParameterExPosition(ParameterEx p) {
  exists(int group |
    sourceParameter(p, _, group) and result = TPositionalParameterPosition(group - 1)
  )
}

/** Gets the declaration signature and group of each resolved parameter for `arg`. */
pragma[nomagic]
ArgumentPosition getResolvedArgumentPosition(CallExpr call, Argument arg, boolean setter) {
  exists(Callable target, ParameterEx p, string signature, int group |
    TI::resolveArgumentParameter(call, target, arg, p) and
    (if target instanceof SetterMethodDeclaration then setter = true else setter = false) and
    sourceParameter(p, signature, group) and
    result = TResolvedArgumentPosition(signature, group)
  )
}

/** Gets the call-site operand independently of the resolved parameter's label or index. */
ArgumentPosition getLegacySourceArgumentPosition(CallExpr call, Argument arg) {
  arg = call.getAnArgument() and
  result = TLegacySourceArgumentPosition([arg.getName() + ":", arg.getPositionalIndex().toString()])
}

ArgumentPosition getFunctionValueArgumentPosition(CallExpr call, Argument arg) {
  exists(int index | arg = call.getArgument(index) and arg.isPositional() |
    result = TFunctionValueArgumentPosition(index)
  )
}

/** Gets the position of the new value passed to a subscript setter. */
ArgumentPosition setterValueArgumentPosition() { result = TSetterValueArgumentPosition() }

/** Gets the position of the new value passed to a property setter. */
ArgumentPosition propertySetterValueArgumentPosition() {
  result = TPropertySetterValueArgumentPosition()
}
