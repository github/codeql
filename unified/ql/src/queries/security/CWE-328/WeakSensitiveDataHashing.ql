/**
 * @name Use of a broken or weak cryptographic hashing algorithm on sensitive data
 * @description Using broken or weak cryptographic hashing algorithms can compromise security.
 * @kind path-problem
 * @problem.severity warning
 * @security-severity 7.5
 * @precision high
 * @id swift/weak-sensitive-data-hashing
 * @tags security
 *       external/cwe/cwe-327
 *       external/cwe/cwe-328
 */

import swift
import codeql.swift.security.SensitiveExprs
import codeql.swift.dataflow.DataFlow
import codeql.swift.dataflow.TaintTracking
import codeql.swift.dataflow.ExternalFlow
import WeakSensitiveDataHashingFlow::PathGraph

// Copied from swift/ql/lib/codeql/swift/security/WeakSensitiveDataHashingQuery.qll.
/**
 * Provides a taint tracking configuration to find use of broken or weak
 * cryptographic hashing algorithms on sensitive data.
 */

/**
 * A taint tracking configuration from sensitive expressions to broken or weak
 * hashing sinks.
 */
module WeakSensitiveDataHashingConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) {
    exists(SensitiveExpr se |
      node.asExpr() = se and
      not se.getSensitiveType() instanceof SensitivePassword // responsibility of the weak password hashing query
    )
  }

  predicate isSink(DataFlow::Node node) { node instanceof WeakSensitiveDataHashingSink }

  predicate isBarrier(DataFlow::Node node) { node instanceof WeakSensitiveDataHashingBarrier }

  predicate isBarrierIn(DataFlow::Node node) {
    // make sources barriers so that we only report the closest instance
    isSource(node)
  }

  predicate isBarrierOut(DataFlow::Node node) {
    // make sinks barriers so that we only report the closest instance
    isSink(node)
  }

  predicate isAdditionalFlowStep(DataFlow::Node nodeFrom, DataFlow::Node nodeTo) {
    any(WeakSensitiveDataHashingAdditionalFlowStep s).step(nodeFrom, nodeTo)
  }

  predicate observeDiffInformedIncrementalMode() { any() }
}

module WeakSensitiveDataHashingFlow = TaintTracking::Global<WeakSensitiveDataHashingConfig>;

// Copied from swift/ql/lib/codeql/swift/security/WeakSensitiveDataHashingExtensions.qll.
/**
 * Provides classes and predicates for reasoning about use of broken or weak
 * cryptographic hashing algorithms on sensitive data.
 */

/**
 * A dataflow sink for weak sensitive data hashing vulnerabilities. That is,
 * a `DataFlow::Node` that is passed into a weak hashing function.
 */
abstract class WeakSensitiveDataHashingSink extends DataFlow::Node {
  /**
   * Gets the name of the hashing algorithm, for display.
   */
  abstract string getAlgorithm();
}

/**
 * A barrier for weak sensitive data hashing vulnerabilities.
 */
abstract class WeakSensitiveDataHashingBarrier extends DataFlow::Node { }

/**
 * A unit class for adding additional flow steps.
 */
class WeakSensitiveDataHashingAdditionalFlowStep extends Unit {
  /**
   * Holds if the step from `node1` to `node2` should be considered a flow
   * step for paths related to weak sensitive data hashing vulnerabilities.
   */
  abstract predicate step(DataFlow::Node nodeFrom, DataFlow::Node nodeTo);
}

