overlay[local?]
module;

private import go
private import semmle.go.controlflow.ControlFlowGraphImpl
private import semmle.go.dataflow.SsaImpl as SsaImpl
private import semmle.go.controlflow.Guards
private import DataFlowUtil
private import DataFlowImplCommon
private import ContainerFlow
private import FlowSummaryImpl as FlowSummaryImpl
private import semmle.go.dataflow.FlowSummary as FlowSummary
private import semmle.go.dataflow.ExternalFlow
private import codeql.util.Unit
private import VariableCapture as VariableCapture
import DataFlowNodes::Private

private newtype TReturnKind =
  MkReturnKind(int i) { exists(SignatureType st | exists(st.getResultType(i))) }

ReturnKind getReturnKind(int i) { result = MkReturnKind(i) }

/**
 * A return kind. A return kind describes how a value can be returned
 * from a callable. For Go, this is either a return of a single value
 * or of one of multiple values.
 */
class ReturnKind extends TReturnKind {
  int i;

  ReturnKind() { this = MkReturnKind(i) }

  /** Gets the index of this return value. */
  int getIndex() { result = i }

  /** Gets a textual representation of this return kind. */
  string toString() { result = "return[" + i + "]" }
}

/**
 * Gets a node that can read the value returned from `call` with return kind
 * `kind`.
 */
OutNode getAnOutNode(DataFlowCall call, ReturnKind kind) {
  exists(DataFlow::CallNode c, int i | c.asExpr() = call and kind = MkReturnKind(i) |
    result = c.getResult(i)
  )
}

bindingset[insn]
pragma[inline_late]
private DataFlow::PostUpdateNode getPostUpdateNodeForInsn(IR::Instruction insn) {
  result.getPreUpdateNode().asInstruction() = insn
}

/** Holds if a type assertion carries the asserted value from `nodeFrom` to `nodeTo`. */
predicate typeAssertionFlowStep(IR::Instruction nodeFrom, IR::Instruction nodeTo) {
  exists(IR::Instruction evalAssert, TypeAssertExpr assert |
    nodeFrom = IR::evalExprInstruction(assert.getExpr().stripParens()) and
    evalAssert = IR::evalExprInstruction(assert) and
    if exists(IR::extractTupleElement(evalAssert, _))
    then nodeTo = IR::extractTupleElement(evalAssert, 0)
    else nodeTo = evalAssert
  )
}

/** Holds if ordinary SSA carries variable `v` from `nodeFrom` to `nodeTo`. */
predicate ssaLocalFlowStep(SsaSourceVariable v, Node nodeFrom, Node nodeTo) {
  exists(SsaImpl::DataFlowIntegration::Node pred, SsaImpl::DataFlowIntegration::Node succ |
    SsaImpl::DataFlowIntegration::localFlowStep(v, pred, succ, _) and
    nodeFrom = getNodeFromSsaNode(pred) and
    nodeTo = getNodeFromSsaNode(succ)
  )
}

/**
 * Holds if data flows from `nodeFrom` to `nodeTo` in exactly one local
 * (intra-procedural) step, not taking function models into account.
 */
predicate basicLocalFlowStep(Node nodeFrom, Node nodeTo) {
  // Instruction -> Instruction
  exists(Expr pred, Expr succ |
    succ.(LogicalBinaryExpr).getAnOperand() = pred or
    succ.(ConversionExpr).getOperand() = pred
  |
    nodeFrom = exprNode(pred) and
    nodeTo = exprNode(succ)
  )
  or
  typeAssertionFlowStep(nodeFrom.asInstruction(), nodeTo.asInstruction())
  or
  exists(SsaSourceVariable v |
    not v instanceof VariableCapture::CapturedVariable and
    ssaLocalFlowStep(v, nodeFrom, nodeTo)
  )
  or
  VariableCapture::localFlowStep(nodeFrom, nodeTo)
  or
  exists(SsaImpl::TempDataFlowIntegration::Node pred, SsaImpl::TempDataFlowIntegration::Node succ |
    SsaImpl::TempDataFlowIntegration::localFlowStep(_, pred, succ, _) and
    nodeFrom = getNodeFromTempSsaNode(pred) and
    nodeTo = getNodeFromTempSsaNode(succ)
  )
  or
  exists(IR::DeferReadInstruction invInsn |
    (
      invInsn instanceof IR::DeferReadArgInstruction or
      invInsn instanceof IR::DeferReadReceiverInstruction
    ) and
    nodeFrom = getPostUpdateNodeForInsn(invInsn) and
    nodeTo = getPostUpdateNodeForInsn(invInsn.getSavedInstruction())
  )
  or
  deferredPostUpdateFlowStep(nodeFrom, nodeTo)
}

