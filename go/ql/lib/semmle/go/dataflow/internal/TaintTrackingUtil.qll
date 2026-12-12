/**
 * Provides Go-specific definitions for use in the taint-tracking library.
 */
overlay[local?]
module;

private import go
private import semmle.go.controlflow.ControlFlowGraphImpl
private import FlowSummaryImpl as FlowSummaryImpl
private import codeql.util.Unit
private import DataFlowPrivate as DataFlowPrivate
private import semmle.go.dataflow.SsaImpl as SsaImpl

/**
 * Holds if taint can flow from `src` to `sink` in zero or more
 * local (intra-procedural) steps.
 */
overlay[caller?]
pragma[inline]
predicate localTaint(DataFlow::Node src, DataFlow::Node sink) { localTaintStep*(src, sink) }

/**
 * Holds if taint can flow from `src` to `sink` in zero or more
 * local (intra-procedural) steps.
 */
overlay[caller?]
pragma[inline]
predicate localExprTaint(Expr src, Expr sink) {
  localTaint(DataFlow::exprNode(src), DataFlow::exprNode(sink))
}

/**
 * Holds if taint can flow in one local step from `src` to `sink`,
 * excluding internal capture-storage nodes.
 */
predicate localTaintStep(DataFlow::Node src, DataFlow::Node sink) {
  not DataFlowPrivate::isInternalCaptureNode(src) and
  not DataFlowPrivate::isInternalCaptureNode(sink) and
  (
    DataFlow::localFlowStep(src, sink) or
    localAdditionalTaintStep(src, sink, _) or
    // Simple flow through library code is included in the exposed local
    // step relation, even though flow is technically inter-procedural
    FlowSummaryImpl::Private::Steps::summaryThroughStepTaint(src, sink, _)
  )
}

private Type getElementType(Type containerType) {
  result = containerType.(ArrayType).getElementType() or
  result = containerType.(SliceType).getElementType() or
  result = containerType.(ChanType).getElementType() or
  result = containerType.(MapType).getValueType() or
  result = containerType.(PointerType).getPointerType()
}

/**
 * Holds if default `TaintTracking::Configuration`s should allow implicit reads
 * of `c` at sinks and inputs to additional taint steps.
 */
bindingset[node]
predicate defaultImplicitTaintRead(DataFlow::Node node, DataFlow::ContentSet cs) {
  exists(Type containerType, DataFlow::Content c |
    node instanceof DataFlow::ArgumentNode and
    getElementType*(node.getType()) = containerType and
    cs.asOneContent() = c
  |
    containerType instanceof ArrayType and
    c instanceof DataFlow::ArrayContent
    or
    containerType instanceof SliceType and
    c instanceof DataFlow::ArrayContent
    or
    containerType instanceof ChanType and
    c instanceof DataFlow::CollectionContent
    or
    containerType instanceof MapType and
    c instanceof DataFlow::MapValueContent
    or
    c.(DataFlow::PointerContent).getPointerType() = containerType
  )
}

/**
 * A unit class for adding additional taint steps.
 *
 * Extend this class to add additional taint steps that should apply to all
 * taint configurations.
 */
class AdditionalTaintStep extends Unit {
  /**
   * Holds if the step from `node1` to `node2` should be considered a taint
   * step for all configurations.
   */
  abstract predicate step(DataFlow::Node node1, DataFlow::Node node2);
}

private predicate localAdditionalForwardTaintStep(
  DataFlow::Node pred, DataFlow::Node succ, string model
) {
  exists(DataFlow::Node pred2 |
    pred2 = pred
    or
    pred2 = pred.(DataFlow::PostUpdateNode).getPreUpdateNode()
  |
    referenceStep(pred2, succ) or
    elementWriteStep(pred2, succ) or
    fieldReadStep(pred2, succ) or
    elementStep(pred2, succ) or
    tupleStep(pred2, succ) or
    stringConcatStep(pred2, succ) or
    sliceStep(pred2, succ)
  ) and
  model = ""
  or
  any(FunctionModel fm).forwardTaintStep(pred, succ) and model = "FunctionModel"
  or
  any(AdditionalTaintStep a).step(pred, succ) and model = "AdditionalTaintStep"
  or
  FlowSummaryImpl::Private::Steps::summaryLocalStep(pred, succ, false, model)
}