private class WeakSensitiveDataHashingSinks extends SinkModelCsv {
  override predicate row(string row) {
    row =
      [
        // CryptoKit
        ";Insecure.MD5;true;hash(data:);;;Argument[0];weak-hash-input-MD5",
        ";Insecure.MD5;true;hash(bufferPointer:);;;Argument[0];weak-hash-input-MD5",
        ";Insecure.MD5;true;update(data:);;;Argument[0];weak-hash-input-MD5",
        ";Insecure.MD5;true;update(bufferPointer:);;;Argument[0];weak-hash-input-MD5",
        ";Insecure.SHA1;true;hash(data:);;;Argument[0];weak-hash-input-SHA1",
        ";Insecure.SHA1;true;hash(bufferPointer:);;;Argument[0];weak-hash-input-SHA1",
        ";Insecure.SHA1;true;update(data:);;;Argument[0];weak-hash-input-SHA1",
        ";Insecure.SHA1;true;update(bufferPointer:);;;Argument[0];weak-hash-input-SHA1",
        // CryptoSwift
        ";MD5;true;calculate(for:);;;Argument[0];weak-hash-input-MD5",
        ";MD5;true;callAsFunction(_:);;;Argument[0];weak-hash-input-MD5",
        ";MD5;true;process(block:currentHash:);;;Argument[0];weak-hash-input-MD5",
        ";MD5;true;update(withBytes:isLast:);;;Argument[0];weak-hash-input-MD5",
        ";SHA1;true;calculate(for:);;;Argument[0];weak-hash-input-SHA1",
        ";SHA1;true;callAsFunction(_:);;;Argument[0];weak-hash-input-SHA1",
        ";SHA1;true;process(block:currentHash:);;;Argument[0];weak-hash-input-SHA1",
        ";SHA1;true;update(withBytes:isLast:);;;Argument[0];weak-hash-input-SHA1",
        ";Digest;true;md5(_:);;;Argument[0];weak-hash-input-MD5",
        ";Digest;true;sha1(_:);;;Argument[0];weak-hash-input-SHA1",
        ";Array;true;md5();;;Argument[-1];weak-hash-input-MD5",
        ";Array;true;sha1();;;Argument[-1];weak-hash-input-SHA1",
        ";Data;true;md5();;;Argument[-1];weak-hash-input-MD5",
        ";Data;true;sha1();;;Argument[-1];weak-hash-input-SHA1",
        ";String;true;md5();;;Argument[-1];weak-hash-input-MD5",
        ";String;true;sha1();;;Argument[-1];weak-hash-input-SHA1",
      ]
  }
}

/**
 * A sink defined in a CSV model.
 */
private class DefaultWeakSensitiveDataHashingSink extends WeakSensitiveDataHashingSink {
  string algorithm;

  DefaultWeakSensitiveDataHashingSink() { sinkNode(this, "weak-hash-input-" + algorithm) }

  override string getAlgorithm() { result = algorithm }
}

/**
 * A sink for weak sensitive data hashing through a call with a metatype qualifier.
 */
private class WeakSensitiveDataHashingMetatypeSink extends WeakSensitiveDataHashingSink {
  string algorithm;

  WeakSensitiveDataHashingMetatypeSink() {
    exists(CallExpr ce, Type t |
      // call target
      ce.getStaticTarget().getName() =
        ["hash(data:)", "hash(bufferPointer:)", "update(data:)", "update(bufferPointer:)"] and
      // argument
      ce.getAnArgument().getExpr() = this.asExpr() and
      // qualifier
      t = ce.getQualifier().getType() and
      algorithm = ["MD5", "SHA1"] and
      (
        t.getFullName() = "Insecure." + algorithm
        or
        exists(TypeDecl td |
          td.getInterfaceType() = t and
          td.getFullName() = "Insecure." + algorithm
        )
      )
    )
  }

  override string getAlgorithm() { result = algorithm }
}

from
  WeakSensitiveDataHashingFlow::PathNode source, WeakSensitiveDataHashingFlow::PathNode sink,
  string algorithm, SensitiveExpr expr
where
  WeakSensitiveDataHashingFlow::flowPath(source, sink) and
  algorithm = sink.getNode().(WeakSensitiveDataHashingSink).getAlgorithm() and
  expr = source.getNode().asExpr()
select sink.getNode(), source, sink,
  "Insecure hashing algorithm (" + algorithm + ") depends on $@.", source.getNode(),
  "sensitive data (" + expr.getSensitiveType() + " " + expr.getLabel() + ")"
