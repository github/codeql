import java
import utils.test.InlineExpectationsTest

module References implements TestSig {
  string getARelevantTag() { result = ["function", "property", "captures"] }

  predicate hasActualResult(Location location, string element, string tag, string value) {
    exists(MemberRefExpr ref |
      location = ref.getLocation() and
      element = ref.toString() and
      tag = "function" and
      value = ref.getReferencedCallable().getName()
    )
    or
    exists(PropertyRefExpr ref |
      location = ref.getLocation() and
      element = ref.toString() and
      ref.getGetterCallable().getName() = "getDecorated" and
      tag = "property" and
      value = ""
    )
    or
    exists(ClassInstanceExpr ref | ref instanceof MemberRefExpr or ref instanceof PropertyRefExpr |
      location = ref.getLocation() and
      element = ref.toString() and
      tag = "captures" and
      value = "" and
      ref.getNumArgument() = 3 and
      ref.getArgument(0).(VarAccess).getVariable().getName() = "prefix" and
      ref.getArgument(1).(VarAccess).getVariable().getName() = "suffix" and
      ref.getArgument(2).(VarAccess).getVariable().getName() = "receiver"
    )
  }
}

import MakeTest<References>