bindingset[insn]
pragma[inline_late]
private SsaDefinition insnReadsSsaDef(IR::Instruction insn) {
  result = SsaImpl::insnReadsSsaDef(insn)
}

private ControlFlow::Node epilogueNodeAfterDefer(DeferStmt d) {
  result = IR::evalExprInstruction(d.getCall()).getASuccessor()
  or
  exists(ControlFlow::Node mid |
    mid = epilogueNodeAfterDefer(d) and
    (
      mid instanceof IR::DeferReadInstruction or
      mid = IR::evalExprInstruction(any(DeferStmt d2).getCall()) or
      mid.isAdditional(any(DeferStmt d2), "catch-defer-panic") or
      mid instanceof IR::ReadResultInstruction or
      mid instanceof IR::ReadUnnamedResultInstruction
    ) and
    result = mid.getASuccessor()
  )
}

private predicate deferReceiverTakesImplicitAddress(DeferStmt d, IR::Instruction savedInsn) {
  exists(IR::DeferReadReceiverInstruction invInsn |
    invInsn.getDeferStmt() = d and
    savedInsn = invInsn.getSavedInstruction() and
    d.getCall().getTarget().(Method).getReceiverType() instanceof PointerType and
    not savedInsn.getResultType().getUnderlyingType() instanceof PointerType and
    not savedInsn.(IR::ImplicitFieldReadInstruction).getField().getType().getUnderlyingType()
      instanceof PointerType
  )
}

/**
 * Holds if `anc` is on a saved access path of `d` where `d` mutates `anc` in
 * place (via `&` or an implicit pointer-receiver address without crossing a
 * pointer, slice, map, or channel indirection).
 */
private predicate deferMutatesInPlace(DeferStmt d, IR::Instruction anc) {
  exists(AddressExpr ae |
    DataFlow::isDeferSavedArgOrReceiver(d, IR::evalExprInstruction(ae)) and
    (
      anc = IR::evalExprInstruction(ae) or
      anc = IR::evalExprInstruction(ae.getOperand().stripParens())
    )
  )
  or
  deferReceiverTakesImplicitAddress(d, anc)
  or
  exists(IR::Instruction child | deferMutatesInPlace(d, child) |
    exists(IR::FieldReadInstruction fr |
      fr = child and
      not fr.getBase().getResultType().getUnderlyingType() instanceof PointerType and
      not fr.(IR::ImplicitFieldReadInstruction).getField().getType().getUnderlyingType() instanceof
        PointerType and
      anc = fr.getBase()
    )
    or
    exists(IR::ElementReadInstruction er |
      er = child and
      er.getBase().getResultType().getUnderlyingType() instanceof ArrayType and
      anc = er.getBase()
    )
  )
}

cached
private module DataFlowInsnCached {
  private predicate relevantDeferForSsaPostUpdate(DeferStmt d, IR::Instruction anc) {
    DataFlow::isOnDeferSavedAccessPath(d, anc) and
    DataFlow::insnHasPostUpdateNode(anc) and
    not deferMutatesInPlace(d, anc)
  }

