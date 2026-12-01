/**
 * Provides classes and predicates for reasoning about guards and the control
 * flow elements controlled by those guards.
 *
 * This is an instantiation of the shared guards library for Go.
 */
overlay[local?]
module;

private import go
private import semmle.go.controlflow.ControlFlowGraphImpl
private import semmle.go.dataflow.SSA as GoSsa
private import semmle.go.dataflow.SsaImpl as SsaImpl
private import semmle.go.dataflow.internal.DataFlowUtil as DataFlowUtil
private import codeql.controlflow.Guards as SharedGuards
private import codeql.controlflow.SuccessorType

private module GuardsInput implements
  SharedGuards::InputSig<Location, CfgImpl::Cfg::ControlFlowNode, CfgImpl::Cfg::BasicBlock>
{
  private import go as G

  class NormalExitNode = CfgImpl::ControlFlow::NormalExitNode;

  class AstNode = G::AstNode;

  class Expr = G::Expr;

  predicate nodeIsAfterValue(CfgImpl::Cfg::ControlFlowNode node, Expr e, ConditionalSuccessor s) {
    node.isAfterValue(e, s)
  }

  predicate isAdditionalOuterPatternMatch(CfgImpl::Cfg::ControlFlowNode node, AstNode n) {
    node.isAdditionalOuterPatternMatch(n)
  }

  private newtype TConstantValue = TStringValue(string s) { s = any(G::Expr e).getStringValue() }

  class ConstantValue extends TConstantValue {
    /** Gets a textual representation of this constant value. */
    string toString() { this = TStringValue(result) }
  }

  abstract class ConstantExpr extends Expr {
    predicate isNull() { none() }

    boolean asBooleanValue() { none() }

    int asIntegerValue() { none() }

    ConstantValue asConstantValue() { none() }
  }

  private class NilConstant extends ConstantExpr {
    NilConstant() {
      exprRefersToNil(this)
      or
      exprRefersToNil(this.(G::ConversionExpr).getOperand().stripParens())
    }

    override predicate isNull() { any() }
  }

  private class BooleanConstant extends ConstantExpr {
    BooleanConstant() { exists(this.getBoolValue()) }

    override boolean asBooleanValue() { result = this.getBoolValue() }
  }

  private class IntegerConstant extends ConstantExpr {
    IntegerConstant() { exists(this.getIntValue()) }

    override int asIntegerValue() { result = this.getIntValue() }
  }

  private class StringConstant extends ConstantExpr {
    StringConstant() { exists(this.getStringValue()) }

    override ConstantValue asConstantValue() { result = TStringValue(this.getStringValue()) }
  }

  /**
   * An expression that is known not to be `nil`.
   */
  class NonNullExpr extends Expr {
    NonNullExpr() {
      this instanceof G::CompositeLit
      or
      this instanceof G::FuncLit
      or
      this instanceof G::AddressExpr
      or
      DataFlowUtil::isCertainlyNotNil(DataFlow::exprNode(this))
    }
  }

  /**
   * A case clause in a tagged expression `switch` statement, or a case expression in an
   * expressionless `switch` statement.
   */
  class Case extends AstNode {
    G::ExpressionSwitchStmt switch;

    Case() { this = switch.getACase() }

    Expr getSwitchExpr() { result = switch.getExpr() }

    AstNode getAPattern() { result = this.(G::CaseClause).getAnExpr() }
  }

  class Pattern extends AstNode {
    Pattern() { none() }

    Pattern getASubPattern() { none() }
  }

  class AndPattern extends Pattern {
    AndPattern() { none() }
  }

  class OrPattern extends Pattern {
    OrPattern() { none() }
  }

  class NotPattern extends Pattern {
    NotPattern() { none() }

    Pattern getNegatedPattern() { none() }
  }

  class PatternMatchExpr extends Expr {
    PatternMatchExpr() { none() }

    Expr getExpr() { none() }

    AstNode getPattern() { none() }
  }

  additional predicate caseExpressionBranch(
    Expr caseExpr, CfgImpl::Cfg::BasicBlock bb, MatchingSuccessor successor
  ) {
    exists(G::CaseClause cc, G::ExpressionSwitchStmt switch |
      cc = switch.getACase() and
      caseExpr = cc.getAnExpr() and
      bb.getLastNode() = caseExpr.getControlFlowNode() and
      exists(bb.getASuccessor(successor))
    )
  }

  class AndExpr = G::LandExpr;

  class OrExpr = G::LorExpr;

  class NotExpr = G::NotExpr;

  private predicate sameNumericTypeFamily(G::NumericType source, G::NumericType target) {
    source instanceof G::SignedIntegerType and target instanceof G::SignedIntegerType
    or
    source instanceof G::UnsignedIntegerType and target instanceof G::UnsignedIntegerType
    or
    source instanceof G::FloatType and target instanceof G::FloatType
    or
    source instanceof G::ComplexType and target instanceof G::ComplexType
  }

  private predicate isUpcast(G::ConversionExpr conversion) {
    conversion.getOperand().getType().getUnderlyingType() = conversion.getType().getUnderlyingType()
    or
    exists(G::NumericType source, G::NumericType target |
      source = conversion.getOperand().getType().getUnderlyingType() and
      target = conversion.getType().getUnderlyingType() and
      sameNumericTypeFamily(source, target) and
      source.getSize() <= target.getSize()
    )
  }

  /**
   * An expression that has the same value as a specific sub-expression, that
   * is, a parenthesized expression or an upcast.
   */
  class IdExpr extends Expr {
    IdExpr() { this instanceof G::ParenExpr or isUpcast(this) }

    Expr getEqualChildExpr() {
      result = this.(G::ParenExpr).getExpr()
      or
      result = this.(G::ConversionExpr).getOperand()
    }
  }

  /**
   * Holds if `eqtest` is an equality or inequality test between `left` and
   * `right`. The `polarity` indicates whether this is an equality test (true)
   * or inequality test (false).
   */
  pragma[nomagic]
  predicate equalityTest(Expr eqtest, Expr left, Expr right, boolean polarity) {
    exists(G::EqualityTestExpr eq | eq = eqtest |
      left = eq.getLeftOperand() and
      right = eq.getRightOperand() and
      polarity = eq.getPolarity()
    )
  }

  /**
   * A conditional expression. Go has no such expression, so this class is
   * empty.
   */
  class ConditionalExpr extends Expr {
    ConditionalExpr() { none() }

    /** Gets the condition of this expression. */
    Expr getCondition() { none() }

    /** Gets the true branch of this expression. */
    Expr getThen() { none() }

    /** Gets the false branch of this expression. */
    Expr getElse() { none() }
  }

  class Parameter = G::Parameter;

  private int parameterPosition() { result = any(Parameter p).getIndex() }

  /** A parameter position represented by an integer. */
  class ParameterPosition extends int {
    ParameterPosition() { this = parameterPosition() }
  }

  /** An argument position represented by an integer. */
  class ArgumentPosition extends int {
    ArgumentPosition() { this = parameterPosition() }
  }

  /** Holds if arguments at position `apos` match parameters at position `ppos`. */
  overlay[caller?]
  pragma[inline]
  predicate parameterMatch(ParameterPosition ppos, ArgumentPosition apos) { ppos = apos }

  private newtype TNonOverridableMethod =
    TMethod(G::Function function, int resultIndex) {
      exists(function.getFuncDecl()) and
      resultIndex in [-1 .. function.getNumResult() - 1]
    }

  /**
   * A result of a declared function or concrete method, or its normal completion.
   *
   * Calls are restricted separately to calls whose syntactic target is this
   * function or method, excluding interface dispatch.
   */
  class NonOverridableMethod extends TNonOverridableMethod {
    G::Function getFunction() { this = TMethod(result, _) }

    int getResultIndex() { this = TMethod(_, result) }

    string toString() {
      result = this.getFunction().toString() + " result " + this.getResultIndex().toString()
    }

    int getNumParameter() { result = this.getFunction().getNumParameter() }

    Parameter getParameter(ParameterPosition ppos) {
      result = this.getFunction().getParameter(ppos)
    }

    /**
     * Holds if every return maps one expression to each result position.
     *
     * Otherwise, the shared wrapper analysis would treat a partial set of
     * return expressions as exhaustive.
     */
    private predicate hasOnlyPositionMappedReturns() {
      forall(G::ReturnStmt ret | ret.getEnclosingFunction() = this.getFunction().getFuncDecl() |
        ret.getNumExpr() = this.getFunction().getNumResult()
      ) and
      not exists(G::DeferStmt d |
        d.getEnclosingFunction() = this.getFunction().getFuncDecl() and
        CfgImpl::deferRecoversPanic(d)
      ) and
      not exists(G::ResultVariable rv, GoSsa::SsaSourceVariable sv |
        rv = this.getFunction().getResult(this.getResultIndex()) and
        sv.asLocalVariable() = rv
      |
        sv.isCaptured() or
        sv.mayHaveIndirectReferences()
      )
    }

    /** Gets an expression being returned by this function. */
    Expr getAReturnExpr() {
      exists(G::ReturnStmt ret |
        this.getResultIndex() >= 0 and
        this.hasOnlyPositionMappedReturns() and
        ret.getEnclosingFunction() = this.getFunction().getFuncDecl() and
        result = ret.getExpr(this.getResultIndex()).stripParens()
      )
    }
  }

  private predicate extractedCallResult(Expr use, G::CallExpr call, int resultIndex) {
    exists(GoSsa::Ssa::SsaDefinition def, IR::ExtractTupleElementInstruction extract |
      use = def.getARead() and
      def.(GoSsa::Ssa::SsaExplicitWrite).getDefinition() = extract and
      extract.extractsElement(IR::evalExprInstruction(call), resultIndex)
    )
  }

  private predicate nonOverridableCall(
    Expr resultExpr, G::CallExpr call, NonOverridableMethod method
  ) {
    not call = any(G::DeferStmt d).getCall() and
    call.getTarget() = method.getFunction() and
    (
      method.getResultIndex() = -1 and
      resultExpr = call
      or
      method.getResultIndex() = 0 and
      method.getFunction().getNumResult() = 1 and
      resultExpr = call
      or
      method.getResultIndex() >= 0 and
      method.getFunction().getNumResult() > 1 and
      extractedCallResult(resultExpr, call, method.getResultIndex())
    )
  }

  private predicate hasExplicitReceiverArgument(G::CallExpr call) {
    call.getTarget() instanceof G::Method and
    call.getUnwrappedCalleeExpr().(G::SelectorExpr).getBase().stripParens() instanceof G::TypeExpr
  }

  /**
   * Gets the receiver argument when the selector base is passed directly,
   * without promotion or an implicit address/dereference conversion.
   */
  private Expr getDirectReceiverArgument(G::CallExpr call) {
    exists(G::SelectorExpr sel, IR::MethodReadInstruction read |
      sel = call.getUnwrappedCalleeExpr() and
      read.getExpr() = sel and
      read.getReceiver() = IR::evalExprInstruction(result) and
      result = sel.getBase().stripParens() and
      result.getType() = call.getTarget().getParameter(-1).getType()
    )
  }

  class NonOverridableMethodCall extends Expr {
    NonOverridableMethodCall() { nonOverridableCall(this, _, _) }

    private G::CallExpr getCall() { nonOverridableCall(this, result, _) }

    NonOverridableMethod getMethod() { nonOverridableCall(this, _, result) }

    Expr getArgument(ArgumentPosition apos) {
      exists(G::CallExpr call | call = this.getCall() |
        (
          not hasExplicitReceiverArgument(call) and
          (
            apos = -1 and
            result = getDirectReceiverArgument(call)
            or
            apos != -1 and
            result = call.getArgument(apos).stripParens()
          )
          or
          hasExplicitReceiverArgument(call) and
          result = call.getArgument(apos + 1).stripParens()
        ) and
        not (
          call.hasImplicitVarargs() and
          apos = call.getTarget().getNumParameter() - 1
        )
      )
    }
  }
}

