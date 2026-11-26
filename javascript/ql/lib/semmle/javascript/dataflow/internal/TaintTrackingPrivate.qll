private import javascript
private import semmle.javascript.dataflow.internal.DataFlowPrivate
private import semmle.javascript.dataflow.internal.DataFlowNode
private import semmle.javascript.dataflow.internal.Contents::Public
private import semmle.javascript.dataflow.internal.sharedlib.FlowSummaryImpl as FlowSummaryImpl
private import semmle.javascript.dataflow.internal.FlowSummaryPrivate as FlowSummaryPrivate
private import semmle.javascript.dataflow.internal.BarrierGuards

cached
predicate defaultAdditionalTaintStep(DataFlow::Node node1, DataFlow::Node node2) {
  TaintTracking::AdditionalTaintStep::step(node1, node2)
  or
  FlowSummaryPrivate::Steps::summaryLocalStep(node1, node2, false, _) // TODO: preserve 'model' parameter
  or
  // Convert steps out of array elements to plain taint steps
  FlowSummaryPrivate::Steps::summaryReadStep(node1.(FlowSummaryNode).getSummaryNode(),
    ContentSet::arrayElement(), node2.(FlowSummaryNode).getSummaryNode())
  or
  // If the spread argument itself is tainted (not inside a content), store it into the dynamic argument array.
  exists(InvokeExpr invoke, Content c |
    node1 = TValueNode(invoke.getAnArgument().stripParens().(SpreadElement).getOperand()) and
    node2 = TDynamicArgumentStoreNode(invoke, c) and
    c.isUnknownArrayElement()
  )
  or
  // If the array in an .apply() call is tainted (not inside a content), box it in an array element (similar to the case above).
  exists(ApplyCallTaintNode taintNode |
    node1 = taintNode.getArrayNode() and
    node2 = taintNode
  )
}

predicate defaultAdditionalTaintStep(DataFlow::Node node1, DataFlow::Node node2, string model) {
  defaultAdditionalTaintStep(node1, node2) and model = "" // TODO: set model
}

/**
 * Holds if `node` should be a sanitizer in all global taint flow configurations
 * but not in local taint.
 */
cached
predicate defaultTaintSanitizer(DataFlow::Node node) {
  node instanceof DataFlow::VarAccessBarrier or
  node = MakeBarrierGuard<TaintTracking::AdditionalBarrierGuard>::getABarrierNode()
}

/**
 * Holds if default taint-tracking should allow implicit reads
 * of `c` at sinks and inputs to additional taint steps.
 */
bindingset[node]
predicate defaultImplicitTaintRead(DataFlow::Node node, ContentSet c) {
  exists(node) and
  c = [ContentSet::promiseValue(), ContentSet::arrayElement()] and
  // Optional steps are added through isAdditionalFlowStep but we don't want the implicit reads
  not optionalStep(node, _, _)
}

private predicate isArgumentToResolvedCall(DataFlow::Node arg) {
  exists(DataFlowCall c |
    exists(viableCallable(c)) and
    isArgumentNode(arg, c, _)
  )
}

predicate speculativeTaintStep(DataFlow::Node node1, DataFlow::Node node2) {
  exists(DataFlow::CallNode call |
    node1 = call.getAnArgument() and
    node2 = call and
    // A given node can appear as argument in more than one call. For example `x` in `fn.call(x)` is
    // is argument 0 of the `fn.call` call, but also the receiver of a reflective call to `fn`.
    // It is thus not enough to check if `call` has a known target; we nede to ensure that none of the calls
    // involving `node1` have a known target.
    not isArgumentToResolvedCall(node1)
  )
}
