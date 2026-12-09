/**
 * Provides logic for synthesizing parameters.
 */

private import unified
private import AstPlugin
private import NameBinding

// Rank repeated external names by their parameter index.
private int getExternalNameRank(Callable c, Parameter p, string name) {
  p =
    rank[result](Parameter p0, int i |
      p0 = c.getParameter(i) and
      name = p0.getExternalName()
    |
      p0 order by i
    )
}

private predicate parameterPosition(Callable c, Parameter p, int i, string name, int rnk) {
  p = c.getParameter(i) and
  (
    rnk = getExternalNameRank(c, p, name)
    or
    not exists(p.getExternalName()) and
    name = "" and
    rnk = 1
  )
}

private newtype TParameterPosition =
  TReceiverParameter() or
  TCalleeParameter() or
  MkParameterPosition(int i, string name, int rnk) {
    parameterPosition(_, _, i, name, rnk)
    or
    i = [0 .. any(FunctionExpr fe).getNumberOfImplicitParameters() - 1] and
    name = "" and
    rnk = 1
    or
    exists(ConstructorDeclaration cd |
      cd.hasModifier("generated") and
      defaultConstructorParameter(cd, i, name, _) and
      rnk = 1
    )
  }

class ParameterPosition extends TParameterPosition {
  predicate isReceiver() { this = TReceiverParameter() }

  predicate isCallee() { this = TCalleeParameter() }

  int asPosition() { this = MkParameterPosition(result, _, _) }

  string asNamed(int rnk) { this = MkParameterPosition(_, result, rnk) }

  string toString() {
    this.isReceiver() and
    result = "receiver"
    or
    this.isCallee() and
    result = "callee"
    or
    exists(int rnk |
      result = "pos: " + this.asPosition() + ", name: " + this.asNamed(rnk) + ", rnk: " + rnk
    )
  }
}

private newtype TParameterEx =
  TAstParameter(Parameter p) or
  TImplicitReceiverParameter(Callable c) {
    exists(LocalVariable v | v.isImplicitReceiverParameter(c))
  } or
  TImplicitCalleeParameter(Callable c) or
  TImplicitFunctionExprParameter(FunctionExpr fe, int i) {
    i = [0 .. fe.getNumberOfImplicitParameters() - 1]
  } or
  TDefaultConstructorParameter(ConstructorDeclaration cd, int i, string name, boolean hasDefault) {
    cd.hasModifier("generated") and
    defaultConstructorParameter(cd, i, name, hasDefault)
  }

final class ParameterEx = ParameterExImpl;

/**
 * A parameter from source code or a synthesized parameter.
 */
abstract private class ParameterExImpl extends TParameterEx {
  /**
   * Gets the source code parameter that this entity represents, if any.
   */
  Parameter asParameter() { this = TAstParameter(result) }

  /**
   * Holds if this entity represents a regular parameter from source code.
   */
  predicate isParameter() { exists(this.asParameter()) }

  /**
   * Holds if this entity represents an implicit receiver parameter of `c`.
   */
  predicate isImplicitReceiverParameter(Callable c) { this = TImplicitReceiverParameter(c) }

  /**
   * Holds if this entity represents an implicit callee parameter of `c`.
   *
   * Only used to model variable capture.
   */
  predicate isImplicitCalleeParameter(Callable c) { this = TImplicitCalleeParameter(c) }

  /** Holds if this entity represents implicit parameter `i` of `fe`. */
  predicate isImplicitFunctionExprParameter(FunctionExpr fe, int i) {
    this = TImplicitFunctionExprParameter(fe, i)
  }

  /** Holds if this entity represents parameter `i` of `fe`, explicit or implicit. */
  predicate isFunctionExprParameter(FunctionExpr fe, int i) {
    this.asParameter() = fe.getParameter(i)
    or
    this.isImplicitFunctionExprParameter(fe, i)
  }

  /**
   * Holds if this entity represents the `i`th parameter of the default
   * constructor `cd` with name `name`.
   */
  predicate isDefaultConstructorParameter(ConstructorDeclaration cd, int i, string name) {
    this = TDefaultConstructorParameter(cd, i, name, _)
  }

  /** Gets the callable that this parameter belongs to. */
  Callable getCallable() {
    this.asParameter() =
      [
        result.(FunctionDeclaration).getAParameter(),
        result.(ConstructorDeclaration).getAParameter(),
        result.(AccessorDeclaration).getAParameter(),
        result.(FunctionExpr).getAParameter()
      ]
    or
    this.isImplicitReceiverParameter(result)
    or
    this.isImplicitFunctionExprParameter(result, _)
    or
    this.isDefaultConstructorParameter(result, _, _)
    or
    this.isImplicitCalleeParameter(result)
  }

