private import unified
private import codeql.unified.internal.dataflow.AllDataFlow
private import codeql.dataflow.internal.DataFlowImplConsistency

module ConsistencyInput implements InputSig<Location, DataFlowInput> {
  predicate argHasPostUpdateExclude(DataFlowInput::ArgumentNode n) {
    not exists(n.getBasicBlock()) // ignore unreachable data flow nodes
    or
    // The value passed into a setter call technically needs a post-update node
    // because it's an argument to a call, but this rarely matters in practice.
    n.(BuilderNode).isSetterValueArgument(_)
  }

  predicate reverseReadExclude(DataFlow::Node n) {
    // When read steps are contributed by a language plugin we currently don't expect them to
    // have post-update nodes for reverse-reads.
    any(DataFlowPlugin p).step(n, any(Step s | s.read(_)), _)
  }

  predicate postWithInFlowExclude(DataFlow::Node n) {
    // In summaries, 'inout' parameters result in flow directly into the post-update node for an argument
    n instanceof TSummaryNode
  }

  predicate multipleArgumentCallExclude(DataFlowInput::ArgumentNode arg, DataFlowCall call) {
    // When a call expression is updated in place, such as `x[i]` in `x[i] += y`, it invokes both
    // a getter and a setter, which share the explicit arguments.
    exists(CallExpr e | e = call.asSetterCall() | arg.asExpr() = e.getAnArgument().getValue())
  }

  predicate uniqueParameterNodePositionExclude(
    DataFlowCallable c, DataFlowInput::ParameterPosition pos, DataFlow::Node p
  ) {
    // Source parameters additionally have a positional position, for calls to function values.
    pos.isPositional(_) and exists(c) and exists(p)
  }
}

module ConsistencyOutput =
  MakeConsistency<Location, DataFlowInput, TaintTrackingInput, ConsistencyInput>;

import ConsistencyOutput
