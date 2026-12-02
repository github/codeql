/**
 * @name Use of an inappropriate cryptographic hashing algorithm on passwords
 * @description Using inappropriate cryptographic hashing algorithms with passwords can compromise security.
 * @kind path-problem
 * @problem.severity warning
 * @security-severity 7.5
 * @precision high
 * @id swift/weak-password-hashing
 * @tags security
 *       external/cwe/cwe-327
 *       external/cwe/cwe-328
 *       external/cwe/cwe-916
 */

import swift
import codeql.swift.security.SensitiveExprs
import codeql.swift.dataflow.DataFlow
import codeql.swift.dataflow.TaintTracking
import codeql.swift.dataflow.ExternalFlow
import WeakPasswordHashingFlow::PathGraph

// Copied from swift/ql/lib/codeql/swift/security/WeakPasswordHashingQuery.qll.
/**
 * Provides a taint tracking configuration to find use of inappropriate
 * cryptographic hashing algorithms on passwords.
 */

/**
 * A taint tracking configuration from password expressions to inappropriate
 * hashing sinks.
 */
module WeakPasswordHashingConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) {
    exists(SensitiveExpr se |
      node.asExpr() = se and
      se.getSensitiveType() instanceof SensitivePassword
    )
  }

  predicate isSink(DataFlow::Node node) { node instanceof WeakPasswordHashingSink }

  predicate isBarrier(DataFlow::Node node) { node instanceof WeakPasswordHashingBarrier }

  predicate isBarrierIn(DataFlow::Node node) {
    // make sources barriers so that we only report the closest instance
    isSource(node)
  }

  predicate isBarrierOut(DataFlow::Node node) {
    // make sinks barriers so that we only report the closest instance
    isSink(node)
  }

  predicate isAdditionalFlowStep(DataFlow::Node nodeFrom, DataFlow::Node nodeTo) {
    any(WeakPasswordHashingAdditionalFlowStep s).step(nodeFrom, nodeTo)
  }

  predicate observeDiffInformedIncrementalMode() { any() }
}

module WeakPasswordHashingFlow = TaintTracking::Global<WeakPasswordHashingConfig>;

// Copied from swift/ql/lib/codeql/swift/security/WeakPasswordHashingExtensions.qll.
/**
 * Provides classes and predicates for reasoning about use of inappropriate
 * cryptographic hashing algorithms on passwords.
 */

/**
 * A dataflow sink for weak password hashing vulnerabilities. That is,
 * a `DataFlow::Node` that is passed into a weak password hashing function.
 */
abstract class WeakPasswordHashingSink extends DataFlow::Node {
  /**
   * Gets the name of the hashing algorithm, for display.
   */
  abstract string getAlgorithm();
}

/**
 * A barrier for weak password hashing vulnerabilities.
 */
abstract class WeakPasswordHashingBarrier extends DataFlow::Node { }

/**
 * A unit class for adding additional flow steps.
 */
class WeakPasswordHashingAdditionalFlowStep extends Unit {
  /**
   * Holds if the step from `node1` to `node2` should be considered a flow
   * step for paths related to weak password hashing vulnerabilities.
   */
  abstract predicate step(DataFlow::Node nodeFrom, DataFlow::Node nodeTo);
}

/**
 * A sink inherited from weak sensitive data hashing. Password hashing has
 * stronger requirements than sensitive data hashing, since (in addition to
 * its particular qualities) a password *is* sensitive data. Thus, any sink
 * for the weak sensitive data hashing query is a sink for weak password
 * hashing as well.
 */
private class InheritedWeakPasswordHashingSink extends WeakPasswordHashingSink instanceof WeakSensitiveDataHashingSink
{
  override string getAlgorithm() { result = this.(WeakSensitiveDataHashingSink).getAlgorithm() }
}

