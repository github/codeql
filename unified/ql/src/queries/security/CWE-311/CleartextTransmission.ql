/**
 * @name Cleartext transmission of sensitive information
 * @description Transmitting sensitive information across a network in
 *              cleartext can expose it to an attacker.
 * @kind path-problem
 * @problem.severity warning
 * @security-severity 7.5
 * @precision high
 * @id swift/cleartext-transmission
 * @tags security
 *       external/cwe/cwe-319
 */

import swift
import codeql.swift.dataflow.DataFlow
import codeql.swift.security.SensitiveExprs
import codeql.swift.dataflow.ExternalFlow
import codeql.swift.dataflow.TaintTracking

// Copied from swift/ql/lib/codeql/swift/security/CleartextTransmissionQuery.qll

/**
 * A taint configuration from sensitive information to expressions that are
 * transmitted over a network.
 */
module CleartextTransmissionConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) { node.asExpr() instanceof SensitiveExpr }

  predicate isSink(DataFlow::Node node) { node instanceof CleartextTransmissionSink }

  predicate isBarrier(DataFlow::Node barrier) { barrier instanceof CleartextTransmissionBarrier }

  predicate isAdditionalFlowStep(DataFlow::Node nodeFrom, DataFlow::Node nodeTo) {
    any(CleartextTransmissionAdditionalFlowStep s).step(nodeFrom, nodeTo)
  }

  predicate isBarrierIn(DataFlow::Node node) {
    // make sources barriers so that we only report the closest instance
    isSource(node)
  }

  predicate observeDiffInformedIncrementalMode() { any() }
}

/**
 * Detect taint flow of sensitive information to expressions that are transmitted over
 * a network.
 */
module CleartextTransmissionFlow = TaintTracking::Global<CleartextTransmissionConfig>;

// Copied from swift/ql/lib/codeql/swift/security/CleartextTransmissionExtensions.qll

/**
 * A dataflow sink for cleartext transmission vulnerabilities. That is,
 * a `DataFlow::Node` of something that is transmitted over a network.
 */
abstract class CleartextTransmissionSink extends DataFlow::Node { }

/**
 * A barrier for cleartext transmission vulnerabilities.
 */
abstract class CleartextTransmissionBarrier extends DataFlow::Node { }

/**
 * A unit class for adding additional flow steps.
 */
class CleartextTransmissionAdditionalFlowStep extends Unit {
  /**
   * Holds if the step from `node1` to `node2` should be considered a flow
   * step for paths related to cleartext transmission vulnerabilities.
   */
  abstract predicate step(DataFlow::Node nodeFrom, DataFlow::Node nodeTo);
}

/**
 * An `Expr` that transmitted through the Alamofire library.
 */
private class AlamofireTransmittedSink extends CleartextTransmissionSink {
  AlamofireTransmittedSink() {
    // sinks are the first argument containing the URL, and the `parameters`
    // and `headers` arguments to appropriate methods of `Session`.
    exists(CallExpr call, string fName |
      call.getStaticTarget().(Method).hasQualifiedName("Session", fName) and
      fName.regexpMatch("(request|streamRequest|download)\\(.*") and
      (
        call.getArgument(0).getExpr() = this.asExpr() or
        call.getArgumentWithLabel(["headers", "parameters"]).getExpr() = this.asExpr()
      )
    )
  }
}

/**
 * A call to `URL.init`.
 */
private predicate urlInit(CallExpr urlInit, Expr withString) {
  urlInit
      .getStaticTarget()
      .(Method)
      .hasQualifiedName("URL", ["init(string:)", "init(string:relativeTo:)"]) and
  urlInit.getArgument(0).getExpr() = withString
}

/**
 * A data flow configuration for tracking string literals representing `tel:` and similar
 * URLs to creation of URL objects.
 */
private module ExcludeUrlConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) {
    node.asExpr()
        .(StringLiteralExpr)
        .getValue()
        .regexpMatch("^(mailto|file|tel|telprompt|callto|sms):.*")
  }

  predicate isSink(DataFlow::Node node) { urlInit(_, node.asExpr()) }
}

private module ExcludeUrlFlow = TaintTracking::Global<ExcludeUrlConfig>;

/**
 * A `URL` that is a sink for this query. Not all URLs are considered sinks, depending
 * on their content.
 */
private class UrlTransmittedSink extends CleartextTransmissionSink {
  UrlTransmittedSink() {
    urlInit(_, this.asExpr()) and
    // exclude `tel:` and similar URLs. These URLs necessarily contain
    // sensitive data which you expect to transmit only by making the
    // phone call (or similar operation).
    not ExcludeUrlFlow::flowTo(this)
  }
}

/**
 * A barrier for cleartext transmission vulnerabilities.
 *  - encryption; encrypted values are not cleartext.
 *  - booleans; these are more likely to be settings, rather than actual sensitive data.
 */
private class CleartextTransmissionDefaultBarrier extends CleartextTransmissionBarrier {
  CleartextTransmissionDefaultBarrier() {
    this.asExpr() instanceof EncryptedExpr or
    this.asExpr().getType().getUnderlyingType() instanceof BoolType
  }
}

/**
 * An additional taint step for cleartext transmission vulnerabilities.
 */
private class CleartextTransmissionFieldAdditionalFlowStep extends CleartextTransmissionAdditionalFlowStep
{
  override predicate step(DataFlow::Node nodeFrom, DataFlow::Node nodeTo) {
    // if an object is sensitive, its fields are always sensitive.
    nodeTo.asExpr().(MemberRefExpr).getBase() = nodeFrom.asExpr()
  }
}

/**
 * A sink defined in a CSV model.
 */
private class DefaultCleartextTransmissionSink extends CleartextTransmissionSink {
  DefaultCleartextTransmissionSink() { sinkNode(this, "transmission") }
}

private class TransmissionSinks extends SinkModelCsv {
  override predicate row(string row) {
    row =
      ";NWConnection;true;send(content:contentContext:isComplete:completion:);;;Argument[0];transmission"
  }
}

import CleartextTransmissionFlow::PathGraph

from CleartextTransmissionFlow::PathNode sourceNode, CleartextTransmissionFlow::PathNode sinkNode
where CleartextTransmissionFlow::flowPath(sourceNode, sinkNode)
select sinkNode.getNode(), sourceNode, sinkNode,
  "This operation transmits '" + sinkNode.getNode().toString() +
    "', which may contain unencrypted sensitive data from $@.", sourceNode,
  sourceNode.getNode().toString()
