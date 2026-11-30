/**
 * @name Hard-coded cryptographic value
 * @description Using hard-coded keys, passwords, salts or initialization
 *              vectors is not secure.
 * @kind path-problem
 * @problem.severity warning
 * @security-severity 9.8
 * @precision high
 * @id unified/swift/hard-coded-cryptographic-value
 * @tags security
 *       external/cwe/cwe-760
 *       external/cwe/cwe-259
 *       external/cwe/cwe-321
 *       external/cwe/cwe-798
 *       external/cwe/cwe-1204
 */

import unified
private import codeql.unified.internal.typeinference.TypeInference as TypeInference

/**
 * A kind of cryptographic value modeled as a sink for this query.
 */
class CryptographicValueKind extends string {
  CryptographicValueKind() {
    this = "salt"
    // TODO: Enable "iv" (and potentially "key" and "password") as sinks are added.
  }

  /** Gets the models-as-data sink kind string for this cryptographic value kind. */
  string getSinkModelKind() { result = "encryption-" + this }

  /** Gets a description of this value kind for alert messages. */
  string getDescription() {
    this = "salt" and result = "a salt"
    // e.g. "iv" -> "an initialization vector", "key" -> "a key", "password" -> "a password"
  }
}

/**
 * A hard-coded cryptographic value created through a byte-array, string, or number literal.
 */
class HardcodedCryptographicValueSource extends Expr {
  HardcodedCryptographicValueSource() {
    exists(ArrayLiteral arr | this = arr |
      forex(Expr elem | elem = arr.getAnElement() | elem instanceof IntLiteral)
      or
      exists(TypeInference::Type arrayType, TypeInference::Type elemType |
        arrayType = TypeInference::inferType(arr) and
        arrayType.asClass().getName() = "Array" and
        elemType =
          TypeInference::inferType(arr,
            TypeInference::TypePath::singleton(arrayType.getPositionalTypeParameter(0))) and
        elemType.asClass().getName() = "UInt8"
      )
    )
    or
    this instanceof StringLiteral
    or
    this instanceof IntLiteral
    or
    this instanceof FloatLiteral
  }
}

/**
 * A data flow sink for hard-coded cryptographic value vulnerabilities.
 */
class HardcodedCryptographicValueSink extends DataFlow::Node {
  HardcodedCryptographicValueSink() {
    exists(CryptographicValueKind kind | Models::isSink(this, kind.getSinkModelKind()))
  }

  /** Gets a kind of cryptographic value represented by this sink. */
  CryptographicValueKind getAKind() { Models::isSink(this, result.getSinkModelKind()) }
}

/**
 * A barrier for appending, since appending to a hard-coded string or array
 * may (and often does) result in a non-constant value.
 *
 * Ideally, these would not be a barrier when there is flow to *all*
 * inputs.
 */
private class AppendBarrier extends DataFlow::Node {
  AppendBarrier() {
    exists(BinaryExpr be |
      be.getOperator().getValue() = ["+", "+="] and
      this.asExpr() = be.getAnOperand()
    )
    or
    this.asExpr() = any(StringInterpolationExpr sie).getAnElement()
    or
    exists(CallExpr ce, string methodName |
      methodName = ["append", "appending"] and
      ce.getNumberOfArguments() = 1 and
      ce.getArgument(0).isPositional() and
      (
        ce.getCallee().(IdentifierExpr).getValue() = methodName or
        ce.getCallee().(MemberAccessExpr).getMemberName() = methodName
      )
    |
      this.asExpr() = ce.getArgument(0).getValue()
      or
      exists(Expr qual | qual = ce.getCallee().(MemberAccessExpr).getBase() |
        this.asExpr() = qual or
        this.isLocalVariableRead(qual, _)
      )
    )
  }
}

/**
 * A taint-tracking configuration for hard-coded cryptographic value vulnerabilities.
 */
module HardcodedCryptographicValueConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) {
    node.asExpr() instanceof HardcodedCryptographicValueSource
  }

  predicate isSink(DataFlow::Node node) { node instanceof HardcodedCryptographicValueSink }

  predicate isBarrier(DataFlow::Node node) { node instanceof AppendBarrier }

  predicate isBarrierIn(DataFlow::Node node) {
    // make sources barriers so that we only report the closest instance
    isSource(node)
  }

  predicate isBarrierOut(DataFlow::Node node) {
    // make sinks barriers so that we only report the closest instance
    isSink(node)
  }

  // TODO: Once property summaries and generic constructor selectors are supported in shared MaD,
  // model String.utf8 and Array.init(_:) so constant strings converted via [UInt8](str.utf8) flow.
  predicate observeDiffInformedIncrementalMode() { any() }
}

module HardcodedCryptographicValueFlow = TaintTracking::Global<HardcodedCryptographicValueConfig>;

import HardcodedCryptographicValueFlow::PathGraph

from
  HardcodedCryptographicValueFlow::PathNode source, HardcodedCryptographicValueFlow::PathNode sink,
  DataFlow::Node sourceNode, CryptographicValueKind kind
where
  HardcodedCryptographicValueFlow::flowPath(source, sink) and
  sourceNode = source.getNode() and
  kind = sink.getNode().(HardcodedCryptographicValueSink).getAKind()
select sink.getNode(), source, sink,
  "The hard-coded value $@ is used as " + kind.getDescription() + ".", sourceNode,
  sourceNode.toString()