  private IR::Instruction candidateDeferredLaterUse(IR::Instruction laterRead) {
    exists(DeferStmt d |
      relevantDeferForSsaPostUpdate(d, _) and
      laterRead = epilogueNodeAfterDefer(d)
    ) and
    (
      result = laterRead
      or
      result = laterRead.(IR::DeferReadInstruction).getSavedInstruction()
      or
      laterRead instanceof IR::ReadUnnamedResultInstruction and
      SsaImpl::tempDefUseStep(result, laterRead)
      or
      exists(SsaDefinition readDef, SsaExplicitWrite ult |
        laterRead instanceof IR::ReadResultInstruction and
        readDef = insnReadsSsaDef(laterRead) and
        ult = readDef.getAnUltimateDefinition() and
        result = ult.getDefinition().(IR::WriteResultInstruction).getResultRhs()
      )
    )
  }

  bindingset[insn, var]
  pragma[inline_late]
  private predicate insnUsesSsaWithFields(IR::Instruction insn, SsaWithFields var) {
    insn = var.getAUseInstruction()
  }

  /**
   * Holds if `anc` has a post-update node along the saved access path of a
   * deferred call's receiver or argument, and `laterRead` is a subsequent
   * epilogue read of the mutated state (either a later-running `defer` or a
   * function result read).
   */
  cached
  predicate deferredPostUpdateInsnStep(IR::Instruction anc, IR::Instruction laterRead) {
    exists(DeferStmt d |
      laterRead = epilogueNodeAfterDefer(d) and
      (
        relevantDeferForSsaPostUpdate(d, anc) and
        (
          exists(SsaWithFields var, IR::Instruction laterUse |
            anc = var.getAUseInstruction() and
            laterUse = candidateDeferredLaterUse(laterRead) and
            insnUsesSsaWithFields(laterUse, var)
          )
          or
          VariableCapture::deferredPostUpdateReachesCapturedResultRead(d, anc, laterRead)
        )
        or
        exists(ResultVariable rv |
          DataFlow::isOnDeferSavedAccessPath(d, anc) and
          DataFlow::insnHasPostUpdateNode(anc) and
          deferMutatesInPlace(d, anc) and
          anc.reads(rv) and
          laterRead instanceof IR::ReadResultInstruction and
          laterRead.reads(rv)
        )
      )
    )
  }

  /**
   * Holds if `anc` has a post-update node along the saved access path of a
   * deferred call's receiver or argument, and `captureTarget` is a subsequent
   * epilogue capture-store target reading the mutated state.
   */
  cached
  predicate deferredPostUpdateCaptureStep(
    IR::Instruction anc, VariableCapture::Flow::SynthesizedCaptureNode captureTarget
  ) {
    exists(DeferStmt d, IR::Instruction laterRead |
      laterRead = epilogueNodeAfterDefer(d) and
      (
        deferMutatesInPlace(d, anc) and
        VariableCapture::deferredPostUpdateReachesCaptureNode(d, anc, true, laterRead, captureTarget)
        or
        relevantDeferForSsaPostUpdate(d, anc) and
        VariableCapture::deferredPostUpdateReachesCaptureNode(d, anc, false, laterRead,
          captureTarget)
      )
    )
  }

  /** Holds if `insn` is an instruction that always has the same Boolean value `val`. */
  cached
  predicate constantBooleanInstruction(IR::Instruction insn, boolean val) {
    insn.getBoolValue() = val
    or
    exists(SsaExplicitWrite def |
      constantBooleanInstruction(def.getDefinition().getRhs(), val) and
      insn = SsaImpl::getAReadOfSsaDef(def)
    )
    or
    constantBooleanInstruction(insn.(IR::DeferReadInstruction).getSavedInstruction(), val)
  }
}

import DataFlowInsnCached

/**
 * Holds if `nodeFrom` is a post-update node along the saved access path of a
 * deferred call's receiver or argument, and `nodeTo` is a subsequent epilogue
 * read of the mutated state (either a later-running `defer` or a function
 * result read).
 */