/**
 * This is a helper predicate for `localAdditionalBackwardTaintStep`. It mixes
 * local data flow with local forward taint steps. It should only ever be used
 * via its transitive closure, which gives local forward taint flow, that is
 * with backward steps excluded.
 */
private predicate partialLocalForwardTaintFlow(DataFlow::Node pred, DataFlow::Node succ) {
  DataFlow::localFlow(pred, succ) or
  localAdditionalForwardTaintStep(pred, succ, _) or
  // Simple flow through library code is included in the exposed local
  // step relation, even though flow is technically inter-procedural
  FlowSummaryImpl::Private::Steps::summaryThroughStepTaint(pred, succ, _)
}

/**
 * Holds if taint flows backwards from `pred` to `succ` via a function model.
 */
private predicate localAdditionalBackwardTaintStep(
  DataFlow::Node pred, DataFlow::Node succ, string model
) {
  // backward step through function model
  exists(FunctionModel m, DataFlow::Node resultNode |
    m.backwardTaintStep(resultNode, succ) and
    partialLocalForwardTaintFlow+(resultNode, pred.(DataFlow::PostUpdateNode).getPreUpdateNode())
  ) and
  model = "FunctionModel"
}

/**
 * Holds if the additional step from `pred` to `succ` should be included in all
 * global taint flow configurations.
 */
predicate localAdditionalTaintStep(DataFlow::Node pred, DataFlow::Node succ, string model) {
  localAdditionalForwardTaintStep(pred, succ, model) or
  localAdditionalBackwardTaintStep(pred, succ, model)
}

/**
 * Holds if taint flows from `pred` to `succ` via a reference or dereference.
 *
 * The taint-tracking library does not distinguish between a reference and its referent,
 * treating one as tainted if the other is.
 */
predicate referenceStep(DataFlow::Node pred, DataFlow::Node succ) {
  exists(DataFlow::AddressOperationNode addr |
    // from `x` to `&x`
    pred = addr.getOperand() and
    succ = addr
    or
    // from `&x` to `x`
    pred = addr and
    succ.(DataFlow::PostUpdateNode).getPreUpdateNode() = addr.getOperand()
  )
  or
  exists(DataFlow::PointerDereferenceNode deref |
    // from `x` to `*x`
    pred = deref.getOperand() and
    succ = deref
    or
    // from `*x` to `x`
    pred = deref and
    succ.(DataFlow::PostUpdateNode).getPreUpdateNode() = deref.getOperand()
  )
}

/**
 * Holds if there is an assignment of the form `succ[idx] = pred`, meaning that `pred` may taint
 * `succ`.
 */
predicate elementWriteStep(DataFlow::Node pred, DataFlow::Node succ) {
  any(DataFlow::Write w).writesElement(succ, _, pred)
  or
  FlowSummaryImpl::Private::Steps::summaryStoreStep(pred.(DataFlowPrivate::FlowSummaryNode)
        .getSummaryNode(), any(DataFlow::ArrayContent ac).asContentSet(),
    succ.(DataFlowPrivate::FlowSummaryNode).getSummaryNode())
}

/** Holds if taint flows from `pred` to `succ` via a field read. */
predicate fieldReadStep(DataFlow::Node pred, DataFlow::Node succ) {
  succ.(DataFlow::FieldReadNode).getBase() = pred
}

/**
 * Holds if taint flows from `pred` to `succ` via an array, map, slice, or string
 * index operation.
 */
predicate elementStep(DataFlow::Node pred, DataFlow::Node succ) {
  succ.(DataFlow::ElementReadNode).getBase() = pred
  or
  exists(IR::GetNextEntryInstruction nextEntry |
    pred.asInstruction() = nextEntry.getDomain() and
    // only step into the value, not the index
    succ.asInstruction() = IR::extractTupleElement(nextEntry, 1)
  )
}

