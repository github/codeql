/** Provides classes representing the control flow graph. */

private import internal.ControlFlowGraphImpl as CfgImpl
import codeql.controlflow.SuccessorType

final class CfgScope = CfgImpl::CfgScope;

class ControlFlowNode = CfgImpl::ControlFlowNode;

/**
 * DEPRECATED: Use `ControlFlowNode` instead.
 *
 * A node in the control flow graph.
 */
deprecated class CfgNode extends ControlFlowNode {
  /** Gets the CFG scope containing this node. */
  CfgScope getScope() { result = this.getEnclosingCallable() }

  /** Gets an immediate predecessor node of a given flow type, if any. */
  CfgNode getAPredecessor(SuccessorType t) { result.getASuccessor(t) = this }

  /** Holds if this node has conditional successors. */
  predicate isCondition() { exists(this.getASuccessor(any(ConditionalSuccessor t))) }

  /** Holds if this node has more than one predecessor. */
  predicate isJoin() { strictcount(this.getAPredecessor()) > 1 }

  /** Holds if this node has more than one successor. */
  predicate isBranch() { strictcount(this.getASuccessor()) > 1 }
}

module ControlFlow = CfgImpl::ControlFlow;