private predicate deferredPostUpdateFlowStep(Node nodeFrom, Node nodeTo) {
  exists(IR::Instruction anc, IR::Instruction laterRead |
    deferredPostUpdateInsnStep(anc, laterRead) and
    nodeFrom = getPostUpdateNodeForInsn(anc) and
    nodeTo = instructionNode(laterRead)
  )
  or
  exists(IR::Instruction anc, VariableCapture::Flow::SynthesizedCaptureNode captureTarget |
    deferredPostUpdateCaptureStep(anc, captureTarget) and
    nodeFrom = getPostUpdateNodeForInsn(anc) and
    nodeTo.(CaptureNode).getSynthesizedCaptureNode() = captureTarget
  )
}

pragma[noinline]
private Field getASparselyUsedChannelTypedField() {
  result.getType() instanceof ChanType and
  count(result.getARead()) = 2
}

bindingset[v]
pragma[inline_late]
private predicate isValueEntityRead(ValueEntity v, Node n) { n = v.getARead() }

/**
 * Holds if data can flow from `node1` to `node2` in a way that loses the
 * calling context. For example, this would happen with flow through a
 * global or static variable.
 */
predicate jumpStep(Node n1, Node n2) {
  exists(ValueEntity v |
    not v instanceof SsaSourceVariable and
    not v instanceof Field and
    (
      any(Write w).writes(v, n1)
      or
      n1.(DataFlow::PostUpdateNode).getPreUpdateNode() = v.getARead()
    ) and
    isValueEntityRead(v, n2)
  )
  or
  // If a channel-typed field is referenced exactly once in the context of
  // a send statement and once in a receive expression, assume the two are linked.
  exists(
    Field f, DataFlow::ReadNode recvRead, DataFlow::ReadNode sendRead, RecvExpr re, SendStmt ss
  |
    f = getASparselyUsedChannelTypedField() and
    recvRead = f.getARead() and
    sendRead = f.getARead() and
    recvRead.asExpr() = re.getOperand() and
    sendRead.asExpr() = ss.getChannel() and
    n1.(DataFlow::PostUpdateNode).getPreUpdateNode() = sendRead and
    n2 = recvRead
  )
  or
  FlowSummaryImpl::Private::Steps::summaryJumpStep(n1, n2)
}

/**
 * Holds if data can flow from `node1` to `node2` via an assignment to `c`.
 * Thus, `node2` references an object with a content `x` that contains the
 * value of `node1`.
 */
predicate storeStep(Node node1, ContentSet cs, Node node2) {
  exists(Content c | cs.asOneContent() = c |
    // a write `(*p).f = rhs` is modeled as two store steps: `rhs` is flows into field `f` of the
    // post-update node of `(*p)`, which in turn flows into the pointer content of the post-update
    // node of `p`
    exists(Write w, Field f, DataFlow::Node base, DataFlow::Node rhs | w.writesField(base, f, rhs) |
      node1 = rhs and
      node2 = base and
      c = any(DataFlow::FieldContent fc | fc.getField() = f)
      or
      node1 = base and
      node2.(PostUpdateNode).getPreUpdateNode() =
        node1.(PostUpdateNode).getPreUpdateNode().(PointerDereferenceNode).getOperand() and
      c = any(DataFlow::PointerContent pc | pc.getPointerType() = node2.getType())
    )
    or
    node1 = node2.(AddressOperationNode).getOperand() and
    c = any(DataFlow::PointerContent pc | pc.getPointerType() = node2.getType())
    or
    containerStoreStep(node1, node2, c)
    or
    VariableCapture::storeStep(node1, c, node2)
  )
  or
  FlowSummaryImpl::Private::Steps::summaryStoreStep(node1.(FlowSummaryNode).getSummaryNode(), cs,
    node2.(FlowSummaryNode).getSummaryNode())
}

/**
 * Holds if data can flow from `node1` to `node2` via a read of `c`.
 * Thus, `node1` references an object with a content `c` whose value ends up in
 * `node2`.
 */
