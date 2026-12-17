import unified
import codeql.unified.internal.ControlFlowGraph

private predicate relevantCallable(Ast::Callable c) {
  not c instanceof TopLevel and
  c.fromSource()
}

import ControlFlow::TestCfgInline::Restricted<relevantCallable/1>
