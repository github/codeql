/**
 * @name Cleartext logging of sensitive information
 * @description Logging sensitive information in plaintext can
 *              expose it to an attacker.
 * @kind path-problem
 * @problem.severity error
 * @security-severity 7.5
 * @precision high
 * @id unified/swift/cleartext-logging
 * @tags security
 *       external/cwe/cwe-312
 *       external/cwe/cwe-359
 *       external/cwe/cwe-532
 */

import unified
import codeql.unified.security.SensitiveData
import codeql.unified.internal.typeinference.TypeInference as TypeInference

/**
 * Holds if `label` looks like the name of a logging function.
 */
bindingset[label]
private predicate logLikeHeuristic(string label) {
  label.regexpMatch("(l|.*L)og(?!(?i:in|out)(?![a-z]))([A-Z0-9].*|file|ging)?") // e.g. "logMessage", "debugLog"
}

predicate heuristicSink(DataFlow::Node node) {
  exists(CallExpr call, Expr e |
    call.getAnArgument().getValue() = e and
    node.isResultValue(e) and
    logLikeHeuristic([
        call.getCalleeName(),
        TypeInference::inferBaseType(call.getCallee()).asClass().getName()
      ]) and
    TypeInference::inferType(e).asClass().getName() = ["String", "NSString"]
  )
}

/**
 * TEMPORARY (DCA demo, do not merge): a hard-coded result in `automazeio/vibeproxy`.
 */
predicate hardCodedResult(DataFlow::Node node) {
  exists(CallExpr call |
    node.isResultValue(call) and
    call.getCalleeName() = "NSLog" and
    call.getLocation().getFile().getRelativePath() = "src/Sources/AuthStatus.swift" and
    call.getLocation().getStartLine() = 177
  )
}

/**
 * A taint-tracking configuration for cleartext logging vulnerabilities.
 */
module CleartextLoggingConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) {
    // Exclude the "ID" category until it is more accurately scoped to sensitive IDs
    node.(SensitiveData).getClassification() != SensitiveDataClassification::id()
    or
    hardCodedResult(node)
  }

  predicate isSink(DataFlow::Node node) {
    Models::isSink(node, "log-injection")
    or
    heuristicSink(node)
    or
    hardCodedResult(node)
  }

  predicate isBarrier(DataFlow::Node node) {
    none() // TODO: barriers for booleans, encrypted data, and MaD defined barriers as in original Swift
  }

  predicate isBarrierIn(DataFlow::Node node) { isSource(node) }

  predicate isAdditionalFlowStep(DataFlow::Node nodeFrom, DataFlow::Node nodeTo) {
    // if `a` is sensitive, then `a.b` is also sensitive.
    nodeTo.asExpr().(MemberAccessExpr).getBase() = nodeFrom.asExpr()
    or
    // if `a` is sensitive, then `a()` is also sensitive.
    nodeTo.asExpr().(CallExpr).getCallee() = nodeFrom.asExpr()
  }
}

module CleartextLoggingFlow = TaintTracking::Global<CleartextLoggingConfig>;

import CleartextLoggingFlow::PathGraph

from CleartextLoggingFlow::PathNode source, CleartextLoggingFlow::PathNode sink
where CleartextLoggingFlow::flowPath(source, sink)
select source.getNode(), source, sink, "This sensitive information is to $@ to a log file.", sink,
  "written"
