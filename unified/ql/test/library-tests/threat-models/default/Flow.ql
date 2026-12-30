import unified
import codeql.unified.internal.dataflow.AllDataFlow
import utils.test.InlineExpectationsTest

module ThreatModelFlowConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) { node instanceof ActiveThreatModelSource }

  predicate isSink(DataFlow::Node node) { Models::isSink(node, "threat-model-test-sink") }
}

module ThreatModelFlow = TaintTracking::Global<ThreatModelFlowConfig>;

module ThreatModelFlowTest implements TestSig {
  string getARelevantTag() { result = "flow" }

  predicate hasActualResult(Location location, string element, string tag, string value) {
    tag = "flow" and
    exists(DataFlow::Node source, DataFlow::Node sink, string kind |
      ThreatModelFlow::flow(source, sink) and
      // Include inactive kinds of a source that is active through another kind.
      Models::isSource(source, kind) and
      location = sink.getLocation() and
      element = sink.toString() and
      value = kind
    )
  }
}

import MakeTest<ThreatModelFlowTest>
