private import unified
private import codeql.unified.internal.ParameterEx
private import codeql.unified.internal.typeinference.TypeInference as T

private newtype TParameterPosition =
  TReceiverParameter() or
  TCalleeParameter() or
  TSourceParameter(Parameter p) { not p.getDeclaringCallable() instanceof FunctionExpr } or
  TFunctionValueArgument(int index) {
    exists(CallExpr call | T::mayInvokeFunctionValue(call) and exists(call.getArgument(index)))
  } or
  TPositionalParameter(int n) { n = [0 .. 20] } or
  TNamedParameter(string name) {
    name = any(Parameter p).getExternalName()
    or
    name = any(Argument arg).getName()
    or
    name = "#newValue" // the new value passed to a setter method
  }

class ParameterPosition extends TParameterPosition {
  /** Holds if this represents the receiver passed to a call (usually called `this` or `self`). */
  predicate isReceiver() { this = TReceiverParameter() }

  /** Holds if this represents the function value being invoked in a call. */
  predicate isCallee() { this = TCalleeParameter() }

  int asPositional() { this = TPositionalParameter(result) }

  string asNamed() { this = TNamedParameter(result) }

  /** Gets the source parameter identified by this target-qualified position. */
  Parameter asSourceParameter() { this = TSourceParameter(result) }

  /** Gets the raw index passed to a function value, rather than a direct source target. */
  int asFunctionValueArgument() { this = TFunctionValueArgument(result) }

  /** Gets the operand to `Parameter`/`Argument` that represents this position in a MaD model. */
  string asModelOperand() {
    this.isReceiver() and result = "self"
    or
    this.isCallee() and result = "callee"
    or
    result = this.asPositional().toString()
    or
    // Suffix with a colon to prevent a confusing name clash with "receiver". This also aligns with MaD syntax.
    result = this.asNamed() + ":"
    or
    result = this.asSourceParameter().getPositionalIndex().toString()
    or
    result = this.asSourceParameter().getExternalName() + ":"
    or
    result = this.asFunctionValueArgument().toString()
  }

  /** Gets a string representation of this position. */
  string toString() { result = this.asModelOperand() }
}

class ArgumentPosition = ParameterPosition;

/** A parameter position that is either `receiver` or `callee`. */
class ImplicitParameterPosition extends ParameterPosition {
  ImplicitParameterPosition() { this.isReceiver() or this.isCallee() }
}

/** An argument position that is either `receiver` or `callee`. */
class ImplicitArgumentPosition = ImplicitParameterPosition;

predicate parameterMatch(ParameterPosition ppos, ArgumentPosition apos) {
  apos = ppos
  or
  exists(Parameter p |
    p = ppos.asSourceParameter() and
    p = p.getDeclaringCallable().getParameter(apos.asFunctionValueArgument())
  )
}

ParameterPosition getParameterPosition(Parameter p) {
  result.asSourceParameter() = p
  or
  p.getDeclaringCallable() instanceof FunctionExpr and
  (
    result.asPositional() = p.getPositionalIndex()
    or
    result.asNamed() = p.getExternalName()
  )
}

ArgumentPosition getArgumentPosition(Argument arg) {
  exists(ParameterEx parameter |
    T::resolveArgumentParameter(arg.getParent(), _, arg, parameter) and
    parameter.asParameter() = result.asSourceParameter()
  )
  or
  exists(CallExpr call, int index |
    arg = call.getArgument(index) and
    T::mayInvokeFunctionValue(call) and
    result.asFunctionValueArgument() = index
  )
  or
  // Symbolic positions remain available to models and dynamically resolved closures,
  // but cannot match the target-qualified positions of ordinary source parameters.
  result.asPositional() = arg.getPositionalIndex()
  or
  result.asNamed() = arg.getName()
}