private module GuardsImpl = SharedGuards::Make<Location, CfgImpl::Cfg, GuardsInput>;

private module LogicInput implements GuardsImpl::LogicInputSig {
  import GoSsa::Ssa

  predicate implicitReturnDefinition(GuardsInput::NonOverridableMethod method, SsaDefinition def) {
    exists(IR::ReadResultInstruction read, ResultVariable rv, BasicBlock bb, int i |
      method.getResultIndex() >= 0 and
      rv = method.getFunction().getResult(method.getResultIndex()) and
      not exists(GoSsa::SsaSourceVariable sv |
        sv.asLocalVariable() = rv and sv.mayHaveIndirectReferences()
      ) and
      read.reads(rv) and
      read = bb.getNode(i) and
      SsaImpl::ssaDefReachesRead(def.getSourceVariable(), def, bb, i)
    )
  }

  predicate additionalSsaDefinitionValue(SsaDefinition def, GuardValue value) {
    exists(IR::EvalImplicitInitInstruction init |
      def.(SsaExplicitWrite).getDefinition() = init and
      value.asBooleanValue() = init.getBoolValue()
    )
  }

  predicate relevantImplicitReturnSsaDefinition(
    GuardsInput::NonOverridableMethod method, SsaDefinition def
  ) {
    method.getResultIndex() >= 0 and
    def.getSourceVariable().asLocalVariable() =
      method.getFunction().getResult(method.getResultIndex())
  }

