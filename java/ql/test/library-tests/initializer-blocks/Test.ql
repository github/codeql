import java
import utils.test.InlineExpectationsTest

module Blocks implements TestSig {
  string getARelevantTag() { result = ["staticBlock", "instanceBlock"] }

  predicate hasActualResult(Location location, string element, string tag, string value) {
    exists(InitializerMethod m, BlockStmt b, int i |
      m.fromSource() and
      b = m.getExplicitInitBlock(i) and
      b = m.getAnExplicitInitBlock() and
      location = b.getLocation() and
      element = b.toString() and
      (if m instanceof StaticInitializer then tag = "staticBlock" else tag = "instanceBlock") and
      value = i.toString()
    )
  }
}

import MakeTest<Blocks>
