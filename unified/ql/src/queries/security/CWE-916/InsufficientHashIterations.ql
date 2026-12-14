/**
 * @name Insufficient hash iterations
 * @description Using hash functions with fewer than 120,000 iterations is insufficient to protect passwords because a cracking attack will require a low level of computational effort.
 * @kind path-problem
 * @problem.severity error
 * @security-severity 7.8
 * @precision high
 * @id unified/swift/insufficient-hash-iterations
 * @tags security
 *       external/cwe/cwe-916
 */

import unified

/**
 * A literal integer below 120,000 is a source of taint for iterations.
 */
private class IntLiteralSource extends IntLiteral {
  IntLiteralSource() { this.getValue().toInt() < 120000 }
}

/**
 * A taint tracking configuration from the hash iterations source to expressions that use
 * it to initialize hash functions.
 */
module InsufficientHashIterationsConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) { node.asExpr() instanceof IntLiteralSource }

  predicate isSink(DataFlow::Node node) { Models::isSink(node, "hash-iteration-count") }

  predicate observeDiffInformedIncrementalMode() { any() }
}

module InsufficientHashIterationsFlow = TaintTracking::Global<InsufficientHashIterationsConfig>;

import InsufficientHashIterationsFlow::PathGraph

from
  InsufficientHashIterationsFlow::PathNode sourceNode,
  InsufficientHashIterationsFlow::PathNode sinkNode
where InsufficientHashIterationsFlow::flowPath(sourceNode, sinkNode)
select sinkNode.getNode(), sourceNode, sinkNode,
  "The value '" + sourceNode.getNode().toString() +
    "' is an insufficient number of iterations for secure password hashing."
