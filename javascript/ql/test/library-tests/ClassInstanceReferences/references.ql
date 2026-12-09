import javascript
import utils.test.InlineExpectationsTest

private class WalletRead extends DataFlow::SharedTypeTrackingStep {
  override predicate loadStep(DataFlow::Node pred, DataFlow::Node succ, string prop) {
    exists(DataFlow::ClassNode wallet, DataFlow::MethodCallNode read |
      wallet.getName() = "Wallet" and
      read = wallet.getAnInstanceReference().getAMethodCall("read") and
      pred = read.getReceiver() and
      succ = read and
      prop = read.getArgument(0).getStringValue()
    )
  }
}

module InstanceReferences implements TestSig {
  string getARelevantTag() { result = "instance" }

  predicate hasActualResult(Location location, string element, string tag, string value) {
    element = "" and
    tag = "instance" and
    exists(DataFlow::ClassNode cls, DataFlow::CallNode call, DataFlow::Node arg |
      call.getCalleeName() = "inspect" and
      arg = call.getArgument(0) and
      cls.getAnInstanceReference().flowsTo(arg) and
      location = arg.getLocation() and
      value = cls.getName()
    )
  }

  predicate hasOptionalResult(Location location, string element, string tag, string value) {
    none()
  }
}

import MakeTest<InstanceReferences>
