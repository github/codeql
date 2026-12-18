import go
import utils.test.InlineExpectationsTest

module StructPromotedMethodsTest implements TestSig {
  string getARelevantTag() { result = ["implements", "methodDepth"] }

  predicate hasActualResult(Location location, string element, string tag, string value) {
    tag = "implements" and
    exists(DeclaredVariable v, DefinedType iface |
      exists(v.getSpec()) and
      v.getName().startsWith("s") and
      iface.getName() =
        ["LocalIface", "SubLocalIface", "PtrIface", "Writer", "Reader", "Closer", "Hash"] and
      v.getType().implements(iface.getUnderlyingType())
    |
      v.getDeclaration().getLocation() = location and
      element = v.getName() and
      value = iface.getName()
    )
    or
    tag = "methodDepth" and
    exists(DeclaredTypeEntity te, StructType st, string name, int depth |
      te.getName().startsWith("Depth") and
      st = te.getType().getUnderlyingType() and
      exists(st.getMethodAtDepth(name, depth))
    |
      te.getDeclaration().getLocation() = location and
      element = te.getName() and
      value = name + ":" + depth
    )
  }
}

import MakeTest<StructPromotedMethodsTest>
