/**
 * @name Insecure randomness
 * @description Using a cryptographically insecure pseudo-random number generator to generate a
 *              security-sensitive value may allow an attacker to predict what value will
 *              be generated.
 * @kind path-problem
 * @problem.severity warning
 * @security-severity 7.8
 * @precision medium
 * @id cpp/insecure-randomness
 * @tags security
 *       external/cwe/cwe-330
 *       external/cwe/cwe-338
 */

import cpp
import semmle.code.cpp.ir.dataflow.TaintTracking
import semmle.code.cpp.security.RandomNumberGeneration
import InsecureRandomnessFlow::PathGraph

/** Holds if argument `index` supplies a key or IV to an OpenSSL operation. */
private predicate keyOrIvArgument(Function f, int index) {
  f.hasGlobalName(["EVP_EncryptInit_ex", "EVP_DecryptInit_ex", "EVP_CipherInit_ex"]) and
  index = [3, 4]
  or
  f.hasGlobalName([
      "EVP_EncryptInit", "EVP_DecryptInit", "EVP_CipherInit", "EVP_EncryptInit_ex2",
      "EVP_DecryptInit_ex2", "EVP_CipherInit_ex2", "EVP_CipherInit_SKEY"
    ]) and
  index = [2, 3]
  or
  f.hasGlobalName(["EVP_PKEY_new_mac_key", "DSA_do_sign"]) and index = 2
  or
  f.hasGlobalName(["EVP_PKEY_CTX_set_mac_key", "EVP_PKEY_CTX_new_from_pkey"]) and index = 1
  or
  f.hasGlobalName("EVP_PKEY_CTX_new") and index = 0
  or
  f.hasGlobalName(["EVP_DigestSignInit", "EVP_DigestVerifyInit"]) and index = 4
  or
  f.hasGlobalName(["EVP_DigestSignInit_ex", "EVP_DigestVerifyInit_ex", "RSA_sign", "RSA_verify"]) and
  index = 5
  or
  f.hasGlobalName([
      "EVP_SignFinal", "EVP_SignFinal_ex", "EVP_VerifyFinal", "EVP_VerifyFinal_ex", "DSA_do_verify"
    ]) and
  index = 3
}

/**
 * A taint-tracking configuration for flow from a cryptographically insecure
 * random number generator to security-sensitive value such as a key, IV, or nonce.
 */
module InsecureRandomnessConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node source) {
    exists(RandomNumberGeneration generator |
      not generator.isCryptographicallySecure() and
      source = generator.getOutputNode()
    )
  }

  predicate isSink(DataFlow::Node sink) {
    exists(FunctionCall call, int i |
      keyOrIvArgument(call.getTarget(), i) and sink.asIndirectExpr(1) = call.getArgument(i)
    )
  }

  predicate isBarrierIn(DataFlow::Node node) {
    node = any(RandomNumberGeneration generator).getOutputNode()
  }

  predicate isBarrierOut(DataFlow::Node node) { isSink(node) }

  predicate observeDiffInformedIncrementalMode() { any() }
}

module InsecureRandomnessFlow = TaintTracking::Global<InsecureRandomnessConfig>;

from InsecureRandomnessFlow::PathNode source, InsecureRandomnessFlow::PathNode sink
where InsecureRandomnessFlow::flowPath(source, sink)
select sink.getNode(), source, sink,
  "This security-sensitive value depends on $@, which is not cryptographically secure.",
  source.getNode(), "a randomly generated number"