  /**
   * Holds if `rel` evaluating to `branch` ensures that `lesser` is less than
   * `greater`, strictly if `strict` is true.
   */
  private predicate comparison(
    RelationalComparisonExpr rel, boolean branch, GuardsInput::Expr lesser,
    GuardsInput::Expr greater, boolean strict
  ) {
    branch = true and
    lesser = rel.getLesserOperand() and
    greater = rel.getGreaterOperand() and
    (if rel.isStrict() then strict = true else strict = false)
    or
    branch = false and
    lesser = rel.getGreaterOperand() and
    greater = rel.getLesserOperand() and
    (if rel.isStrict() then strict = false else strict = true)
  }

  /**
   * Holds if `guard` evaluating to `val` ensures that:
   * `e <= k` when `upper = true`
   * `e >= k` when `upper = false`
   */
  predicate rangeGuard(
    GuardsImpl::PreGuard guard, GuardValue val, GuardsInput::Expr e, int k, boolean upper
  ) {
    exists(
      RelationalComparisonExpr rel, boolean branch, GuardsInput::Expr lesser,
      GuardsInput::Expr greater, boolean strict, int strictnessAdjustment
    |
      guard = rel and
      val.asBooleanValue() = branch and
      comparison(rel, branch, lesser, greater, strict) and
      (if strict = true then strictnessAdjustment = 1 else strictnessAdjustment = 0)
    |
      // `e < k` or `e <= k`
      e = lesser and
      upper = true and
      k = greater.getIntValue() - strictnessAdjustment
      or
      // `k < e` or `k <= e`
      e = greater and
      upper = false and
      k = lesser.getIntValue() + strictnessAdjustment
    )
  }
}