/** Holds if taint flows from `pred` to `succ` via an extract tuple operation. */
predicate tupleStep(DataFlow::Node pred, DataFlow::Node succ) {
  succ = DataFlow::extractTupleElement(pred, _)
}

/** Holds if taint flows from `pred` to `succ` via string concatenation. */
predicate stringConcatStep(DataFlow::Node pred, DataFlow::Node succ) {
  exists(DataFlow::BinaryOperationNode conc |
    conc.getOperator() = "+" and conc.getType() instanceof StringType
  |
    succ = conc and conc.getAnOperand() = pred
  )
}

/** Holds if taint flows from `pred` to `succ` via a slice operation. */
predicate sliceStep(DataFlow::Node pred, DataFlow::Node succ) {
  succ.(DataFlow::SliceNode).getBase() = pred
}

/**
 * A model of a function specifying that the function propagates taint from
 * a parameter or qualifier to a result.
 */
abstract class FunctionModel extends Function {
  /** Holds if taint propagates through this function from `input` to `output`. */
  pragma[nomagic]
  abstract predicate hasTaintFlow(FunctionInput input, FunctionOutput output);

  /** Gets an input node for this model for the call `c`. */
  DataFlow::Node getAnInputNode(DataFlow::CallNode c) { this.taintStepForCall(result, _, c, _) }

  /** Gets an output node for this model for the call `c`. */
  DataFlow::Node getAnOutputNode(DataFlow::CallNode c) { this.taintStepForCall(_, result, c, _) }

  /** Holds if this function model causes taint to flow from `pred` to `succ` for the call `c`. */
  predicate taintStepForCall(
    DataFlow::Node pred, DataFlow::Node succ, DataFlow::CallNode c, Boolean forward
  ) {
    c = this.getACall() and
    exists(FunctionInput inp, FunctionOutput outp | this.hasTaintFlow(inp, outp) |
      pred = pragma[only_bind_out](inp).getNode(c) and
      succ = pragma[only_bind_out](outp).getNode(c) and
      if inp.isResult() or inp.isResult(_) then forward = false else forward = true
    )
  }

  /** Holds if this function model causes taint to flow from `pred` to `succ`. */
  predicate taintStep(DataFlow::Node pred, DataFlow::Node succ) {
    this.taintStepForCall(pred, succ, _, _)
  }

  /** Holds if this function model causes taint to flow forward from `pred` to `succ`. */
  predicate forwardTaintStep(DataFlow::Node pred, DataFlow::Node succ) {
    this.taintStepForCall(pred, succ, _, true)
  }

  /** Holds if this function model causes taint to flow backwards from `pred` to `succ`. */
  predicate backwardTaintStep(DataFlow::Node pred, DataFlow::Node succ) {
    this.taintStepForCall(pred, succ, _, false)
  }
}

/**
 * Holds if the additional step from `node1` to `node2` should be included in all
 * global taint flow configurations.
 */
predicate defaultAdditionalTaintStep(DataFlow::Node node1, DataFlow::Node node2, string model) {
  localAdditionalTaintStep(node1, node2, model)
}

/**
 * A sanitizer in all global taint flow configurations but not in local taint.
 */
abstract class DefaultTaintSanitizer extends DataFlow::Node { }

/**
 * Holds if `node` should be a sanitizer in all global taint flow configurations
 * but not in local taint.
 */
predicate defaultTaintSanitizer(DataFlow::Node node) { node instanceof DefaultTaintSanitizer }

private predicate equalityTestGuard(DataFlow::Node g, Expr e, boolean outcome) {
  exists(DataFlow::EqualityTestNode eq, DataFlow::Node nonConstNode |
    eq = g and
    eq.getAnOperand().isConst() and
    nonConstNode = eq.getAnOperand() and
    not nonConstNode.isConst() and
    not eq.getAnOperand() = Builtin::nil().getARead() and
    e = nonConstNode.asExpr() and
    outcome = eq.getPolarity()
  )
}

/**
 * An equality test acting as a sanitizer guard for `nonConstNode` by
 * restricting it to a known value.
 *
 * Note that comparisons to `nil` are excluded. This is needed for performance
 * reasons.
 */
