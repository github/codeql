/**
 * Provides classes and predicates for determining "guard-controls"
 * relationships.
 *
 * In their most general form, these relate a guard expression, a value, and a
 * basic block, and state that execution of the basic block implies that
 * control flow must have passed through the guard in order to reach the basic
 * block, and when it did, the guard evaluated to the given value.
 *
 * For example, in `if (x == 0) { A }`, the guard `x == 0` evaluating to `true`
 * controls the basic block `A`, in this case because the true branch dominates
 * `A`, but more elaborate controls-relationships may also hold.
 * For example, in
 * ```java
 * int sz = a != null ? a.length : 0;
 * if (sz != 0) {
 *   // this block is controlled by:
 *   // sz != 0   evaluating to true
 *   // sz        evaluating to not 0
 *   // a.length  evaluating to not 0
 *   // a != null evaluating to true
 *   // a         evaluating to not null
 * }
 * ```
 *
 * The provided predicates are separated into general "controls" predicates and
 * "directly controls" predicates. The former use all possible implication
 * logic as described above, whereas the latter only use control flow dominance
 * of the corresponding conditional successor edges.
 *
 * In some cases, a guard may have a successor edge that can be relevant for
 * controlling the input to an SSA phi node, but does not dominate the
 * preceding block. To support this, the `hasBranchEdge` and
 * `controlsBranchEdge` predicates are provided, where the former only uses the
 * control flow graph similar to the `directlyControls` predicate, and the
 * latter uses the full implication logic.
 *
 * All of these predicates are also available in the more general form that refers
 * to `GuardValue`s instead of `boolean`s.
 *
 * The implementation is nested in two parameterized modules intended to
 * facilitate multiple instantiations of the nested module with different
 * precision levels. For example, more implications are available if the result
 * of Range Analysis is available, but Range Analysis depends on Guards. This
 * allows an initial instantiation of the `Logic` module without Range Analysis
 * that can be used as input to Range Analysis, and a second instantiation
 * using the result of Range Analysis to provide a final and more complete
 * controls relation.
 */
overlay[local?]
module;

private import codeql.controlflow.BasicBlock as BB
private import codeql.controlflow.SuccessorType
private import codeql.util.Boolean
private import codeql.util.Location
private import codeql.util.Unit

signature class TypSig;

signature module InputSig<LocationSig Location, TypSig ControlFlowNode, TypSig BasicBlock> {
  /** A control flow node indicating normal termination of a callable. */
  class NormalExitNode extends ControlFlowNode;

  class AstNode {
    /** Gets a textual representation of this AST node. */
    string toString();

    /** Gets the location of this AST node. */
    Location getLocation();
  }

  class Expr extends AstNode {
    /** Gets the associated control flow node. */
    ControlFlowNode getControlFlowNode();

    /** Gets the basic block containing this expression. */
    BasicBlock getBasicBlock();
  }

  /** Holds if `node` indicates that `e` evaluates to the value `s`. */
  default predicate nodeIsAfterValue(ControlFlowNode node, Expr e, ConditionalSuccessor s) {
    none()
  }

  /**
   * Holds if `node` is an additional node that indicates that the outer pattern of
   * `n` matches, but does not necessarily indicate that the whole pattern matches.
   */
  default predicate isAdditionalOuterPatternMatch(ControlFlowNode node, AstNode n) { none() }

  class ConstantValue {
    /** Gets a textual representation of this constant value. */
    string toString();
  }

  class ConstantExpr extends Expr {
    predicate isNull();

    boolean asBooleanValue();

    int asIntegerValue();

    ConstantValue asConstantValue();
  }

  class NonNullExpr extends Expr;

  class Case extends AstNode {
    Expr getSwitchExpr();

    AstNode getAPattern();
  }

  /** Holds if `c` is the default case in a legacy jump-table CFG. */
  default predicate isDefaultCase(Case c) { none() }

  /** Holds if the case `c` has a legacy jump-table CFG with a match edge from `bb1` to `bb2`. */
  default predicate caseMatchEdge(Case c, BasicBlock bb1, BasicBlock bb2) { none() }

  /**
   * A pattern that can match or fail to match a value.
   *
   * Sub patterns, if any, are treated conjunctively, which means they all must
   * match in order for the whole pattern to match (unless this pattern is an
   * `OrPattern` or a `NotPattern`).
   */
  class Pattern extends AstNode {
    Pattern getASubPattern();
  }

  /**
   * A pattern that matches when all of its nested patterns match, but does not
   * by itself perform any test.
   */
  class AndPattern extends Pattern;

  /**
   * A pattern that matches when any of its nested patterns match, but does not
   * by itself perform any test.
   */
  class OrPattern extends Pattern;

  /**
   * A pattern that matches when its nested pattern does not match, but does not
   * by itself perform any test.
   */
  class NotPattern extends Pattern {
    /** Gets the nested pattern that this pattern negates. */
    Pattern getNegatedPattern();
  }

  /**
   * A pattern matching expression.
   *
   * In Java this is `x instanceof Pattern`, and in C# this is `x is Pattern`.
   */
  class PatternMatchExpr extends Expr {
    /** Gets the expression being matched. */
    Expr getExpr();

    /** Gets the pattern being matched against. */
    AstNode getPattern();
  }

  /**
   * Holds if `subPattern` is a non-deconstructing sub-pattern of `pattern`,
   * such that the value being matched against `pattern` is the same as the
   * value being matched against `subPattern`.
   *
   * `AndPattern`, `OrPattern`, and `NotPattern` are automatically considered
   * non-deconstructing sub-patterns.
   */
  default predicate nonDeconstructingSubPattern(AstNode pattern, AstNode subPattern) { none() }

  class AndExpr extends Expr {
    /** Gets an operand of this expression. */
    Expr getAnOperand();
  }

  class OrExpr extends Expr {
    /** Gets an operand of this expression. */
    Expr getAnOperand();
  }

  class NotExpr extends Expr {
    /** Gets the operand of this expression. */
    Expr getOperand();
  }

  /**
   * An expression that has the same value as a specific sub-expression.
   *
   * For example, in Java, the assignment `x = rhs` has the same value as `rhs`.
   */
  class IdExpr extends Expr {
    Expr getEqualChildExpr();
  }

  /**
   * Holds if `eqtest` is an equality or inequality test between `left` and
   * `right`. The `polarity` indicates whether this is an equality test (true)
   * or inequality test (false).
   */
  predicate equalityTest(Expr eqtest, Expr left, Expr right, boolean polarity);

  class ConditionalExpr extends Expr {
    /** Gets the condition of this expression. */
    Expr getCondition();

    /** Gets the true branch of this expression. */
    Expr getThen();

    /** Gets the false branch of this expression. */
    Expr getElse();
  }

  class Parameter {
    /** Gets a textual representation of this parameter. */
    string toString();

    /** Gets the location of this parameter. */
    Location getLocation();
  }

  class ParameterPosition {
    /** Gets a textual representation of this element. */
    bindingset[this]
    string toString();
  }

  class ArgumentPosition {
    /** Gets a textual representation of this element. */
    bindingset[this]
    string toString();
  }

  /**
   * Holds if the parameter position `ppos` matches the argument position
   * `apos`.
   */
  bindingset[ppos, apos]
  predicate parameterMatch(ParameterPosition ppos, ArgumentPosition apos);

  /** A non-overridable method. */
  class NonOverridableMethod {
    Parameter getParameter(ParameterPosition ppos);

    /** Gets an expression being returned by this method. */
    Expr getAReturnExpr();
  }

  class NonOverridableMethodCall extends Expr {
    NonOverridableMethod getMethod();

    Expr getArgument(ArgumentPosition apos);
  }
}