/** An abstract value that a `Guard` may evaluate to. */
class GuardValue = GuardsImpl::GuardValue;

private module GuardsLogic = GuardsImpl::Logic<LogicInput>;

/**
 * A guard. This is an expression whose value, or a switch case whose match outcome, determines
 * subsequent control flow.
 */
final class Guard extends GuardsLogic::Guard {
  /** Gets the innermost function or file to which this guard belongs. */
  ControlFlow::Root getRoot() { result.isRootOf(this) }
}

/**
 * Holds if `caseExpr` is a case expression in a tagged switch and its matching edge controls
 * `block`.
 */
predicate caseExpressionMatchControls(Expr caseExpr, BasicBlock block) {
  exists(BasicBlock guard, MatchingSuccessor successor |
    GuardsInput::caseExpressionBranch(caseExpr, guard, successor) and
    successor.getValue() = true and
    guard.edgeDominates(block, successor)
  )
}

/**
 * Provides a set of barrier nodes for a guard that validates an expression.
 */
module ValidationWrapper<GuardsLogic::guardChecksSig/3 guardChecks> {
  import GuardsLogic::ValidationWrapper<guardChecks/3>
}

bindingset[this]
private signature class ValidationParamSig;

private module WithValidationParam<ValidationParamSig P> {
  signature predicate guardChecksSig(Guard g, Expr e, GuardValue value, P param);
}