class EqualityTestBarrier extends DefaultTaintSanitizer {
  EqualityTestBarrier() { this = DataFlow::BarrierGuard<equalityTestGuard/3>::getABarrierNode() }
}

/**
 * Holds if data flows from `node` to `switchExprNode`, which is the expression
 * of a switch statement.
 */
private predicate flowsToSwitchExpression(DataFlow::Node node, DataFlow::Node switchExprNode) {
  switchExprNode.asExpr() = any(ExpressionSwitchStmt ess).getExpr() and
  DataFlow::localFlow(node, switchExprNode)
}

/**
 * Holds if `inputNode` is the exit node of a parameter to `fd` and data flows
 * from `inputNode` to the expression of a switch statement.
 */
private predicate isPossibleInputNode(DataFlow::Node inputNode, FuncDef fd) {
  inputNode = any(FunctionInput inp | inp.isParameter(_)).getExitNode(fd) and
  flowsToSwitchExpression(inputNode, _)
}

/**
 * Gets a predecessor of `succ` without following edges corresponding to
 * passing a constant case test in a switch statement which is switching on
 * an expression which data flows to from `inputNode`.
 */
private ControlFlow::Node getANonTestPassingPredecessor(
  ControlFlow::Node succ, DataFlow::Node inputNode, FuncDef fd
) {
  succ.getRoot() = fd and
  isPossibleInputNode(inputNode, fd) and
  result = succ.getAPredecessor() and
  not exists(DataFlow::Node switchExprNode |
    flowsToSwitchExpression(inputNode, switchExprNode) and
    // The case body is reachable only by matching a constant: at least one of
    // the case's test expressions is constant, and none of them is
    // non-constant. (All test expressions of a case share the same matched
    // edge `result -> succ`, so a case mixing constant and non-constant tests
    // must not be treated as a constant-only match.)
    exists(Expr testExpr |
      ControlFlow::isSwitchCaseTestPassingEdge(result, succ, switchExprNode.asExpr(), testExpr) and
      testExpr.isConst()
    ) and
    not exists(Expr nonConstTestExpr |
      ControlFlow::isSwitchCaseTestPassingEdge(result, succ, switchExprNode.asExpr(),
        nonConstTestExpr) and
      not nonConstTestExpr.isConst()
    )
  )
}

private ControlFlow::Node getANonTestPassingReachingNodeRecursive(
  ControlFlow::Node n, DataFlow::Node inputNode, FuncDef fd
) {
  n.getRoot() = fd and
  isPossibleInputNode(inputNode, fd) and
  (
    result = n or
    result =
      getANonTestPassingReachingNodeRecursive(getANonTestPassingPredecessor(n, inputNode, fd),
        inputNode, fd)
  )
}

/**
 * Gets a node by following predecessors from `ret` without following edges
 * corresponding to passing a constant case test in a switch statement which is
 * switching on an expression which data flows to from `inputNode`.
 */
private ControlFlow::Node getANonTestPassingReachingNodeBase(
  IR::ReturnInstruction ret, DataFlow::Node inputNode
) {
  result = getANonTestPassingReachingNodeRecursive(ret, inputNode, ret.getRoot())
}

/**
 * Holds if every way to get from the entry node of the function to `ret`
 * involves passing a constant test case in a switch statement which is
 * switching on an expression which data flows to from `inputNode`.
 */
private predicate mustPassConstantCaseTestToReach(
  IR::ReturnInstruction ret, DataFlow::Node inputNode
) {
  isPossibleInputNode(inputNode, ret.getRoot()) and
  not exists(ControlFlow::Node entry | entry = ret.getRoot().getEntryNode() |
    entry = getANonTestPassingReachingNodeBase(ret, inputNode)
  )
}

/**
 * Holds if whenever `outp` of function `f` satisfies `p`, the input `inp` of
 * `f` matched a constant in a case clause of a switch statement.
 *
 * We check this by looking for guards on `inp` that collectively dominate all
 * the `return` statements in `f` that can return `true`. This means that if
 * `f` returns `true`, one of the guards must have been satisfied. (Similar
 * reasoning is applied for statements returning `false`, `nil` or a non-`nil`
 * value.)
 */