/** Provides guards-related predicates and classes. */
module Make<
  LocationSig Location, BB::CfgSig<Location> Cfg,
  InputSig<Location, Cfg::ControlFlowNode, Cfg::BasicBlock> Input>
{
  private module Cfg_ = Cfg;

  private import Cfg_
  private import Input

  private newtype TAbstractSingleValue =
    TValueNull() or
    TValueBool(Boolean b) or
    TValueInt(int i) { exists(ConstantExpr c | c.asIntegerValue() = i) or i = 0 } or
    TValueConstant(ConstantValue c) { exists(ConstantExpr ce | ce.asConstantValue() = c) }

  private newtype TGuardValue =
    TValue(TAbstractSingleValue val, Boolean isVal) {
      val instanceof TValueBool implies isVal = true
    } or
    TIntRange(int bound, Boolean upper) {
      exists(ConstantExpr c | c.asIntegerValue() + [-1, 0, 1] = bound) and
      // exclude edge cases to avoid overflow issues when computing duals
      bound != 2147483647 and
      bound != -2147483648
    } or
    TMatch(Boolean matches) or
    TException(Boolean throws)

  private class AbstractSingleValue extends TAbstractSingleValue {
    /** Gets a textual representation of this value. */
    string toString() {
      result = "null" and this instanceof TValueNull
      or
      result = "true" and this = TValueBool(true)
      or
      result = "false" and this = TValueBool(false)
      or
      exists(int i | result = i.toString() and this = TValueInt(i))
      or
      exists(ConstantValue c | result = c.toString() and this = TValueConstant(c))
    }
  }

  /** An abstract value that a `Guard` may evaluate to. */
  class GuardValue extends TGuardValue {
    /**
     * Gets the dual value. Examples of dual values include:
     * - null vs. not null
     * - true vs. false
     * - evaluating to a specific value vs. evaluating to any other value
     * - a pattern matching successfully vs. not matching
     * - throwing an exception vs. not throwing an exception
     */
    GuardValue getDualValue() {
      exists(AbstractSingleValue val, boolean isVal |
        this = TValue(val, isVal) and
        result = TValue(val, isVal.booleanNot())
      )
      or
      exists(boolean b |
        this = TValue(TValueBool(b), true) and
        result = TValue(TValueBool(b.booleanNot()), true)
      )
      or
      exists(int bound, int d, boolean upper |
        upper = true and d = 1
        or
        upper = false and d = -1
      |
        this = TIntRange(bound, pragma[only_bind_into](upper)) and
        result = TIntRange(bound + d, pragma[only_bind_into](upper.booleanNot()))
      )
      or
      exists(boolean matches |
        this = TMatch(matches) and
        result = TMatch(matches.booleanNot())
      )
      or
      exists(boolean throws |
        this = TException(throws) and
        result = TException(throws.booleanNot())
      )
    }

    /** Holds if this value represents a single concrete value. */
    predicate isSingleton() { this = TValue(_, true) }

    /** Holds if this value represents `null`. */
    predicate isNullValue() { this.isNullness(true) }

    /** Holds if this value represents non-`null`. */
    predicate isNonNullValue() { this.isNullness(false) }

    /** Holds if this value represents `null` or non-`null` as indicated by `isNull`. */
    predicate isNullness(boolean isNull) { this = TValue(TValueNull(), isNull) }

    /** Gets the integer that this value represents, if any. */
    int asIntValue() { this = TValue(TValueInt(result), true) }

    /** Gets the boolean that this value represents, if any. */
    boolean asBooleanValue() { this = TValue(TValueBool(result), true) }

    /** Gets the constant that this value represents, if any. */
    ConstantValue asConstantValue() { this = TValue(TValueConstant(result), true) }

    /**
     * Holds if this value represents an integer range.
     *
     * If `upper = true` the range is `(-infinity, bound]`.
     * If `upper = false` the range is `[bound, infinity)`.
     */
    predicate isIntRange(int bound, boolean upper) { this = TIntRange(bound, upper) }

    /** Holds if this value represents a successful pattern match. */
    predicate isMatch() { this = TMatch(true) }

    /** Holds if this value represents an unsuccessful pattern match. */
    predicate isNonMatch() { this = TMatch(false) }

    /** Holds if this value represents a pattern match with the given outcome. */
    predicate isMatch(boolean outcome) { this = TMatch(outcome) }

    /** Holds if this value represents throwing an exception (or exiting). */
    predicate isThrowsException() { this = TException(true) }

    /** Gets a textual representation of this value. */
    string toString() {
      exists(AbstractSingleValue val |
        this = TValue(val, true) and result = val.toString()
        or
        this = TValue(val, false) and result = "not " + val.toString()
      )
      or
      exists(int bound |
        this = TIntRange(bound, true) and result = "Upper bound " + bound.toString()
        or
        this = TIntRange(bound, false) and result = "Lower bound " + bound.toString()
      )
      or
      exists(boolean matches | this = TMatch(matches) |
        matches = true and result = "match"
        or
        matches = false and result = "no match"
      )
      or
      exists(boolean throws | this = TException(throws) |
        throws = true and result = "exception"
        or
        throws = false and result = "no exception"
      )
    }
  }

  bindingset[a, b]
  pragma[inline_late]
  private predicate disjointValues(GuardValue a, GuardValue b) {
    a = b.getDualValue()
    or
    exists(AbstractSingleValue a1, AbstractSingleValue b1 |
      a = TValue(a1, true) and
      b = TValue(b1, true) and
      a1 != b1
    )
    or
    exists(int upperbound, int lowerbound |
      a = TIntRange(upperbound, true) and b = TIntRange(lowerbound, false)
      or
      b = TIntRange(upperbound, true) and a = TIntRange(lowerbound, false)
    |
      upperbound < lowerbound
    )
    or
    exists(int bound, boolean upper, int k |
      a = TIntRange(bound, upper) and b.asIntValue() = k
      or
      b = TIntRange(bound, upper) and a.asIntValue() = k
    |
      upper = true and bound < k
      or
      upper = false and bound > k
    )
  }

  private predicate constantHasValue(ConstantExpr c, GuardValue v) {
    c.isNull() and v.isNullValue()
    or
    v.asBooleanValue() = c.asBooleanValue()
    or
    v.asIntValue() = c.asIntegerValue()
    or
    v.asConstantValue() = c.asConstantValue()
  }

  private predicate trivialHasValue(Expr e, GuardValue v) {
    constantHasValue(e, v)
    or
    e instanceof NonNullExpr and v.isNonNullValue()
  }

  /** Holds if `t` is an exception-like successor type. */
  private predicate exceptionLike(SuccessorType t) {
    t instanceof ExceptionSuccessor or
    t instanceof ExitSuccessor
  }

  private predicate exceptionBranchPoint(BasicBlock bb1, BasicBlock normalSucc, BasicBlock excSucc) {
    exists(SuccessorType norm, SuccessorType exc |
      bb1.getASuccessor(norm) = normalSucc and
      bb1.getASuccessor(exc) = excSucc and
      normalSucc != excSucc and
      exceptionLike(exc) and
      not exceptionLike(norm)
    )
  }

  private predicate branchEdge(BasicBlock bb1, BasicBlock bb2, GuardValue v) {
    exists(ConditionalSuccessor s | bb1.getASuccessor(s) = bb2 |
      s instanceof NullnessSuccessor and v = TValue(TValueNull(), s.getValue())
      or
      s instanceof BooleanSuccessor and v = TValue(TValueBool(s.getValue()), true)
      or
      s instanceof MatchingSuccessor and v = TMatch(s.getValue())
    )
    or
    exceptionBranchPoint(bb1, bb2, _) and v = TException(false)
    or
    exceptionBranchPoint(bb1, _, bb2) and v = TException(true)
  }

  private predicate caseBranchEdge(BasicBlock bb1, BasicBlock bb2, GuardValue v, Case c) {
    v.asBooleanValue() = true and
    caseMatchEdge(c, bb1, bb2)
  }

  private predicate equalityTestSymmetric(Expr eqtest, Expr e1, Expr e2, boolean eqval) {
    equalityTest(eqtest, e1, e2, eqval)
    or
    equalityTest(eqtest, e2, e1, eqval)
  }

  private predicate exprMatch(Expr e, AstNode pattern) {
    exists(Case c |
      e = c.getSwitchExpr() and
      pattern = c.getAPattern()
    )
    or
    exists(PatternMatchExpr pm |
      e = pm.getExpr() and
      pattern = pm.getPattern()
    )
    or
    exists(AstNode parent | exprMatch(e, parent) |
      nonDeconstructingSubPattern(parent, pattern)
      or
      pattern = parent.(AndPattern).getASubPattern()
      or
      pattern = parent.(OrPattern).getASubPattern()
      or
      pattern = parent.(NotPattern).getASubPattern()
    )
  }

  // legacy C++ support
  private predicate constcaseEquality(PreGuard g, Expr e1, ConstantExpr e2) {
    exists(Case c |
      caseMatchEdge(c, _, _) and
      g = c and
      e1 = c.getSwitchExpr() and
      e2 = c.getAPattern()
    )
  }

  /**
   * Holds if the fact that `e` evaluates to the value `v` is represented by a
   * node in the basic block `bb` and not by a branch edge.
   *
   * For example, this holds for short-circuiting boolean expressions like
   * `a || b` and disjunctive patterns like `p or q`, where the control-flow
   * branching happens at the operands, while the nodes for the implied value
   * of the entire expression or pattern occur later within subsequent basic blocks.
   */
  private predicate midBlockGuard(Expr e, BasicBlock bb, GuardValue v) {
    exists(ControlFlowNode node, ConditionalSuccessor s |
      nodeIsAfterValue(node, e, s) and
      bb.getNode(_) = node and
      not e.(PreGuard).hasValueBranchEdge(_, bb, v) and
      (
        s instanceof BooleanSuccessor and v.asBooleanValue() = s.getValue()
        or
        s instanceof MatchingSuccessor and
        v.isMatch(s.getValue()) and
        (
          bb.getNode(0) = node
          or
          isAdditionalOuterPatternMatch(_, e)
        )
      )
    )
  }

  final private class FinalAstNode = AstNode;

  /**
   * A guard. This may be any expression whose value determines subsequent
   * control flow. It may also be a switch case, which as a guard is considered
   * to evaluate to either true or false depending on whether the case matches.
   */
  final class PreGuard extends FinalAstNode {
    /**
     * Holds if this guard evaluating to `v` corresponds to taking the edge
     * from `bb1` to `bb2`. For ordinary conditional branching this guard is
     * the last node in `bb1`, but for switch case matching it is the switch
     * expression, which may either be in `bb1` or an earlier basic block.
     */
    predicate hasValueBranchEdge(BasicBlock bb1, BasicBlock bb2, GuardValue v) {
      bb1.getLastNode() = this.(Expr).getControlFlowNode() and
      branchEdge(bb1, bb2, v) and
      not this instanceof Case and
      not isAdditionalOuterPatternMatch(bb2.getNode(0), this)
      or
      // legacy C++ support
      caseBranchEdge(bb1, bb2, v, this)
    }

    /**
     * Holds if this guard evaluating to `v` directly controls the basic block `bb`.
     *
     * That is, `bb` is dominated by the `v`-successor edge of this guard.
     */
    predicate directlyValueControls(BasicBlock bb, GuardValue v) {
      exists(BasicBlock guard, BasicBlock succ |
        this.hasValueBranchEdge(guard, succ, v) and
        dominatingEdge(guard, succ) and
        succ.dominates(bb)
      )
      or
      exists(BasicBlock guard |
        midBlockGuard(this, guard, v) and
        guard.dominates(bb)
      )
    }

    /**
     * Holds if this guard is the last node in `bb1` and that its successor is
     * `bb2` exactly when evaluating to `branch`.
     */
    predicate hasBranchEdge(BasicBlock bb1, BasicBlock bb2, boolean branch) {
      this.hasValueBranchEdge(bb1, bb2, any(GuardValue gv | gv.asBooleanValue() = branch))
    }

    /**
     * Holds if this guard evaluating to `branch` directly controls the basic
     * block `bb`.
     *
     * That is, `bb` is dominated by the `branch`-successor edge of this guard.
     */
    predicate directlyControls(BasicBlock bb, boolean branch) {
      this.directlyValueControls(bb, any(GuardValue gv | gv.asBooleanValue() = branch))
    }

    /**
     * Holds if this guard tests equality between `e1` and `e2` upon evaluating
     * to `eqval`.
     */
    predicate isEquality(Expr e1, Expr e2, GuardValue eqval) {
      equalityTestSymmetric(this, e1, e2, eqval.asBooleanValue())
      or
      exprMatch(e1, this) and this = e2 and eqval.isMatch()
      or
      exprMatch(e2, this) and this = e1 and eqval.isMatch()
      or
      // legacy C++ support
      constcaseEquality(this, e1, e2) and eqval.asBooleanValue() = true
      or
      constcaseEquality(this, e2, e1) and eqval.asBooleanValue() = true
    }

    /**
     * Gets the basic block of this guard. For expressions, this is the basic
     * block of the expression itself, and for switch cases, this is the basic
     * block of the expression being compared against the cases.
     */
    BasicBlock getBasicBlock() {
      result = this.(Expr).getBasicBlock()
      or
      result = this.(Case).getSwitchExpr().getBasicBlock()
    }
  }

  private Expr getBranchExpr(ConditionalExpr cond, boolean branch) {
    branch = true and result = cond.getThen()
    or
    branch = false and result = cond.getElse()
  }

  private predicate baseImpliesStep(PreGuard g1, GuardValue v1, PreGuard g2, GuardValue v2) {
    g1.(AndExpr).getAnOperand() = g2 and v1.asBooleanValue() = true and v2 = v1
    or
    g1.(OrExpr).getAnOperand() = g2 and v1.asBooleanValue() = false and v2 = v1
    or
    g1.(NotExpr).getOperand() = g2 and v1.asBooleanValue().booleanNot() = v2.asBooleanValue()
    or
    not g1 instanceof OrPattern and
    not g1 instanceof NotPattern and
    g1.(Pattern).getASubPattern() = g2 and
    v1.isMatch() and
    v2 = v1
    or
    g1.(OrPattern).getASubPattern() = g2 and v1.isNonMatch() and v2 = v1
    or
    exists(boolean match |
      g2 = g1.(NotPattern).getNegatedPattern() and
      v1.isMatch(match) and
      v2.isMatch(match.booleanNot())
    )
    or
    exists(GuardValue eqval, ConstantExpr constant, GuardValue cv |
      g1.isEquality(g2, constant, eqval) and
      constantHasValue(constant, cv)
    |
      v1 = eqval and v2 = cv
      or
      v1 = eqval.getDualValue() and v2 = cv.getDualValue()
    )
    or
    exists(Case c |
      // A switch without an explicit expression is treated as matching the boolean value 'true'.
      // This is valid syntax in e.g. Go and Ruby
      g1 = c.getAPattern() and
      not exists(c.getSwitchExpr()) and
      g2 = g1 and
      v1 = TMatch(v2.asBooleanValue())
    )
    or
    exists(NonNullExpr nonnull |
      g1.isEquality(g2, nonnull, v1) and
      v2.isNonNullValue() and
      not g2 instanceof NonNullExpr // disregard trivial guard
    )
    or
    exists(Case c1, Expr switchExpr |
      g1 = c1 and
      isDefaultCase(c1) and
      c1.getSwitchExpr() = switchExpr and
      v1.asBooleanValue() = true and
      g2.(Case).getSwitchExpr() = switchExpr and
      v2.asBooleanValue() = false and
      g1 != g2
    )
    or
    g1 = any(PatternMatchExpr pme | g2 = pme.getPattern()) and
    v2.isMatch(v1.asBooleanValue())
  }

  private predicate normalExitBlock(BasicBlock bb) { bb.getNode(_) instanceof NormalExitNode }

  signature module LogicInputSig {
    class SsaDefinition {
      /** Gets the basic block to which this SSA definition belongs. */
      BasicBlock getBasicBlock();

      Expr getARead();

      /** Gets a textual representation of this SSA definition. */
      string toString();

      /** Gets the location of this SSA definition. */
      Location getLocation();
    }

    class SsaExplicitWrite extends SsaDefinition {
      Expr getValue();
    }

    class SsaPhiDefinition extends SsaDefinition {
      /** Holds if `inp` is an input to the phi node along the edge originating in `bb`. */
      predicate hasInputFromBlock(SsaDefinition inp, BasicBlock bb);
    }

    class SsaParameterInit extends SsaDefinition {
      Parameter getParameter();
    }

    /**
     * Holds if `def` supplies an implicit return value of `method`.
     *
     * This supports languages where a return statement can return a named result
     * without containing a return expression.
     */
    default predicate implicitReturnDefinition(NonOverridableMethod method, SsaDefinition def) {
      none()
    }

    /**
     * Holds if `def` has the known abstract value `value`, even though it does
     * not expose a source expression through `SsaExplicitWrite`.
     */
    default predicate additionalSsaDefinitionValue(SsaDefinition def, GuardValue value) { none() }

    /**
     * Holds if `def` defines the implicit return value represented by `method`, or is an SSA
     * definition traversed while determining that value.
     */
    default predicate relevantImplicitReturnSsaDefinition(
      NonOverridableMethod method, SsaDefinition def
    ) {
      none()
    }

    /**
     * Holds if `guard` evaluating to `val` ensures that:
     * `e <= k` when `upper = true`
     * `e >= k` when `upper = false`
     */
    default predicate rangeGuard(PreGuard guard, GuardValue val, Expr e, int k, boolean upper) {
      none()
    }

    /**
     * Holds if `guard` evaluating to `val` ensures that:
     * `e == null` when `isNull = true`
     * `e != null` when `isNull = false`
     */
    default predicate additionalNullCheck(PreGuard guard, GuardValue val, Expr e, boolean isNull) {
      none()
    }

    /**
     * Holds if the assumption that `g1` has been evaluated to `v1` implies that
     * `g2` has been evaluated to `v2`, that is, the evaluation of `g2` to `v2`
     * dominates the evaluation of `g1` to `v1`.
     */
    default predicate additionalImpliesStep(PreGuard g1, GuardValue v1, PreGuard g2, GuardValue v2) {
      none()
    }
  }

  /**
   * Provides the `Guard` class with suitable 'controls' predicates augmented
   * with logical implications based on SSA.
   */
  module Logic<LogicInputSig LogicInput> {
    private import LogicInput

    bindingset[bb1, bb2]
    pragma[inline_late]
    private predicate strictlyDominatesCheck(BasicBlock bb1, BasicBlock bb2) {
      bb1.strictlyDominates(bb2)
    }

    /**
     * Holds if `guard` evaluating to `v` directly controls `phi` taking the value
     * `inp`. This means that `guard` evaluating to `v` must control all the input
     * edges to `phi` that read `inp`.
     *
     * We also require that `guard` dominates `phi` in order to allow logical inferences
     * from the value of `phi` to the value of `guard`.
     *
     * Trivial cases where `guard` controls `phi` itself are excluded, since that makes
     * logical inferences from `phi` to `guard` trivial and irrelevant.
     */
    private predicate guardControlsPhiBranch(
      Guard guard, GuardValue v, SsaPhiDefinition phi, SsaDefinition inp
    ) {
      exists(BasicBlock bbPhi |
        phi.hasInputFromBlock(inp, _) and
        phi.getBasicBlock() = bbPhi and
        strictlyDominatesCheck(guard.getBasicBlock(), bbPhi) and
        not guard.directlyValueControls(bbPhi, _) and
        forex(BasicBlock bbInput | phi.hasInputFromBlock(inp, bbInput) |
          guard.directlyValueControls(bbInput, v) or
          guard.hasValueBranchEdge(bbInput, bbPhi, v)
        )
      )
    }

    private predicate ssaDefinitionHasValue(SsaDefinition def, GuardValue value) {
      exists(SsaExplicitWrite write | def = write and exprHasValue(write.getValue(), value))
      or
      additionalSsaDefinitionValue(def, value)
    }

    /**
     * Holds if `phi` takes an input with value `inputValue` exactly when `guard`
     * is `v`. That is, `guard == v` directly controls that input and
     * `guard == v.getDualValue()`
     * directly controls all other inputs to `phi`.
     *
     * This makes `phi` similar to the conditional
     * `phi = guard==v ? inputValue : ...`.
     */
    private predicate guardDeterminesPhiInput(
      Guard guard, GuardValue v, SsaPhiDefinition phi, GuardValue inputValue
    ) {
      exists(GuardValue dv, SsaDefinition inp |
        // The `forall` below implies that there's only one `inp` guarded by
        // `guard == v`, but checking this upfront using `unique` as opposed to
        // merely stating `guardControlsPhiBranch(guard, v, phi, inp)` improves
        // performance of the `forall` check.
        inp = unique(SsaDefinition inp0 | guardControlsPhiBranch(guard, v, phi, inp0)) and
        ssaDefinitionHasValue(inp, inputValue) and
        dv = v.getDualValue() and
        forall(SsaDefinition other | phi.hasInputFromBlock(other, _) and other != inp |
          guardControlsPhiBranch(guard, dv, phi, other)
        )
      )
    }

    pragma[nomagic]
    private predicate guardChecksEqualVars(
      Guard guard, SsaDefinition v1, SsaDefinition v2, boolean branch
    ) {
      equalityTestSymmetric(guard, v1.getARead(), v2.getARead(), branch)
    }

    private predicate guardReadsSsaVar(Guard guard, SsaDefinition def) {
      def.getARead() = guard
      or
      // A read of `y` can be considered as a read of `x` if guarded by `x == y`.
      exists(Guard eqtest, SsaDefinition other, boolean branch |
        guardChecksEqualVars(eqtest, def, other, branch) and
        other.getARead() = guard and
        eqtest.directlyControls(guard.getBasicBlock(), branch)
      )
      or
      // An expression `x = ...` can be considered as a read of `x`.
      guard.(IdExpr).getEqualChildExpr() = def.(SsaExplicitWrite).getValue()
    }

    private predicate valueStep(Expr e1, Expr e2) {
      e2.(ConditionalExpr).getThen() = e1 or
      e2.(ConditionalExpr).getElse() = e1 or
      e2.(IdExpr).getEqualChildExpr() = e1
    }

    /**
     * Gets a sub-expression of `e` whose value can flow to `e` through
     * `valueStep`s
     */
    private Expr possibleValue(Expr e) {
      result = possibleValue(any(Expr e1 | valueStep(e1, e)))
      or
      result = e and not valueStep(_, e)
    }

    /**
     * Gets an ultimate definition of `v` that is not itself a phi node. The
     * boolean `fromBackEdge` indicates whether the flow from `result` to `v` goes
     * through a back edge.
     */
    private SsaDefinition getAnUltimateDefinition(SsaDefinition v, boolean fromBackEdge) {
      result = v and not v instanceof SsaPhiDefinition and fromBackEdge = false
      or
      exists(SsaDefinition inp, BasicBlock bb, boolean fbe |
        v.(SsaPhiDefinition).hasInputFromBlock(inp, bb) and
        result = getAnUltimateDefinition(inp, fbe) and
        (if v.getBasicBlock().dominates(bb) then fromBackEdge = true else fromBackEdge = fbe)
      )
    }

    /**
     * Holds if `v` can have a value that is not representable as a `GuardValue`.
     */
    private predicate hasPossibleUnknownValue(SsaDefinition v) {
      exists(SsaDefinition def | def = getAnUltimateDefinition(v, _) |
        not exists(def.(SsaExplicitWrite).getValue())
        or
        exists(Expr e | e = possibleValue(def.(SsaExplicitWrite).getValue()) |
          not constantHasValue(e, _)
        )
      )
    }

    /**
     * Holds if `e` equals `k` and may be assigned to `v`. The boolean
     * `fromBackEdge` indicates whether the flow from `e` to `v` goes through a
     * back edge.
     *
     * This predicate is restricted to cases where all such possible values are
     * constants, which means that the `GuardValue`s are singleton values.
     */
    private predicate possibleValue(SsaDefinition v, boolean fromBackEdge, Expr e, GuardValue k) {
      not hasPossibleUnknownValue(v) and
      exists(SsaExplicitWrite def |
        def = getAnUltimateDefinition(v, fromBackEdge) and
        e = possibleValue(def.getValue()) and
        constantHasValue(e, k)
      )
    }

    /**
     * Holds if `e` equals `k` and may be assigned to `v` without going through
     * back edges, and all other possible ultimate definitions of `v` are different
     * from `k`. The trivial case where `v` is an `SsaExplicitWrite` with `e` as
     * the only possible value is excluded.
     */
    private predicate uniqueValue(SsaDefinition v, Expr e, GuardValue k) {
      possibleValue(v, false, e, k) and
      not possibleValue(v, true, e, k) and
      // there's only one expression with the value `k`
      e = unique(Expr e0 | possibleValue(v, _, e0, k)) and
      // and `v` has at least two possible values
      2 <= strictcount(GuardValue k0 | possibleValue(v, _, _, k0))
    }

    /**
     * Holds if `phi` has exactly two inputs, `def1` and `e2`, and that `def1`
     * does not come from a back-edge into `phi`.
     */
    private predicate phiWithTwoInputs(SsaPhiDefinition phi, SsaDefinition def1, Expr e2) {
      exists(SsaExplicitWrite def2, BasicBlock bb1 |
        2 = strictcount(SsaDefinition inp, BasicBlock bb | phi.hasInputFromBlock(inp, bb)) and
        phi.hasInputFromBlock(def1, bb1) and
        phi.hasInputFromBlock(def2, _) and
        def1 != def2 and
        not phi.getBasicBlock().dominates(bb1) and
        def2.getValue() = e2
      )
    }

    private predicate impliesStep1(Guard g1, GuardValue v1, Guard g2, GuardValue v2) {
      baseImpliesStep(g1, v1, g2, v2)
      or
      exists(SsaDefinition def, Expr e, BasicBlock bb1 |
        // If `def = g2 ? v1 : ...` and all other assignments to `def` are different from
        // `v1` then a guard proving `def == v1` ensures that `g2` evaluates to `v2`.
        uniqueValue(def, e, v1) and
        guardReadsSsaVar(g1, def) and
        g2.directlyValueControls(e.getBasicBlock(), v2) and
        bb1 = g1.getBasicBlock() and
        not g2.directlyValueControls(bb1, v2)
      )
      or
      exists(int k, boolean upper |
        rangeGuard(g1, v1, g2, k, upper) and
        v2 = TIntRange(k, upper)
      )
      or
      exists(boolean isNull |
        additionalNullCheck(g1, v1, g2, isNull) and
        v2.isNullness(isNull) and
        not (g2 instanceof NonNullExpr and isNull = false) // disregard trivial guard
      )
    }

    /**
     * Holds if `g` evaluating to `v` implies that `def` evaluates to `ssaVal`.
     * The included set of implications is somewhat restricted to avoid a
     * recursive dependency on `exprHasValue`.
     */
    private predicate baseSsaValueCheck(SsaDefinition def, GuardValue ssaVal, Guard g, GuardValue v) {
      exists(Guard g0, GuardValue v0 |
        guardReadsSsaVar(g0, def) and v0 = ssaVal
        or
        baseSsaValueCheck(def, ssaVal, g0, v0)
      |
        impliesStep1(g, v, g0, v0)
        or
        additionalImpliesStep(g, v, g0, v0)
      )
    }

    private predicate exprHasValue(Expr e, GuardValue v) {
      constantHasValue(e, v)
      or
      e instanceof NonNullExpr and v.isNonNullValue()
      or
      exprHasValue(e.(IdExpr).getEqualChildExpr(), v)
      or
      exists(ConditionalExpr cond | cond = e |
        exprHasValue(cond.getThen(), v) and exprHasValue(cond.getElse(), v)
      )
      or
      exists(SsaDefinition def, Guard g, GuardValue gv |
        e = def.getARead() and
        g.directlyValueControls(e.getBasicBlock(), gv) and
        baseSsaValueCheck(def, v, g, gv)
      )
      or
      exists(SsaExplicitWrite def |
        exprHasValue(def.getValue(), v) and
        e = def.getARead()
      )
    }

    private predicate impliesStep2(Guard g1, GuardValue v1, Guard g2, GuardValue v2) {
      (
        impliesStep1(g1, v1, g2, v2)
        or
        exists(Expr nonnull |
          exprHasValue(nonnull, v2) and
          g1.isEquality(g2, nonnull, v1) and
          v2.isNonNullValue()
        )
      ) and
      not trivialHasValue(g2, v2) // disregard trivial guard
    }

    bindingset[g1, v1]
    pragma[inline_late]
    private predicate unboundImpliesStep(Guard g1, GuardValue v1, Guard g2, GuardValue v2) {
      g1.(IdExpr).getEqualChildExpr() = g2 and v1 = v2 and not v1 instanceof TException
      or
      exists(ConditionalExpr cond, boolean branch, Expr e, GuardValue ev |
        cond = g1 and
        e = getBranchExpr(cond, branch) and
        exprHasValue(e, ev) and
        disjointValues(v1, ev)
      |
        // g1 === g2 ? e : ...;
        // g1 === g2 ? ... : e;
        g2 = cond.getCondition() and
        v2.asBooleanValue() = branch.booleanNot()
        or
        // g1 === ... ? g2 : e
        // g1 === ... ? e : g2
        g2 = getBranchExpr(cond, branch.booleanNot()) and
        v2 = v1 and
        not trivialHasValue(g2, v2) // disregard trivial guard
      )
    }

    bindingset[def1, v1]
    pragma[inline_late]
    private predicate impliesStepSsaGuard(SsaDefinition def1, GuardValue v1, Guard g2, GuardValue v2) {
      def1.(SsaExplicitWrite).getValue() = g2 and
      v1 = v2 and
      not trivialHasValue(g2, v2) // disregard trivial guard
      or
      exists(GuardValue ev |
        guardDeterminesPhiInput(g2, v2.getDualValue(), def1, ev) and
        disjointValues(v1, ev)
      )
    }

    bindingset[def1, v]
    pragma[inline_late]
    private predicate impliesStepSsa(SsaDefinition def1, GuardValue v, SsaDefinition def2) {
      exists(Expr e, GuardValue ev |
        phiWithTwoInputs(def1, def2, e) and
        exprHasValue(e, ev) and
        disjointValues(v, ev)
      )
    }

    private signature predicate baseGuardValueSig(Guard guard, GuardValue v);

    cached
    private module Cached {
      /**
       * Calculates the transitive closure of all the guard implication steps
       * starting from a given set of base cases.
       */
      cached
      module ImpliesTC<baseGuardValueSig/2 baseGuardValue> {
        /**
         * Holds if `tgtGuard` evaluating to `tgtVal` implies that `guard`
         * evaluates to `v`.
         */
        pragma[nomagic]
        cached
        predicate guardControls(Guard guard, GuardValue v, Guard tgtGuard, GuardValue tgtVal) {
          baseGuardValue(tgtGuard, tgtVal) and
          guard = tgtGuard and
          v = tgtVal
          or
          exists(Guard g0, GuardValue v0 |
            guardControls(g0, v0, tgtGuard, tgtVal) and
            impliesStep2(g0, v0, guard, v)
          )
          or
          exists(Guard g0, GuardValue v0 |
            guardControls(g0, v0, tgtGuard, tgtVal) and
            unboundImpliesStep(g0, v0, guard, v)
          )
          or
          exists(SsaDefinition def0, GuardValue v0 |
            ssaControls(def0, v0, tgtGuard, tgtVal) and
            impliesStepSsaGuard(def0, v0, guard, v)
          )
          or
          exists(Guard g0, GuardValue v0 |
            guardControls(g0, v0, tgtGuard, tgtVal) and
            WrapperGuard::wrapperImpliesStep(g0, v0, guard, v)
          )
          or
          exists(Guard g0, GuardValue v0 |
            guardControls(g0, v0, tgtGuard, tgtVal) and
            additionalImpliesStep(g0, v0, guard, v)
          )
          or
          baseGuardValue(tgtGuard, tgtVal) and
          disjunctiveGuardControls(guard, v, tgtGuard, tgtVal)
        }

        /**
         * Holds if `tgtGuard` evaluating to `tgtVal` implies that `def`
         * evaluates to `v`.
         */
        pragma[nomagic]
        cached
        predicate ssaControls(SsaDefinition def, GuardValue v, Guard tgtGuard, GuardValue tgtVal) {
          exists(Guard g0 |
            guardControls(g0, v, tgtGuard, tgtVal) and
            guardReadsSsaVar(g0, def)
          )
          or
          exists(SsaDefinition def0 |
            ssaControls(def0, v, tgtGuard, tgtVal) and
            impliesStepSsa(def0, v, def)
          )
        }
      }

      /**
       * Holds if `guard` evaluating to `v` implies that `e` is guaranteed to be
       * null if `isNull` is true, and non-null if `isNull` is false.
       */
      cached
      predicate nullGuard(Guard guard, GuardValue v, Expr e, boolean isNull) {
        impliesStep2(guard, v, e, any(GuardValue gv | gv.isNullness(isNull))) or
        WrapperGuard::wrapperImpliesStep(guard, v, e, any(GuardValue gv | gv.isNullness(isNull))) or
        additionalImpliesStep(guard, v, e, any(GuardValue gv | gv.isNullness(isNull)))
      }
    }

    private import Cached

    predicate nullGuard = Cached::nullGuard/4;

    private predicate hasAValueBranchEdge(Guard guard, GuardValue v) {
      guard.hasValueBranchEdge(_, _, v)
      or
      midBlockGuard(guard, _, v)
    }

    private module BranchImplies = ImpliesTC<hasAValueBranchEdge/2>;

    private predicate guardControlsBranchEdge(
      Guard guard, BasicBlock bb1, BasicBlock bb2, GuardValue v
    ) {
      exists(Guard g0, GuardValue v0 |
        g0.hasValueBranchEdge(bb1, bb2, v0) and
        BranchImplies::guardControls(guard, v, g0, v0)
      )
    }

    private predicate guardControlsBlock(Guard guard, BasicBlock bb, GuardValue v) {
      exists(Guard g0, GuardValue v0 |
        midBlockGuard(g0, bb, v0) and
        BranchImplies::guardControls(guard, v, g0, v0)
      )
    }

    /**
     * Holds if `def` evaluating to `v` controls the control-flow branch
     * edge from `bb1` to `bb2`. That is, following the edge from `bb1` to
     * `bb2` implies that `def` evaluated to `v`.
     */
    predicate ssaControlsBranchEdge(SsaDefinition def, BasicBlock bb1, BasicBlock bb2, GuardValue v) {
      exists(Guard g0, GuardValue v0 |
        g0.hasValueBranchEdge(bb1, bb2, v0) and
        BranchImplies::ssaControls(def, v, g0, v0)
      )
    }

    /**
     * Holds if `def` evaluating to `v` controls the basic block `bb`.
     * That is, execution of `bb` implies that `def` evaluated to `v`.
     */
    pragma[nomagic]
    predicate ssaControls(SsaDefinition def, BasicBlock bb, GuardValue v) {
      exists(BasicBlock guard, BasicBlock succ |
        ssaControlsBranchEdge(def, guard, succ, v) and
        dominatingEdge(guard, succ) and
        succ.dominates(bb)
      )
      or
      exists(Guard g0, BasicBlock guardbb, GuardValue v0 |
        midBlockGuard(g0, guardbb, v0) and
        BranchImplies::ssaControls(def, v, g0, v0) and
        guardbb.dominates(bb)
      )
    }

    private import DisjunctiveGuard

    private module DisjunctiveGuard {
      /**
       * Holds if `disjunction` evaluating to `val` means that either
       * `disjunct1` or `disjunct2` is `val`.
       */
      private predicate disjunction(
        Guard disjunction, GuardValue val, Guard disjunct1, Guard disjunct2
      ) {
        2 =
          strictcount(Guard op |
            disjunction.(OrExpr).getAnOperand() = op or disjunction.(AndExpr).getAnOperand() = op
          ) and
        disjunct1 != disjunct2 and
        (
          exists(OrExpr d | d = disjunction |
            d.getAnOperand() = disjunct1 and
            d.getAnOperand() = disjunct2 and
            val.asBooleanValue() = true
          )
          or
          exists(AndExpr d | d = disjunction |
            d.getAnOperand() = disjunct1 and
            d.getAnOperand() = disjunct2 and
            val.asBooleanValue() = false
          )
        )
      }

      private predicate disjunct(Guard guard, GuardValue val) { disjunction(_, val, guard, _) }

      module DisjunctImplies = ImpliesTC<disjunct/2>;

      /**
       * Holds if one of the disjuncts in `disjunction` evaluating to `dv` implies that `def`
       * evaluates to `v`. The other disjunct is `otherDisjunct`.
       */
      pragma[nomagic]
      private predicate ssaControlsDisjunct(
        SsaDefinition def, GuardValue v, Guard disjunction, Guard otherDisjunct, GuardValue dv
      ) {
        exists(Guard disjunct |
          disjunction(disjunction, dv, disjunct, otherDisjunct) and
          DisjunctImplies::ssaControls(def, v, disjunct, dv)
        )
      }

      /**
       * Holds if the disjunction of `def` evaluating to `v` and
       * `otherDisjunct` evaluating to `dv` controls `bb`.
       */
      pragma[nomagic]
      private predicate ssaDisjunctionControls(
        SsaDefinition def, GuardValue v, Guard otherDisjunct, GuardValue dv, BasicBlock bb
      ) {
        exists(Guard disjunction |
          ssaControlsDisjunct(def, v, disjunction, otherDisjunct, dv) and
          disjunction.valueControls(bb, dv)
        )
      }

      /**
       * Holds if `tgtGuard` evaluating to `tgtVal` implies that `def`
       * evaluates to `v`. The basic block of `tgtGuard` is `bb`.
       */
      pragma[nomagic]
      private predicate ssaControlsGuard(
        SsaDefinition def, GuardValue v, Guard tgtGuard, GuardValue tgtVal, BasicBlock bb
      ) {
        (
          BranchImplies::ssaControls(def, v, tgtGuard, tgtVal) or
          WrapperGuard::ReturnImplies::ssaControls(def, v, tgtGuard, tgtVal)
        ) and
        tgtGuard.getBasicBlock() = bb
      }

      pragma[nomagic]
      private predicate relevantValue1(SsaDefinition def, GuardValue v1) {
        DisjunctImplies::ssaControls(def, v1, _, _)
      }

      pragma[nomagic]
      private predicate relevantValue2(SsaDefinition def, GuardValue v2) {
        ssaControlsGuard(def, v2, _, _, _)
      }

      pragma[nomagic]
      private predicate relevantDisjointValues(SsaDefinition def, GuardValue v1, GuardValue v2) {
        relevantValue1(def, v1) and
        relevantValue2(def, v2) and
        disjointValues(v1, v2)
      }

      /**
       * Holds if `tgtGuard` evaluating to `tgtVal` implies that `def`
       * evaluates to a value disjoint from `v`. The basic block of `tgtGuard` is `bb`.
       */
      pragma[nomagic]
      private predicate ssaControlsGuard2(
        SsaDefinition def, GuardValue v, Guard tgtGuard, GuardValue tgtVal, BasicBlock bb
      ) {
        exists(GuardValue v2 |
          ssaControlsGuard(def, v2, tgtGuard, tgtVal, bb) and
          relevantDisjointValues(def, v, v2)
        )
      }

      /**
       * Holds if `tgtGuard` evaluating to `tgtVal` implies that `guard`
       * evaluates to `v`.
       */
      pragma[nomagic]
      predicate disjunctiveGuardControls(
        Guard guard, GuardValue v, Guard tgtGuard, GuardValue tgtVal
      ) {
        exists(SsaDefinition def, GuardValue v1, BasicBlock bb |
          // If `def==v1 || guard==v` controls `bb`,
          ssaDisjunctionControls(def, v1, guard, v, bb) and
          // and `tgtGuard==tgtVal` in `bb` implies `def` having some value `v2` disjoint from `v1`,
          ssaControlsGuard2(def, v1, tgtGuard, tgtVal, bb)
          // then assuming `tgtGuard==tgtVal` it follows that `def` cannot be `v1`
          // and therefore we must have `guard==v`.
        )
      }
    }

    /**
     * Provides an implementation of guard implication logic for guard
     * wrappers.
     */
    private module WrapperGuard {
      private import codeql.util.DenseRank

      final private class FinalExpr = Expr;

      class ReturnExpr extends FinalExpr {
        ReturnExpr() { any(NonOverridableMethod m).getAReturnExpr() = this }

        NonOverridableMethod getMethod() { result.getAReturnExpr() = this }

        pragma[nomagic]
        BasicBlock getBasicBlock() { result = super.getBasicBlock() }
      }

      private module DenseRankInput implements DenseRankInputSig1 {
        class C = NonOverridableMethod;

        class Ranked = ReturnExpr;

        int getRank(NonOverridableMethod m, ReturnExpr ret) {
          m.getAReturnExpr() = ret and
          result = ret.getLocation().getStartLine()
        }
      }

      private module ReturnExprRank = DenseRank1<DenseRankInput>;

      private predicate rankedReturnExpr = ReturnExprRank::denseRank/2;

      private int maxRank(NonOverridableMethod m) {
        result = max(int rnk | exists(rankedReturnExpr(m, rnk)))
      }

      private predicate relevantCallValue(NonOverridableMethodCall call, GuardValue val) {
        BranchImplies::guardControls(call, val, _, _) or
        ReturnImplies::guardControls(call, val, _, _) or
        DisjunctImplies::guardControls(call, val, _, _)
      }

      /**
       * Holds if a call to `m` having a return value of `retval` is reachable
       * by a chain of implications.
       */
      predicate relevantReturnValue(NonOverridableMethod m, GuardValue retval) {
        exists(NonOverridableMethodCall call |
          relevantCallValue(call, retval) and
          call.getMethod() = m and
          not retval instanceof TException
        )
      }

      /**
       * Holds if `def` evaluating to `defVal` implies that `guard` evaluates to `guardVal`.
       */
      predicate ssaImpliesGuard(
        NonOverridableMethod method, SsaDefinition def, GuardValue defVal, Guard guard,
        GuardValue guardVal
      ) {
        relevantReturnValue(method, defVal) and
        relevantImplicitReturnSsaDefinition(method, def) and
        (
          impliesStepSsaGuard(def, defVal, guard, guardVal)
          or
          exists(SsaDefinition next |
            impliesStepSsa(def, defVal, next) and
            ssaImpliesGuard(method, next, defVal, guard, guardVal)
          )
        )
      }

      /**
       * Holds if a call to `m` having a return value of `retval` is reachable
       * by a chain of implications, and `ret` is a return expression in `m`
       * that could possibly have the value `retval`.
       */
      predicate relevantReturnExprValue(NonOverridableMethod m, ReturnExpr ret, GuardValue retval) {
        relevantReturnValue(m, retval) and
        ret = m.getAReturnExpr() and
        not exists(GuardValue notRetval |
          exprHasValue(ret, notRetval) and
          disjointValues(notRetval, retval)
        )
      }

      private predicate returnGuard(Guard guard, GuardValue val) {
        relevantReturnExprValue(_, guard, val)
        or
        exists(NonOverridableMethod m, SsaDefinition ret, GuardValue retval |
          relevantReturnValue(m, retval) and
          implicitReturnDefinition(m, ret) and
          ssaImpliesGuard(m, ret, retval, guard, val)
        )
      }

      module ReturnImplies = ImpliesTC<returnGuard/2>;

      pragma[nomagic]
      private predicate directlyControlsReturn(Guard guard, GuardValue val, ReturnExpr ret) {
        guard.directlyValueControls(ret.getBasicBlock(), val)
      }

      private predicate parameterControlsReturnExpr(
        SsaParameterInit param, GuardValue val, ReturnExpr ret
      ) {
        exists(Guard g0, GuardValue v0 |
          directlyControlsReturn(g0, v0, ret) and
          BranchImplies::ssaControls(param, val, g0, v0)
        )
      }

      /**
       * Holds if `ret` is a return expression in a non-overridable method that
       * on a return value of `retval` allows the conclusion that the `ppos`th
       * parameter has the value `val`.
       */
      private predicate validReturnInCustomGuard(
        ReturnExpr ret, int rnk, NonOverridableMethod m, ParameterPosition ppos, GuardValue retval,
        GuardValue val
      ) {
        exists(SsaParameterInit param |
          ret = rankedReturnExpr(m, rnk) and
          param.getParameter() = m.getParameter(ppos)
        |
          parameterControlsReturnExpr(param, val, ret) and
          relevantReturnExprValue(m, ret, retval)
          or
          ReturnImplies::ssaControls(param, val, ret, retval)
        )
      }

      private predicate validReturnInCustomGuardToRank(
        int rnk, NonOverridableMethod m, ParameterPosition ppos, GuardValue retval, GuardValue val
      ) {
        // The forall-range has been pushed all the way into
        // `relevantReturnExprValue` and `validReturnInCustomGuard`. This means
        // that this base case ensures that at least one return expression
        // non-vacuously satisfies that it's a valid implication from return
        // value to parameter value.
        validReturnInCustomGuard(_, _, m, ppos, retval, val) and rnk = 0
        or
        validReturnInCustomGuardToRank(rnk - 1, m, ppos, retval, val) and
        rnk <= maxRank(m) and
        forall(ReturnExpr ret |
          ret = rankedReturnExpr(m, rnk) and
          not exists(GuardValue notRetval |
            exprHasValue(ret, notRetval) and
            disjointValues(notRetval, retval)
          )
        |
          validReturnInCustomGuard(ret, rnk, m, ppos, retval, val)
        )
      }

      private predicate guardDirectlyControlsExit(Guard guard, GuardValue val) {
        exists(BasicBlock bb |
          guard.directlyValueControls(bb, val) and
          normalExitBlock(bb)
        )
      }

      /**
       * Gets a non-overridable method that performs a check on the `ppos`th
       * parameter. A return value equal to `retval` allows us to conclude
       * that the argument has the value `val`.
       */
      private NonOverridableMethod wrapperGuard(
        ParameterPosition ppos, GuardValue retval, GuardValue val
      ) {
        validReturnInCustomGuardToRank(maxRank(result), result, ppos, retval, val)
        or
        exists(SsaDefinition ret, SsaParameterInit param, Guard guard, GuardValue guardVal |
          implicitReturnDefinition(result, ret) and
          param.getParameter() = result.getParameter(ppos) and
          ssaImpliesGuard(result, ret, retval, guard, guardVal) and
          ReturnImplies::ssaControls(param, val, guard, guardVal)
        )
        or
        exists(SsaParameterInit param, Guard g0, GuardValue v0 |
          param.getParameter() = result.getParameter(ppos) and
          guardDirectlyControlsExit(g0, v0) and
          retval = TException(false) and
          BranchImplies::ssaControls(param, val, g0, v0)
        )
      }

      /**
       * Holds if the assumption that `g1` has been evaluated to `v1` implies that
       * `g2` has been evaluated to `v2`, that is, the evaluation of `g2` to `v2`
       * dominates the evaluation of `g1` to `v1`.
       *
       * This predicate covers the implication steps that arise from calls to
       * guard wrappers.
       */
      predicate wrapperImpliesStep(PreGuard g1, GuardValue v1, PreGuard g2, GuardValue v2) {
        exists(NonOverridableMethodCall call, ParameterPosition ppos, ArgumentPosition apos |
          g1 = call and
          call.getMethod() = wrapperGuard(ppos, v1, v2) and
          call.getArgument(apos) = g2 and
          parameterMatch(pragma[only_bind_out](ppos), pragma[only_bind_out](apos)) and
          not trivialHasValue(g2, v2) // disregard trivial guard
        )
      }
    }

    signature predicate guardChecksSig(Guard g, Expr e, GuardValue gv);

    bindingset[this]
    signature class ParamSig;

    private module WithParam<ParamSig P> {
      signature predicate guardChecksSig(Guard g, Expr e, GuardValue gv, P par);
    }

    /**
     * Extends a `BarrierGuard` input predicate with wrapped invocations.
     */
    module ValidationWrapper<guardChecksSig/3 guardChecks0> {
      private predicate guardChecksWithParam(Guard g, Expr e, GuardValue gv, Unit par) {
        guardChecks0(g, e, gv) and exists(par)
      }

      private module ParameterizedWrapper =
        ParameterizedValidationWrapper<Unit, guardChecksWithParam/4>;

      /**
       * Holds if the guard `g` validates the SSA definition `def` upon evaluating to `val`.
       */
      predicate guardChecksDef(Guard g, SsaDefinition def, GuardValue val) {
        ParameterizedWrapper::guardChecksDef(g, def, val, _)
      }
    }

    /**
     * Extends a `BarrierGuard` input predicate with wrapped invocations.
     */
    module ParameterizedValidationWrapper<ParamSig P, WithParam<P>::guardChecksSig/4 guardChecks0> {
      private import WrapperGuard

      /**
       * Holds if `ret` is a return expression in a non-overridable method that
       * on a return value of `retval` allows the conclusion that the `ppos`th
       * parameter has been validated by the given guard.
       */
      private predicate validReturnInValidationWrapper(
        ReturnExpr ret, ParameterPosition ppos, GuardValue retval, P par
      ) {
        exists(NonOverridableMethod m, SsaParameterInit param, Guard guard, GuardValue val |
          m.getAReturnExpr() = ret and
          param.getParameter() = m.getParameter(ppos) and
          guardChecksDef(guard, param, val, par)
        |
          guard.valueControls(ret.getBasicBlock(), val) and
          relevantReturnExprValue(m, ret, retval)
          or
          ReturnImplies::guardControls(guard, val, ret, retval)
        )
      }

      /**
       * Gets a non-overridable method that performs a check on the `ppos`th
       * parameter. A return value equal to `retval` allows us to conclude
       * that the argument has been validated by the given guard.
       */
      private NonOverridableMethod validationWrapper(
        ParameterPosition ppos, GuardValue retval, P par
      ) {
        forex(ReturnExpr ret |
          result.getAReturnExpr() = ret and
          not exists(GuardValue notRetval |
            exprHasValue(ret, notRetval) and
            disjointValues(notRetval, retval)
          )
        |
          validReturnInValidationWrapper(ret, ppos, retval, par)
        )
        or
        exists(SsaDefinition ret, SsaParameterInit param, Guard guard, GuardValue guardVal |
          implicitReturnDefinition(result, ret) and
          param.getParameter() = result.getParameter(ppos) and
          ssaImpliesGuard(result, ret, retval, guard, guardVal) and
          guardChecksDef(guard, param, guardVal, par)
        )
        or
        exists(SsaParameterInit param, BasicBlock bb, Guard guard, GuardValue val |
          param.getParameter() = result.getParameter(ppos) and
          guardChecksDef(guard, param, val, par) and
          guard.valueControls(bb, val) and
          normalExitBlock(bb) and
          retval = TException(false)
        )
      }

      /**
       * Holds if the guard `g` validates the expression `e` upon evaluating to `val`.
       */
      predicate guardChecks(Guard g, Expr e, GuardValue val, P par) {
        guardChecks0(g, e, val, par)
        or
        exists(NonOverridableMethodCall call, ParameterPosition ppos, ArgumentPosition apos |
          g = call and
          call.getMethod() = validationWrapper(ppos, val, par) and
          call.getArgument(apos) = e and
          parameterMatch(pragma[only_bind_out](ppos), pragma[only_bind_out](apos))
        )
      }

      /**
       * Holds if the guard `g` validates the SSA definition `def` upon evaluating to `val`.
       */
      predicate guardChecksDef(Guard g, SsaDefinition def, GuardValue val, P par) {
        exists(Expr e |
          guardChecks(g, e, val, par) and
          guardReadsSsaVar(e, def)
        )
      }
    }

    /**
     * A guard. This may be any expression whose value determines subsequent
     * control flow. It may also be a switch case, which as a guard is considered
     * to evaluate to either true or false depending on whether the case matches.
     */
    final class Guard extends PreGuard {
      /**
       * Holds if this guard evaluating to `v` controls the control-flow branch
       * edge from `bb1` to `bb2`. That is, following the edge from `bb1` to
       * `bb2` implies that this guard evaluated to `v`.
       *
       * Note that this goes beyond mere control-flow graph dominance, as it
       * also considers additional logical reasoning.
       */
      predicate valueControlsBranchEdge(BasicBlock bb1, BasicBlock bb2, GuardValue v) {
        guardControlsBranchEdge(this, bb1, bb2, v)
      }

      /**
       * Holds if this guard evaluating to `v` controls the basic block `bb`.
       * That is, execution of `bb` implies that this guard evaluated to `v`.
       *
       * Note that this goes beyond mere control-flow graph dominance, as it
       * also considers additional logical reasoning.
       */
      predicate valueControls(BasicBlock bb, GuardValue v) {
        exists(BasicBlock guard, BasicBlock succ |
          this.valueControlsBranchEdge(guard, succ, v) and
          dominatingEdge(guard, succ) and
          succ.dominates(bb)
        )
        or
        exists(BasicBlock guard |
          guardControlsBlock(this, guard, v) and
          guard.dominates(bb)
        )
      }

      /**
       * Holds if this guard evaluating to `branch` controls the control-flow
       * branch edge from `bb1` to `bb2`. That is, following the edge from
       * `bb1` to `bb2` implies that this guard evaluated to `branch`.
       *
       * Note that this goes beyond mere control-flow graph dominance, as it
       * also considers additional logical reasoning.
       */
      predicate controlsBranchEdge(BasicBlock bb1, BasicBlock bb2, boolean branch) {
        this.valueControlsBranchEdge(bb1, bb2, any(GuardValue gv | gv.asBooleanValue() = branch))
      }

      /**
       * Holds if this guard evaluating to `branch` controls the basic block
       * `bb`. That is, execution of `bb` implies that this guard evaluated to
       * `branch`.
       *
       * Note that this goes beyond mere control-flow graph dominance, as it
       * also considers additional logical reasoning.
       */
      predicate controls(BasicBlock bb, boolean branch) {
        this.valueControls(bb, any(GuardValue gv | gv.asBooleanValue() = branch))
      }
    }

    private predicate exprHasValueAlias = exprHasValue/2;

    private predicate disjointValuesAlias = disjointValues/2;

    /** Provides utility predicates for working with `GuardValue`s. */
    module InternalUtil {
      predicate exprHasValue = exprHasValueAlias/2;

      predicate disjointValues = disjointValuesAlias/2;
    }
  }
}
