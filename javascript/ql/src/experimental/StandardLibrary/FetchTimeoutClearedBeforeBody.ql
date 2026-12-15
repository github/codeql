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

/** Holds if `first` runs before `later` in the same block, possibly enclosing `later`. */
private predicate precedes(Stmt first, Stmt later) {
  exists(BlockStmt block, int i, int j |
    block.getStmt(i) = first and block.getStmt(j) = later.getParentStmt*() and i < j
  )
}

/** Gets a try statement with an unconditional clear in its finally block. */
private TryStmt clearsOnExit(DataFlow::CallNode clear) {
  result.getFinally().getAStmt().(ExprStmt).getExpr() = clear.asExpr()
}

private predicate clearedBefore(DataFlow::CallNode clear, Stmt later) {
  (
    precedes(any(ExprStmt s | s.getExpr() = clear.asExpr()), later)
    or
    precedes(clearsOnExit(clear), later)
  )
}

/** Holds if a helper clears the timer before its caller receives the response. */
private predicate returnsAfterCleanup(AwaitExpr response, DataFlow::CallNode clear) {
  exists(ReturnStmt ret |
    response.flow().(DataFlow::SourceNode).flowsTo(ret.getExpr().flow()) and
    (
      clearedBefore(clear, ret)
      or
      ret.getParentStmt+() = clearsOnExit(clear).getBody()
    )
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
      clearedBefore(clear, read.asExpr().getEnclosingStmt())
      or
      exists(AwaitExpr callerResponse, DataFlow::CallNode wrapperCall |
        returnsAfterCleanup(response, clear) and
        wrapperCall.getACallee() = fetchCall.getEnclosingFunction() and
        callerResponse.getOperand() = wrapperCall.asExpr() and
        callerResponse.flow().(DataFlow::SourceNode).flowsTo(read.getReceiver())
      )
    )
  )
}

/** Holds if another active timer aborts the same request while its body is read. */
private predicate hasBodyTimer(
  DataFlow::MethodCallNode read, DataFlow::CallNode fetchCall, DataFlow::CallNode arm
) {
  exists(DataFlow::NewNode controller, DataFlow::CallNode timer, Stmt use |
    controller = DataFlow::globalVarRef("AbortController").getAnInstantiation() and
    controller.getAPropertyRead("signal").flowsTo(fetchCall.getOptionArgument(1, "signal")) and
    timer = DataFlow::globalVarRef("setTimeout").getACall() and
    timer != arm and
    timer.getCallback(0).getFunction() = controller.getAMemberCall("abort").getEnclosingFunction() and
    timer.getEnclosingFunction() = read.getEnclosingFunction() and
    use = read.asExpr().getEnclosingStmt() and
    precedes(timer.asExpr().getEnclosingStmt(), use) and
    not exists(DataFlow::CallNode cancel |
      cancel = DataFlow::globalVarRef("clearTimeout").getACall() and
      timer.flowsTo(cancel.getArgument(0)) and
      clearedBefore(cancel, use)
    )
  )
}

/** Holds if the read races a promise that rejects on a separate deadline. */
private predicate racesDeadline(DataFlow::MethodCallNode read) {
  exists(
    DataFlow::ArrayLiteralNode inputs, DataFlow::NewNode deadline, DataFlow::FunctionNode executor,
    DataFlow::CallNode timer, DataFlow::CallNode reject
  |
    inputs.flowsTo(DataFlow::globalVarRef("Promise").getAMemberCall("race").getArgument(0)) and
    read.flowsTo(inputs.getAnElement()) and
    deadline = DataFlow::globalVarRef("Promise").getAnInstantiation() and
    deadline.flowsTo(inputs.getAnElement()) and
    executor = deadline.getCallback(0) and
    timer = DataFlow::globalVarRef("setTimeout").getACall() and
    timer.getEnclosingFunction() = executor.getFunction() and
    reject.getEnclosingFunction() = timer.getCallback(0).getFunction() and
    executor.getParameter(1).flowsTo(reject.getCalleeNode())
  )
}

from
  DataFlow::CallNode arm, DataFlow::CallNode clear, DataFlow::CallNode fetchCall,
  DataFlow::MethodCallNode read
where
  requestTimer(arm, clear, fetchCall) and
  read.getMethodName() = ["arrayBuffer", "blob", "bytes", "formData", "json", "text"] and
  not hasBodyTimer(read, fetchCall, arm) and
  not racesDeadline(read) and
  bodyReadAfterTimer(read, fetchCall, clear) and
  callsPlatformFunction(arm, "setTimeout") and
  callsPlatformFunction(clear, "clearTimeout") and
  callsPlatformFunction(fetchCall, "fetch")
select read, "This response body read starts after its fetch timeout is cleared."
