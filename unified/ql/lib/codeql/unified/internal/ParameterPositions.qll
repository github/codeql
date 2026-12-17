/**
 * Provides positions used to match arguments and parameters in type inference,
 * guards and data flow.
 */

private import unified
private import ParameterEx
private import typeinference.CallSignatures as Signatures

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
  TSourceParameterPosition(string signature, int group) { sourceParameter(_, signature, group) } or
  TModeledParameterPosition(string operand) { operand = modelOperand() }

/** A position of a parameter. */
class ParameterPosition extends TParameterPosition {
  predicate isReceiver() { this = TReceiverParameterPosition() }

  predicate isCallee() { this = TCalleeParameterPosition() }

  /** Holds if this is capture group `group` in declaration signature `signature`. */
  predicate isSourcePosition(string signature, int group) {
    this = TSourceParameterPosition(signature, group)
  }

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
    result = "parameter: " + this.getSourceOperand()
  }
}

private predicate sourceArgument(Argument arg, string signature, int index) {
  exists(CallExpr call |
    arg = call.getArgument(index) and
    signature = [Signatures::callSignature(call), Signatures::setterCallSignature(call)]
  )
}

private predicate setterValue(string signature, int index, string operand) {
  exists(CallExpr call |
    signature = Signatures::setterCallSignature(call) and index = call.getNumberOfArguments()
  ) and
  operand = "#newValue:"
  or
  signature = Signatures::propertySetterSignature() and index = 0 and operand = "0"
}

private newtype TArgumentPosition =
  TReceiverArgumentPosition() or
  TCalleeArgumentPosition() or
  TSourceArgumentPosition(string signature, int index) {
    sourceArgument(_, signature, index) or setterValue(signature, index, _)
  } or
  TFunctionValueArgumentPosition(string signature, int index) {
    exists(CallExpr call |
      signature = Signatures::callSignature(call) and call.getArgument(index).isPositional()
    )
  } or
  TModeledArgumentPosition(string operand) { operand = modelOperand() }

/** A position of an argument. */
class ArgumentPosition extends TArgumentPosition {
  predicate isReceiver() { this = TReceiverArgumentPosition() }

  predicate isCallee() { this = TCalleeArgumentPosition() }

  /** Holds if this is raw argument `index` in call signature `signature`. */
  predicate isSourcePosition(string signature, int index) {
    this = TSourceArgumentPosition(signature, index)
  }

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
    exists(string signature, int index |
      this = TSourceArgumentPosition(signature, index)
      or
      this = TFunctionValueArgumentPosition(signature, index)
    |
      exists(Argument arg |
        sourceArgument(arg, signature, index) and
        result = [arg.getName() + ":", arg.getPositionalIndex().toString()]
      )
      or
      setterValue(signature, index, result)
    )
  }

  string toString() {
    this.isReceiver() and result = "receiver"
    or
    this.isCallee() and result = "callee"
    or
    this = TModeledArgumentPosition(result)
    or
    result = "argument: " + this.getSourceOperand()
  }
}

/** An argument position that is either `receiver` or `callee`. */
class ImplicitArgumentPosition extends ArgumentPosition {
  ImplicitArgumentPosition() { this.isReceiver() or this.isCallee() }
}

bindingset[ppos, apos]
pragma[inline_late]
predicate typeInferenceParameterMatch(ParameterPosition ppos, ArgumentPosition apos) {
  ppos.isReceiver() and apos.isReceiver()
  or
  ppos.isCallee() and apos.isCallee()
  or
  exists(string parameters, string arguments, int group, int index |
    ppos.isSourcePosition(parameters, group) and
    apos.isSourcePosition(arguments, index) and
    Signatures::matchesPosition(arguments, index, parameters, group)
  )
}

bindingset[ppos, apos]
pragma[inline_late]
predicate dataFlowParameterMatch(ParameterPosition ppos, ArgumentPosition apos) {
  typeInferenceParameterMatch(ppos, apos)
  or
  // Function values are called without the declaration's original external labels.
  exists(int index |
    apos = TFunctionValueArgumentPosition(_, index) and ppos.isSourcePosition(_, index + 1)
  )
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
  exists(string signature, int group |
    sourceParameter(p, signature, group) and result = TSourceParameterPosition(signature, group)
  )
}

ParameterPosition getParameterPosition(Parameter p) {
  result = getParameterExPosition(any(ParameterEx ex | ex.asParameter() = p))
}

ArgumentPosition getArgumentPosition(CallExpr call, Argument arg) {
  exists(int index | arg = call.getArgument(index) |
    result = TSourceArgumentPosition(Signatures::callSignature(call), index)
  )
}

ArgumentPosition getSetterArgumentPosition(CallExpr call, Argument arg) {
  exists(int index | arg = call.getArgument(index) |
    result =
      TSourceArgumentPosition(pragma[only_bind_out](Signatures::setterCallSignature(call)), index)
  )
}

ArgumentPosition getFunctionValueArgumentPosition(CallExpr call, Argument arg) {
  exists(int index | arg = call.getArgument(index) and arg.isPositional() |
    result = TFunctionValueArgumentPosition(Signatures::callSignature(call), index)
  )
}

/** Gets the position of the new value passed to a subscript setter. */
ArgumentPosition setterValueArgumentPosition(CallExpr call) {
  result =
    TSourceArgumentPosition(Signatures::setterCallSignature(call), call.getNumberOfArguments())
}

/** Gets the position of the new value passed to a property setter. */
ArgumentPosition propertySetterValueArgumentPosition() {
  result = TSourceArgumentPosition(Signatures::propertySetterSignature(), 0)
}