predicate readStep(Node node1, ContentSet cs, Node node2) {
  exists(Content c | cs.asOneContent() = c |
    node1 = node2.(PointerDereferenceNode).getOperand() and
    c = any(DataFlow::PointerContent pc | pc.getPointerType() = node1.getType())
    or
    exists(FieldReadNode read |
      node2 = read and
      node1 = read.getBase() and
      c = any(DataFlow::FieldContent fc | fc.getField() = read.getField())
    )
    or
    containerReadStep(node1, node2, c)
    or
    VariableCapture::readStep(node1, c, node2)
  )
  or
  FlowSummaryImpl::Private::Steps::summaryReadStep(node1.(FlowSummaryNode).getSummaryNode(), cs,
    node2.(FlowSummaryNode).getSummaryNode())
  or
  any(ImplicitFieldReadNode ifrn).shouldImplicitlyReadAllFields(node1) and
  cs.isUniversalContent() and
  node1 = node2
}

/**
 * Holds if values stored inside content `c` are cleared at node `n`.
 */
predicate clearsContent(Node n, ContentSet c) {
  // TODO: Add summaryClearsContent for FlowSummaryNodes and clearing for definite field
  // overwrites. First establish with regression tests that use-use flow cannot bypass
  // summary clearing via pre-update nodes, and that overwrite rules only clear content
  // that is definitely replaced, rather than merely stored into.
  VariableCapture::clearsContent(n, c.asOneContent())
}

/**
 * Holds if the value that is being tracked is expected to be stored inside content `c`
 * at node `n`.
 */
predicate expectsContent(Node n, ContentSet c) {
  FlowSummaryImpl::Private::Steps::summaryExpectsContent(n.(FlowSummaryNode).getSummaryNode(), c)
}

predicate typeStrongerThan(DataFlowType t1, DataFlowType t2) { none() }

predicate localMustFlowStep(Node node1, Node node2) { none() }

/** Gets the type of `n` used for type pruning. */
DataFlowType getNodeType(Node n) { result = TTodoDataFlowType() and exists(n) }

/**
 * Holds if `t1` and `t2` are compatible, that is, whether data can flow from
 * a node of type `t1` to a node of type `t2`.
 */
predicate compatibleTypes(DataFlowType t1, DataFlowType t2) {
  t1 = TTodoDataFlowType() and t2 = TTodoDataFlowType() // stub implementation
}

//////////////////////////////////////////////////////////////////////////////
// Java QL library compatibility wrappers
//////////////////////////////////////////////////////////////////////////////
/** A node that performs a type cast. */
class CastNode extends ExprNode {
  override ConversionExpr expr;
}

/**
 * Holds if `n` should never be skipped over in the `PathGraph` and in path
 * explanations.
 */
predicate neverSkipInPathGraph(Node n) {
  exists(DataFlow::FunctionModel fm | fm.getAnInputNode(_) = n or fm.getAnOutputNode(_) = n)
  or
  exists(TaintTracking::FunctionModel fm | fm.getAnInputNode(_) = n or fm.getAnOutputNode(_) = n)
}

class DataFlowExpr = Expr;

private newtype TDataFlowType = TTodoDataFlowType()

class DataFlowType extends TDataFlowType {
  /** Gets a textual representation of this element. */
  string toString() { result = "" }
}

private newtype TDataFlowCallable =
  TCallable(Callable c) or
  TFileScope(File f) or
  TExternalFileScope() or
  TSummarizedCallable(FlowSummary::SummarizedCallable c)

class DataFlowCallable extends TDataFlowCallable {
  /**
   * Gets the `Callable` corresponding to this `DataFlowCallable`, if any.
   */
  Callable asCallable() { this = TCallable(result) }

  /**
   * Gets the `File` whose root scope corresponds to this `DataFlowCallable`, if any.
   */
  File asFileScope() { this = TFileScope(result) }

  /**
   * Holds if this `DataFlowCallable` is an external file scope.
   */
  predicate isExternalFileScope() { this = TExternalFileScope() }

  /**
   * Gets the `SummarizedCallable` corresponding to this `DataFlowCallable`, if any.
   */
  FlowSummary::SummarizedCallable asSummarizedCallable() { this = TSummarizedCallable(result) }