predicate functionEnsuresInputIsConstant(
  Function f, FunctionInput inp, FunctionOutput outp, DataFlow::Property p
) {
  exists(FuncDecl fd |
    fd.getFunction() = f and
    not exists(int i | outp.isResult(i) |
      (p.isBoolean(false) or p.isNil()) and
      exists(IR::ReadUnnamedResultInstruction rr |
        rr.getFunction() = fd and
        rr.getIndex() = i and
        SsaImpl::unnamedResultMayBeZeroedByRecover(rr)
      )
      or
      exists(ResultVariable rv, DataFlow::ReadNode rrNode |
        rv = fd.getResultVar(i) and
        rrNode.asInstruction().(IR::ReadResultInstruction).reads(rv)
      |
        exists(IR::ReturnInstruction ri |
          ri.getRoot() = fd and not exists(ri.getReturnStmt().getAnExpr())
        )
        or
        exists(DeferStmt d | d.getEnclosingFunction() = fd and CfgImpl::deferRecoversPanic(d))
        or
        DataFlowPrivate::deferredPostUpdateInsnStep(_, rrNode.asInstruction())
        or
        rv.(SsaSourceVariable).mayHaveIndirectReferences()
        or
        exists(SsaDefinition def |
          rrNode.readsSsaDefinition(def) and
          def.getAnUltimateDefinition() instanceof SsaUncertainWrite
        )
      )
    )
  |
    exists(boolean b |
      p.isBoolean(b) and
      forex(DataFlow::Node ret, IR::ReturnInstruction ri |
        ret = outp.getEntryNode(fd) and
        ri.getReturnStmt().getAnExpr() = ret.asExpr() and
        DataFlow::possiblyReturnsBool(fd, outp, ret, b)
      |
        mustPassConstantCaseTestToReach(ri, inp.getExitNode(fd))
      )
    )
    or
    p.isNonNil() and
    forex(DataFlow::Node ret, IR::ReturnInstruction ri |
      ret = outp.getEntryNode(fd) and
      ri.getReturnStmt().getAnExpr() = ret.asExpr() and
      DataFlow::possiblyReturnsNonNil(fd, outp, ret)
    |
      mustPassConstantCaseTestToReach(ri, inp.getExitNode(fd))
    )
    or
    p.isNil() and
    forex(DataFlow::Node ret, IR::ReturnInstruction ri |
      ret = outp.getEntryNode(fd) and
      ri.getReturnStmt().getAnExpr() = ret.asExpr() and
      exprRefersToNil(ret.asExpr())
    |
      DataFlow::localFlow(inp.getExitNode(fd), _) and
      mustPassConstantCaseTestToReach(ri, inp.getExitNode(fd))
    )
  )
}

/**
 * Holds if whenever `outputNode` satisfies `p`, `inputNode` matched a constant
 * in a case clause of a switch statement.
 */
pragma[noinline]
predicate inputIsConstantIfOutputHasProperty(
  DataFlow::Node inputNode, DataFlow::Node outputNode, DataFlow::Property p
) {
  exists(Function f, FunctionInput inp, FunctionOutput outp, DataFlow::CallNode call |
    functionEnsuresInputIsConstant(f, inp, outp, p) and
    call = pragma[only_bind_out](f).getACall() and
    inputNode = pragma[only_bind_out](inp).getNode(call) and
    DataFlow::localFlow(pragma[only_bind_out](outp).getNode(call), outputNode)
  )
}

private predicate listOfConstantsComparisonSanitizerGuard(DataFlow::Node g, Expr e, boolean outcome) {
  exists(DataFlow::Node guardedExpr |
    exists(DataFlow::Node outputNode, DataFlow::Property p |
      inputIsConstantIfOutputHasProperty(guardedExpr, outputNode, p) and
      p.checkOn(g, outcome, outputNode)
    ) and
    e = guardedExpr.asExpr()
  )
}

