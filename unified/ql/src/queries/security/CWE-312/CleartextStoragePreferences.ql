/**
 * @name Cleartext storage of sensitive information in an application preference store
 * @description Storing sensitive information in a non-encrypted store can expose it to an attacker.
 * @kind path-problem
 * @problem.severity warning
 * @security-severity 7.5
 * @precision high
 * @id unified/swift/cleartext-storage-preferences
 * @tags security
 *       external/cwe/cwe-312
 */

import unified
import codeql.unified.security.SensitiveData

/**
 * A taint-tracking configuration for sensitive data stored in application preferences.
 */
module CleartextStoragePreferencesConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) {
    // Exclude the "ID" category until it is more accurately scoped to sensitive IDs.
    node.(SensitiveData).getClassification() != SensitiveDataClassification::id()
    or
    Models::isSource(node, ["sensitive-password", "sensitive-credential", "sensitive-private-info"])
  }

  predicate isSink(DataFlow::Node node) { Models::isSink(node, "preferences-store") }

  // TODO: Port the original Swift barriers for encrypted values and booleans.
  predicate isBarrierIn(DataFlow::Node node) { isSource(node) }

  predicate observeDiffInformedIncrementalMode() { any() }
}

module CleartextStoragePreferencesFlow = TaintTracking::Global<CleartextStoragePreferencesConfig>;

import CleartextStoragePreferencesFlow::PathGraph

from
  CleartextStoragePreferencesFlow::PathNode source, CleartextStoragePreferencesFlow::PathNode sink
where CleartextStoragePreferencesFlow::flowPath(source, sink)
select sink.getNode(), source, sink,
  "This operation may store unencrypted sensitive data from $@ in a preference store.",
  source.getNode(), source.getNode().toString()