  abstract ParameterPosition getPosition();

  /** Gets the external name of this parameter, if any. */
  abstract string getExternalName();

  /** Holds if this parameter has a default value. */
  abstract predicate hasDefault();

  /** Gets the type declaration of this parameter, if any. */
  abstract AstNode getType();

  /**
   * Gets the control flow node associated with this parameter.
   */
  abstract ControlFlowNode getControlFlowNode();

  /** Gets a textual representation of this parameter. */
  abstract string toString();

  /** Gets the location of this parameter. */
  abstract Location getLocation();
}

private class AstParameterEx extends ParameterExImpl, TAstParameter {
  Parameter p;

  AstParameterEx() { this = TAstParameter(p) }

  override ParameterPosition getPosition() {
    exists(int i, string name, int rnk |
      parameterPosition(_, p, i, name, rnk) and
      result = MkParameterPosition(i, name, rnk)
    )
  }

  override string getExternalName() { result = p.getExternalName() }

  override predicate hasDefault() { exists(p.getDefault()) }

  override AstNode getType() { result = p.getType() }

  override ControlFlowNode getControlFlowNode() {
    result.injects(p.getPattern())
    or
    not exists(p.getPattern()) and
    result.injects(p)
  }

  override string toString() { result = p.toString() }

  override Location getLocation() { result = p.getLocation() }
}

private class ImplicitReceiverParameterEx extends ParameterExImpl, TImplicitReceiverParameter {
  Callable c;

  ImplicitReceiverParameterEx() { this = TImplicitReceiverParameter(c) }

  override ParameterPosition getPosition() { result.isReceiver() }

  override string getExternalName() { none() }

  override predicate hasDefault() { none() }

  override AstNode getType() { none() }

  override ControlFlowNode getControlFlowNode() {
    result.(ControlFlow::EntryNode).getEnclosingCallable() = c
  }

  override string toString() {
    exists(LocalVariable v |
      v.isImplicitReceiverParameter(c) and
      result = v.getName()
    )
  }

  override Location getLocation() { result = c.getLocation() }
}

private class ImplicitCalleeParameter extends ParameterExImpl, TImplicitCalleeParameter {
  Callable c;

  ImplicitCalleeParameter() { this = TImplicitCalleeParameter(c) }

  override ParameterPosition getPosition() { result.isCallee() }

  override string getExternalName() { none() }

  override predicate hasDefault() { none() }

  override AstNode getType() { none() }

  override ControlFlowNode getControlFlowNode() {
    result.(ControlFlow::EntryNode).getEnclosingCallable() = c
  }

  override string toString() { result = "implicit callee parameter" }

  override Location getLocation() { result = c.getLocation() }
}

/**
 * An implicit parameter of a function expression inferred from usage of
 * implicit parameters inside its body.
 */
private class ImplicitFunctionExprParameterEx extends ParameterExImpl,
  TImplicitFunctionExprParameter
{
  FunctionExpr fe;
  int i;

  ImplicitFunctionExprParameterEx() { this = TImplicitFunctionExprParameter(fe, i) }

  override ParameterPosition getPosition() { result = MkParameterPosition(i, "", 1) }

  override string getExternalName() { none() }

  override predicate hasDefault() { none() }

  override AstNode getType() { none() }

  override ControlFlowNode getControlFlowNode() {
    result.(ControlFlow::EntryNode).getEnclosingCallable() = fe
  }

  override string toString() { result = "implicit parameter " + i }

  override Location getLocation() { result = fe.getLocation() }
}

private class DefaultConstructorParameterEx extends ParameterExImpl, TDefaultConstructorParameter {
  ConstructorDeclaration cd;
  int i;
  string name;
  boolean hasDefault;

  DefaultConstructorParameterEx() { this = TDefaultConstructorParameter(cd, i, name, hasDefault) }

  override ParameterPosition getPosition() { result = MkParameterPosition(i, name, 1) }

  override AstNode getType() { defaultConstructorParameterType(cd, i, result) }

  override string getExternalName() { result = name }

  override predicate hasDefault() { hasDefault = true }

  override ControlFlowNode getControlFlowNode() {
    result.(ControlFlow::EntryNode).getEnclosingCallable() = cd
  }

  override string toString() { result = name + " [" + cd.getName() + " default constructor]" }

  override Location getLocation() { result = cd.getLocation() }
}
