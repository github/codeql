private import unified
private import AllDataFlow
private import codeql.dataflow.TaintTracking

module TaintTrackingInput implements InputSig<Location, DataFlowInput> {
  predicate defaultTaintSanitizer(Node node) { none() } // TODO

  predicate defaultAdditionalTaintStep(Node src, Node sink, string model) {
    step(src, any(Step s | s.taint()), sink) and model = ""
    or
    // Read steps give rise to taint steps.
    // TODO: Restrict this to contents that may carry taint.
    DataFlowInput::readStep(src, _, sink) and model = ""
    or
    FlowSummaryOutput::summaryLocalStep(src, sink, false, model)
  }

  bindingset[node]
  predicate defaultImplicitTaintRead(Node node, ContentSet c) { none() } // TODO

  predicate speculativeTaintStep(Node src, Node sink) { none() } // TODO
}

module TaintTrackingOutput = TaintFlowMake<Location, DataFlowInput, TaintTrackingInput>;
