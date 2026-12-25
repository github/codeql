import java
import semmle.code.java.Reflection
import utils.test.InlineExpectationsTest

module MethodLookup implements TestSig {
  string getARelevantTag() { result = "target" }

  predicate hasActualResult(Location location, string element, string tag, string value) {
    exists(ReflectiveGetMethodCall call |
      tag = "target" and
      location = call.getLocation() and
      element = call.toString() and
      value = call.inferAccessedMethod().getSignature()
    )
  }
}

import MakeTest<MethodLookup>
