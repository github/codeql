/**
 * @name Fetch timeout cleared before reading the response body
 * @description Clearing a fetch abort timer before reading its response body can leave the body read without that deadline.
 * @kind problem
 * @problem.severity warning
 * @precision medium
 * @id js/fetch-timeout-cleared-before-body
 * @tags correctness
 *       reliability
 *       experimental
 */

import javascript

/** Connects the abort timer, its cleanup, and the fetch that uses the controller's signal. */
private predicate requestTimer(
  DataFlow::CallNode arm, DataFlow::CallNode clear, DataFlow::CallNode fetchCall
) {
  exists(DataFlow::NewNode controller, DataFlow::MethodCallNode abort |
    controller = DataFlow::globalVarRef("AbortController").getAnInstantiation() and
    abort = controller.getAMemberCall("abort") and
    abort.getEnclosingFunction() = arm.getCallback(0).getFunction() and
    arm.getNumArgument() = 2 and
    clear.getNumArgument() = 1 and
    arm.flowsTo(clear.getArgument(0)) and
    controller.getAPropertyRead("signal").flowsTo(fetchCall.getOptionArgument(1, "signal")) and
    arm.getEnclosingFunction() = fetchCall.getEnclosingFunction() and
    clear.getEnclosingFunction() = fetchCall.getEnclosingFunction()
  )
}

/** Resolves platform functions through aliases and injected implementations. */
private module PlatformFunctionConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node source) {
    source = DataFlow::globalVarRef(["fetch", "setTimeout", "clearTimeout"])
  }

  predicate isSink(DataFlow::Node sink) {
    exists(DataFlow::CallNode arm, DataFlow::CallNode clear, DataFlow::CallNode fetchCall |
      requestTimer(arm, clear, fetchCall) and
      sink = [arm, clear, fetchCall].getCalleeNode()
    )
  }

  predicate isAdditionalFlowStep(DataFlow::Node pred, DataFlow::Node succ) {
    succ.(DataFlow::MethodCallNode).calls(pred, "bind")
  }
}

private module PlatformFunctionFlow = DataFlow::Global<PlatformFunctionConfig>;

private predicate callsPlatformFunction(DataFlow::CallNode call, string name) {
  PlatformFunctionFlow::flow(DataFlow::globalVarRef(name), call.getCalleeNode())
}

/** Gets an unconditional cleanup statement or the try statement that owns it. */
private Stmt cleanupStatement(DataFlow::CallNode clear) {
  result.(ExprStmt).getExpr() = clear.asExpr()
  or
  result.(TryStmt).getFinally().getStmt(0).(ExprStmt).getExpr() = clear.asExpr()
}

/** Holds if the body read occurs in a later statement in the same block. */
private predicate readsAfterCleanup(DataFlow::MethodCallNode read, DataFlow::CallNode clear) {
  exists(BlockStmt block, int cleanupIndex, int readIndex |
    block.getStmt(cleanupIndex) = cleanupStatement(clear) and
    block.getStmt(readIndex) = read.asExpr().getEnclosingStmt().getParentStmt*() and
    cleanupIndex < readIndex and
    read.getEnclosingFunction() = clear.getEnclosingFunction()
  )
}

/** Holds if the response comes from the same function or from a helper that cleans up on return. */
private predicate bodyReadAfterTimer(
  DataFlow::MethodCallNode read, DataFlow::CallNode fetchCall, DataFlow::CallNode clear
) {
  exists(AwaitExpr response |
    response.getOperand() = fetchCall.asExpr() and
    (
      response.flow().(DataFlow::SourceNode).flowsTo(read.getReceiver()) and
      readsAfterCleanup(read, clear)
      or
      exists(
        AwaitExpr callerResponse, ReturnStmt ret, TryStmt guard, DataFlow::CallNode wrapperCall
      |
        ret.getExpr() = response and
        ret.getParentStmt() = guard.getBody() and
        guard.getFinally().getStmt(0).(ExprStmt).getExpr() = clear.asExpr() and
        wrapperCall.getACallee() = fetchCall.getEnclosingFunction() and
        callerResponse.getOperand() = wrapperCall.asExpr() and
        callerResponse.flow().(DataFlow::SourceNode).flowsTo(read.getReceiver())
      )
    )
  )
}

from
  DataFlow::CallNode arm, DataFlow::CallNode clear, DataFlow::CallNode fetchCall,
  DataFlow::MethodCallNode read
where
  requestTimer(arm, clear, fetchCall) and
  read.getMethodName() = ["arrayBuffer", "blob", "bytes", "formData", "json", "text"] and
  // A separately managed body read can use its own deadline.
  read.asExpr() = [any(AwaitExpr a).getOperand(), any(ReturnStmt r).getExpr()] and
  bodyReadAfterTimer(read, fetchCall, clear) and
  callsPlatformFunction(arm, "setTimeout") and
  callsPlatformFunction(clear, "clearTimeout") and
  callsPlatformFunction(fetchCall, "fetch")
select read, "This response body read starts after its fetch timeout is cleared."
