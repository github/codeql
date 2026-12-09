import javascript
import utils.test.InlineExpectationsTest

DataFlow::CallNode getACall(string name) {
  result.getCalleeName() = name
  or
  result.getCalleeNode().getALocalSource() = DataFlow::globalVarRef(name)
}

module TestConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node source) {
    source.(DataFlow::InvokeNode).getCalleeName() = "SOURCE"
  }

  predicate isSink(DataFlow::Node sink) {
    exists(DataFlow::InvokeNode call |
      call.getCalleeName() = "SINK" and
      sink = call.getArgument(0)
    )
  }

  predicate isBarrier(DataFlow::Node node) {
    node = DataFlow::MakeBarrierGuard<SimpleBarrierGuard>::getABarrierNode()
  }
}

module TestFlow = TaintTracking::Global<TestConfig>;

module EqualCtxConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node source) {
    source.(DataFlow::InvokeNode).getCalleeName() = "SOURCE"
  }

  predicate isSink(DataFlow::Node sink) {
    exists(DataFlow::InvokeNode call |
      call.getCalleeName() = "SINK_EQUAL_CTX" and
      sink = call.getArgument(0)
    )
  }

  DataFlow::FlowFeature getAFeature() {
    result instanceof DataFlow::FeatureEqualSourceSinkCallContext
  }
}

module EqualCtxFlow = TaintTracking::Global<EqualCtxConfig>;

class SimpleBarrierGuard extends DataFlow::CallNode {
  SimpleBarrierGuard() { this = getACall(["BARRIER", "BARRIER2"]) }

  predicate blocksExpr(boolean outcome, Expr expr) {
    outcome = true and
    expr = this.getArgument(0).asExpr()
  }
}

module InlineTest implements TestSig {
  string getARelevantTag() { result = ["flow", "equalCtxFlow"] }

  predicate hasActualResult(Location location, string element, string tag, string value) {
    element = "" and
    exists(DataFlow::InvokeNode source, DataFlow::Node sink |
      (
        tag = "flow" and TestFlow::flow(source, sink)
        or
        tag = "equalCtxFlow" and EqualCtxFlow::flow(source, sink)
      ) and
      source.getCalleeName() = "SOURCE" and
      value = source.getArgument(0).getStringValue() and
      location = sink.getLocation()
    )
  }
}

import MakeTest<InlineTest>
