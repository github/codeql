/**
 * @name Insecure TLS configuration
 * @description TLS v1.0 and v1.1 versions are known to be vulnerable. TLS v1.2 or v1.3 should be used instead.
 * @kind path-problem
 * @problem.severity error
 * @security-severity 7.5
 * @precision high
 * @id unified/swift/insecure-tls
 * @tags security
 *       external/cwe/cwe-757
 */

import unified

// TODO: Use property source models once they match static enum case reads.
private predicate isInsecureVersion(MemberAccessExpr access) {
  exists(string type | type = access.getBase().(Identifier).getValue() |
    type = "tls_protocol_version_t" and access.getMemberName() = ["TLSv10", "TLSv11"]
    or
    type = "SSLProtocol" and access.getMemberName() = ["tlsProtocol10", "tlsProtocol11"]
  )
}

module InsecureTlsConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) {
    node.isResultValue(any(MemberAccessExpr e | isInsecureVersion(e)))
  }

  predicate isSink(DataFlow::Node node) { Models::isSink(node, "tls-protocol-version") }
}

module InsecureTlsFlow = DataFlow::Global<InsecureTlsConfig>;

import InsecureTlsFlow::PathGraph

from InsecureTlsFlow::PathNode sourceNode, InsecureTlsFlow::PathNode sinkNode
where InsecureTlsFlow::flowPath(sourceNode, sinkNode)
select sinkNode.getNode(), sourceNode, sinkNode, "This TLS configuration is insecure."
