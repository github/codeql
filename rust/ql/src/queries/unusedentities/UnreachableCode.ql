/**
 * @name Unreachable code
 * @description Code that cannot be reached should be deleted.
 * @kind problem
 * @problem.severity recommendation
 * @precision medium
 * @id rust/dead-code
 * @tags maintainability
 *       quality
 */

import rust
import codeql.rust.controlflow.ControlFlowGraph
import codeql.rust.controlflow.internal.ControlFlowGraphImpl as ControlFlowGraphImpl

/** Holds if `n` is a direct element of a statement list. */
private predicate statementListElement(AstNode n) { n = any(StmtList list).getStmtOrExpr(_) }

/** Holds if `n` is a statement-list element that executes at runtime. */
private predicate runtimeStatementListElement(AstNode n) {
  statementListElement(n) and
  not n instanceof BlockExpr and
  (
    not n instanceof Item
    or
    n instanceof MacroCall
    or
    n instanceof AsmExpr
  )
}

/**
 * Gets a node we'd prefer not to report as unreachable. These will be removed
 * from the AST for the purposes of this query, with successor links being
 * made across them where appropriate.
 */
predicate hiddenNode(AstNode n) {
  // isolated node (not intended to be part of the CFG)
  not ControlFlowGraphImpl::preSucc(n, _) and
  not ControlFlowGraphImpl::preSucc(_, n)
  or
  not runtimeStatementListElement(n) and
  not n instanceof MacroExpr
  or
  n.isFromMacroExpansion()
}

/**
 * Successor relation for edges out of `hiddenNode`s.
 */
private predicate succHidden(AstNode a, AstNode b) {
  hiddenNode(a) and
  ControlFlowGraphImpl::preSucc(a, b)
}

/**
 * Successor relation that removes / links over `hiddenNode`s.
 */
private predicate succWithHiding(AstNode a, AstNode b) {
  exists(AstNode mid |
    not hiddenNode(a) and
    ControlFlowGraphImpl::preSucc(a, mid) and
    succHidden*(mid, b) and
    not hiddenNode(b)
  )
}

/**
 * An AST node that is reachable.
 */
predicate reachable(AstNode n) { n = any(ControlFlowNode cfn).getAstNode() }

/**
 * Holds if `n` is an AST node that's unreachable, and any predecessors
 * of it are reachable (to avoid duplicate results).
 */
private predicate firstUnreachable(AstNode n) {
  not reachable(n) and
  not hiddenNode(n) and
  forall(AstNode pred | succWithHiding(pred, n) | reachable(pred))
}

from AstNode n
where
  firstUnreachable(n) and
  exists(n.getFile().getRelativePath()) // in source
select n, "This code is never reached."