  /**
   * Gets the type of this callable.
   *
   * If this is a `File` root scope, this has no value.
   */
  SignatureType getType() { result = [this.asCallable(), this.asSummarizedCallable()].getType() }

  /**
   * Gets a string representation of this callable.
   */
  string toString() {
    result = this.asCallable().toString() or
    result = "File scope: " + this.asFileScope().toString() or
    result = "Summary: " + this.asSummarizedCallable().toString()
  }

  /** Gets the location of this callable. */
  Location getLocation() {
    result = this.asCallable().getLocation() or
    result = this.asFileScope().getLocation() or
    result = this.asSummarizedCallable().getLocation()
  }
}

/** A function call relevant for data flow. */
class DataFlowCall extends Expr {
  DataFlow::CallNode call;

  DataFlowCall() { this = call.asExpr() }

  /**
   * Gets the nth argument for this call.
   */
  ArgumentNode getArgument(int n) { result.argumentOf(this, n) }

  /** Gets the data flow node corresponding to this call. */
  ExprNode getNode() { result = call }

  /** Gets the enclosing callable of this call. */
  DataFlowCallable getEnclosingCallable() {
    // NB. At present calls cannot occur inside summarized callables-- this will change if we implement advanced lambda support.
    result.asCallable().getFuncDef() = this.getEnclosingFunction()
    or
    not exists(this.getEnclosingFunction()) and result.asFileScope() = this.getFile()
  }

  /** Gets the location of this call. */
  Location getLocation() { result = super.getLocation() }
}

/** An argument that always has the same Boolean value. */
private class ConstantBooleanArgumentNode extends ArgumentNode {
  ConstantBooleanArgumentNode() { constantBooleanInstruction(this.asInstruction(), _) }

  /** Gets the Boolean value of this argument. */
  boolean getBooleanValue() { constantBooleanInstruction(this.asInstruction(), result) }
}

/**
 * Holds if `guard` evaluating to `branch` will certainly not happen in calling
 * context `call`.
 *
 * In particular it does not hold because it checks that `param` has value `b`, but
 * in context `call` it is known to have value `!b`. Note this is `noinline`d in order
 * to avoid a bad join order in `isUnreachableInCall`.
 */
pragma[noinline]
private predicate falsifiedGuard(DataFlowCall call, Guard guard, boolean branch) {
  exists(SsaParameterNode param, ConstantBooleanArgumentNode arg |
    // get constant bool argument and parameter for this call
    viableParamArg(call, pragma[only_bind_into](param), pragma[only_bind_into](arg)) and
    // which is used in a guard controlling `n` with the opposite value of `arg`
    guard = param.getAUse().asExpr() and
    branch = arg.getBooleanValue().booleanNot()
  )
}

class NodeRegion instanceof BasicBlock {
  string toString() { result = "NodeRegion" }

  predicate contains(Node n) { n.getBasicBlock() = this }
}

/**
 * Holds if the nodes in `nr` are unreachable when the call context is `call`.
 */
predicate isUnreachableInCall(NodeRegion nr, DataFlowCall call) {
  exists(Guard guard, boolean branch |
    falsifiedGuard(call, guard, branch) and
    guard.controls(nr, branch)
  )
}

/**
 * Holds if access paths with `c` at their head always should be tracked at high
 * precision. This disables adaptive access path precision for such access paths.
 */
predicate forceHighPrecision(Content c) {
  c instanceof ArrayContent or c instanceof CollectionContent
}

/** Holds if `call` invokes a function value rather than a named function or method. */
predicate isLambdaCall(CallExpr call) { not exists(call.getTarget()) }

/**
 * Gets the `i`th argument of call `c`, where the receiver of a method call
 * counts as argument -1 and the closure object of a lambda call counts as argument -2.
 */
