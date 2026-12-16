/**
 * Provides classes for working with concepts relating to the Macaron web framework
 */
overlay[local?]
module;

import go

private module Macaron {
  private class Context extends Http::ResponseWriter::Range {
    SsaWithFields v;

    Context() {
      this = v.getBaseDefinition().getSourceVariable().asLocalVariable() and
      exists(Method m | m.hasQualifiedName("gopkg.in/macaron.v1", "Context", "Redirect") |
        v.getType().getMethod("Redirect") = m
      )
    }

    override DataFlow::Node getANode() { result = v.similar().getAUse().getASuccessor*() }
  }
}