/**
 * A comparison against a list of constants, acting as a sanitizer guard for
 * `guardedExpr` by restricting it to a known value.
 *
 * Currently this only looks for functions containing a switch statement, but
 * it could equally look for a check for membership of a constant map or
 * constant array, which does not need to be in its own function.
 */
class ListOfConstantsComparisonSanitizerGuard extends TaintTracking::DefaultTaintSanitizer {
  ListOfConstantsComparisonSanitizerGuard() {
    this = DataFlow::BarrierGuard<listOfConstantsComparisonSanitizerGuard/3>::getABarrierNode()
  }
}

private predicate isNilSliceOrMapNode(DataFlow::Node n) {
  exprRefersToNil(n.asExpr())
  or
  exists(ConversionExpr ce |
    ce = n.asExpr() and
    exprRefersToNil(ce.getOperand().stripParens())
  )
}

/**
 * Holds if `use` is guaranteed to refer to the same slice or map header that
 * `clearUse` evaluated for `var` (where `isDeferredClear` indicates whether
 * `clearUse` was evaluated earlier at `defer clear(...)` registration time).
 */
private predicate sameClearedValue(
  SsaWithFields var, DataFlow::Node clearUse, boolean isDeferredClear, DataFlow::Node use
) {
  clearUse = var.getAUse() and
  use = var.getAUse() and
  (
    isDeferredClear = false
    or
    isDeferredClear = true and
    (
      exists(SsaSourceVariable v |
        v = var.getBaseDefinition().getSourceVariable() and
        clearUse.asInstruction().reads(v) and
        not v.mayHaveIndirectReferences()
      )
      or
      exists(SsaSourceVariable v |
        exists(var.getField()) and
        v = var.getBaseDefinition().getSourceVariable() and
        not v.mayHaveIndirectReferences() and
        not v.isCaptured() and
        forall(SsaWithFields q | q = var.getQualifier+() |
          not q.getType().getUnderlyingType() instanceof PointerType
        ) and
        forall(SsaWithFields step, DataFlow::Write w |
          step = var.getQualifier*() and
          w.getRoot() = clearUse.getRoot() and
          w.writesFieldPreUpdate(_, step.getField(), _)
        |
          w.dominatesNode(clearUse.asInstruction()) and
          w != clearUse.asInstruction()
        )
      )
      or
      globalValueNumber(clearUse) = globalValueNumber(use)
    )
  )
}

/**
 * Holds if ultimate definition `ult` of a named result read `rr` is cleared by
 * `call` (evaluating `clearUse` for `var`) along every path to `rr`.
 */
bindingset[var, clearUse, isDeferredClear, arg, call, rr, ult]
pragma[inline]
private predicate namedResultUltCleared(
  SsaWithFields var, DataFlow::Node clearUse, boolean isDeferredClear, DataFlow::Node arg,
  DataFlow::CallNode call, IR::ReadResultInstruction rr, SsaDefinition ult
) {
  not SsaImpl::ssaWriteReachesReadWithoutClear(ult, rr, call.asInstruction()) and
  not arg.asInstruction().(IR::DeferReadArgInstruction).isSavedInLoop() and
  (
    ult = var.getBaseDefinition().getAnUltimateDefinition() and
    not exists(var.getField()) and
    sameClearedValue(var, clearUse, isDeferredClear, clearUse)
    or
    exists(DataFlow::Node rhsNode |
      rhsNode.asInstruction() = ult.(SsaExplicitWrite).getDefinition().getRhs() and
      sameClearedValue(var, clearUse, isDeferredClear, rhsNode)
    )
  )
}

/**
 * The `clear` built-in function deletes or zeroes out all elements of a map or slice
 * and therefore acts as a general sanitizer for taint flow to any uses dominated by it.
 */
