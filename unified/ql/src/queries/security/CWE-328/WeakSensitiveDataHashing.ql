/**
 * @name Use of a broken or weak cryptographic hashing algorithm on sensitive data
 * @description Using broken or weak cryptographic hashing algorithms can compromise security.
 * @kind path-problem
 * @problem.severity warning
 * @security-severity 7.5
 * @precision high
 * @id unified/swift/weak-sensitive-data-hashing
 * @tags security
 *       external/cwe/cwe-327
 *       external/cwe/cwe-328
 */

import unified
import codeql.unified.security.SensitiveData

/**
 * Holds if `node` is a sink for weak sensitive data hashing using `algorithm`.
 */
private predicate isWeakSensitiveDataHashingSink(DataFlow::Node node, string algorithm) {
  exists(string kind | Models::isSink(node, kind) |
    algorithm = kind.regexpCapture("weak-hash-input-(.+)", 1)
  )
}

/**
 * A taint tracking configuration from sensitive expressions to broken or weak
 * hashing sinks.
 */
module WeakSensitiveDataHashingConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) {
    node instanceof SensitiveData and
    not node.(SensitiveData).getClassification() = SensitiveDataClassification::password() // responsibility of the weak password hashing query
  }

  predicate isSink(DataFlow::Node node) { isWeakSensitiveDataHashingSink(node, _) }

  predicate isBarrierIn(DataFlow::Node node) {
    // make sources barriers so that we only report the closest instance
    isSource(node)
  }

  predicate isBarrierOut(DataFlow::Node node) {
    // make sinks barriers so that we only report the closest instance
    isSink(node)
  }

  predicate observeDiffInformedIncrementalMode() { any() }
}

module WeakSensitiveDataHashingFlow = TaintTracking::Global<WeakSensitiveDataHashingConfig>;

import WeakSensitiveDataHashingFlow::PathGraph

from
  WeakSensitiveDataHashingFlow::PathNode source, WeakSensitiveDataHashingFlow::PathNode sink,
  string algorithm, SensitiveData sensitiveData
where
  WeakSensitiveDataHashingFlow::flowPath(source, sink) and
  isWeakSensitiveDataHashingSink(sink.getNode(), algorithm) and
  sensitiveData = source.getNode()
select sink.getNode(), source, sink,
  "Insecure hashing algorithm (" + algorithm + ") depends on $@.", source.getNode(),
  "sensitive data (" + sensitiveData.getClassification() + " " + sensitiveData.toString() + ")"
