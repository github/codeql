/**
 * @name Use of an inappropriate cryptographic hashing algorithm on passwords
 * @description Using inappropriate cryptographic hashing algorithms with passwords can compromise security.
 * @kind path-problem
 * @problem.severity warning
 * @security-severity 7.5
 * @precision high
 * @id unified/swift/weak-password-hashing
 * @tags security
 *       external/cwe/cwe-327
 *       external/cwe/cwe-328
 *       external/cwe/cwe-916
 */

import unified
import codeql.unified.security.SensitiveData

/**
 * Holds if `node` is a sink for weak password hashing using `algorithm`.
 */
private predicate isWeakPasswordHashingSink(DataFlow::Node node, string algorithm) {
  exists(string kind | Models::isSink(node, kind) |
    // match the following sinks:
    // - `weak-hash-input-<algorithm>` (sinks that apply to both this query and `unified/swift/weak-sensitive-data-hashing`)
    // - `weak-password-hash-input-<algorithm>` (sinks that apply to just this query)
    algorithm = kind.regexpCapture("weak-(?:password-)?hash-input-(.+)", 1)
  )
}

/**
 * A taint tracking configuration from password expressions to inappropriate
 * hashing sinks.
 */
module WeakPasswordHashingConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) {
    node.(SensitiveData).getClassification() = SensitiveDataClassification::password()
  }

  predicate isSink(DataFlow::Node node) { isWeakPasswordHashingSink(node, _) }

  predicate isBarrier(DataFlow::Node node) {
    // A barrier for weak password hashing, when it occurs inside of
    // certain cryptographic algorithms as part of their design.
    exists(Parameter param, ClassLikeDeclaration cls, string name |
      node.asExpr() = param.getPattern() and
      param.getParent().getParent+() = cls and
      (
        name = cls.resolve().getName()
        or
        name = cls.getExtensionTarget().(Identifier).getValue()
      ) and
      name = ["HMAC", "PBKDF1", "PBKDF2"]
    )
  }

  predicate isBarrierIn(DataFlow::Node node) {
    // make sources barriers so that we only report the closest instance
    isSource(node)
  }

  predicate isBarrierOut(DataFlow::Node node) {
    // make sinks barriers so that we only report the closest instance
    isSink(node)
  }
}

module WeakPasswordHashingFlow = TaintTracking::Global<WeakPasswordHashingConfig>;

import WeakPasswordHashingFlow::PathGraph

from
  WeakPasswordHashingFlow::PathNode source, WeakPasswordHashingFlow::PathNode sink, string algorithm
where
  WeakPasswordHashingFlow::flowPath(source, sink) and
  isWeakPasswordHashingSink(sink.getNode(), algorithm)
select sink.getNode(), source, sink,
  "Insecure hashing algorithm (" + algorithm + ") depends on $@.", source.getNode(),
  "password (" + source.getNode().toString() + ")"