private class ClearSanitizer extends DefaultTaintSanitizer {
  ClearSanitizer() {
    exists(
      SsaWithFields var, DataFlow::CallNode call, DataFlow::Node arg, DataFlow::Node clearUse,
      boolean isDeferredClear
    |
      call = Builtin::clear().getACall() and
      arg = call.getAnArgument() and
      (
        not arg.asInstruction() instanceof IR::DeferReadArgInstruction and
        clearUse = arg and
        isDeferredClear = false
        or
        clearUse.asInstruction() =
          arg.asInstruction().(IR::DeferReadArgInstruction).getSavedInstruction() and
        isDeferredClear = true
      ) and
      clearUse = var.getAUse() and
      arg != this and
      call.getBasicBlock() instanceof ReachableBasicBlock and
      call.getEnclosingCallable() = this.getEnclosingCallable()
    |
      not this.asInstruction() instanceof IR::ReadResultInstruction and
      call.asInstruction().dominatesNode(this.asInstruction()) and
      call.asInstruction() != this.asInstruction() and
      sameClearedValue(var, clearUse, isDeferredClear, this)
      or
      exists(IR::DeferReadInstruction dr |
        this.asInstruction() = dr and
        call.asInstruction().dominatesNode(dr) and
        call.asInstruction() != dr and
        not dr.isSavedInLoop() and
        sameClearedValue(var, clearUse, isDeferredClear,
          DataFlow::instructionNode(dr.getSavedInstruction()))
      )
      or
      exists(IR::ReadUnnamedResultInstruction rr |
        this.asInstruction() = rr and
        exists(IR::Instruction retRhs | SsaImpl::tempDefUseStep(retRhs, rr) |
          sameClearedValue(var, clearUse, isDeferredClear, DataFlow::instructionNode(retRhs)) and
          not SsaImpl::tempWriteReachesReadWithoutClear(retRhs, rr, call.asInstruction())
        ) and
        forex(IR::Instruction retRhs | SsaImpl::tempDefUseStep(retRhs, rr) |
          sameClearedValue(var, clearUse, isDeferredClear, DataFlow::instructionNode(retRhs)) and
          not SsaImpl::tempWriteReachesReadWithoutClear(retRhs, rr, call.asInstruction())
          or
          isNilSliceOrMapNode(DataFlow::instructionNode(retRhs))
        )
      )
      or
      exists(IR::ReadResultInstruction rr, SsaDefinition def |
        this.asInstruction() = rr and
        not rr instanceof IR::ReadUnnamedResultInstruction and
        this.(DataFlow::ReadNode).readsSsaDefinition(def) and
        exists(SsaDefinition ult | ult = def.getAnUltimateDefinition() |
          namedResultUltCleared(var, clearUse, isDeferredClear, arg, call, rr, ult)
        ) and
        forall(SsaDefinition ult | ult = def.getAnUltimateDefinition() |
          ult.(SsaExplicitWrite).getDefinition() instanceof IR::EvalImplicitInitInstruction
          or
          exists(DataFlow::Node rhsNode |
            rhsNode.asInstruction() = ult.(SsaExplicitWrite).getDefinition().getRhs() and
            isNilSliceOrMapNode(rhsNode)
          )
          or
          namedResultUltCleared(var, clearUse, isDeferredClear, arg, call, rr, ult)
        )
      )
    )
  }
}

import SpeculativeTaintFlow

private module SpeculativeTaintFlow {
  private import semmle.go.dataflow.internal.DataFlowDispatch as DataFlowDispatch

  /**
   * Holds if the additional step from `src` to `sink` should be considered in
   * speculative taint flow exploration.
   */
  predicate speculativeTaintStep(DataFlow::Node src, DataFlow::Node sink) {
    exists(DataFlowPrivate::DataFlowCall call, DataFlowDispatch::ArgumentPosition argpos |
      // TODO: exclude neutrals and anything that has QL modeling.
      not exists(DataFlowDispatch::viableCallable(call)) and
      src.(DataFlow::ArgumentNode).argumentOf(call, argpos)
    |
      argpos != -1 and
      sink.(DataFlow::PostUpdateNode)
          .getPreUpdateNode()
          .(DataFlow::ArgumentNode)
          .argumentOf(call, -1)
      or
      sink.(DataFlowPrivate::OutNode).getCall() = call
    )
  }
}