Node getArgument(CallNode c, int i) {
  result = c.getArgument(i)
  or
  result = c.(MethodCallNode).getReceiver() and
  i = -1
  or
  isLambdaCall(c.getCall()) and
  result = c.getCalleeNode() and
  i = -2
}

/** Holds if `n` is an implementation node used only for inter-procedural capture flow. */
predicate isInternalCaptureNode(Node n) {
  n instanceof CaptureNode or
  n instanceof CapturedVariablesParameterNode
}

/** Holds if `n` should be hidden from path explanations. */
predicate nodeIsHidden(Node n) {
  n instanceof FlowSummaryNode
  or
  n instanceof SsaSynthReadNode
  or
  n instanceof TempSsaNode
  or
  n.(SsaNode).getDefinition() instanceof SsaImpl::PhiNode
  or
  n.asInstruction() instanceof IR::DeferReadInstruction
  or
  n.(PostUpdateNode).getPreUpdateNode().asInstruction() instanceof IR::DeferReadInstruction
  or
  n.asInstruction() instanceof IR::ReadUnnamedResultInstruction
  or
  isInternalCaptureNode(n)
}

class LambdaCallKind = Unit;

/** Holds if `e` is the callee expression of a call with a statically known target. */
private predicate isResolvedCallCallee(Expr e) {
  exists(CallExpr call | exists(call.getTarget()) | e = CfgImpl::unwrapCallee(call.getCalleeExpr()))
}

pragma[nomagic]
private Node getFunctionValueRead(Function f) {
  result = f.getARead() and
  not isResolvedCallCallee(result.asExpr())
}

/** Holds if `creation` is an expression that creates a lambda of kind `kind` for `c`. */
predicate lambdaCreation(Node creation, LambdaCallKind kind, DataFlowCallable c) {
  exists(Callable callable | callable = [c.asCallable(), c.asSummarizedCallable()] |
    creation.asExpr() = callable.asFuncLit()
    or
    creation = getFunctionValueRead(callable.asFunction())
    or
    exists(Method declared, Method actual |
      creation = getFunctionValueRead(declared) and
      actual.implements(declared) and
      callable.asFunction() = actual
    )
  ) and
  exists(kind)
}

/** Holds if `call` is a lambda call of kind `kind` where `receiver` is the lambda expression. */
predicate lambdaCall(DataFlowCall call, LambdaCallKind kind, Node receiver) {
  isLambdaCall(call.(CallExpr)) and
  receiver = getArgument(call.getNode(), -2) and
  exists(kind)
}

/** Extra data-flow steps needed for lambda flow analysis. */
predicate additionalLambdaFlowStep(Node nodeFrom, Node nodeTo, boolean preservesValue) {
  (
    VariableCapture::flowInsensitiveStep(nodeFrom, nodeTo)
    or
    nodeFrom.asExpr() = nodeTo.asExpr().(GenericFunctionInstantiationExpr).getBase()
  ) and
  preservesValue = true
}

predicate knownSourceModel(Node source, string model) { sourceNode(source, _, model) }

predicate knownSinkModel(Node sink, string model) { sinkNode(sink, _, model) }

class DataFlowSecondLevelScope = Unit;

/**
 * Holds if flow is allowed to pass from parameter `p` and back to itself as a
 * side-effect, resulting in a summary from `p` to itself.
 *
 * One example would be to allow flow like `p.foo = p.bar;`, which is disallowed
 * by default as a heuristic.
 */
predicate allowParameterReturnInSelf(ParameterNode p) {
  VariableCapture::Flow::heuristicAllowInstanceParameterReturnInSelf(p.(CapturedVariablesParameterNode)
        .getFunction())
  or
  exists(DataFlowCallable c, int pos |
    p.isParameterOf(c, pos) and
    FlowSummaryImpl::Private::summaryAllowParameterReturnInSelf(c.asSummarizedCallable(), pos)
  )
}

/** An approximated `Content`. */
class ContentApprox = Unit;

/** Gets an approximated value for content `c`. */
overlay[caller?]
pragma[inline]
ContentApprox getContentApprox(Content c) { any() }
