import cpp
import utils.test.InlineExpectationsTest

module OverridesTest implements TestSig {
  string getARelevantTag() { result = "overrides" }

  predicate hasActualResult(Location location, string element, string tag, string value) {
    exists(MemberFunction f, MemberFunction overridden |
      f.overrides(overridden) and
      location = f.getLocation() and
      element = f.toString() and
      tag = "overrides" and
      value =
        overridden.getQualifiedName() + "(" +
          concat(int i | | overridden.getParameter(i).getType().toString(), "," order by i) + ")"
    )
  }
}

import MakeTest<OverridesTest>