/**
 * Provides a parameterized set of guard checks extended with wrapped invocations.
 */
module ParameterizedValidationWrapper<
  ValidationParamSig P, WithValidationParam<P>::guardChecksSig/4 guardChecks0>
{
  private predicate guardChecksAdjusted(
    GuardsLogic::Guard g, GuardsInput::Expr e, GuardValue value, P param
  ) {
    guardChecks0(g, e, value, param)
  }

  private module Wrapper = GuardsLogic::ParameterizedValidationWrapper<P, guardChecksAdjusted/4>;

  /** Holds if `guard` validates `e` upon evaluating to `value`. */
  predicate guardChecks(Guard guard, Expr e, GuardValue value, P param) {
    Wrapper::guardChecks(guard, e, value, param)
  }
}

/**
 * Holds if `bb` can only be reached when the expression `e` evaluates to `b`.
 *
 * This is the replacement for the old
 * `ConditionGuardNode.ensures(e, b) and ConditionGuardNode.dominates(bb)`
 * idiom.
 */
overlay[caller?]
pragma[inline]
predicate guardEnsures(Expr e, boolean b, BasicBlock bb) { e.(Guard).controls(bb, b) }

/**
 * DEPRECATED: Use `guardValueEnsuresEq` with a `GuardValue` and `Guard.valueControls` instead.
 *
 * Holds if `guard` evaluating to `branch` ensures that `i = j` holds.
 */
deprecated predicate guardEnsuresEq(Guard guard, boolean branch, DataFlow::Node i, DataFlow::Node j) {
  guardValueEnsuresEq(guard, any(GuardValue value | value.asBooleanValue() = branch), i, j)
}

/** Holds if `guard` evaluating to `value` ensures that `i = j` holds. */
predicate guardValueEnsuresEq(Guard guard, GuardValue value, DataFlow::Node i, DataFlow::Node j) {
  guard.isEquality(i.asExpr(), j.asExpr(), value)
}

/**
 * DEPRECATED: Use `guardValueEnsuresNeq` with a `GuardValue` and `Guard.valueControls` instead.
 *
 * Holds if `guard` evaluating to `branch` ensures that `i != j` holds.
 */
deprecated predicate guardEnsuresNeq(Guard guard, boolean branch, DataFlow::Node i, DataFlow::Node j) {
  guardValueEnsuresNeq(guard, any(GuardValue value | value.asBooleanValue() = branch), i, j)
}

/** Holds if `guard` evaluating to `value` ensures that `i != j` holds. */
predicate guardValueEnsuresNeq(Guard guard, GuardValue value, DataFlow::Node i, DataFlow::Node j) {
  exists(GuardValue eqval |
    guard.isEquality(i.asExpr(), j.asExpr(), eqval) and
    value = eqval.getDualValue()
  )
}

/**
 * DEPRECATED: Use `guardValueEnsuresLeq` with a `GuardValue` and `Guard.valueControls` instead.
 *
 * Holds if `guard` evaluating to `branch` ensures that `lesser <= greater + bias`
 * holds.
 */
deprecated predicate guardEnsuresLeq(
  Guard guard, boolean branch, DataFlow::Node lesser, DataFlow::Node greater, int bias
) {
  guardValueEnsuresLeq(guard, any(GuardValue value | value.asBooleanValue() = branch), lesser,
    greater, bias)
}

/**
 * Holds if `guard` evaluating to `value` ensures that `lesser <= greater + bias`
 * holds.
 */
predicate guardValueEnsuresLeq(
  Guard guard, GuardValue value, DataFlow::Node lesser, DataFlow::Node greater, int bias
) {
  exists(DataFlow::RelationalComparisonNode rel |
    guard = rel.asExpr() and
    rel.leq(value.asBooleanValue(), lesser, greater, bias)
  )
  or
  guardValueEnsuresEq(guard, value, lesser, greater) and bias = 0
}
