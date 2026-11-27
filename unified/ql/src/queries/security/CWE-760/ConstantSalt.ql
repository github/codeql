/**
 * @name Use of constant salts
 * @description Using constant salts for password hashing is not secure because potential attackers can precompute the hash value via dictionary attacks.
 * @kind path-problem
 * @problem.severity error
 * @security-severity 7.5
 * @precision high
 * @id unified/swift/constant-salt
 * @tags security
 *       external/cwe/cwe-760
 */

import unified
private import codeql.unified.internal.typeinference.TypeInference as TypeInference

/**
 * A constant salt is created through a byte array, string literal, or number literal.
 */
class ConstantSaltSource extends Expr {
  ConstantSaltSource() {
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
 * A barrier for appending, since appending strings to a constant string
 * may (and often does) result in a non-constant string.
 *
 * Ideally, these would not be a barrier when there is flow to *all*
 * inputs.
 */
private class AppendConstantSaltBarrier extends DataFlow::Node {
  AppendConstantSaltBarrier() {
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
 * A taint configuration from the source of constant salts to expressions that use
 * them to initialize password-based encryption keys.
 */
module ConstantSaltConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) { node.asExpr() instanceof ConstantSaltSource }

  predicate isSink(DataFlow::Node node) {
    // TODO: Cover any remaining RNCryptor salt APIs (e.g. RNCryptor.EncryptorV3) from ConstantSaltExtensions.qll.
    Models::isSink(node, "encryption-salt")
  }

  predicate isBarrier(DataFlow::Node node) { node instanceof AppendConstantSaltBarrier }

  predicate isBarrierIn(DataFlow::Node node) {
    // make sources barriers so that we only report the closest instance
    isSource(node)
  }

  // TODO: Once property summaries and generic constructor selectors are supported in shared MaD,
  // model String.utf8 and Array.init(_:) so constant strings converted via [UInt8](str.utf8) flow.
  predicate observeDiffInformedIncrementalMode() { any() }
}

module ConstantSaltFlow = TaintTracking::Global<ConstantSaltConfig>;

import ConstantSaltFlow::PathGraph

from
  ConstantSaltFlow::PathNode sourcePathNode, ConstantSaltFlow::PathNode sinkPathNode,
  DataFlow::Node sourceNode
where
  ConstantSaltFlow::flowPath(sourcePathNode, sinkPathNode) and sourceNode = sourcePathNode.getNode()
select sinkPathNode.getNode(), sourcePathNode, sinkPathNode,
  "The value $@ is used as a constant, which is insecure for hashing passwords.", sourceNode,
  sourceNode.toString()
