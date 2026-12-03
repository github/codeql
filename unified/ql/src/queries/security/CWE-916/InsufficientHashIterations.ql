/**
 * @name Insufficient hash iterations
 * @description Using hash functions with fewer than 120,000 iterations is insufficient to protect passwords because a cracking attack will require a low level of computational effort.
 * @kind path-problem
 * @problem.severity error
 * @security-severity 7.8
 * @precision high
 * @id swift/insufficient-hash-iterations
 * @tags security
 *       external/cwe/cwe-916
 */

import swift
import codeql.swift.dataflow.DataFlow
import codeql.swift.dataflow.TaintTracking
import codeql.swift.dataflow.ExternalFlow
import InsufficientHashIterationsFlow::PathGraph

// Copied from swift/ql/lib/codeql/swift/security/InsufficientHashIterationsQuery.qll.

/**
 * An `Expr` that is used to initialize a password-based encryption key.
 */
abstract private class IterationsSource extends Expr { }

/**
 * A literal integer that is 120,000 or less is a source of taint for iterations.
 */
private class IntLiteralSource extends IterationsSource instanceof IntegerLiteralExpr {
  IntLiteralSource() { this.getStringValue().toInt() < 120000 }
}

/**
 * A taint tracking configuration from the hash iterations source to expressions that use
 * it to initialize hash functions.
 */
module InsufficientHashIterationsConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) { node.asExpr() instanceof IterationsSource }

  predicate isSink(DataFlow::Node node) { node instanceof InsufficientHashIterationsSink }

  predicate isBarrier(DataFlow::Node node) { node instanceof InsufficientHashIterationsBarrier }

  predicate isAdditionalFlowStep(DataFlow::Node nodeFrom, DataFlow::Node nodeTo) {
    any(InsufficientHashIterationsAdditionalFlowStep s).step(nodeFrom, nodeTo)
  }

  predicate observeDiffInformedIncrementalMode() { any() }
}

module InsufficientHashIterationsFlow = TaintTracking::Global<InsufficientHashIterationsConfig>;

// Copied from swift/ql/lib/codeql/swift/security/InsufficientHashIterationsExtensions.qll.

/**
 * A dataflow sink for insufficient hash interation vulnerabilities. That is,
 * a `DataFlow::Node` of something that is used as the iteration count of a
 * hash function.
 */
abstract class InsufficientHashIterationsSink extends DataFlow::Node { }

/**
 * A barrier for insufficient hash interation vulnerabilities.
 */
abstract class InsufficientHashIterationsBarrier extends DataFlow::Node { }

/**
 * A unit class for adding additional flow steps.
 */
class InsufficientHashIterationsAdditionalFlowStep extends Unit {
  /**
   * Holds if the step from `node1` to `node2` should be considered a flow
   * step for paths related to insufficient hash interation vulnerabilities.
   */
  abstract predicate step(DataFlow::Node nodeFrom, DataFlow::Node nodeTo);
}

/**
 * A sink for the CryptoSwift library.
 */
private class CryptoSwiftHashIterationsSink extends InsufficientHashIterationsSink {
  CryptoSwiftHashIterationsSink() {
    // `iterations` arg in `init` is a sink
    exists(NominalTypeDecl c, Initializer f, CallExpr call |
      c.getName() = ["PBKDF1", "PBKDF2"] and
      c.getAMember() = f and
      call.getStaticTarget() = f and
      call.getArgumentWithLabel("iterations").getExpr() = this.asExpr()
    )
  }
}

/**
 * A sink defined in a CSV model.
 */
private class DefaultHashIterationsSink extends InsufficientHashIterationsSink {
  DefaultHashIterationsSink() { sinkNode(this, "hash-iteration-count") }
}

from
  InsufficientHashIterationsFlow::PathNode sourceNode,
  InsufficientHashIterationsFlow::PathNode sinkNode
where InsufficientHashIterationsFlow::flowPath(sourceNode, sinkNode)
select sinkNode.getNode(), sourceNode, sinkNode,
  "The value '" + sourceNode.getNode().toString() +
    "' is an insufficient number of iterations for secure password hashing."
