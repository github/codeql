import unified
import utils.test.InlineExpectationsTest
import codeql.unified.internal.AnalysisQuality

module TaintReachTest implements TestSig {
  string getARelevantTag() { result = "tainted" }

  predicate hasActualResult(Location location, string element, string tag, string value) {
    tag = "tainted" and
    exists(DataFlow::Node node, string kind |
      node = TaintReach::taintedNode() and
      Models::isSource(node, kind) and
      node.getLocation().getFile().fromSource() and
      location = node.getLocation() and
      element = node.toString() and
      value = kind
    )
  }
}

import MakeTest<TaintReachTest>
