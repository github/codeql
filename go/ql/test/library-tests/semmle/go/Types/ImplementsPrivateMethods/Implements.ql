import go
import utils.test.InlineExpectationsTest

module ImplementsPrivateMethodsTest implements TestSig {
  string getARelevantTag() { result = "implements" }

  predicate hasActualResult(Location location, string element, string tag, string value) {
    tag = "implements" and
    exists(DeclaredVariable v, DefinedType iface |
      exists(v.getSpec()) and
      iface.getPackage().getName() = ["pkg1", "pkg2"] and
      iface.getName() = ["ExportedOnly", "SecretIface"] and
      v.getType().implements(iface.getUnderlyingType())
    |
      v.getDeclaration().getLocation() = location and
      element = v.getName() and
      value = iface.getPackage().getName() + "." + iface.getName()
    )
  }
}

import MakeTest<ImplementsPrivateMethodsTest>
