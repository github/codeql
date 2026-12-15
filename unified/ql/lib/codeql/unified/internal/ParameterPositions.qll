/**
 * Provides positions used to match arguments and parameters in type inference,
 * guards and data flow.
 */

private import unified
private import AstPlugin

// Rank repeated labels in declaration and call order.
private int getParameterNameRank(Callable c, Parameter p, string name) {
  p =
    rank[result](Parameter p0, int i |
      p0 = c.getParameter(i) and
      name = p0.getExternalName()
    |
      p0 order by i
    )
}

private int getArgumentNameRank(CallExpr c, Argument arg, string name) {
  arg =
    rank[result](Argument arg0, int i |
      arg0 = c.getArgument(i) and
      name = arg0.getName()
    |
      arg0 order by i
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
  TPositionalParameterPosition(int i, int ordinal) {
    exists(Callable c, Parameter p | p = c.getParameter(i) and ordinal = p.getPositionalIndex())
    or
    i = [0 .. any(FunctionExpr fe).getNumberOfImplicitParameters() - 1] and ordinal = i
  } or
  TNamedParameterPosition(int i, string name, int rnk) {
    exists(Callable c, Parameter p |
      p = c.getParameter(i) and rnk = getParameterNameRank(c, p, name)
    )
    or
    exists(ConstructorDeclaration cd |
      cd.hasModifier("generated") and
      defaultConstructorParameter(cd, i, name, _) and
      rnk = 1
    )
  } or
  TModeledParameterPosition(string operand) { operand = modelOperand() }

/** A position of a parameter. */
class ParameterPosition extends TParameterPosition {
  predicate isReceiver() { this = TReceiverParameterPosition() }

  predicate isCallee() { this = TCalleeParameterPosition() }

  /** Gets the index among all parameters, including labeled ones. */
  int getPosition() {
    this = TPositionalParameterPosition(result, _) or this = TNamedParameterPosition(result, _, _)
  }

  /** Gets the index among unlabeled parameters only. */
  int asPositionalIndex() { this = TPositionalParameterPosition(_, result) }

  string asNamed(int rnk) { this = TNamedParameterPosition(_, result, rnk) }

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
    result = this.asPositionalIndex().toString()
    or
    result = this.asNamed(_) + ":"
  }

  string toString() {
    this.isReceiver() and result = "receiver"
    or
    this.isCallee() and result = "callee"
    or
    this = TModeledParameterPosition(result)
    or
    result = "pos: " + this.asPositionalIndex()
    or
    exists(int rnk |
      result = "pos: " + this.getPosition() + ", name: " + this.asNamed(rnk) + ", rnk: " + rnk
    )
  }
}

private newtype TArgumentPosition =
  TReceiverArgumentPosition() or
  TCalleeArgumentPosition() or
  TPositionalArgumentPosition(int i, int ordinal) {
    exists(CallExpr c, Argument arg | arg = c.getArgument(i) and ordinal = arg.getPositionalIndex())
    or
    i = 0 and ordinal = 0 // The new value passed to a property setter.
  } or
  TNamedArgumentPosition(string name, int rnk) {
    rnk = getArgumentNameRank(_, _, name)
    or
    name = "#newValue" and rnk = 1 // The new value passed to a setter method.
  } or
  TModeledArgumentPosition(string operand) { operand = modelOperand() }

/** A position of an argument. */
class ArgumentPosition extends TArgumentPosition {
  predicate isReceiver() { this = TReceiverArgumentPosition() }

  predicate isCallee() { this = TCalleeArgumentPosition() }

  /** Gets the index of an unlabeled argument among all arguments, including labeled ones. */
  int asPosition() { this = TPositionalArgumentPosition(result, _) }

  /** Gets the index among unlabeled arguments only. */
  int asPositionalIndex() { this = TPositionalArgumentPosition(_, result) }

  string asNamed(int rnk) { this = TNamedArgumentPosition(result, rnk) }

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
    result = this.asPositionalIndex().toString()
    or
    result = this.asNamed(_) + ":"
  }

  string toString() {
    this.isReceiver() and result = "receiver"
    or
    this.isCallee() and result = "callee"
    or
    this = TModeledArgumentPosition(result)
    or
    result = "pos: " + this.asPosition()
    or
    exists(int rnk | result = "name: " + this.asNamed(rnk) + ", rnk: " + rnk)
  }
}

/** An argument position that is either `receiver` or `callee`. */
class ImplicitArgumentPosition extends ArgumentPosition {
  ImplicitArgumentPosition() { this.isReceiver() or this.isCallee() }
}

private predicate receiverCalleeOrLabelMatch(ParameterPosition ppos, ArgumentPosition apos) {
  ppos.isReceiver() and apos.isReceiver()
  or
  ppos.isCallee() and apos.isCallee()
  or
  exists(int rnk | ppos.asNamed(rnk) = apos.asNamed(rnk))
}

predicate typeInferenceParameterMatch(ParameterPosition ppos, ArgumentPosition apos) {
  receiverCalleeOrLabelMatch(ppos, apos)
  or
  // As an approximation, match unlabeled arguments (such as the first trailing
  // closure in Swift) by raw index, counting labeled arguments and parameters too.
  // TODO: Handle trailing closures whose index shifts when a defaulted parameter is skipped.
  ppos.getPosition() = apos.asPosition()
}

predicate dataFlowParameterMatch(ParameterPosition ppos, ArgumentPosition apos) {
  receiverCalleeOrLabelMatch(ppos, apos)
  or
  ppos.asPositionalIndex() = apos.asPositionalIndex()
  or
  // Legacy MaD does not distinguish repeated labels and counts only unlabeled arguments.
  ppos.getModelOperand() = apos.getSourceOperand()
  or
  ppos.getSourceOperand() = apos.getModelOperand()
  or
  ppos.getModelOperand() = apos.getModelOperand()
}

ParameterPosition getParameterPosition(Parameter p) {
  exists(Callable c, int i | p = c.getParameter(i) |
    result = TPositionalParameterPosition(i, p.getPositionalIndex())
    or
    exists(string name |
      result = TNamedParameterPosition(i, name, getParameterNameRank(c, p, name))
    )
  )
}

ArgumentPosition getArgumentPosition(CallExpr c, Argument arg) {
  exists(int i | arg = c.getArgument(i) |
    result = TPositionalArgumentPosition(i, arg.getPositionalIndex())
    or
    exists(string name | result = TNamedArgumentPosition(name, getArgumentNameRank(c, arg, name)))
  )
}

/** Gets the position of the new value passed to a setter. */
ArgumentPosition setterValueArgumentPosition(boolean isMethod) {
  // A setter method takes the new value as a named parameter, `#newValue`
  isMethod = true and result = TNamedArgumentPosition("#newValue", 1)
  or
  // A property setter takes the new value as its only parameter
  isMethod = false and result = TPositionalArgumentPosition(0, 0)
}
