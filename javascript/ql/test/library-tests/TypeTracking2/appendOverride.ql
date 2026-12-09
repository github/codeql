import javascript
import semmle.javascript.dataflow.internal.StepSummary
import utils.test.InlineExpectationsTest

private class ParcelReceiver extends DataFlow::SourceNode {
  ParcelReceiver() {
    this = any(DataFlow::ClassNode cls | cls.getName() = "Parcel").getAReceiverNode()
  }

  override DataFlow::SourceNode track(DataFlow::TypeTracker prev, DataFlow::TypeTracker next) {
    prev.start() and next = prev and result = DataFlow::globalVarRef("seedAppend").getACall()
  }
}

private class RedirectingTracker extends DataFlow::TypeTracker {
  RedirectingTracker() { this.hasCall() = false }

  override DataFlow::TypeTracker append(StepSummary summary) {
    this.start() and summary = StoreStep("original") and result.startInProp("redirected")
    or
    this.startInProp("redirected") and summary = LoadStep("redirected") and result.start()
  }
}

module TestConfig implements TestSig {
  string getARelevantTag() { result = "redirected" }

  predicate hasActualResult(Location location, string element, string tag, string value) {
    tag = "redirected" and
    element = "" and
    value = "" and
    exists(DataFlow::ClassNode cls, DataFlow::Node arg |
      cls.getName() = "Parcel" and
      arg = DataFlow::globalVarRef("inspectAppend").getACall().getArgument(0) and
      cls.getAnInstanceReference().flowsTo(arg) and
      location = arg.getLocation()
    )
  }

  predicate hasOptionalResult(Location location, string element, string tag, string value) {
    none()
  }
}

import MakeTest<TestConfig>
