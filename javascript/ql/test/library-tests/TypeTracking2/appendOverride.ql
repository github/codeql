import javascript
import semmle.javascript.dataflow.internal.StepSummary
import utils.test.InlineExpectationsTest

private class RedirectingTracker extends DataFlow::TypeTracker {
  RedirectingTracker() { this.hasCall() = false }

  override DataFlow::TypeTracker append(StepSummary summary) {
    this.start() and summary = StoreStep("original") and result.startInProp("redirected")
    or
    this.startInProp("redirected") and summary = LoadStep("redirected") and result.start()
  }
}

private DataFlow::SourceNode tracked(DataFlow::TypeTracker t) {
  t.start() and result = DataFlow::globalVarRef("seedAppend").getACall()
  or
  exists(DataFlow::TypeTracker prev | result = tracked(prev).track(prev, t))
}

module TestConfig implements TestSig {
  string getARelevantTag() { result = "redirected" }

  predicate hasActualResult(Location location, string element, string tag, string value) {
    tag = "redirected" and
    element = "" and
    value = "" and
    exists(DataFlow::Node arg |
      arg = DataFlow::globalVarRef("inspectAppend").getACall().getArgument(0) and
      tracked(DataFlow::TypeTracker::end()).flowsTo(arg) and
      location = arg.getLocation()
    )
  }

  predicate hasOptionalResult(Location location, string element, string tag, string value) {
    none()
  }
}

import MakeTest<TestConfig>
