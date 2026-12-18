/**
 * @name Abort listener retained after a promise race
 * @description Racing an abort-only promise can leave its listener attached after another promise settles.
 * @kind problem
 * @problem.severity warning
 * @precision medium
 * @id js/abandoned-abort-listener
 * @tags correctness
 *       reliability
 *       experimental
 */

import javascript

/** Holds if the listener completes the promise using one of the executor's callbacks. */
private predicate settlesOnAbort(DataFlow::MethodCallNode listen, DataFlow::FunctionNode executor) {
  exists(DataFlow::ParameterNode settle | settle = executor.getParameter([0, 1]) |
    settle.flowsTo(listen.getArgument(1))
    or
    exists(DataFlow::CallNode call |
      call.getEnclosingFunction() = listen.getCallback(1).getFunction() and
      (
        settle.flowsTo(call.getCalleeNode())
        or
        call.(DataFlow::MethodCallNode).getMethodName() = "then" and
        settle.flowsTo(call.getArgument([0, 1]))
      )
    )
  )
}

/** Gets an inline promise or a call to a helper that returns or directly awaits it. */
private DataFlow::SourceNode abortWait(DataFlow::NewNode promise) {
  result = promise
  or
  exists(DataFlow::CallNode call, Function helper |
    helper = promise.getEnclosingFunction() and
    helper = call.getACallee() and
    (
      helper.getAReturnedExpr() = promise.asExpr()
      or
      helper.getBody().(BlockStmt).getAStmt().(ExprStmt).getExpr().(AwaitExpr).getOperand() =
        promise.asExpr()
    ) and
    (
      result = call
      or
      result.(DataFlow::MethodCallNode).calls(call, "then")
    )
  )
}

/** Gets a cleanup call that runs when the race either fulfills or rejects. */
private DataFlow::CallNode raceCleanup(DataFlow::MethodCallNode race) {
  exists(AwaitExpr waited, TryStmt guard |
    race.flowsTo(waited.getOperand().flow()) and
    waited.getEnclosingStmt().getParentStmt() = guard.getBody() and
    result.getInvokeExpr() = guard.getFinally().getStmt(0).(ExprStmt).getExpr()
  )
  or
  exists(Function callback |
    callback = race.getAMemberCall("finally").getCallback(0).getFunction() and
    result.getInvokeExpr() = [callback.getBody(), callback.getBodyStmt(0).(ExprStmt).getExpr()]
  )
}

/** Holds if the race removes the listener directly or aborts its cleanup signal. */
private predicate raceDetachesListener(
  DataFlow::MethodCallNode race, DataFlow::MethodCallNode listen, DataFlow::ParameterNode signal
) {
  exists(DataFlow::CallNode cleanup | cleanup = raceCleanup(race) |
    cleanup.(DataFlow::MethodCallNode).getMethodName() = "removeEventListener" and
    cleanup.getArgument(0).getStringValue() = "abort" and
    signal.flowsTo(cleanup.(DataFlow::MethodCallNode).getReceiver()) and
    listen.getArgument(1).getALocalSource() = cleanup.getArgument(1).getALocalSource()
    or
    exists(DataFlow::NewNode controller |
      controller = DataFlow::globalVarRef("AbortController").getAnInstantiation() and
      cleanup = controller.getAMemberCall("abort") and
      controller.getAPropertyRead("signal").flowsTo(listen.getOptionArgument(2, "signal"))
    )
  )
}

from
  DataFlow::MethodCallNode race, DataFlow::ArrayLiteralNode entries, DataFlow::Node wait,
  DataFlow::NewNode promise, DataFlow::FunctionNode executor, DataFlow::MethodCallNode listen,
  DataFlow::ParameterNode signal
where
  race = DataFlow::globalVarRef("Promise").getAMemberCall("race") and
  entries.flowsTo(race.getArgument(0)) and
  entries.getSize() > 1 and
  wait = entries.getAnElement() and
  abortWait(promise).flowsTo(wait) and
  promise = DataFlow::globalVarRef("Promise").getAnInstantiation() and
  executor = promise.getCallback(0) and
  listen.getEnclosingFunction() = executor.getFunction() and
  listen.getMethodName() = "addEventListener" and
  listen.getArgument(0).getStringValue() = "abort" and
  signal.flowsTo(listen.getReceiver()) and
  signal.getAPropertyRead("aborted").asExpr().getEnclosingFunction() =
    [executor.getFunction(), promise.getEnclosingFunction()] and
  settlesOnAbort(listen, executor) and
  not raceDetachesListener(race, listen, signal)
select wait,
  "Remove the abort listener when the race settles, even if this promise is still pending."
