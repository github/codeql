private import unified
private import AllDataFlow
private import codeql.dataflow.TaintTracking

module TaintTrackingInput implements InputSig<Location, DataFlowInput> {
  predicate defaultTaintSanitizer(Node node) { none() } // TODO

  predicate defaultAdditionalTaintStep(Node src, Node sink, string model) {
    step(src, any(Step s | s.taint()), sink) and model = ""
    or
    exists(ContentSet c |
      DataFlowInput::readStep(src, c, sink) and
      c.getAReadContent() instanceof TaintInheritingContent
    ) and
    model = ""
    or
    FlowSummaryOutput::summaryLocalStep(src, sink, false, model)
  }

  bindingset[node]
  predicate defaultImplicitTaintRead(Node node, ContentSet c) { none() } // TODO

  predicate speculativeTaintStep(Node src, Node sink) { none() } // TODO
}

module TaintTrackingOutput = TaintFlowMake<Location, DataFlowInput, TaintTrackingInput>;
