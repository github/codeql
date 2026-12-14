/**
 * @name Insecure TLS configuration
 * @description TLS v1.0 and v1.1 versions are known to be vulnerable. TLS v1.2 or v1.3 should be used instead.
 * @kind path-problem
 * @problem.severity error
 * @security-severity 7.5
 * @precision high
 * @id swift/insecure-tls
 * @tags security
 *       external/cwe/cwe-757
 */

import swift
import codeql.swift.dataflow.DataFlow
import codeql.swift.dataflow.ExternalFlow
import codeql.swift.dataflow.TaintTracking

// From swift/ql/lib/codeql/swift/security/InsecureTLSExtensions.qll

/**
 * A dataflow source for insecure TLS configuration vulnerabilities. That is,
 * a `DataFlow::Node` for something that is an insecure TLS version.
 */
abstract class InsecureTlsExtensionsSource extends DataFlow::Node { }

/**
 * A dataflow sink for insecure TLS configuration vulnerabilities. That is,
 * a `DataFlow::Node` of something that is used as a TLS version.
 */
abstract class InsecureTlsExtensionsSink extends DataFlow::Node { }

/**
 * A barrier for insecure TLS configuration vulnerabilities.
 */
abstract class InsecureTlsExtensionsBarrier extends DataFlow::Node { }

/**
 * A unit class for adding additional flow steps.
 */
class InsecureTlsExtensionsAdditionalFlowStep extends Unit {
  /**
   * Holds if the step from `node1` to `node2` should be considered a flow
   * step for paths related to insecure TLS configuration vulnerabilities.
   */
  abstract predicate step(DataFlow::Node nodeFrom, DataFlow::Node nodeTo);
}

/**
 * A source for enum values that represent an insecure version of TLS.
 */
private class EnumInsecureTlsExtensionsSource extends InsecureTlsExtensionsSource {
  EnumInsecureTlsExtensionsSource() {
    this.asExpr().(MethodLookupExpr).getMember().(EnumElementDecl).getName() =
      ["TLSv10", "TLSv11", "tlsProtocol10", "tlsProtocol11"]
  }
}

private class TlsExtensionsSinks extends SinkModelCsv {
  override predicate row(string row) {
    row =
      [
        // TLS-related properties of `URLSessionConfiguration`
        ";URLSessionConfiguration;false;tlsMinimumSupportedProtocolVersion;;;PostUpdate;tls-protocol-version",
        ";URLSessionConfiguration;false;tlsMinimumSupportedProtocol;;;PostUpdate;tls-protocol-version",
        ";URLSessionConfiguration;false;tlsMaximumSupportedProtocolVersion;;;PostUpdate;tls-protocol-version",
        ";URLSessionConfiguration;false;tlsMaximumSupportedProtocol;;;PostUpdate;tls-protocol-version",
      ]
  }
}

/**
 * A sink defined in a CSV model.
 */
private class DefaultTlsExtensionsSink extends InsecureTlsExtensionsSink {
  DefaultTlsExtensionsSink() { sinkNode(this, "tls-protocol-version") }
}

// From swift/ql/lib/codeql/swift/security/InsecureTLSQuery.qll

/**
 * A taint config to detect insecure configuration of `NSURLSessionConfiguration`.
 */
module InsecureTlsConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) { node instanceof InsecureTlsExtensionsSource }

  predicate isSink(DataFlow::Node node) { node instanceof InsecureTlsExtensionsSink }

  predicate isBarrier(DataFlow::Node node) { node instanceof InsecureTlsExtensionsBarrier }

  predicate isAdditionalFlowStep(DataFlow::Node nodeFrom, DataFlow::Node nodeTo) {
    any(InsecureTlsExtensionsAdditionalFlowStep s).step(nodeFrom, nodeTo)
  }

  predicate observeDiffInformedIncrementalMode() {
    none() // query selects some Swift nodes (e.g. "[post] self") that have location file://:0:0:0:0, which always fall outside the diff range.
  }
}

module InsecureTlsFlow = TaintTracking::Global<InsecureTlsConfig>;

import InsecureTlsFlow::PathGraph

from InsecureTlsFlow::PathNode sourceNode, InsecureTlsFlow::PathNode sinkNode
where InsecureTlsFlow::flowPath(sourceNode, sinkNode)
select sinkNode.getNode(), sourceNode, sinkNode, "This TLS configuration is insecure."
