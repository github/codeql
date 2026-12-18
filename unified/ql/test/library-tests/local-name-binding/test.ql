import unified
import utils.test.InlineExpectationsTest
import utils.test.CommentUtil
import codeql.unified.internal.NameBinding

module VariableAccessTest implements TestSig {
  string getARelevantTag() { result = ["access", "implicit-qualifier", "captured"] }

  additional predicate declAt(LocalName v, string filepath, int line) {
    v.getLocation().hasLocationInfo(filepath, line, _, _, _)
  }

  private predicate decl(LocalName v, string alias) {
    exists(string filepath, int line, string tag |
      declAt(v, filepath, line) and
      if exists(v.getABinding())
      then
        // explicit declarations must be annotated with 'name'
        tag = "name"
      else (
        // implicit declarations have their own tags
        v.getName() = "self" and tag = "implicit-self"
        or
        tag = "implicit-param" + v.getName().regexpCapture("\\$([0-9]+)", 1)
      )
    |
      keyValueCommentAt(filepath, line, tag, alias)
      or
      not keyValueCommentAt(filepath, line, tag, _) and
      alias = v.getName()
    )
  }

  private PotentialLocalNameAccess getUniqueDeclarationSite(LocalName name) {
    result = unique(PotentialLocalNameAccess ac | ac.isBindingSite() and ac.getLocalName() = name)
  }

  predicate hasActualResult(Location location, string element, string tag, string value) {
    exists(PotentialLocalNameAccess va, LocalName v |
      v = va.getLocalName() and
      not va = getUniqueDeclarationSite(v) and // no need to annotate declaration site, if there is only one
      location = va.getLocation() and
      element = va.toString() and
      decl(v, value) and
      tag = "access"
    )
    or
    exists(UnqualifiedMemberAccess access, LocalName v |
      v = access.getImplicitQualifierVariable() and
      location = access.getLocation() and
      element = access.toString() and
      decl(v, value) and
      access.isInstanceAccess() and // For now, don't annotate receiver access in static methods. It technically exists, it's just not important yet.
      tag = "implicit-qualifier"
    )
    or
    exists(LocalVariable v |
      v.isCaptured() and
      location = v.getLocation() and
      element = v.toString() and
      decl(v, value) and
      tag = "captured"
    )
  }
}

import MakeTest<VariableAccessTest>

private LocalName getVariableAt(string name, string filepath, int line) {
  VariableAccessTest::declAt(result, filepath, line) and
  result.getLocation().getFile().fromSource() and
  result.getName() = name and
  // Implicit locals for an alias's own name in its RHS share the alias's line.
  not exists(getRhsAlias(result))
}

query predicate ambiguousVariable(LocalName v, string name, string filepath, int line) {
  v = getVariableAt(name, filepath, line) and
  strictcount(getVariableAt(name, filepath, line)) >= 2
}
