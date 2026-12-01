/**
 * @name Arbitrary file write during a zip extraction from a user controlled source
 * @description Unpacking user controlled zips without validating whether the
 *              destination file path is within the destination directory can cause files
 *              outside the destination directory to be overwritten.
 * @kind path-problem
 * @problem.severity error
 * @security-severity 7.5
 * @precision high
 * @id unified/swift/unsafe-unpacking
 * @tags security
 *       experimental
 *       external/cwe/cwe-022
 */

import unified

/**
 * A taint configuration for tainted data that reaches an unsafe unpack sink.
 */
module UnsafeUnpackConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) { Models::isSource(node, "remote") }

  predicate isSink(DataFlow::Node node) { Models::isSink(node, "unsafe-unpack") }

  predicate isBarrier(DataFlow::Node node) {
    // TODO: Port numeric barriers from original Swift's UnsafeUnpackExtensions.qll.
    none()
  }

  predicate isAdditionalFlowStep(DataFlow::Node nodeFrom, DataFlow::Node nodeTo) {
    exists(CallExpr initCall, CallExpr call, MemberAccessExpr member, Argument arg |
      // Downloading data to a file taints the path used for subsequent extraction. That is, we
      // want flow from:
      // ```
      // try Data(contentsOf: remoteURL).write(to: source)
      // ```
      // to:
      // ```
      // try SSZipArchive.unzipFile(atPath: sourcePath, toDestination: destinationPath, delegate: nil)
      // ```
      call.getCallee() = member and
      member.getMemberName() = "write" and // `Data::write(to:options?:)` I think.
      member.getBase() = initCall and
      initCall.getCallee().(Identifier).getValue() = "Data" and
      arg = call.getAnArgument() and
      arg.getName() = "to" and
      nodeFrom.isResultValue(initCall) and
      nodeTo.isPostUpdate(arg.getValue())
    )
  }

  predicate observeDiffInformedIncrementalMode() { any() }
}

/**
 * Detect taint flow of tainted data that reaches an unsafe unpack sink.
 */
module UnsafeUnpackFlow = TaintTracking::Global<UnsafeUnpackConfig>;

import UnsafeUnpackFlow::PathGraph

from UnsafeUnpackFlow::PathNode sourceNode, UnsafeUnpackFlow::PathNode sinkNode
where UnsafeUnpackFlow::flowPath(sourceNode, sinkNode)
select sinkNode.getNode(), sourceNode, sinkNode,
  "Unsafe unpacking from a malicious zip retrieved from a remote location."
