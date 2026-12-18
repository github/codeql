/**
 * @name Cleartext transmission of sensitive information
 * @description Transmitting sensitive information across a network in
 *              cleartext can expose it to an attacker.
 * @kind path-problem
 * @problem.severity warning
 * @security-severity 7.5
 * @precision high
 * @id unified/swift/cleartext-transmission
 * @tags security
 *       external/cwe/cwe-319
 */

import unified
import codeql.unified.security.SensitiveData

/**
 * A taint configuration for tracking `tel:` and similar URLs to `URL` construction.
 * These URLs necessarily contain sensitive data that is expected to be transmitted
 * by making the phone call (or similar operation).
 */
private module ExcludeUrlConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) {
    node.asExpr()
        .(StringLiteral)
        .getValue()
        .regexpMatch("^(mailto|file|tel|telprompt|callto|sms):.*")
  }

  predicate isSink(DataFlow::Node node) { Models::isSink(node, "transmission-url") }
}

private module ExcludeUrlFlow = TaintTracking::Global<ExcludeUrlConfig>;

/**
 * A taint configuration from sensitive information to expressions that are
 * transmitted over a network.
 */
module CleartextTransmissionConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) {
    // Exclude the "ID" category until it is more accurately scoped to sensitive IDs.
    node.(SensitiveData).getClassification() != SensitiveDataClassification::id()
    or
    Models::isSource(node, ["sensitive-password", "sensitive-credential", "sensitive-private-info"])
  }

  predicate isSink(DataFlow::Node node) {
    Models::isSink(node, "transmission")
    or
    Models::isSink(node, "transmission-url") and
    not ExcludeUrlFlow::flowTo(node)
  }

  predicate isBarrier(DataFlow::Node node) {
    none() // TODO: Port encryption and boolean barriers from original Swift
  }

  predicate isAdditionalFlowStep(DataFlow::Node nodeFrom, DataFlow::Node nodeTo) {
    // If an object is sensitive, its fields are also sensitive.
    nodeTo.asExpr().(MemberAccessExpr).getBase() = nodeFrom.asExpr()
  }

  predicate isBarrierIn(DataFlow::Node node) {
    // Make sources barriers so that we only report the closest instance.
    isSource(node)
  }

  predicate observeDiffInformedIncrementalMode() { any() }
}

module CleartextTransmissionFlow = TaintTracking::Global<CleartextTransmissionConfig>;

import CleartextTransmissionFlow::PathGraph

from CleartextTransmissionFlow::PathNode sourceNode, CleartextTransmissionFlow::PathNode sinkNode
where CleartextTransmissionFlow::flowPath(sourceNode, sinkNode)
select sinkNode.getNode(), sourceNode, sinkNode,
  "This operation transmits '" + sinkNode.getNode().toString() +
    "', which may contain unencrypted sensitive data from $@.", sourceNode,
  sourceNode.getNode().toString()