private class WeakSensitiveDataHashingSinks extends SinkModelCsv {
  override predicate row(string row) {
    row =
      [
        // CryptoKit
        // (SHA-256, SHA-384 and SHA-512 are all variants of the SHA-2 algorithm)
        ";SHA256;true;hash(data:);;;Argument[0];weak-password-hash-input-SHA256",
        ";SHA256;true;hash(bufferPointer:);;;Argument[0];weak-password-hash-input-SHA256",
        ";SHA256;true;update(data:);;;Argument[0];weak-password-hash-input-SHA256",
        ";SHA256;true;update(bufferPointer:);;;Argument[0];weak-password-hash-input-SHA256",
        ";SHA384;true;hash(data:);;;Argument[0];weak-password-hash-input-SHA384",
        ";SHA384;true;hash(bufferPointer:);;;Argument[0];weak-password-hash-input-SHA384",
        ";SHA384;true;update(data:);;;Argument[0];weak-password-hash-input-SHA384",
        ";SHA384;true;update(bufferPointer:);;;Argument[0];weak-password-hash-input-SHA384",
        ";SHA512;true;hash(data:);;;Argument[0];weak-password-hash-input-SHA512",
        ";SHA512;true;hash(bufferPointer:);;;Argument[0];weak-password-hash-input-SHA512",
        ";SHA512;true;update(data:);;;Argument[0];weak-password-hash-input-SHA512",
        ";SHA512;true;update(bufferPointer:);;;Argument[0];weak-password-hash-input-SHA512",
        // CryptoSwift
        ";SHA2;true;calculate(for:);;;Argument[0];weak-password-hash-input-SHA2",
        ";SHA2;true;callAsFunction(_:);;;Argument[0];weak-password-hash-input-SHA2",
        ";SHA2;true;process64(block:currentHash:);;;Argument[0];weak-password-hash-input-SHA2",
        ";SHA2;true;process32(block:currentHash:);;;Argument[0];weak-password-hash-input-SHA2",
        ";SHA2;true;update(withBytes:isLast:);;;Argument[0];weak-password-hash-input-SHA2",
        ";SHA3;true;calculate(for:);;;Argument[0];weak-password-hash-input-SHA2",
        ";SHA3;true;callAsFunction(_:);;;Argument[0];weak-password-hash-input-SHA2",
        ";SHA3;true;process(block:currentHash:);;;Argument[0];weak-password-hash-input-SHA2",
        ";SHA3;true;update(withBytes:isLast:);;;Argument[0];weak-password-hash-input-SHA2",
        ";Digest;true;sha2(_:variant:);;;Argument[0];weak-password-hash-input-SHA2",
        ";Digest;true;sha3(_:variant:);;;Argument[0];weak-password-hash-input-SHA3",
        ";Digest;true;sha224(_:);;;Argument[0];weak-password-hash-input-SHA224",
        ";Digest;true;sha256(_:);;;Argument[0];weak-password-hash-input-SHA256",
        ";Digest;true;sha384(_:);;;Argument[0];weak-password-hash-input-SHA384",
        ";Digest;true;sha512(_:);;;Argument[0];weak-password-hash-input-SHA512",
        ";Array;true;sha2(_:);;;Argument[-1];weak-password-hash-input-SHA2",
        ";Array;true;sha3(_:);;;Argument[-1];weak-password-hash-input-SHA3",
        ";Array;true;sha224();;;Argument[-1];weak-password-hash-input-SHA224",
        ";Array;true;sha256();;;Argument[-1];weak-password-hash-input-SHA256",
        ";Array;true;sha384();;;Argument[-1];weak-password-hash-input-SHA384",
        ";Array;true;sha512();;;Argument[-1];weak-password-hash-input-SHA512",
        ";Data;true;sha2(_:);;;Argument[-1];weak-password-hash-input-SHA2",
        ";Data;true;sha3(_:);;;Argument[-1];weak-password-hash-input-SHA3",
        ";Data;true;sha224();;;Argument[-1];weak-password-hash-input-SHA224",
        ";Data;true;sha256();;;Argument[-1];weak-password-hash-input-SHA256",
        ";Data;true;sha384();;;Argument[-1];weak-password-hash-input-SHA384",
        ";Data;true;sha512();;;Argument[-1];weak-password-hash-input-SHA512",
        ";String;true;sha2(_:);;;Argument[-1];weak-password-hash-input-SHA2",
        ";String;true;sha3(_:);;;Argument[-1];weak-password-hash-input-SHA3",
        ";String;true;sha224();;;Argument[-1];weak-password-hash-input-SHA224",
        ";String;true;sha256();;;Argument[-1];weak-password-hash-input-SHA256",
        ";String;true;sha384();;;Argument[-1];weak-password-hash-input-SHA384",
        ";String;true;sha512();;;Argument[-1];weak-password-hash-input-SHA512",
      ]
  }
}

/**
 * A sink defined in a CSV model.
 */
private class DefaultWeakPasswordHashingSink extends WeakPasswordHashingSink {
  string algorithm;

  DefaultWeakPasswordHashingSink() { sinkNode(this, "weak-password-hash-input-" + algorithm) }

  override string getAlgorithm() { result = algorithm }
}

/**
 * A sink for weak password hashing through a call with a metatype qualifier.
 */
private class WeakPasswordHashingMetatypeSink extends WeakPasswordHashingSink {
  string algorithm;

  WeakPasswordHashingMetatypeSink() {
    exists(CallExpr ce, Type t |
      // call target
      ce.getStaticTarget().getName() =
        ["hash(data:)", "hash(bufferPointer:)", "update(data:)", "update(bufferPointer:)"] and
      // argument
      ce.getAnArgument().getExpr() = this.asExpr() and
      // qualifier
      t = ce.getQualifier().getType() and
      algorithm = ["SHA256", "SHA384", "SHA512"] and
      (
        t.getFullName() = algorithm
        or
        exists(TypeDecl td |
          td.getInterfaceType() = t and
          td.getFullName() = algorithm
        )
      )
    )
  }

  override string getAlgorithm() { result = algorithm }
}

/**
 * A barrier for weak password hashing, when it occurs inside of
 * certain cryptographic algorithms as part of their design.
 */
class WeakPasswordHashingImplementationBarrier extends WeakPasswordHashingBarrier {
  WeakPasswordHashingImplementationBarrier() {
    this.asParameter()
        .getDeclaringFunction()
        .(Function)
        .getDeclaringDecl*()
        .(NominalTypeDecl)
        .getName() = ["HMAC", "PBKDF1", "PBKDF2"]
  }
}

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
  WeakPasswordHashingFlow::PathNode source, WeakPasswordHashingFlow::PathNode sink, string algorithm
where
  WeakPasswordHashingFlow::flowPath(source, sink) and
  algorithm = sink.getNode().(WeakPasswordHashingSink).getAlgorithm()
select sink.getNode(), source, sink,
  "Insecure hashing algorithm (" + algorithm + ") depends on $@.", source.getNode(),
  "password (" + source.getNode().asExpr() + ")"
