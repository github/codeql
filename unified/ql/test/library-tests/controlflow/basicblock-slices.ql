import unified
import codeql.unified.internal.ControlFlowGraph

private predicate relevantCallable(Ast::Callable c) { c.fromSource() }

import ControlFlow::TestCfgInline::Restricted<relevantCallable/1>::BlockSlices
